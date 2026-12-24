use super::rules::Condition;
use crate::collect::audio::process_path;
use crate::collect::people::when;
use crate::collect::senses::{self, sign};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Win32::System::Power::{
    CallNtPowerInformation, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE,
    GetSystemPowerStatus, SYSTEM_POWER_STATUS, SystemExecutionState,
};
use windows::Win32::System::ProcessStatus::K32EnumProcesses;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

const WEEK: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Power {
    pub level: u8,
    pub plugged: bool,
    pub temperature: Option<f64>,
}

pub struct Device {
    pub name: String,
    pub power: Option<Power>,
}

#[derive(Default)]
pub struct World {
    pub topics: HashMap<&'static str, Value>,
    pub now: u64,
    pub started: u64,
    pub minute: u32,
    pub weekday: u32,
    pub idle: u64,
    pub plugged: bool,
    pub level: Option<u8>,
    pub offline: bool,
    pub kept: bool,
    pub running: Vec<String>,
    pub new_day: bool,
    pub home: HashMap<String, String>,
    pub mqtt: HashMap<String, String>,
    pub devices: Vec<Device>,
    pub senses: senses::Now,
}

pub fn window(text: &str) -> Option<(u32, u32)> {
    let minute = |text: &str| {
        let (hour, minute) = text.trim().split_once(':')?;
        let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
        (hour < 24 && minute < 60).then_some(hour * 60 + minute)
    };
    let (from, to) = text.split_once('-')?;
    Some((minute(from)?, minute(to)?))
}

pub fn days(text: &str) -> u8 {
    text.to_ascii_lowercase()
        .split([',', ' ', ';'])
        .fold(0, |mask, word| {
            mask | match word {
                "weekdays" => 0b011_1110,
                "weekends" => 0b100_0001,
                word => WEEK
                    .iter()
                    .position(|day| !word.is_empty() && word.starts_with(day))
                    .map_or(0, |day| 1 << day),
            }
        })
}

fn contains(text: &str, part: &str) -> bool {
    text.to_lowercase().contains(&part.to_lowercase())
}

fn one_of(text: &str, names: &str) -> bool {
    names.split('|').map(str::trim).any(|name| {
        text.eq_ignore_ascii_case(name) || text.eq_ignore_ascii_case(&format!("{name}.exe"))
    })
}

pub fn compare(read: f64, condition: &Condition, held: bool) -> bool {
    let Some(value) = condition.value else {
        return false;
    };
    let limit = condition.release.filter(|_| held).unwrap_or(value);
    match condition.op.as_str() {
        "<" => read < limit,
        "<=" => read <= limit,
        ">=" => read >= limit,
        "=" => read == value,
        _ => read > limit,
    }
}

fn said(holds: bool, detail: impl FnOnce() -> String) -> Option<String> {
    holds.then(detail)
}

