use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const TAIL: u64 = 512 * 1024;

pub fn read() -> Option<Value> {
    let home = PathBuf::from(std::env::var_os("USERPROFILE")?);
    Some(json!(
        [claude(&home), codex(&home)]
            .into_iter()
            .filter(|plan| !plan.is_null())
            .collect::<Vec<_>>()
    ))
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
                        "name": match window["window_minutes"].as_u64()? {
                            10_080 => "Week".to_owned(),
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

fn tail(path: &Path) -> Option<String> {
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
}
