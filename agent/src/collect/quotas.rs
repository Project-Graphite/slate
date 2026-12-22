use crate::actions::CREATE_NO_WINDOW;
use crate::local::BEACON;
use crate::server::now_ms;
use crate::wait::until;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredFree, CredReadW};
use windows::core::w;

const TAIL: u64 = 512 * 1024;
const WEEK_MINUTES: u64 = 10_080;
const ANTIGRAVITY_FRESH: Duration = Duration::from_secs(900);
const ANTIGRAVITY_AFTER_FAILURE: Duration = Duration::from_secs(1_800);
const ANTIGRAVITY_PATIENCE: Duration = Duration::from_secs(20);
const REFRESH_PATIENCE: Duration = Duration::from_secs(13);

#[derive(Default)]
struct Reading {
    plan: Value,
    next: Option<Instant>,
}

#[derive(Default)]
pub struct Quotas {
    antigravity: Mutex<Reading>,
}

impl Quotas {
    pub fn read(&self) -> Option<Value> {
        let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
        let beacon = BEACON
            .ask(&json!({"op": "snapshot"}))
            .map(|mut reply| reply["snapshot"]["account_usage"].take())
            .unwrap_or_default();
        Some(json!(
            [
                newer(claude(&home), beacon_limits(&beacon)),
                codex(&home),
                self.antigravity(&home)
            ]
            .into_iter()
            .filter(|plan| !plan.is_null())
            .collect::<Vec<_>>()
        ))
    }

    fn antigravity(&self, home: &Path) -> Value {
        let mut reading = self.antigravity.lock().unwrap();
        if reading.next.is_none_or(|next| Instant::now() >= next) {
            let read = antigravity(home);
            reading.next = Some(
                Instant::now()
                    + if read.is_ok() {
                        ANTIGRAVITY_FRESH
                    } else {
                        ANTIGRAVITY_AFTER_FAILURE
                    },
            );
            match read {
                Ok(plan) => reading.plan = plan,
                Err(error) => crate::log::write(&format!("Antigravity limits: {error}")),
            }
        }
        reading.plan.clone()
    }

    pub fn act(self: &Arc<Self>, message: &Value) -> Result<Value, String> {
        if message["act"] != "quotas.refresh" {
            return Err("unknown limits action".to_owned());
        }
        let claude = aside(|| BEACON.ask(&json!({"op": "refresh_usage"})).map(drop));
        let quotas = self.clone();
        let antigravity = aside(move || {
            let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
            let mut reading = quotas.antigravity.lock().unwrap();
            reading.plan = antigravity(&home)?;
            reading.next = Some(Instant::now() + ANTIGRAVITY_FRESH);
            Ok(())
        });
        let end = Instant::now() + REFRESH_PATIENCE;
        let failed = [("Claude", claude), ("Antigravity", antigravity)]
            .into_iter()
            .filter_map(|(name, done)| {
                match done.recv_timeout(end.saturating_duration_since(Instant::now())) {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => Some(format!("{name}: {error}")),
                    Err(_) => Some(format!("{name} is still being read")),
                }
            })
            .collect::<Vec<_>>();
        if failed.is_empty() {
            Ok("Limits are up to date".into())
        } else {
            Err(failed.join(". "))
        }
    }
}

fn aside(
    work: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Receiver<Result<(), String>> {
    let (done, result) = channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    result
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
    fs::read(home.join(".claude.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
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
                        "name": match window["window_minutes"].as_u64()? {
                            WEEK_MINUTES => "Week".to_owned(),
                            minutes if minutes % 1_440 == 0 => format!("{} days", minutes / 1_440),
                            minutes => format!("{} hours", minutes / 60),
                        },
                        "used": window["used_percent"].as_f64()?,
                        "resets": window["resets_at"].as_u64().map(|seconds| seconds * 1_000),
                    }))
                })
                .collect::<Vec<_>>();
            (!windows.is_empty())
                .then(|| json!({"name": "Codex", "at": line["timestamp"], "windows": windows}))
        })
}

fn newest(folder: &Path, depth: usize) -> Vec<(SystemTime, PathBuf)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    if depth > 0 {
        let mut folders = entries
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect::<Vec<_>>();
        folders.sort();
        return folders
            .iter()
            .rev()
            .map(|folder| newest(folder, depth - 1))
            .filter(|files| !files.is_empty())
            .take(2)
            .flatten()
            .collect();
    }
    let mut files = entries
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect::<Vec<_>>();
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
        println!("{:#}", Quotas::default().read().unwrap());
    }
}