fn words(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

fn read(text: &str, condition: &Condition, held: bool) -> Option<String> {
    let number = |text: &str| text.trim().parse::<f64>().ok();
    let same = || match condition.value {
        Some(value) => number(text) == Some(value),
        None => text.eq_ignore_ascii_case(&condition.arg),
    };
    said(
        match condition.op.as_str() {
            "on" => !["", "0", "false", "off", "no", "null"]
                .iter()
                .any(|off| text.eq_ignore_ascii_case(off)),
            "=" => same(),
            "!=" => !same(),
            _ => number(text).is_some_and(|read| compare(read, condition, held)),
        },
        || text.to_owned(),
    )
}

pub fn epoch_ms(text: &str) -> Option<u64> {
    u64::try_from(when::epoch(text)? * 1_000).ok()
}

impl World {
    fn topic(&self, name: &str) -> &Value {
        self.topics.get(name).unwrap_or(&Value::Null)
    }

    fn list(&self, topic: &str, key: &str) -> impl Iterator<Item = &Value> {
        let state = self.topic(topic);
        let list = if key.is_empty() { state } else { &state[key] };
        list.as_array().into_iter().flatten()
    }

    fn events(&self) -> impl Iterator<Item = (u64, Option<u64>, &str)> {
        ["events", "feeds"]
            .into_iter()
            .flat_map(|key| self.list("calendar", key))
            .filter(|event| event["allDay"] != true)
            .filter_map(|event| {
                let at = |key: &str| event[key].as_str().and_then(epoch_ms);
                let title = event["title"].as_str().unwrap_or_default();
                Some((at("start")?, at("end"), title))
            })
    }

    pub fn upcoming<'a>(
        &'a self,
        condition: &'a Condition,
    ) -> impl Iterator<Item = (String, &'a str)> {
        let ahead = (condition.value.unwrap_or_default() * 60_000.0) as u64;
        self.events()
            .filter(move |(start, _, title)| {
                contains(title, &condition.name) && self.now < *start && start - self.now <= ahead
            })
            .map(|(start, _, title)| (format!("{}@{start}", title.to_lowercase()), title))
    }

    pub fn again(&self, condition: &Condition) -> Vec<String> {
        match condition.kind.as_str() {
            "soon" => self.upcoming(condition).map(|(key, _)| key).collect(),
            "sense" => self
                .senses
                .heard(&condition.name)
                .map(|signal| format!("{}@{}", signal.name, signal.at))
                .collect(),
            "seated" => {
                let every = condition.value.unwrap_or_default() * 60.0;
                vec![format!(
                    "seated {}",
                    (self.senses.found.seated as f64 / every) as u64
                )]
            }
            _ => Vec::new(),
        }
    }

    fn agent(&self, name: &str, waiting: bool) -> Option<String> {
        let (states, direct): (&[&str], &str) = if waiting {
            (
                &[
                    "needs_permission",
                    "needs_answer",
                    "needs_plan_approval",
                    "needs_mcp_input",
                ],
                "waiting",
            )
        } else {
            (&["starting", "working"], "working")
        };
        let ours = |one: &Value| {
            ["project", "provider", "folder"]
                .iter()
                .any(|key| contains(one[key].as_str().unwrap_or_default(), name))
        };
        let beacon = self
            .list("agents", "sessions")
            .filter(|one| states.iter().any(|state| one["state"] == *state));
        let found = beacon
            .chain(
                self.list("sessions", "sessions")
                    .filter(|one| one["state"] == direct),
            )
            .chain(self.list("approvals", "requests").filter(move |_| waiting))
            .find(|one| ours(one))?;
        let who = ["project", "provider"]
            .iter()
            .find_map(|key| found[key].as_str())
            .unwrap_or("An agent");
        Some(format!(
            "{who} {}",
            if waiting { "needs you" } else { "is working" }
        ))
    }

    fn battery(&self, condition: &Condition, held: bool) -> Option<String> {
        let name = condition.name.as_str();
        let low = condition.op.starts_with('<');
        let peripherals = self
            .list("batteries", "")
            .filter(|one| one["away"] != true)
            .filter_map(|one| {
                Some((
                    one["name"].as_str()?,
                    one["level"].as_f64()?,
                    one["charging"] == true,
                ))
            });
        let devices = self.devices.iter().filter_map(|device| {
            let power = device.power?;
            Some((device.name.as_str(), power.level.into(), power.plugged))
        });
        self.level
            .map(|level| ("PC", level.into(), self.plugged))
            .into_iter()
            .chain(peripherals)
            .chain(devices)
            .find(|(one, level, charging)| {
                contains(one, name) && !(low && *charging) && compare(*level, condition, held)
            })
            .map(|(one, level, _)| format!("{one} {level:.0} %"))
    }

    #[cfg(test)]
    pub fn check(&self, condition: &Condition, held: bool) -> bool {
        self.found(condition, held).is_some()
    }

    pub fn found(&self, condition: &Condition, held: bool) -> Option<String> {
        let name = condition.name.as_str();
        let ours = |value: &Value| contains(value.as_str().unwrap_or_default(), name);
        let number = |value: &Value| {
            value
                .as_f64()
                .filter(|read| compare(*read, condition, held))
        };
        let load = |value: &Value, label: &str, unit: &str| {
            number(value).map(|read| format!("{label} {read:.0} {unit}"))
        };
        let quiet = |holds: bool| said(holds, String::new);
        let used_by =
            |topic: &str, key: &str| self.list(topic, key).find(|app| ours(app)).map(words);
        let first = |topic: &str, key: &str, field: &str, matches: &dyn Fn(&Value) -> bool| {
            self.list(topic, key)
                .find(|one| ours(&one[field]) && matches(one))
                .map(|one| words(&one[field]))
        };
        let device = |matches: &dyn Fn(&Power) -> bool| {
            self.devices
                .iter()
                .find(|device| {
                    contains(&device.name, name) && device.power.as_ref().is_some_and(matches)
                })
                .map(|device| device.name.clone())
        };
        let sun = |key: &str| {
            let at = self.topic("weather")["days"][0][key].as_str()?.get(11..)?;
            window(&format!("{at}-{at}")).map(|(minute, _)| minute)
        };
        let front = self.topic("front");
        match condition.kind.as_str() {
            "app" => front["program"]
                .as_str()
                .filter(|program| one_of(program, name))
                .map(str::to_owned),
            "running" => self
                .running
                .iter()
                .find(|program| one_of(program, name))
                .cloned(),
            "fullscreen" => said(front["full"] == true, || {
                front["title"].as_str().unwrap_or_default().to_owned()
            }),
            "game" => {
                let game = &self.topic("games")["running"]["name"];
                said(game.is_string() && ours(game), || words(game))
            }
            "locked" | "dark" | "asleep" => {
                quiet(self.topic("pc")[condition.kind.as_str()] == true)
            }
            "idle" => said(
                condition
                    .value
                    .is_some_and(|minutes| self.idle as f64 >= minutes * 60.0),
                || format!("Away for {} min", self.idle / 60),
            ),
            "kept" => quiet(self.kept),
            "unplugged" => quiet(!self.plugged),
            "time" => quiet(window(&condition.arg).is_some_and(|(from, to)| {
                if from <= to {
                    (from..to).contains(&self.minute)
                } else {
                    self.minute >= from || self.minute < to
                }
            })),
            "days" => quiet(days(&condition.arg) & 1 << self.weekday != 0),
            "sunup" | "sundown" => {
                let up = (sun("sunrise")?..sun("sunset")?).contains(&self.minute);
                quiet(up == (condition.kind == "sunup"))
            }
            "newday" => quiet(self.new_day),
            "cpu" => load(&self.topic("stats")["cpu"], "CPU", "%"),
            "gpu" => load(&self.topic("stats")["gpu"]["load"], "GPU", "%"),
            "gputemp" => load(&self.topic("stats")["gpu"]["temp"], "GPU", "°C"),
            "cputemp" => load(&self.topic("stats")["cpuTemp"], "CPU", "°C"),
            "memory" => {
                let stats = self.topic("stats");
                let share = stats["used"].as_f64()? * 100.0 / stats["total"].as_f64()?;
                load(&share.into(), "Memory", "%")
            }
            "battery" => self.battery(condition, held),
            "device" => self
                .devices
                .iter()
                .find(|device| contains(&device.name, name))
                .map(|device| device.name.clone()),
            "charging" => device(&|power| power.plugged),
            "devicetemp" => device(&|power| {
                power
                    .temperature
                    .is_some_and(|read| compare(read, condition, held))
            }),
            "monitor" => first("monitors", "monitors", "name", &|_| true),
            "sound" => first("devices", "outputs", "name", &|_| true)
                .or_else(|| first("devices", "inputs", "name", &|_| true)),
            "music" => {
                let media = self.topic("media");
                said(media["playing"] == true && ours(&media["app"]), || {
                    let parts = [&media["title"], &media["artist"]];
                    let parts = parts.iter().filter_map(|part| part.as_str());
                    parts
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ")
                })
            }
            "mic" => used_by("privacy", "mic"),
            "camera" => used_by("privacy", "camera"),
            "call" => {
                let call = &self.topic("discord")["call"];
                said(call.is_object() && ours(&call["name"]), || {
                    words(&call["name"])
                })
            }
            "live" | "streaming" | "recording" => {
                let obs = self.topic("obs");
                let streaming = obs["stream"]["on"] == true;
                let recording = obs["record"]["on"] == true;
                let captured = self.topic("capture")["recording"] == true;
                match condition.kind.as_str() {
                    "streaming" => said(streaming, || "OBS is streaming".to_owned()),
                    "live" => said(streaming || recording, || {
                        if streaming {
                            "OBS is streaming".to_owned()
                        } else {
                            "OBS is recording".to_owned()
                        }
                    }),
                    _ => said(recording || captured, || "The PC is recording".to_owned()),
                }
            }
            "agent" => self.agent(name, true),
            "busy" => self.agent(name, false),
            "quota" => self
                .list("quotas", "")
                .filter(|card| ours(&card["name"]))
                .find_map(|card| {
                    let window = card["windows"]
                        .as_array()?
                        .iter()
                        .find(|window| number(&window["used"]).is_some())?;
                    Some(format!(
                        "{} {} {:.0} %",
                        words(&card["name"]),
                        words(&window["name"]),
                        window["used"].as_f64()?
                    ))
                }),
            "offline" => quiet(self.offline),
            "ping" => self
                .list("network", "targets")
                .filter(|target| ours(&target["name"]))
                .find_map(|target| {
                    let host = words(&target["name"]);
                    match target["ms"].as_f64() {
                        Some(_) if target["loss"].as_u64().is_none_or(|loss| loss < 50) => {
                            number(&target["ms"]).map(|ms| format!("{host} {ms:.0} ms"))
                        }
                        _ => said(condition.op.starts_with('>'), || {
                            format!("{host} does not answer")
                        }),
                    }
                }),
            "website" => first("websites", "sites", "name", &|site| site["up"] == false)
                .map(|site| format!("{site} is down")),
            "checks" => self
                .list("github", "mine")
                .find(|pull| pull["checks"] == "failing" && ours(&pull["repo"]))
                .map(|pull| format!("Checks fail on {}#{}", words(&pull["repo"]), pull["number"])),
            "review" => self
                .list("github", "reviews")
                .find(|pull| pull["draft"] != true && ours(&pull["repo"]))
                .map(|pull| format!("{}#{}", words(&pull["repo"]), pull["number"])),
            "mail" => {
                let unread = self
                    .list("mail", "accounts")
                    .filter(|account| ours(&account["name"]))
                    .filter_map(|account| account["unread"].as_u64())
                    .sum::<u64>();
                said(unread > 0, || format!("{unread} unread"))
            }
            "trello" => {
                let midnight = self.now + u64::from(1_440 - self.minute) * 60_000;
                let due = self
                    .list("trello", "cards")
                    .filter(|card| card["done"] != true && ours(&card["board"]))
                    .filter_map(|card| card["due"].as_str().and_then(epoch_ms))
                    .filter(|due| *due < midnight)
                    .count();
                said(due > 0, || {
                    let cards = if due == 1 { "card" } else { "cards" };
                    format!("{due} Trello {cards} due")
                })
            }
            "printer" => first("printers", "printers", "name", &|printer| {
                printer["status"] == "finished"
            })
            .map(|printer| format!("{printer} has finished")),
            "screentime" => {
                let seconds = self
                    .list("screentime", "today")
                    .filter(|app| ours(&app["app"]))
                    .filter_map(|app| app["seconds"].as_u64())
                    .sum::<u64>();
                said(
                    condition
                        .value
                        .is_some_and(|minutes| seconds as f64 >= minutes * 60.0),
                    || format!("{} min today", seconds / 60),
                )
            }
            "home" => read(self.home.get(name)?, condition, held),
            "mqtt" => read(self.mqtt.get(name)?, condition, held),
            "pushed" => {
                let entry = &self.topic("pushed")[name];
                if condition.op == "stale" {
                    let since = entry["at"].as_u64().unwrap_or_default().max(self.started);
                    let quiet = self.now.saturating_sub(since);
                    return said(quiet as f64 >= condition.value? * 1_000.0, || {
                        format!("{name} is quiet")
                    });
                }
                let value = &entry["value"];
                (!value.is_null())
                    .then(|| read(&words(value), condition, held))
                    .flatten()
            }
            "event" => self
                .events()
                .find(|(start, end, title)| {
                    contains(title, name)
                        && *start <= self.now
                        && end.is_some_and(|end| self.now < end)
                })
                .map(|(_, _, title)| title.to_owned()),
            "soon" => {
                let titles = self
                    .upcoming(condition)
                    .map(|(_, title)| title)
                    .collect::<Vec<_>>();
                said(!titles.is_empty(), || titles.join(" · "))
            }
            "sense" => quiet(self.senses.heard(name).next().is_some()),
            "state" => senses::names(name)
                .find(|name| self.senses.states.contains(*name))
                .and_then(sign)
                .map(|sign| sign.title.to_owned()),
            "here" => quiet(self.senses.found.here == Some(true)),
            "gone" => {
                let found = self.senses.found;
                quiet(found.here == Some(false) && found.gone as f64 >= condition.value? * 60.0)
            }
            "back" => {
                let away = self.senses.found.back;
                said(away as f64 >= condition.value? * 60.0, || {
                    format!("Back after {} min", away / 60)
                })
            }
            "seated" => {
                let seated = self.senses.found.seated;
                said(seated as f64 >= condition.value? * 60.0, || {
                    format!("You have sat for {} min", seated / 60)
                })
            }
            _ => None,
        }
    }
}

