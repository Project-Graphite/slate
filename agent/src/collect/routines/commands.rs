use super::process::{self, Running};
use crate::actions::CREATE_NO_WINDOW;
use crate::config::{Command, Config};
use crate::server::now_ms;
use crate::wait::until;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::process::{self as system, ExitStatus};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NEW_CONSOLE;

const SOON: Duration = Duration::from_millis(1_500);
const CHECKS: u64 = 5;
const RENEWAL: u64 = 30;
const SHOWN: usize = 30;

#[derive(Clone, Default)]
struct Seen {
    lines: Vec<String>,
    at: u64,
    ok: Option<bool>,
    running: bool,
    on: Option<bool>,
    checked: u64,
    value: Option<f64>,
}

static SEEN: LazyLock<Mutex<HashMap<String, Seen>>> = LazyLock::new(Mutex::default);

fn note(name: &str, change: impl FnOnce(&mut Seen)) {
    change(SEEN.lock().unwrap().entry(name.to_owned()).or_default());
}

fn program(parts: &[String]) -> system::Command {
    let (path, args) = parts
        .split_first()
        .map_or(("", parts), |(path, args)| (path, args));
    if path.to_ascii_lowercase().ends_with(".ps1") {
        let mut command = system::Command::new("powershell.exe");
        command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path]);
        command.args(args);
        command
    } else {
        let mut command = system::Command::new(path);
        command.args(args);
        command
    }
}

fn parts(command: &Command, args: &[String], number: Option<f64>) -> Vec<String> {
    std::iter::once(&command.path)
        .chain(args)
        .map(|part| match number {
            Some(number) => part.replace("{value}", &number.to_string()),
            None => part.clone(),
        })
        .collect()
}

pub fn number(command: &Command, given: Option<f64>) -> Result<Option<f64>, String> {
    let takes = command.args.iter().any(|arg| arg.contains("{value}"));
    let Some([low, high, step]) = command.range else {
        return if takes {
            Err("Give the command a lowest and a highest number".to_owned())
        } else {
            Ok(None)
        };
    };
    let given = given.ok_or("This command needs a number")?;
    if !(low..=high).contains(&given) {
        return Err(format!("The number has to be from {low} to {high}"));
    }
    let steps = if step > 0.0 {
        ((given - low) / step).round()
    } else {
        0.0
    };
    let kept = if step > 0.0 {
        (low + steps * step).min(high)
    } else {
        given
    };
    Ok(Some((kept * 1_000.0).round() / 1_000.0))
}

pub fn last_number(lines: &[String]) -> Option<f64> {
    lines.iter().rev().find_map(|line| {
        line.split(|letter: char| !(letter.is_ascii_digit() || letter == '.' || letter == '-'))
            .filter_map(|word| word.trim_matches('.').parse().ok())
            .next_back()
    })
}

