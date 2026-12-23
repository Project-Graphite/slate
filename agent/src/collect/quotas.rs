mod antigravity;
mod claude;
mod codex;
mod codexbar;
pub mod engine;
mod remote;
mod services;

use crate::actions::CREATE_NO_WINDOW;
use crate::config::Config;
use crate::hub::Hub;
use crate::local::BEACON;
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::Account;
use crate::wait::until;
use engine::{HEALTHY, Outcome, Sources, span};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use ureq::Agent;
use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredFree, CredReadW};
use windows::core::w;

const TAIL: u64 = 512 * 1024;
const WEEK_MINUTES: u64 = 10_080;
const ANTIGRAVITY_OPEN: u64 = 60_000;
const ANTIGRAVITY_FRESH: u64 = 900_000;
const ANTIGRAVITY_AFTER_FAILURE: u64 = 1_800_000;
const ANTIGRAVITY_PATIENCE: Duration = Duration::from_secs(20);
const REFRESH_PATIENCE: Duration = Duration::from_secs(13);
const BEACON_TRUSTED: u64 = 600_000;
const LIVE_STALE: u64 = 360_000;
const EXTERNAL_FRESH: u64 = 600_000;
const CLAUDE_OLD: u64 = 1_800_000;

static HUB: OnceLock<Arc<Hub>> = OnceLock::new();

pub fn register(registry: &mut Registry) {
    let _ = HUB.set(registry.hub.clone());
    registry.service(&services::ACCOUNTS);
    registry.service(&services::OPTIONS);
}

#[derive(Default)]
struct Timed {
    next: u64,
    value: Value,
    busy: bool,
}

fn behind(
    slot: &Arc<Mutex<Timed>>,
    now: u64,
    work: impl FnOnce(&Value) -> (Option<Value>, u64) + Send + 'static,
) -> Value {
    let mut reading = slot.lock().unwrap();
    if now >= reading.next && !reading.busy {
        reading.busy = true;
        let previous = reading.value.clone();
        let slot = slot.clone();
        std::thread::spawn(move || {
            let (value, wait) = work(&previous);
            let mut reading = slot.lock().unwrap();
            reading.busy = false;
            reading.next = now + wait;
            if let Some(value) = value {
                reading.value = value;
            }
            drop(reading);
            if let Some(hub) = HUB.get() {
                hub.poke("quotas");
            }
        });
    }
    reading.value.clone()
}

pub struct Quotas {
    config: Arc<Config>,
    agent: Agent,
    sources: Sources,
    antigravity: Arc<Mutex<Timed>>,
    codexbar: Arc<Mutex<Timed>>,
    spend: Arc<Mutex<Timed>>,
    plans: Mutex<HashMap<String, (u64, Option<String>)>>,
}