pub struct Clock {
    pub day: u32,
    pub minute: u32,
    pub weekday: u32,
}

pub fn clock() -> Clock {
    let now = unsafe { GetLocalTime() };
    Clock {
        day: u32::from(now.wYear) * 10_000 + u32::from(now.wMonth) * 100 + u32::from(now.wDay),
        minute: u32::from(now.wHour) * 60 + u32::from(now.wMinute),
        weekday: now.wDayOfWeek.into(),
    }
}

pub fn idle_seconds() -> u64 {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        return 0;
    }
    u64::from(unsafe { GetTickCount() }.wrapping_sub(last.dwTime) / 1_000)
}

pub fn power() -> (bool, Option<u8>) {
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return (true, None);
    }
    (
        status.ACLineStatus != 0,
        (status.BatteryLifePercent <= 100 && status.BatteryFlag & 128 == 0)
            .then_some(status.BatteryLifePercent),
    )
}

pub fn kept_awake() -> bool {
    execution().contains(ES_SYSTEM_REQUIRED)
}

pub fn in_use() -> bool {
    idle_seconds() < 60 || execution().contains(ES_DISPLAY_REQUIRED)
}

fn execution() -> EXECUTION_STATE {
    let mut state = EXECUTION_STATE::default();
    let read = unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            None,
            0,
            Some((&raw mut state).cast()),
            size_of::<EXECUTION_STATE>() as u32,
        )
    };
    if read.is_ok() {
        state
    } else {
        EXECUTION_STATE::default()
    }
}