fn check(command: &Command) -> Option<bool> {
    if command.check.is_empty() {
        return None;
    }
    let mut run = program(&command.check);
    if !command.folder.is_empty() {
        run.current_dir(&command.folder);
    }
    let mut child = run
        .stdin(system::Stdio::null())
        .stdout(system::Stdio::null())
        .stderr(system::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let mut ended = None;
    until(Duration::from_secs(10), || {
        ended = child.try_wait().ok().flatten();
        ended.is_some()
    });
    if ended.is_none() {
        let _ = child.kill();
    }
    ended.map(|status| status.success())
}

fn start(
    name: &str,
    command: &Command,
    parts: &[String],
) -> Result<Arc<Mutex<Option<ExitStatus>>>, String> {
    let mut running = Running::start(program(parts), &command.folder).map_err(|why| {
        let why = format!("{name} did not start: {why}");
        note(name, |seen| {
            seen.lines = vec![why.clone()];
            seen.ok = Some(false);
            seen.at = now_ms();
        });
        why
    })?;
    note(name, |seen| {
        seen.running = true;
        seen.lines.clear();
    });
    let done = Arc::new(Mutex::new(None));
    let (told, name) = (done.clone(), name.to_owned());
    let limit = (command.limit > 0).then(|| Duration::from_secs(command.limit));
    thread::spawn(move || {
        let started = Instant::now();
        let mut late = false;
        let status = loop {
            if let Some(status) = running.ended() {
                break status;
            }
            if limit.is_some_and(|limit| started.elapsed() > limit) {
                late = true;
                if let Err(why) = running.kill() {
                    crate::log::write(&format!("{name}: {why}"));
                }
            }
            thread::sleep(Duration::from_millis(100));
            note(&name, |seen| seen.lines = running.lines(SHOWN));
        };
        let mut lines = running.lines(SHOWN);
        if late {
            lines.push("Stopped at its time limit".to_owned());
        }
        note(&name, |seen| {
            seen.value = last_number(&lines);
            seen.lines = lines;
            seen.ok = Some(status.success() && !late);
            seen.running = false;
            seen.at = now_ms();
        });
        *told.lock().unwrap() = Some(status);
    });
    Ok(done)
}

fn terminal(name: &str, command: &Command, parts: &[String]) -> Result<String, String> {
    let mut shell = system::Command::new("cmd.exe");
    shell
        .arg("/k")
        .args(parts)
        .creation_flags(CREATE_NEW_CONSOLE.0);
    if !command.folder.is_empty() {
        shell.current_dir(&command.folder);
    }
    shell
        .spawn()
        .map_err(|error| format!("{name} did not start: {error}"))?;
    Ok(format!("{name} is running in a terminal"))
}

pub fn already(command: &Command, on: bool) -> bool {
    !command.off.is_empty() && check(command) == Some(on)
}

pub fn run(name: &str, command: &Command, given: Option<f64>) -> Result<String, String> {
    let was = check(command);
    let args = if was == Some(true) && !command.off.is_empty() {
        &command.off
    } else {
        &command.args
    };
    let parts = parts(command, args, number(command, given)?);
    if command.terminal {
        return terminal(name, command, &parts);
    }
    if SEEN
        .lock()
        .unwrap()
        .get(name)
        .is_some_and(|seen| seen.running)
    {
        return Err(format!("{name} is still running"));
    }
    let done = start(name, command, &parts)?;
    let ended = || *done.lock().unwrap();
    until(SOON, || ended().is_some());
    match ended() {
        None => Ok(format!("{name} is running")),
        Some(status) if !status.success() => Err(format!("{name} failed with {status}")),
        Some(_) => match check(command) {
            Some(on) => {
                note(name, |seen| seen.on = Some(on));
                if Some(on) == was {
                    Err(format!(
                        "{name} ran, but it is still {}",
                        if on { "on" } else { "off" }
                    ))
                } else {
                    Ok(format!("{name} is {}", if on { "on" } else { "off" }))
                }
            }
            None => Ok(format!("{name} finished")),
        },
    }
}

fn due(command: &Command, seen: &Seen, now: u64) -> (bool, bool) {
    let renews = !command.terminal && command.range.is_none() && command.every > 0;
    let output = renews && !seen.running && now >= seen.at + command.every * 1_000;
    let state = !command.check.is_empty()
        && now >= seen.checked + command.every.clamp(CHECKS, RENEWAL) * 1_000;
    (output, state)
}

pub fn output(name: &str) -> Value {
    let seen = SEEN.lock().unwrap().get(name).cloned().unwrap_or_default();
    json!({"lines": seen.lines, "running": seen.running})
}

pub fn state(config: &Config) -> Value {
    let commands = config.read(|settings| settings.commands.clone());
    let now = now_ms();
    let shown = commands
        .iter()
        .map(|(name, command)| {
            let seen = SEEN.lock().unwrap().get(name).cloned().unwrap_or_default();
            let (output, state) = due(command, &seen, now);
            if output {
                let asked = parts(command, &command.args, None);
                let command = Command {
                    limit: if command.limit == 0 {
                        RENEWAL
                    } else {
                        command.limit
                    },
                    ..command.clone()
                };
                let _ = start(name, &command, &asked);
            }
            if state {
                note(name, |seen| seen.checked = now);
                let (name, command) = (name.clone(), command.clone());
                thread::spawn(move || {
                    let on = check(&command);
                    note(&name, |seen| seen.on = on);
                });
            }
            json!({
                "name": name,
                "confirm": command.confirm,
                "terminal": command.terminal,
                "range": command.range,
                "value": command.value.then_some(seen.value).flatten(),
                "on": seen.on,
                "running": seen.running,
                "ok": seen.ok,
                "at": seen.at,
                "lines": if command.output { seen.lines } else { Vec::new() },
            })
        })
        .collect::<Vec<_>>();
    json!({"commands": shown})
}

pub fn clean(mut command: Command) -> Result<Command, String> {
    command.path = command.path.trim().trim_matches('"').to_owned();
    if command.path.is_empty() {
        return Err("Fill in the path".to_owned());
    }
    command.folder = command.folder.trim().trim_matches('"').to_owned();
    if !command.folder.is_empty() && !std::path::Path::new(&command.folder).is_dir() {
        return Err("The working folder does not exist".to_owned());
    }
    if command.check.len() == 1 {
        command.check = process::split(&command.check[0]);
    }
    if command
        .range
        .is_some_and(|[low, high, step]| high < low || step < 0.0)
    {
        return Err("The highest number has to be above the lowest".to_owned());
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(args: &[&str]) -> Command {
        Command {
            path: "cmd.exe".to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            ..Command::default()
        }
    }

    #[test]
    fn a_number_is_checked_and_written_by_the_pc() {
        let seek = Command {
            range: Some([0.0, 100.0, 0.5]),
            ..cmd(&["{value}%"])
        };
        assert_eq!(number(&seek, Some(12.3)), Ok(Some(12.5)));
        assert!(number(&seek, Some(101.0)).is_err());
        assert!(number(&seek, None).is_err());
        assert!(number(&cmd(&["{value}"]), Some(1.0)).is_err());
        assert_eq!(number(&cmd(&["a"]), Some(1.0)), Ok(None));
        assert_eq!(parts(&seek, &seek.args, Some(5.0))[1], "5%");
        assert_eq!(
            last_number(&["load 3 of 7.5 GB.".to_owned(), "done".to_owned()]),
            Some(7.5)
        );
    }

    #[test]
    fn an_on_off_command_knows_when_it_is_already_there() {
        let lit = Command {
            check: ["cmd.exe", "/d", "/c", "exit 0"]
                .map(str::to_owned)
                .to_vec(),
            off: vec!["off".to_owned()],
            ..cmd(&["on"])
        };
        assert!(already(&lit, true));
        assert!(!already(&lit, false));
        assert!(!already(&cmd(&["once"]), true));
    }

    #[test]
    fn output_is_kept_and_a_late_command_is_stopped() {
        let echo = cmd(&["/d", "/c", "echo 42 degrees"]);
        assert_eq!(
            run("slate echo", &echo, None).unwrap(),
            "slate echo finished"
        );
        let seen = SEEN.lock().unwrap()["slate echo"].clone();
        assert_eq!((seen.value, seen.ok), (Some(42.0), Some(true)));
        assert_eq!(seen.lines, ["42 degrees"]);
        assert_eq!(
            output("slate echo"),
            json!({"lines": ["42 degrees"], "running": false})
        );
        let gone = Command {
            path: "no such program".to_owned(),
            ..Command::default()
        };
        let why = run("slate gone", &gone, None).unwrap_err();
        assert_eq!(
            output("slate gone"),
            json!({"lines": [why], "running": false})
        );
        let slow = Command {
            limit: 2,
            ..cmd(&["/d", "/c", "ping -n 20 127.0.0.1"])
        };
        assert_eq!(
            run("slate slow", &slow, None).unwrap(),
            "slate slow is running"
        );
        assert!(run("slate slow", &slow, None).is_err());
        assert!(until(Duration::from_secs(8), || {
            !SEEN.lock().unwrap()["slate slow"].running
        }));
        assert_eq!(SEEN.lock().unwrap()["slate slow"].ok, Some(false));
    }
}
