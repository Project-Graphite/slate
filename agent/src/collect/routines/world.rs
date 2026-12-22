use super::rules::Condition;
use crate::collect::audio::process_path;
use serde_json::Value;
use std::collections::HashMap;
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::K32EnumProcesses;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

const WEEK: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

#[derive(Default)]
pub struct World {
    pub topics: HashMap<&'static str, Value>,
    pub now: u64,
    pub minute: u32,
    pub weekday: u32,
    pub idle: u64,
    pub plugged: bool,
    pub level: Option<u8>,
    pub offline: bool,
    pub running: Vec<String>,
    pub new_day: bool,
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

fn named<'a>(state: &'a Value, name: &str) -> Option<&'a Value> {
    let values = if state["values"].is_null() {
        state
    } else {
        &state["values"]
    };
    match values.as_array() {
        Some(list) => list
            .iter()
            .find(|one| ["name", "key", "topic"].iter().any(|key| one[key] == name))
            .map(|one| &one["value"]),
        None => values.get(name),
    }
}

pub fn epoch_ms(text: &str) -> Option<u64> {
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let year = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_era = year % 400 * 365 + year % 400 / 4 - year % 400 / 100 + day_of_year;
    let days = year / 400 * 146_097 + of_era - 719_468;
    let seconds = days * 86_400 + part(11, 13)? * 3_600 + part(14, 16)? * 60 + part(17, 19)?;
    u64::try_from(seconds * 1_000).ok()
}

impl World {
    fn topic(&self, name: &str) -> &Value {
        self.topics.get(name).unwrap_or(&Value::Null)
    }

    fn any(&self, topic: &str, key: &str, matches: impl Fn(&Value) -> bool) -> bool {
        let state = self.topic(topic);
        let list = if key.is_empty() { state } else { &state[key] };
        list.as_array().is_some_and(|list| list.iter().any(matches))
    }

    pub fn check(&self, condition: &Condition, held: bool) -> bool {
        let name = condition.name.as_str();
        let number = |value: &Value| {
            value
                .as_f64()
                .is_some_and(|read| compare(read, condition, held))
        };
        let used_by = |value: &Value| value.as_str().is_some_and(|app| contains(app, name));
        match condition.kind.as_str() {
            "app" => self.topic("front")["program"]
                .as_str()
                .is_some_and(|program| one_of(program, name)),
            "running" => self.running.iter().any(|program| one_of(program, name)),
            "fullscreen" => self.topic("front")["full"] == true,
            "game" => !self.topic("games")["running"].is_null(),
            "locked" => self.topic("pc")["locked"] == true,
            "idle" => condition
                .value
                .is_some_and(|minutes| self.idle as f64 >= minutes * 60.0),
            "unplugged" => !self.plugged,
            "time" => window(&condition.arg).is_some_and(|(from, to)| {
                if from <= to {
                    (from..to).contains(&self.minute)
                } else {
                    self.minute >= from || self.minute < to
                }
            }),
            "days" => days(&condition.arg) & 1 << self.weekday != 0,
            "newday" => self.new_day,
            "cpu" => number(&self.topic("stats")["cpu"]),
            "gpu" => number(&self.topic("stats")["gpu"]["load"]),
            "gputemp" => number(&self.topic("stats")["gpu"]["temp"]),
            "cputemp" => {
                number(&self.topic("sensors")["cpuTemp"]) || number(&self.topic("stats")["cpuTemp"])
            }
            "memory" => {
                let stats = self.topic("stats");
                stats["used"]
                    .as_f64()
                    .zip(stats["total"].as_f64())
                    .is_some_and(|(used, total)| compare(used * 100.0 / total, condition, held))
            }
            "battery" if name.is_empty() => self
                .level
                .is_some_and(|level| compare(level.into(), condition, held)),
            "battery" => self.any("batteries", "", |battery| {
                battery["away"] != true
                    && battery["name"]
                        .as_str()
                        .is_some_and(|one| contains(one, name))
                    && number(&battery["level"])
            }),
            "music" => {
                let media = self.topic("media");
                media["playing"] == true && used_by(&media["app"])
            }
            "mic" => self.any("privacy", "mic", used_by),
            "camera" => self.any("privacy", "camera", used_by),
            "live" => ["streaming", "recording"]
                .iter()
                .any(|key| self.topic("obs")[key] == true),
            "agent" => self.any("agents", "requests", |_| true),
            "offline" => self.offline,
            "website" => self.any("websites", "sites", |site| {
                (site["up"] == false || site["ok"] == false) && used_by(&site["name"])
            }),
            "checks" => self.any("github", "mine", |pull| {
                pull["checks"] == "failing" && used_by(&pull["repo"])
            }),
            "review" => self.any("github", "reviews", |_| true),
            "pushed" | "mqtt" => {
                let Some(value) = named(self.topic(&condition.kind), name) else {
                    return false;
                };
                let text = value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_owned);
                match condition.op.as_str() {
                    "on" => ["true", "on", "1", "yes"]
                        .iter()
                        .any(|on| text.eq_ignore_ascii_case(on)),
                    "=" if condition.value.is_none() => text.eq_ignore_ascii_case(&condition.arg),
                    _ => text
                        .parse()
                        .is_ok_and(|read| compare(read, condition, held)),
                }
            }
            "event" | "soon" => self.any("calendar", "events", |event| {
                if event["allDay"] == true || !used_by(&event["title"]) {
                    return false;
                }
                let at = |key: &str| event[key].as_str().and_then(epoch_ms);
                let Some(start) = at("start") else {
                    return false;
                };
                if condition.kind == "event" {
                    start <= self.now && at("end").is_some_and(|end| self.now < end)
                } else {
                    let ahead = (condition.value.unwrap_or_default() * 60_000.0) as u64;
                    self.now < start && start - self.now <= ahead
                }
            }),
            _ => false,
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
                ("pushed", json!({"values": {"door": "open", "temp": 31}})),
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