pub fn offline() -> bool {
    !NetworkInformation::GetInternetConnectionProfile()
        .and_then(|profile| profile.GetNetworkConnectivityLevel())
        .is_ok_and(|level| level == NetworkConnectivityLevel::InternetAccess)
}

pub fn programs() -> Vec<String> {
    let mut ids = [0u32; 4096];
    let mut used = 0;
    if !unsafe { K32EnumProcesses(ids.as_mut_ptr(), size_of_val(&ids) as u32, &mut used) }.as_bool()
    {
        return Vec::new();
    }
    ids[..used as usize / size_of::<u32>()]
        .iter()
        .filter_map(|id| process_path(*id))
        .filter_map(|path| path.rsplit('\\').next().map(str::to_ascii_lowercase))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn asked(kind: &str, name: &str, op: &str, value: Option<f64>, arg: &str) -> Condition {
        Condition {
            kind: kind.to_owned(),
            name: name.to_owned(),
            op: op.to_owned(),
            value,
            arg: arg.to_owned(),
            ..Condition::default()
        }
    }

    #[test]
    fn conditions_read_the_topics_and_missing_ones_do_not_hold() {
        let world = World {
            topics: HashMap::from([
                ("front", json!({"program": "code.exe", "full": false})),
                ("privacy", json!({"mic": ["Teams"], "camera": null})),
                (
                    "pushed",
                    json!({"door": {"value": "open", "at": 1}, "temp": {"value": 31, "at": 1}}),
                ),
                (
                    "calendar",
                    json!({"events": [{"title": "Standup", "allDay": false, "start": "1970-01-01T00:10:00Z", "end": "1970-01-01T00:20:00Z"}]}),
                ),
            ]),
            now: 500_000,
            minute: 23 * 60,
            weekday: 1,
            idle: 301,
            level: Some(15),
            ..World::default()
        };
        let holds = |condition: Condition| world.check(&condition, false);
        assert!(holds(asked("app", "devenv|Code", "", None, "")));
        assert!(holds(asked("mic", "team", "", None, "")));
        assert!(!holds(asked("camera", "", "", None, "")));
        assert!(holds(asked("pushed", "door", "=", None, "Open")));
        assert!(holds(asked("pushed", "temp", ">", Some(30.0), "")));
        assert!(!holds(asked("mqtt", "temp", ">", Some(30.0), "")));
        assert!(holds(asked("soon", "stand", "", Some(2.0), "")));
        assert!(!holds(asked("event", "", "", None, "")));
        assert!(holds(asked("time", "", "", None, "22:00-07:00")));
        assert!(holds(asked("days", "", "", None, "weekdays")));
        assert!(holds(asked("idle", "", "", Some(5.0), "")));
        assert!(holds(asked("battery", "", "<", Some(20.0), "")));
        assert!(!holds(asked("cpu", "", "<", Some(20.0), "")));
    }

    fn said_by(topic: &'static str, state: Value, condition: Condition) -> Option<String> {
        let world = World {
            topics: HashMap::from([(topic, state)]),
            now: epoch_ms("2026-12-22T14:00:00Z").unwrap() + 60_000,
            minute: 14 * 60 + 1,
            ..World::default()
        };
        world.found(&condition, false)
    }

    fn named(kind: &str, name: &str) -> Condition {
        asked(kind, name, "", None, "")
    }

    fn above(kind: &str, value: f64) -> Condition {
        asked(kind, "", ">", Some(value), "")
    }

    #[test]
    fn what_the_pc_shows_is_read() {
        let front = json!({"program": "code.exe", "title": "main.rs", "full": true});
        assert_eq!(
            said_by("front", front, named("fullscreen", "")).as_deref(),
            Some("main.rs")
        );
        let games = json!({"scanning": false, "running": {"id": "steam:620", "name": "Portal 2", "pid": 7}});
        assert!(said_by("games", games.clone(), named("game", "portal")).is_some());
        assert!(said_by("games", json!({"running": null}), named("game", "")).is_none());
        let pc = json!({"locked": true, "dark": false, "asleep": false});
        assert!(said_by("pc", pc.clone(), named("locked", "")).is_some());
        assert!(said_by("pc", pc, named("dark", "")).is_none());
        let stats = json!({"cpu": 91.4, "used": 30, "total": 32, "cpuTemp": 71.0, "gpu": {"load": 55.0, "temp": 62.0}});
        for (kind, limit) in [
            ("cpu", 90.0),
            ("memory", 90.0),
            ("cputemp", 70.0),
            ("gpu", 50.0),
            ("gputemp", 60.0),
        ] {
            assert!(
                said_by("stats", stats.clone(), above(kind, limit)).is_some(),
                "{kind}"
            );
        }
        let monitors =
            json!({"monitors": [{"id": "a", "name": "LG TV", "number": 2, "primary": false}]});
        assert!(said_by("monitors", monitors, named("monitor", "lg")).is_some());
        let devices = json!({"outputs": [{"id": "a", "name": "Headphones"}], "inputs": [{"id": "b", "name": "Desk mic"}]});
        assert!(said_by("devices", devices.clone(), named("sound", "headphones")).is_some());
        assert!(said_by("devices", devices, named("sound", "desk")).is_some());
        let media = json!({"app": "Spotify", "title": "One", "artist": "Two", "playing": true});
        assert_eq!(
            said_by("media", media, named("music", "spot")).as_deref(),
            Some("One · Two")
        );
        let screentime = json!({"on": true, "today": [{"app": "Code", "seconds": 3_700}]});
        assert!(
            said_by(
                "screentime",
                screentime,
                asked("screentime", "code", "", Some(60.0), "")
            )
            .is_some()
        );
    }

    #[test]
    fn calls_and_recordings_are_read() {
        let discord = json!({"call": {"id": "1", "name": "General", "server": "Home"}});
        assert!(said_by("discord", discord, named("call", "")).is_some());
        assert!(said_by("discord", json!({"call": null}), named("call", "")).is_none());
        let obs = json!({"connected": true, "stream": {"there": true, "on": true}, "record": {"there": true, "on": false}});
        for (kind, holds) in [("streaming", true), ("live", true), ("recording", false)] {
            assert_eq!(
                said_by("obs", obs.clone(), named(kind, "")).is_some(),
                holds,
                "{kind}"
            );
        }
        let capture = json!({"by": "nvidia", "running": true, "recording": true});
        assert!(said_by("capture", capture, named("recording", "")).is_some());
    }

    #[test]
    fn agents_and_plan_limits_are_read() {
        let beacon = json!({"sessions": [{"id": "b", "provider": "claude", "state": "needs_permission", "project": "slate"}]});
        assert_eq!(
            said_by("agents", beacon.clone(), named("agent", "slate")).as_deref(),
            Some("slate needs you")
        );
        assert!(said_by("agents", beacon, named("busy", "")).is_none());
        let own = json!({"sessions": [{"id": "codex:1", "provider": "codex", "project": "duet", "state": "working"}]});
        assert!(said_by("sessions", own.clone(), named("busy", "codex")).is_some());
        assert!(said_by("sessions", own, named("agent", "")).is_none());
        let approvals = json!({"requests": [{"provider": "claude", "folder": "C:/work/slate"}]});
        assert_eq!(
            said_by("approvals", approvals, named("agent", "slate")).as_deref(),
            Some("claude needs you")
        );
        let quotas = json!([{"name": "Claude", "windows": [{"name": "5 hours", "used": 20.0}, {"name": "Week", "used": 93.0}]}]);
        assert_eq!(
            said_by("quotas", quotas, above("quota", 90.0)).as_deref(),
            Some("Claude Week 93 %")
        );
    }

    #[test]
    fn what_arrives_from_outside_is_read() {
        let network = json!({"targets": [{"name": "Router", "ms": 180.0, "loss": 0}]});
        assert!(said_by("network", network, above("ping", 100.0)).is_some());
        let websites = json!({"setup": true, "sites": [{"id": "a", "name": "Blog", "up": false}, {"id": "b", "name": "Shop", "up": null}]});
        assert_eq!(
            said_by("websites", websites.clone(), named("website", "")).as_deref(),
            Some("Blog is down")
        );
        assert!(said_by("websites", websites, named("website", "shop")).is_none());
        let github = json!({"mine": [{"repo": "o/r", "number": 4, "checks": "failing"}], "reviews": [{"repo": "o/r", "number": 5, "draft": false}]});
        assert!(said_by("github", github.clone(), named("checks", "o/r")).is_some());
        assert_eq!(
            said_by("github", github, named("review", "")).as_deref(),
            Some("o/r#5")
        );
        let mail = json!({"state": "ok", "accounts": [{"id": "a", "name": "Work", "unread": 3}, {"id": "b", "name": "Home", "error": "no"}]});
        assert_eq!(
            said_by("mail", mail, named("mail", "")).as_deref(),
            Some("3 unread")
        );
        let trello = json!({"state": "ok", "cards": [{"name": "A", "done": false, "board": "Home", "due": "2026-12-22T17:00:00.000Z"}, {"name": "B", "done": true, "board": "Home", "due": "2026-12-22T09:00:00.000Z"}]});
        assert_eq!(
            said_by("trello", trello, named("trello", "home")).as_deref(),
            Some("1 Trello card due")
        );
        let printers = json!({"printers": [{"name": "Voron", "status": "finished"}]});
        assert!(said_by("printers", printers, named("printer", "")).is_some());
        let feeds = json!({"events": [], "feeds": [{"title": "Review", "start": "2026-12-22T14:00:00Z", "end": "2026-12-22T15:00:00Z"}]});
        assert_eq!(
            said_by("calendar", feeds, named("event", "rev")).as_deref(),
            Some("Review")
        );
        let weather =
            json!({"days": [{"sunrise": "2026-12-22T06:46", "sunset": "2026-12-22T17:00"}]});
        assert!(said_by("weather", weather.clone(), named("sunup", "")).is_some());
        assert!(said_by("weather", weather, named("sundown", "")).is_none());
        let pushed = json!({"door": {"value": "open", "at": 1}});
        assert!(
            said_by(
                "pushed",
                pushed,
                asked("pushed", "door", "stale", Some(60.0), "")
            )
            .is_some()
        );
    }

    #[test]
    fn batteries_devices_and_the_house_are_read() {
        let world = World {
            topics: HashMap::from([(
                "batteries",
                json!([{"name": "Mouse", "level": 9, "charging": false, "away": false}, {"name": "Pad", "level": 2, "away": true}]),
            )]),
            devices: vec![Device {
                name: "Kitchen".to_owned(),
                power: Some(Power {
                    level: 40,
                    plugged: true,
                    temperature: Some(41.0),
                }),
            }],
            home: HashMap::from([("light.desk".to_owned(), "on".to_owned())]),
            mqtt: HashMap::from([("room/co2".to_owned(), "1200".to_owned())]),
            ..World::default()
        };
        let said = |condition: Condition| world.found(&condition, false);
        assert_eq!(
            said(asked("battery", "", "<", Some(20.0), "")).as_deref(),
            Some("Mouse 9 %")
        );
        assert!(said(asked("battery", "kitchen", "<", Some(50.0), "")).is_none());
        assert!(said(named("device", "kitchen")).is_some());
        assert!(said(named("charging", "")).is_some());
        assert!(said(above("devicetemp", 40.0)).is_some());
        assert!(said(asked("home", "light.desk", "on", None, "")).is_some());
        assert!(said(asked("home", "light.desk", "!=", None, "on")).is_none());
        assert!(said(asked("mqtt", "room/co2", ">", Some(1_000.0), "")).is_some());
    }

    #[test]
    fn times_and_dates_are_read() {
        assert_eq!(window("9:00-17:30"), Some((540, 1_050)));
        assert_eq!(window("25:00-1:00"), None);
        assert_eq!(days("Monday, fri"), 0b10_0010);
        assert_eq!(days("someday"), 0);
        assert_eq!(
            epoch_ms("2026-12-22T09:00:00.000Z"),
            Some(1_797_930_000_000)
        );
    }
}
