use super::engine::{span, window};
use crate::actions::CREATE_NO_WINDOW;
use crate::wait::until;
use serde_json::{Value, json};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(25);
pub const HELD: u64 = 6 * 3_600_000;

pub fn program() -> Option<PathBuf> {
    let listed = std::env::var_os("PATH")?;
    std::env::split_paths(&listed)
        .chain(
            std::env::var_os("LOCALAPPDATA")
                .map(|local| PathBuf::from(local).join(r"Programs\CodexBar")),
        )
        .map(|folder| folder.join("codexbar-cli.exe"))
        .find(|path| path.is_file())
}

fn run(program: &Path, args: &[&str]) -> Option<Value> {
    let mut running = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let mut output = running.stdout.take()?;
    let reading = std::thread::spawn(move || {
        let mut text = Vec::new();
        output.read_to_end(&mut text).map(|_| text)
    });
    if !until(PATIENCE, || {
        running.try_wait().is_ok_and(|status| status.is_some())
    }) {
        let _ = running.kill();
        let _ = running.wait();
        return None;
    }
    serde_json::from_slice(&reading.join().ok()?.ok()?).ok()
}

pub fn read(program: &Path, now: u64) -> Option<Vec<Value>> {
    let providers = run(program, &["config", "providers", "--json"])?;
    Some(
        providers
            .as_array()?
            .iter()
            .filter(|provider| provider["enabled"] == true)
            .filter_map(|provider| provider["provider"].as_str())
            .filter(|id| {
                !["claude", "both", "all", "cli"].contains(id)
                    && !id.starts_with('-')
                    && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
            })
            .flat_map(|id| {
                let reply = run(program, &["usage", "-p", id, "--json"]);
                let read = reply.map(|reply| cards(&reply, now)).unwrap_or_default();
                if read.is_empty() {
                    vec![json!({"id": id, "name": name(id), "windows": [], "error": "CodexBar could not read it"})]
                } else {
                    read
                }
            })
            .filter(|card| card["id"] != "claude")
            .collect(),
    )
}

fn name(id: &str) -> String {
    match id {
        "zai" => "Z.ai",
        "openrouter" => "OpenRouter",
        "deepseek" => "DeepSeek",
        "minimax" => "MiniMax",
        "opencode" => "OpenCode",
        "opencodego" => "OpenCode Go",
        "jetbrains" => "JetBrains AI",
        "vertexai" => "Vertex AI",
        "alibaba" => "Alibaba Coding Plan",
        "longcat" => "LongCat",
        "commandcode" => "Command Code",
        other => return super::capital(other),
    }
    .to_owned()
}

fn cards(reply: &Value, now: u64) -> Vec<Value> {
    let items = reply
        .as_array()
        .map_or_else(|| vec![reply], |items| items.iter().collect());
    items
        .into_iter()
        .filter_map(|item| {
            let id = item["provider"].as_str()?.to_ascii_lowercase();
            if id == "cli" {
                return None;
            }
            let usage = &item["usage"];
            let labels = &item["rateWindowLabels"];
            let limit = |found: &Value, key: &str| {
                if found["isSyntheticPlaceholder"] == true {
                    return None;
                }
                let minutes = found["windowMinutes"].as_u64().filter(|minutes| *minutes > 0);
                let title = labels[key].as_str().map_or_else(
                    || match key {
                        "primary" | "secondary" | "tertiary" => {
                            minutes.map_or_else(|| super::capital(key), span)
                        }
                        title => title.to_owned(),
                    },
                    str::to_owned,
                );
                let mut shown = window(
                    &title,
                    found["usedPercent"].as_f64()?.max(0.),
                    found["resetsAt"].clone(),
                    minutes,
                );
                shown["note"] = found["resetDescription"].clone();
                Some(shown)
            };
            let windows = ["primary", "secondary", "tertiary"]
                .into_iter()
                .filter_map(|key| limit(&usage[key], key))
                .chain(
                    usage["extraRateWindows"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|extra| {
                            limit(&extra["window"], extra["title"].as_str().unwrap_or("More"))
                        }),
                )
                .collect::<Vec<_>>();
            let extra = item["credits"]["remaining"]
                .as_f64()
                .map(|left| format!("Credits: {}", (left * 100.).round() / 100.));
            let error = item["error"]
                .as_str()
                .or_else(|| item["error"]["message"].as_str())
                .map(str::to_owned)
                .or_else(|| windows.is_empty().then(|| "CodexBar has no measured limits".to_owned()));
            let at = if usage["updatedAt"].is_string() {
                usage["updatedAt"].clone()
            } else {
                now.into()
            };
            Some(json!({"id": id, "name": name(&id), "plan": usage["loginMethod"], "at": at, "windows": windows, "extra": extra, "error": error}))
        })
        .collect()
}

