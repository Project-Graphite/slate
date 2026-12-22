use super::engine::{Outcome, span, window};
use crate::actions::CREATE_NO_WINDOW;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(15);

pub fn command() -> Option<Command> {
    let folders = std::env::split_paths(&std::env::var_os("PATH")?).collect::<Vec<PathBuf>>();
    if let Some(program) = folders
        .iter()
        .map(|folder| folder.join("codex.exe"))
        .find(|path| path.is_file())
    {
        return Some(Command::new(program));
    }
    let script = folders
        .iter()
        .map(|folder| folder.join(r"node_modules\@openai\codex\bin\codex.js"))
        .find(|path| path.is_file())?;
    let mut node = Command::new("node.exe");
    node.arg(script);
    Some(node)
}

pub fn read(mut command: Command, now: u64) -> Outcome {
    match ask(&mut command) {
        Ok(reply) => match limits(&reply, now) {
            Some(card) => Outcome::Read(card),
            None => Outcome::Unrecognized("Codex gave no measured limits".to_owned()),
        },
        Err(why) => Outcome::Failed(format!("The live Codex limits could not be read: {why}")),
    }
}

fn ask(command: &mut Command) -> Result<Value, String> {
    let mut running = command
        .arg("app-server")
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|error| error.to_string())?;
    let answered = talk(&mut running);
    let _ = running.kill();
    let _ = running.wait();
    answered
}

fn talk(running: &mut std::process::Child) -> Result<Value, String> {
    let mut input = running.stdin.take().ok_or("it has no input")?;
    let output = running.stdout.take().ok_or("it has no output")?;
    let (heard, lines) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if heard.send(line).is_err() {
                break;
            }
        }
    });
    let end = Instant::now() + PATIENCE;
    let mut call = |request: Value| -> Result<Value, String> {
        writeln!(input, "{request}").map_err(|error| error.to_string())?;
        let Some(id) = request["id"].as_u64() else {
            return Ok(Value::Null);
        };
        loop {
            let line = lines
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .map_err(|error| match error {
                    RecvTimeoutError::Timeout => "Codex did not answer in time",
                    RecvTimeoutError::Disconnected => "Codex stopped before answering",
                })?;
            let Ok(mut reply) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if reply["id"] != id || !reply["method"].is_null() {
                continue;
            }
            if !reply["error"].is_null() {
                return Err("Codex refused the request".to_owned());
            }
            return Ok(reply["result"].take());
        }
    };
    call(
        json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "slate", "title": "Slate", "version": env!("CARGO_PKG_VERSION")}}}),
    )?;
    call(json!({"method": "initialized"}))?;
    call(json!({"id": 2, "method": "account/rateLimits/read"}))
}

fn limits(reply: &Value, now: u64) -> Option<Value> {
    let named = &reply["rateLimitsByLimitId"]["codex"];
    let rate = if named.is_object() {
        named
    } else {
        &reply["rateLimits"]
    };
    let windows = ["primary", "secondary"]
        .into_iter()
        .filter_map(|key| {
            let found = &rate[key];
            let minutes = found["windowDurationMins"]
                .as_u64()
                .filter(|minutes| *minutes > 0);
            Some(window(
                &minutes.map_or_else(|| super::capital(key), span),
                found["usedPercent"].as_f64()?.max(0.),
                found["resetsAt"]
                    .as_u64()
                    .map(|seconds| seconds * 1_000)
                    .into(),
                minutes,
            ))
        })
        .collect::<Vec<_>>();
    if windows.is_empty() {
        return None;
    }
    let credits = &rate["credits"];
    let extra = super::said(
        windows
            .iter()
            .any(|window| window["used"].as_f64() >= Some(100.))
            || rate["rateLimitReachedType"].is_string()
            || rate["spendControlReached"] == true
            || reply["ordinaryUsageAllowed"] == false,
        super::credits(
            &credits["unlimited"],
            &credits["hasCredits"],
            &credits["balance"],
        ),
    );
    let plan = rate["planType"]
        .as_str()
        .map(|plan| super::capital(&plan.replace('_', " ")));
    Some(
        json!({"id": "codex", "name": "Codex", "plan": plan, "at": now, "windows": windows, "extra": extra}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_server_reply_becomes_windows_and_credits() {
        let card = limits(
            &json!({"rateLimits": {"planType": "pro_lite", "primary": {"usedPercent": 100, "windowDurationMins": 300, "resetsAt": 5},
                "secondary": {"usedPercent": 3, "windowDurationMins": 10080}, "credits": {"hasCredits": true, "balance": "12.5"}}}),
            7,
        )
        .unwrap();
        assert_eq!(card["windows"][0]["name"], "5 hours");
        assert_eq!(card["windows"][0]["resets"], 5_000);
        assert_eq!(card["windows"][1]["name"], "Week");
        assert_eq!(card["plan"], "Pro lite");
        assert_eq!(card["extra"], "Limit reached. Credits: 12.5");
        assert!(limits(&json!({"rateLimits": {}}), 7).is_none());
    }
}