impl Quotas {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            agent: engine::agent(),
            sources: Sources::default(),
            antigravity: Arc::default(),
            codexbar: Arc::default(),
            spend: Arc::default(),
            plans: Mutex::default(),
        }
    }

    pub fn read(&self) -> Option<Value> {
        let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
        let now = now_ms();
        let options = self.config.account("limit-sources");
        let switched = |key: &str| options.as_ref().is_some_and(|options| options.on(key));
        let accounts = self.config.accounts("limits");
        let program = codexbar::program();
        let mut cards = std::thread::scope(|scope| {
            let claude = scope.spawn(|| self.claude(&home, switched("wsl"), now));
            let codex = scope.spawn(|| self.codex(&home, switched("codex"), now));
            let grok = scope.spawn(|| self.grok(&home, now));
            let vibe = scope.spawn(|| self.vibe(&home, now));
            let added = accounts
                .iter()
                .map(|account| scope.spawn(move || self.added(account, now)))
                .collect::<Vec<_>>();
            [claude, codex, grok, vibe]
                .into_iter()
                .chain(added)
                .map(|job| job.join().unwrap_or_default())
                .collect::<Vec<_>>()
        });
        cards.insert(2, self.antigravity(&home, now));
        cards.push(command_code());
        let external = self.codexbar(program.as_deref(), now);
        let spend = self.spend(program.as_deref().filter(|_| switched("spend")), now);
        cards.retain(|card| !card.is_null());
        let mut cards = preferred(cards, external, now);
        if !spend.is_null() {
            cards.push(spend);
        }
        Some(cards.into())
    }

    fn ask(
        &self,
        key: &str,
        who: (&str, &str),
        healthy: u64,
        sign_in: impl FnOnce() -> Result<Option<String>, String>,
        fetch: impl FnOnce(&str) -> Outcome,
    ) -> Value {
        let source = self.sources.get(key);
        let mut state = source.lock().unwrap();
        state.ask(now_ms(), who, healthy, sign_in, fetch);
        state.card.clone().unwrap_or_default()
    }

    fn claude(&self, home: &Path, wsl: bool, now: u64) -> Value {
        let beacon = self
            .config
            .allows("beacon")
            .then(|| BEACON.ask(&json!({"op": "snapshot"})).ok())
            .flatten()
            .and_then(|reply| beacon_limits(&reply["snapshot"]["account_usage"]));
        let trusted = beacon
            .as_ref()
            .is_some_and(|beacon| claude::cached_at(beacon) + BEACON_TRUSTED > now);
        let local = newer(claude(home), beacon);
        let fresh = trusted || claude::cached_at(&local) + HEALTHY > now;
        let folder = claude::folder(home);
        let direct = self.claude_account(
            "claude",
            "Claude",
            || {
                if wsl && !folder.join(".credentials.json").is_file() {
                    claude::in_wsl().unwrap_or(folder)
                } else {
                    folder
                }
            },
            fresh,
            now,
        );
        let plan = direct["plan"].clone();
        let mut card = newer(direct, Some(local).filter(|local| !local.is_null()));
        if card.is_object() {
            card["id"] = "claude".into();
            if card["plan"].is_null() {
                card["plan"] = plan;
            }
        }
        card
    }

    fn claude_account(
        &self,
        id: &str,
        name: &str,
        folder: impl FnOnce() -> PathBuf,
        fresh: bool,
        now: u64,
    ) -> Value {
        let source = self.sources.get(id);
        let mut state = source.lock().unwrap();
        let kept = self
            .config
            .folder()
            .join(format!("limits-{}.json", id.replace('@', "-")));
        if state.next == 0
            && state.card.is_none()
            && let Some(saved) = fs::read(&kept)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        {
            state.next = saved["next"]
                .as_u64()
                .unwrap_or_default()
                .min(now + 3_605_000);
            state.card = Some(saved["card"].clone()).filter(|card| !card.is_null());
        }
        let old = state
            .card
            .as_ref()
            .is_some_and(|card| claude::cached_at(card) + CLAUDE_OLD <= now);
        if (!fresh || old) && now >= state.next {
            let mut plan = String::new();
            state.ask(
                now,
                (id, name),
                HEALTHY,
                || {
                    Ok(claude::sign_in(&folder(), now)?.map(|sign_in| {
                        plan = sign_in.plan;
                        sign_in.token
                    }))
                },
                |token| {
                    let card = json!({"id": id, "name": name});
                    claude::read(&self.agent, claude::URL, token, card, now)
                },
            );
            if let Some(card) = &mut state.card
                && !plan.is_empty()
            {
                card["plan"] = plan.into();
            }
            let saved = json!({"next": state.next, "card": state.card}).to_string();
            if let Err(error) = crate::config::write(&kept, saved.as_bytes()) {
                crate::log::write(&format!("The Claude limits were not kept: {error}"));
            }
        }
        state.card.clone().unwrap_or_default()
    }

    fn codex(&self, home: &Path, live: bool, now: u64) -> Value {
        let local = codex(home);
        if !live {
            return local;
        }
        let mut card = self.ask(
            "codex-live",
            ("codex", "Codex"),
            HEALTHY,
            || Ok(Some(String::new())),
            |_| match codex::command() {
                Some(command) => codex::read(command, now),
                None => Outcome::Failed("The Codex program is not on this PC".to_owned()),
            },
        );
        if card["at"].as_u64().is_some_and(|at| at + LIVE_STALE > now) {
            card["details"] = local["details"].clone();
            card
        } else if local.is_null() {
            card
        } else {
            let mut local = local;
            local["error"] = card["error"].take();
            local
        }
    }

    fn antigravity(&self, home: &Path, now: u64) -> Value {
        let home = home.to_owned();
        behind(&self.antigravity, now, move |kept| {
            let (mut value, wait) = match antigravity::read(&antigravity::running(), now) {
                Some(plan) => (plan, ANTIGRAVITY_OPEN),
                None => match antigravity(&home) {
                    Ok(plan) if plan.is_null() => (plan, ANTIGRAVITY_OPEN),
                    Ok(plan) => (plan, ANTIGRAVITY_FRESH),
                    Err(error) => {
                        crate::log::write(&format!("Antigravity limits: {error}"));
                        (failed_antigravity(kept, error), ANTIGRAVITY_AFTER_FAILURE)
                    }
                },
            };
            if value.is_object() {
                value["id"] = "antigravity".into();
            }
            (Some(value), wait)
        })
    }

    fn plan(&self, key: String, now: u64, read: impl FnOnce() -> Option<String>) -> Option<String> {
        let mut plans = self.plans.lock().unwrap();
        let known = plans.entry(key).or_default();
        if now >= known.0 {
            let found = read();
            known.0 = now
                + if found.is_some() {
                    6 * 3_600_000
                } else {
                    1_800_000
                };
            known.1 = found.or(known.1.take());
        }
        known.1.clone()
    }

    fn grok(&self, home: &Path, now: u64) -> Value {
        let file = std::env::var_os("GROK_HOME")
            .map_or_else(|| home.join(".grok"), PathBuf::from)
            .join("auth.json");
        if !file.is_file() {
            return Value::Null;
        }
        let fallback = Cell::new("Grok");
        self.ask(
            "grok",
            ("grok", "Grok"),
            HEALTHY,
            || {
                let auth = json_file(&file).ok_or("The Grok sign-in file cannot be read")?;
                Ok(remote::grok_sign_in(&auth, now)?.map(|(token, plan)| {
                    fallback.set(plan);
                    token
                }))
            },
            |token| {
                let plan = self.plan(format!("grok {token}"), now, || {
                    remote::grok_plan(&self.agent, remote::GROK, token)
                });
                let plan = plan.as_deref().unwrap_or(fallback.get());
                remote::grok(&self.agent, remote::GROK, token, plan, now)
            },
        )
    }

    fn vibe(&self, home: &Path, now: u64) -> Value {
        let folder =
            std::env::var_os("VIBE_HOME").map_or_else(|| home.join(".vibe"), PathBuf::from);
        if !folder.is_dir() {
            return Value::Null;
        }
        self.ask(
            "vibe",
            ("vibe", "Mistral Vibe"),
            HEALTHY,
            || Ok(vibe_key(&folder)),
            |key| remote::vibe(&self.agent, remote::MISTRAL, key, now),
        )
    }

    fn added(&self, account: &Account, now: u64) -> Value {
        let provider = account.text("provider");
        let label = account.text("name");
        let (kind, name) = match provider {
            "claude" => ("claude", "Claude"),
            "ollama" => ("ollama", "Ollama"),
            "zai" => ("zai", "Z.ai"),
            "cline" => ("cline", "Cline"),
            _ => ("minimax", "MiniMax"),
        };
        let name = if label.is_empty() {
            name.to_owned()
        } else {
            format!("{name}, {label}")
        };
        let id = format!("{kind}@{}", account.id);
        let mut card = match provider {
            "claude" => {
                let folder = PathBuf::from(account.text("folder"));
                self.claude_account(&id, &name, || folder, false, now)
            }
            "cline" => {
                let signed = RefCell::new(None);
                self.ask(
                    &id,
                    (&id, &name),
                    300_000,
                    || {
                        Ok(cline_file(now)?.map(|sign_in| {
                            let token = sign_in.token.clone();
                            signed.replace(Some(sign_in));
                            token
                        }))
                    },
                    |token| {
                        let plan = self.plan(format!("cline {token}"), now, || {
                            remote::cline_plan(&self.agent, remote::CLINE, token)
                        });
                        match &*signed.borrow() {
                            Some(sign_in) => remote::cline(
                                &self.agent,
                                remote::CLINE,
                                sign_in,
                                plan.as_deref(),
                                now,
                            ),
                            None => Outcome::Failed("Sign in to Cline on this PC".to_owned()),
                        }
                    },
                )
            }
            _ => self.ask(
                &id,
                (&id, &name),
                HEALTHY,
                || {
                    key(account)
                        .map(Some)
                        .ok_or_else(|| "Add the API key in Slate on the PC".to_owned())
                },
                |key| match provider {
                    "ollama" => remote::ollama(&self.agent, remote::OLLAMA, key, now),
                    "zai" => remote::zai(&self.agent, remote::ZAI, key, now),
                    "minimax" => remote::minimax(&self.agent, &remote::MINIMAX, key, now),
                    _ => remote::minimax(&self.agent, &remote::MINIMAX_CHINA, key, now),
                },
            ),
        };
        if card.is_object() {
            card["id"] = id.into();
            card["name"] = name.into();
        }
        card
    }

    fn codexbar(&self, program: Option<&Path>, now: u64) -> Vec<Value> {
        let Some(program) = program.map(Path::to_owned) else {
            return Vec::new();
        };
        behind(&self.codexbar, now, move |previous| {
            match codexbar::read(&program, now) {
                Some(latest) => (Some(held(previous.clone(), latest, now).into()), HEALTHY),
                None => (None, 60_000),
            }
        })
        .as_array()
        .cloned()
        .unwrap_or_default()
    }

    fn spend(&self, program: Option<&Path>, now: u64) -> Value {
        let Some(program) = program.map(Path::to_owned) else {
            return Value::Null;
        };
        behind(&self.spend, now, move |_| {
            match codexbar::spend(&program, now) {
                Some(card) => (Some(card), 1_200_000),
                None => (None, 300_000),
            }
        })
    }

    pub fn act(self: &Arc<Self>, message: &Value) -> Result<Value, String> {
        if message["act"] != "quotas.refresh" {
            return Err("unknown limits action".to_owned());
        }
        let quotas = self.clone();
        let (done, result) = channel();
        std::thread::spawn(move || {
            let beacon = if BEACON.running(&quotas.config) {
                BEACON
                    .ask_within(REFRESH_PATIENCE * 4, &json!({"op": "refresh_usage"}))
                    .map(drop)
            } else {
                Ok(())
            };
            quotas.antigravity.lock().unwrap().next = 0;
            quotas.codexbar.lock().unwrap().next = 0;
            quotas.spend.lock().unwrap().next = 0;
            quotas.read();
            if !until(REFRESH_PATIENCE, || {
                [&quotas.antigravity, &quotas.codexbar, &quotas.spend]
                    .iter()
                    .all(|slot| !slot.lock().unwrap().busy)
            }) {
                return;
            }
            let failed = quotas
                .read()
                .iter()
                .flat_map(|cards| cards.as_array().into_iter().flatten())
                .filter_map(|card| {
                    Some(format!(
                        "{}: {}",
                        card["name"].as_str()?,
                        card["error"].as_str()?
                    ))
                })
                .chain(beacon.err())
                .collect::<Vec<_>>();
            let _ = done.send(failed);
        });
        match result.recv_timeout(REFRESH_PATIENCE) {
            Ok(failed) if failed.is_empty() => Ok("Limits are up to date".into()),
            Ok(failed) => Err(failed.join(". ")),
            Err(_) => Ok("The limits are still being read and will follow".into()),
        }
    }
}