pub fn spend(program: &Path, now: u64) -> Option<Value> {
    overview(
        &run(
            program,
            &[
                "cost",
                "--provider",
                "both",
                "--days",
                "30",
                "--format",
                "json",
            ],
        )?,
        now,
    )
}

fn overview(reply: &Value, now: u64) -> Option<Value> {
    let (mut cost, mut tokens, mut lines) = (0., 0., Vec::new());
    let mut models = std::collections::BTreeMap::<String, f64>::new();
    for item in reply.as_array()? {
        let Some(id) = item["provider"].as_str().filter(|id| *id != "cli") else {
            continue;
        };
        let number = |key: &str, total: &str| {
            item[key]
                .as_f64()
                .or_else(|| item["totals"][total].as_f64())
        };
        let spent = number("last30DaysCostUSD", "totalCost").unwrap_or_default();
        let used = number("last30DaysTokens", "totalTokens").unwrap_or_default();
        if spent <= 0. && used <= 0. {
            continue;
        }
        cost += spent;
        tokens += used;
        lines.push(format!(
            "{}: ${spent:.2}, {}",
            name(id),
            super::counted(used)
        ));
        for day in item["daily"].as_array().into_iter().flatten() {
            for model in day["modelBreakdowns"].as_array().into_iter().flatten() {
                if let Some(named) = model["modelName"].as_str() {
                    *models.entry(named.to_owned()).or_default() +=
                        model["cost"].as_f64().unwrap_or_default();
                }
            }
        }
    }
    if lines.is_empty() {
        return None;
    }
    let mut models = models.into_iter().collect::<Vec<_>>();
    models.sort_by(|a, b| b.1.total_cmp(&a.1));
    lines.extend(
        models
            .into_iter()
            .take(3)
            .map(|(model, cost)| format!("{model}: ${cost:.2}")),
    );
    Some(
        json!({"id": "overview", "name": "Spend, 30 days", "plan": format!("${cost:.2}, {} tokens", super::counted(tokens)), "at": now, "windows": [], "details": lines}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codexbar_readings_and_costs_become_cards() {
        let read = cards(
            &json!([{"provider": "cursor", "usage": {"loginMethod": "Pro", "primary": {"usedPercent": 20, "windowMinutes": 43200},
                "secondary": {"usedPercent": 5, "isSyntheticPlaceholder": true}, "extraRateWindows": [{"title": "On demand", "window": {"usedPercent": 1}}]},
                "credits": {"remaining": 3}}]),
            8,
        );
        assert_eq!(read[0]["name"], "Cursor");
        assert_eq!(read[0]["windows"][0]["name"], "Month");
        assert_eq!(read[0]["windows"][1]["name"], "On demand");
        assert_eq!(read[0]["extra"], "Credits: 3");
        let spend = overview(
            &json!([{"provider": "codex", "last30DaysCostUSD": 4.5, "last30DaysTokens": 2_000_000,
            "daily": [{"modelBreakdowns": [{"modelName": "m", "cost": 4.5}]}]}]),
            1,
        )
        .unwrap();
        assert_eq!(spend["plan"], "$4.50, 2.0M tokens");
        assert_eq!(spend["details"][1], "m: $4.50");
    }
}
