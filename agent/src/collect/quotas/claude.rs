use super::engine::{Outcome, get_json, iso_ms, unrecognized, window};
use crate::actions::CREATE_NO_WINDOW;
use serde_json::{Value, json};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use ureq::Agent;

pub const URL: &str = "https://api.anthropic.com/api/oauth/usage";
const MARGIN: u64 = 60_000;
const WEEK: u64 = 10_080;

pub struct SignIn {
    pub token: String,
    pub plan: String,
}

pub fn folder(home: &Path) -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| home.join(".claude"), PathBuf::from)
}

pub fn sign_in(folder: &Path, now: u64) -> Result<Option<SignIn>, String> {
    let Ok(bytes) = fs::read(folder.join(".credentials.json")) else {
        return Ok(None);
    };
    let file = serde_json::from_slice::<Value>(&bytes)
        .map_err(|_| "The Claude Code sign-in file cannot be read".to_owned())?;
    let account = &file["claudeAiOauth"];
    let Some(token) = account["accessToken"]
        .as_str()
        .filter(|token| !token.is_empty())
    else {
        return Ok(None);
    };
    if account["expiresAt"]
        .as_u64()
        .is_some_and(|expires| expires < now + MARGIN)
    {
        return Err("The sign-in expired. It renews when Claude Code runs".to_owned());
    }
    Ok(Some(SignIn {
        token: token.to_owned(),
        plan: plan(
            account["subscriptionType"].as_str().unwrap_or_default(),
            account["rateLimitTier"].as_str().unwrap_or_default(),
        ),
    }))
}