fn json_file(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn key(account: &Account) -> Option<String> {
    account.secret("key").or_else(|| {
        let variable = match account.text("provider") {
            "ollama" => "OLLAMA_API_KEY",
            "zai" => "ZAI_API_KEY",
            "minimax" => "MINIMAX_API_KEY",
            "minimax-china" => "MINIMAX_CN_API_KEY",
            _ => return None,
        };
        std::env::var(variable)
            .ok()
            .filter(|key| !key.trim().is_empty())
    })
}

fn vibe_key(folder: &Path) -> Option<String> {
    std::env::var("MISTRAL_API_KEY")
        .ok()
        .or_else(|| {
            fs::read_to_string(folder.join(".env"))
                .ok()?
                .lines()
                .find_map(|line| line.trim().strip_prefix("MISTRAL_API_KEY="))
                .map(|key| key.trim().trim_matches(['"', '\'']).to_owned())
        })
        .or_else(|| {
            crate::credentials::read_named("ai.mistral.vibe").map(|key| key.replace('\0', ""))
        })
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
}

fn cline_file(now: u64) -> Result<Option<remote::Cline>, String> {
    let data = std::env::var_os("CLINE_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("CLINE_DIR")
                .map(PathBuf::from)
                .or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".cline")))
                .map(|home| home.join("data"))
        });
    let file = data.and_then(|data| json_file(&data.join(r"settings\providers.json")));
    remote::cline_sign_in(&file.unwrap_or_default(), now)
}

fn command_code() -> Value {
    let Some(file) = std::env::var_os("APPDATA")
        .map(|data| PathBuf::from(data).join(r"Command Code\app-state.json"))
    else {
        return Value::Null;
    };
    let written = fs::metadata(&file)
        .and_then(|found| found.modified())
        .ok()
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_millis() as u64);
    json_file(&file)
        .and_then(|state| remote::command_code(&state, written))
        .unwrap_or_default()
}

fn held(previous: Value, latest: Vec<Value>, now: u64) -> Vec<Value> {
    let measured = |card: &Value| {
        card["error"].is_null()
            && card["windows"]
                .as_array()
                .is_some_and(|all| !all.is_empty())
    };
    latest
        .into_iter()
        .map(|card| {
            let old = previous
                .as_array()
                .into_iter()
                .flatten()
                .find(|old| old["id"] == card["id"]);
            match old {
                Some(old)
                    if !measured(&card)
                        && measured(old)
                        && claude::cached_at(old) + codexbar::HELD > now =>
                {
                    old.clone()
                }
                _ => card,
            }
        })
        .collect()
}

fn preferred(local: Vec<Value>, external: Vec<Value>, now: u64) -> Vec<Value> {
    let measured = |card: &Value| {
        card["error"].is_null()
            && card["windows"]
                .as_array()
                .is_some_and(|all| !all.is_empty())
    };
    let gemini = |card: &Value| {
        card["windows"].as_array().is_some_and(|windows| {
            windows.iter().any(|window| {
                window["name"]
                    .as_str()
                    .is_some_and(|name| name.contains("Gemini"))
            })
        })
    };
    let mut cards = local;
    for other in external {
        match cards.iter_mut().find(|card| card["id"] == other["id"]) {
            Some(card) => {
                let fresh = measured(&other) && claude::cached_at(&other) + EXTERNAL_FRESH > now;
                if (fresh && !(gemini(card) && !gemini(&other)))
                    || !measured(card) && measured(&other)
                {
                    let details = card["details"].take();
                    *card = other;
                    card["details"] = details;
                }
            }
            None => cards.push(other),
        }
    }
    cards
}