pub fn in_wsl() -> Option<PathBuf> {
    let listed = Command::new("wsl.exe")
        .args(["--list", "--running", "--quiet"])
        .env("WSL_UTF8", "1")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .map(|line| line.trim_matches(['\0', ' ', '\r']))
        .filter(|name| !name.is_empty() && !name.starts_with("docker-"))
        .flat_map(|name| {
            let root = PathBuf::from(format!(r"\\wsl.localhost\{name}"));
            fs::read_dir(root.join("home"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .chain([root.join("root")])
        })
        .map(|home| home.join(".claude"))
        .find(|folder| folder.join(".credentials.json").is_file())
}

fn plan(subscription: &str, tier: &str) -> String {
    let mut plan = super::capital(subscription);
    let times = tier.split_once("max_").map(|(_, times)| times);
    if let Some(times) = times.filter(|times| times.ends_with('x')) {
        if plan != "Max" {
            plan.push_str(" Max");
        }
        plan = format!("{plan} {times}").trim().to_owned();
    }
    plan
}

pub fn read(agent: &Agent, url: &str, token: &str, card: Value, now: u64) -> Outcome {
    let reply = get_json(
        agent,
        url,
        token,
        &[("anthropic-beta", "oauth-2025-04-20")],
        "Claude",
    );
    match reply {
        Ok(reply) => {
            let windows = windows(&reply);
            if windows.is_empty() {
                return unrecognized("Claude");
            }
            let mut card = card;
            card["at"] = now.into();
            card["windows"] = windows.into();
            card["extra"] = extra(&reply).into();
            Outcome::Read(card)
        }
        Err(Outcome::Refused(_)) => Outcome::Refused(
            "Claude did not accept the sign-in. It renews when Claude Code runs".to_owned(),
        ),
        Err(other) => other,
    }
}

fn windows(reply: &Value) -> Vec<Value> {
    let mut windows = reply["limits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|limit| {
            let (name, minutes) = match limit["kind"].as_str().unwrap_or_default() {
                "session" => ("5 hours".to_owned(), Some(300)),
                "weekly_all" => ("Week".to_owned(), Some(WEEK)),
                "weekly_scoped" => (
                    format!(
                        "Week, {}",
                        limit["scope"]["model"]["display_name"]
                            .as_str()
                            .unwrap_or("one model")
                    ),
                    Some(WEEK),
                ),
                other => (super::capital(&other.replace('_', " ")), None),
            };
            window(
                &name,
                limit["percent"].as_f64().unwrap_or_default(),
                limit["resets_at"].clone(),
                minutes,
            )
        })
        .collect::<Vec<_>>();
    if windows.is_empty() {
        for (key, name, minutes) in [("five_hour", "5 hours", 300), ("seven_day", "Week", WEEK)] {
            if let Some(used) = reply[key]["utilization"].as_f64() {
                windows.push(window(
                    name,
                    used,
                    reply[key]["resets_at"].clone(),
                    Some(minutes),
                ));
            }
        }
    }
    if let Some(spend) = spend(&reply["spend"]) {
        windows.push(spend);
    }
    windows
}

fn money(amount: &Value) -> Option<(f64, String)> {
    let minor = amount["amount_minor"].as_f64()?;
    let exponent = amount["exponent"].as_i64().unwrap_or(2).clamp(0, 6) as i32;
    let value = minor / 10_f64.powi(exponent);
    let text = match amount["currency"].as_str().unwrap_or("USD") {
        "USD" => format!("${value:.2}"),
        "EUR" => format!("€{value:.2}"),
        "GBP" => format!("£{value:.2}"),
        other => format!("{other} {value:.2}"),
    };
    Some((value, text))
}

fn spend(spend: &Value) -> Option<Value> {
    if !spend.is_object() || spend["enabled"] == false {
        return None;
    }
    let used = money(&spend["used"]);
    let limit = money(&spend["limit"]);
    let percent = spend["percent"].as_f64().or_else(|| {
        Some(used.as_ref()?.0 / limit.as_ref().filter(|limit| limit.0 > 0.)?.0 * 100.)
    })?;
    let mut shown = window("Monthly spend", percent.clamp(0., 100.), Value::Null, None);
    if let (Some(used), Some(limit)) = (used, limit) {
        shown["note"] = json!(format!("{} of {}", used.1, limit.1));
    }
    Some(shown)
}

fn extra(reply: &Value) -> Option<String> {
    let extra = &reply["extra_usage"];
    let mut said = Vec::new();
    if extra["spend_limit_reached"] == true {
        said.push("Limit reached".to_owned());
    }
    if extra["is_enabled"] == true {
        said.push(format!(
            "Extra usage on, {:.0}% used",
            extra["utilization"].as_f64().unwrap_or_default()
        ));
    }
    (!said.is_empty()).then(|| said.join(". "))
}

pub fn cached_at(card: &Value) -> u64 {
    card["at"]
        .as_u64()
        .or_else(|| iso_ms(card["at"].as_str()?))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::engine::{State, agent, fake};
    use super::*;

    #[test]
    fn the_usage_reply_becomes_windows_spend_and_extra_usage() {
        let url = fake::serve(vec![(
            200,
            "",
            json!({"limits": [
                {"kind": "session", "percent": 12, "resets_at": "2027-01-15T08:00:00Z"},
                {"kind": "weekly_scoped", "percent": 40.55, "scope": {"model": {"display_name": "Opus"}}}
            ], "spend": {"enabled": true, "used": {"amount_minor": 250, "currency": "USD"}, "limit": {"amount_minor": 1000}},
            "extra_usage": {"is_enabled": true, "utilization": 25}})
            .to_string(),
        )]);
        let Outcome::Read(card) = read(&agent(), &url, "made-up", json!({"name": "Claude"}), 9)
        else {
            panic!("not read");
        };
        assert_eq!(card["windows"][0]["name"], "5 hours");
        assert_eq!(card["windows"][1]["name"], "Week, Opus");
        assert_eq!(card["windows"][2]["used"], 25.);
        assert_eq!(card["windows"][2]["note"], "$2.50 of $10.00");
        assert_eq!(card["extra"], "Extra usage on, 25% used");
    }

    #[test]
    fn a_server_that_says_wait_is_waited_for() {
        let url = fake::serve(vec![(429, "Retry-After: 600\r\n", "{}".to_owned())]);
        let mut state = State::default();
        state.ask(
            1_000,
            ("claude", "Claude"),
            super::super::engine::HEALTHY,
            || Ok(Some("made-up".to_owned())),
            |token| read(&agent(), &url, token, json!({}), 1_000),
        );
        assert_eq!(state.next, 1_000 + 605_000);
    }

    #[test]
    fn an_expired_or_missing_sign_in_is_never_sent() {
        let folder = std::env::temp_dir().join(format!("slate-claude-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert!(sign_in(&folder, 5).unwrap().is_none());
        fs::write(
            folder.join(".credentials.json"),
            json!({"claudeAiOauth": {"accessToken": "made-up", "expiresAt": 90_000, "subscriptionType": "max", "rateLimitTier": "default_claude_max_5x"}}).to_string(),
        )
        .unwrap();
        assert_eq!(sign_in(&folder, 5).unwrap().unwrap().plan, "Max 5x");
        assert!(sign_in(&folder, 60_000).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