fn said(reached: bool, credits: Option<String>) -> Option<String> {
    let said = reached
        .then(|| "Limit reached".to_owned())
        .into_iter()
        .chain(credits)
        .collect::<Vec<_>>();
    (!said.is_empty()).then(|| said.join(". "))
}

fn credits(unlimited: &Value, has: &Value, balance: &Value) -> Option<String> {
    if unlimited == &Value::Bool(true) {
        Some("Credits: unlimited".to_owned())
    } else if has == &Value::Bool(false) {
        Some("Credits not enabled".to_owned())
    } else {
        let balance = balance.as_str()?.parse::<f64>().ok()?;
        Some(format!("Credits: {}", (balance * 100.).round() / 100.))
    }
}

fn counted(tokens: f64) -> String {
    match tokens {
        tokens if tokens >= 1e6 => format!("{:.1}M", tokens / 1e6),
        tokens if tokens >= 1e3 => format!("{:.1}k", tokens / 1e3),
        tokens => format!("{tokens:.0}"),
    }
}

fn newer(cached: Value, beacon: Option<Value>) -> Value {
    match beacon {
        Some(mut beacon) if beacon["at"].as_u64() > cached["at"].as_u64() => {
            if let Some(windows) = beacon["windows"].as_array_mut() {
                let others = cached["windows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|old| windows.iter().all(|new| new["name"] != old["name"]))
                    .cloned()
                    .collect::<Vec<_>>();
                windows.extend(others);
            }
            beacon
        }
        _ => cached,
    }
}

fn beacon_limits(usage: &Value) -> Option<Value> {
    let windows = [
        ("five_hour", "5 hours", 300),
        ("seven_day", "Week", WEEK_MINUTES),
    ]
    .into_iter()
    .filter_map(|(key, name, minutes)| {
        Some(json!({
            "name": name,
            "used": usage[format!("{key}_percent")].as_f64()?,
            "resets": usage[format!("{key}_resets_at")],
            "minutes": minutes,
        }))
    })
    .collect::<Vec<_>>();
    (!windows.is_empty())
        .then(|| json!({"name": "Claude", "at": usage["fetched_ms"], "windows": windows}))
}

fn signed_in() -> bool {
    let mut found = std::ptr::null_mut();
    unsafe {
        let there = CredReadW(
            w!("gemini:antigravity"),
            CRED_TYPE_GENERIC,
            None,
            &mut found,
        )
        .is_ok();
        if there {
            CredFree(found.cast());
        }
        there
    }
}

fn antigravity(home: &Path) -> Result<Value, String> {
    let program = home.join(r".gemini\bin\agy.exe");
    if !program.is_file() || !signed_in() {
        return Ok(Value::Null);
    }
    let output = std::env::temp_dir().join(format!("slate-agy-{}.json", std::process::id()));
    let file = File::create(&output).map_err(|error| error.to_string())?;
    let mut running = Command::new(program)
        .args(["usage", "--json"])
        .current_dir(std::env::temp_dir())
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env("BROWSER", "false")
        .env_remove("SSH_CONNECTION")
        .env_remove("SSH_CLIENT")
        .env_remove("SSH_TTY")
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|error| error.to_string())?;
    let ended = until(ANTIGRAVITY_PATIENCE, || {
        running.try_wait().is_ok_and(|status| status.is_some())
    });
    if !ended {
        running.kill().map_err(|error| error.to_string())?;
    }
    let text = fs::read(&output);
    let _ = fs::remove_file(&output);
    if !ended {
        return Err("agy did not answer in time".to_owned());
    }
    text.ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .and_then(|reply| antigravity_limits(&reply, now_ms()))
        .ok_or_else(|| "agy gave no usage".to_owned())
}

fn failed_antigravity(kept: &Value, error: String) -> Value {
    let mut card = if kept.is_object() {
        kept.clone()
    } else {
        json!({"name": "Antigravity", "windows": []})
    };
    card["error"] = error.into();
    card
}

fn antigravity_limits(reply: &Value, now: u64) -> Option<Value> {
    if reply["status"] != "SUCCESS" || reply["command"]["name"] != "usage" {
        return None;
    }
    let windows = reply["command"]["data"]["groups"]
        .as_array()?
        .iter()
        .flat_map(|group| {
            let models = if group["name"]
                .as_str()
                .is_some_and(|name| name.starts_with("Gemini"))
            {
                "Gemini"
            } else {
                "Claude and GPT"
            };
            group["buckets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|bucket| bucket["disabled"] != true)
                .filter_map(move |bucket| {
                    let (span, minutes) = match bucket["window"].as_str()? {
                        "5h" => ("5 hours", 300),
                        "weekly" => ("Week", WEEK_MINUTES),
                        _ => return None,
                    };
                    let left = bucket["remaining_fraction"]
                        .as_f64()
                        .filter(|left| (0. ..=1.).contains(left))?;
                    Some(json!({
                        "name": format!("{span}, {models}"),
                        "used": ((1. - left) * 1_000.).round() / 10.,
                        "resets": bucket["reset_time"],
                        "minutes": minutes,
                    }))
                })
        })
        .collect::<Vec<_>>();
    (!windows.is_empty()).then(|| json!({"name": "Antigravity", "at": now, "windows": windows}))
}

fn claude(home: &Path) -> Value {
    json_file(&home.join(".claude.json"))
        .and_then(|config| claude_limits(&config["cachedUsageUtilization"]))
        .unwrap_or_default()
}

fn claude_limits(cached: &Value) -> Option<Value> {
    let windows = cached["utilization"]
        .as_object()?
        .iter()
        .filter_map(|(key, window)| {
            Some(json!({
                "name": match key.as_str() {
                    "five_hour" => "5 hours".to_owned(),
                    "seven_day" => "Week".to_owned(),
                    other => format!("Week, {}", capital(other.strip_prefix("seven_day_")?)),
                },
                "used": window["utilization"].as_f64()?,
                "resets": window["resets_at"],
                "minutes": if key == "five_hour" { 300 } else { WEEK_MINUTES },
            }))
        })
        .collect::<Vec<_>>();
    (!windows.is_empty())
        .then(|| json!({"name": "Claude", "at": cached["fetchedAtMs"], "windows": windows}))
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn codex(home: &Path) -> Value {
    newest(&home.join(r".codex\sessions"), 3)
        .into_iter()
        .take(5)
        .find_map(|(_, path)| codex_limits(&tail(&path)?))
        .unwrap_or_default()
}

fn codex_limits(text: &str) -> Option<Value> {
    text.lines()
        .rev()
        .filter(|line| line.contains(r#""rate_limits":{"#))
        .find_map(|line| {
            let line = serde_json::from_str::<Value>(line).ok()?;
            let limits = &line["payload"]["rate_limits"];
            let windows = ["primary", "secondary"]
                .into_iter()
                .filter_map(|key| {
                    let window = &limits[key];
                    Some(json!({
                        "minutes": window["window_minutes"],
                        "name": span(window["window_minutes"].as_u64()?),
                        "used": window["used_percent"].as_f64()?,
                        "resets": window["resets_at"].as_u64().map(|seconds| seconds * 1_000),
                    }))
                })
                .collect::<Vec<_>>();
            let balance = &limits["credits"];
            let extra = said(
                windows.iter().any(|window| window["used"].as_f64() >= Some(100.))
                    || limits["rate_limit_reached_type"].is_string()
                    || limits["spend_control_reached"] == true,
                credits(&balance["unlimited"], &balance["has_credits"], &balance["balance"]),
            );
            let plan = limits["plan_type"].as_str().map(capital);
            (!windows.is_empty()).then(|| {
                json!({"id": "codex", "name": "Codex", "plan": plan, "at": line["timestamp"].as_str().and_then(engine::iso_ms), "windows": windows, "extra": extra, "details": codex_session(text)})
            })
        })
}

fn codex_session(text: &str) -> Vec<String> {
    let mut model = None;
    let mut used = None;
    for line in text.lines().rev() {
        if model.is_some() && used.is_some() {
            break;
        }
        if !line.contains(r#""token_count""#) && !line.contains(r#""turn_context""#) {
            continue;
        }
        let Ok(mut line) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if model.is_none() && line["type"] == "turn_context" {
            let payload = &line["payload"];
            model = payload["model"]
                .as_str()
                .map(|model| match payload["effort"].as_str() {
                    Some(effort) => format!("{model}, {effort}"),
                    None => model.to_owned(),
                });
        }
        if used.is_none()
            && line["payload"]["type"] == "token_count"
            && line["payload"]["info"].is_object()
        {
            used = Some(line["payload"]["info"].take());
        }
    }
    let used = used.unwrap_or_default();
    let count = |of: &str, key: &str| used[of][key].as_f64().map(counted);
    let total = |key: &str| count("total_token_usage", key);
    [
        model.map(|model| format!("Latest session: {model}")),
        total("total_tokens").map(|tokens| format!("Session tokens: {tokens}")),
        total("input_tokens")
            .zip(total("output_tokens"))
            .map(|(input, output)| {
                format!(
                    "In {input}, out {output}, cached {}, reasoning {}",
                    total("cached_input_tokens").unwrap_or_else(|| "0".to_owned()),
                    total("reasoning_output_tokens").unwrap_or_else(|| "0".to_owned())
                )
            }),
        count("last_token_usage", "input_tokens")
            .zip(used["model_context_window"].as_f64().map(counted))
            .map(|(last, window)| format!("Last input {last} of {window} context")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn newest(folder: &Path, depth: usize) -> Vec<(SystemTime, PathBuf)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut files = if depth > 0 {
        let mut folders = entries
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect::<Vec<_>>();
        folders.sort();
        folders
            .iter()
            .rev()
            .map(|folder| newest(folder, depth - 1))
            .filter(|files| !files.is_empty())
            .take(if depth == 1 { 14 } else { 2 })
            .flatten()
            .collect::<Vec<_>>()
    } else {
        entries
            .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
            .collect()
    };
    files.sort_by(|a, b| b.cmp(a));
    files
}

pub fn tail(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL)))
        .ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_windows_are_named() {
        let limits = claude_limits(&json!({"fetchedAtMs": 5, "utilization": {
            "five_hour": {"utilization": 42, "resets_at": "2026-12-22T00:00:00Z"},
            "seven_day_fable": {"utilization": 93.0, "resets_at": null},
            "extra": null
        }}))
        .unwrap();
        assert_eq!(limits["windows"][0]["name"], "5 hours");
        assert_eq!(limits["windows"][1]["name"], "Week, Fable");
        assert!(claude_limits(&Value::Null).is_none());
    }

    #[test]
    fn the_last_codex_reading_wins() {
        let line = |percent: u32| {
            format!(
                r#"{{"timestamp":"t{percent}","payload":{{"rate_limits":{{"primary":{{"used_percent":{percent},"window_minutes":300,"resets_at":5}},"secondary":null}}}}}}"#
            )
        };
        let limits = codex_limits(&format!("{}\n{}\nnot json", line(10), line(20))).unwrap();
        assert_eq!(limits["windows"][0]["used"], 20.);
        assert_eq!(limits["windows"][0]["name"], "5 hours");
    }

    #[test]
    fn antigravity_limits_turn_what_is_left_into_what_is_used() {
        let reply = json!({"status": "SUCCESS", "command": {"name": "usage", "data": {"groups": [
            {"name": "Gemini Models", "buckets": [
                {"window": "weekly", "remaining_fraction": 0.97, "reset_time": "2026-12-28T12:00:00Z"},
                {"window": "5h", "remaining_fraction": 0.5, "disabled": true}
            ]},
            {"name": "Claude and GPT models", "buckets": [{"window": "5h", "remaining_fraction": 1}]}
        ]}}});
        let limits = antigravity_limits(&reply, 7).unwrap();
        assert_eq!(limits["windows"][0]["name"], "Week, Gemini");
        assert_eq!(limits["windows"][0]["used"], 3.0);
        assert_eq!(limits["windows"][1]["name"], "5 hours, Claude and GPT");
        assert_eq!(limits["windows"].as_array().unwrap().len(), 2);
        assert!(antigravity_limits(&json!({"status": "SUCCESS"}), 7).is_none());
        assert_eq!(newer(json!({"at": 5}), Some(json!({"at": 9})))["at"], 9);
        assert_eq!(newer(json!({"at": 5}), None)["at"], 5);
        let merged = newer(
            json!({"at": 5, "windows": [{"name": "Week", "used": 1}, {"name": "Week, Opus", "used": 2}]}),
            Some(json!({"at": 9, "windows": [{"name": "Week", "used": 3}]})),
        );
        assert_eq!(merged["windows"][0]["used"], 3);
        assert_eq!(merged["windows"][1]["name"], "Week, Opus");
    }

    #[test]
    #[ignore = "reads this PC's plan limits"]
    fn show_the_limits() {
        let folder = std::env::temp_dir().join(format!("slate-limits-{}", std::process::id()));
        let config = Arc::new(Config::at(folder).unwrap());
        println!("{:#}", Quotas::new(config).read().unwrap());
    }

    #[test]
    fn codex_tells_its_credits_and_session() {
        let text = [
            r#"{"type":"turn_context","payload":{"model":"m-1","effort":"high"}}"#,
            r#"{"timestamp":"2027-01-15T08:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":1500,"input_tokens":1000,"output_tokens":500},"last_token_usage":{"input_tokens":200},"model_context_window":2000000},"rate_limits":{"plan_type":"plus","primary":{"used_percent":100,"window_minutes":10080},"credits":{"has_credits":true,"balance":"4"}}}}"#,
        ]
        .join("\n");
        let card = codex_limits(&text).unwrap();
        assert_eq!(card["at"], 1_800_000_000_000_u64);
        assert_eq!(card["plan"], "Plus");
        assert_eq!(card["extra"], "Limit reached. Credits: 4");
        assert_eq!(card["details"][0], "Latest session: m-1, high");
        assert_eq!(card["details"][3], "Last input 200 of 2.0M context");
    }

    #[test]
    fn codexbar_wins_only_while_its_reading_is_fresh_and_good_ones_are_held() {
        let good = |id: &str, at: u64| json!({"id": id, "at": at, "windows": [{"name": "Week"}]});
        let now = 10_000_000;
        let merged = preferred(
            vec![good("codex", 1)],
            vec![good("codex", now), good("cursor", now)],
            now,
        );
        assert_eq!(merged[0]["at"], now);
        assert_eq!(merged[1]["id"], "cursor");
        let stale = preferred(vec![good("codex", 1)], vec![good("codex", 2)], now);
        assert_eq!(stale[0]["at"], 1);
        let kept = held(
            json!([good("cursor", now - 1)]),
            vec![json!({"id": "cursor", "windows": [], "error": "no"})],
            now,
        );
        assert_eq!(kept[0]["windows"][0]["name"], "Week");
    }

    #[test]
    fn a_slow_source_does_not_hold_up_the_others() {
        let slot = Arc::new(Mutex::new(Timed::default()));
        let (go, wait) = channel::<()>();
        let first = behind(&slot, 1, move |_| {
            wait.recv().unwrap();
            (Some(json!("read")), 10)
        });
        assert!(first.is_null());
        assert!(behind(&slot, 1, |_| (Some(json!("twice")), 10)).is_null());
        go.send(()).unwrap();
        assert!(until(Duration::from_secs(2), || !slot.lock().unwrap().busy));
        assert_eq!(behind(&slot, 2, |_| (None, 10)), "read");
    }

    #[test]
    fn a_session_resumed_from_an_older_day_counts_as_the_newest() {
        let folder = std::env::temp_dir().join(format!("slate-rollouts-{}", std::process::id()));
        let written = |day: &str, seconds: u64| {
            let path = folder.join(format!(r"2026\01\{day}"));
            fs::create_dir_all(&path).unwrap();
            File::create(path.join(day))
                .unwrap()
                .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
                .unwrap();
        };
        written("01", 300);
        written("02", 100);
        written("03", 200);
        let found = newest(&folder, 3);
        assert!(found[0].1.ends_with("01"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn antigravity_keeps_its_last_reading_and_says_why_it_is_old() {
        let kept = json!({"name": "Antigravity", "windows": [{"name": "Week"}]});
        let card = failed_antigravity(&kept, "agy gave no usage".to_owned());
        assert_eq!(card["windows"], kept["windows"]);
        assert_eq!(card["error"], "agy gave no usage");
        assert_eq!(
            failed_antigravity(&Value::Null, "x".to_owned())["windows"],
            json!([])
        );
    }

    #[test]
    fn old_claude_limits_are_asked_for_again_while_another_reading_is_fresh() {
        let folder = std::env::temp_dir().join(format!("slate-claude-old-{}", std::process::id()));
        let quotas = Quotas::new(Arc::new(Config::at(folder.clone()).unwrap()));
        fs::write(
            folder.join("limits-claude.json"),
            r#"{"next":0,"card":{"id":"claude","at":1,"windows":[]}}"#,
        )
        .unwrap();
        let card = quotas.claude_account("claude", "Claude", || folder.clone(), true, now_ms());
        assert!(card.is_null());
        fs::remove_dir_all(folder).unwrap();
    }
}
