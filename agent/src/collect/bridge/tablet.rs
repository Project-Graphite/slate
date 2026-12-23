use super::codes;
use crate::actions;
use crate::collect::clipboard;
use crate::config::Config;
use crate::icons;
use crate::mods::{DEVICES, Mod};
use crate::overlay::{self, Tone};
use crate::registry::Registry;
use crate::services::{Account, Ask, Field, Service};
use crate::wait::until;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const NOTICE: usize = 200;
const RETRY: Duration = Duration::from_secs(600);
const SILENT: Duration = Duration::from_secs(900);
const HELD_ON: Duration = Duration::from_secs(30);

static PLUG: OnceLock<(Arc<Config>, Arc<Mutex<Charger>>)> = OnceLock::new();

pub static CHARGER: Service = Service {
    id: "charger",
    name: "Device charger",
    about: "Switches a smart plug so a device that stays plugged in keeps its battery healthy",
    group: "Device and PC",
    help: "Give the web address that turns the plug on and the one that turns it off, or the names of two commands. Then turn on battery care on the device and choose the two levels there.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "on",
            title: "Turns the power on",
            ask: Ask::Secret("A web address or the name of a command"),
            needed: true,
        },
        Field {
            key: "off",
            title: "Turns the power off",
            ask: Ask::Secret("A web address or the name of a command"),
            needed: true,
        },
    ],
    topics: &[],
    check,
};

static TABLET_CHARGER: Mod = Mod::new(
    DEVICES,
    "charger",
    "Battery care",
    "Switches a smart plug so a device left plugged in keeps its battery healthy",
    icons::BATTERY,
    &[],
    &["tablet.battery"],
)
.services(&["charger"])
.needing(1);

static DEVICE_NOTICES: Mod = Mod::new(
    DEVICES,
    "devicenotices",
    "Device notifications",
    "Shows on the PC what arrives on a device",
    icons::PHONE,
    &[],
    &["tablet.notice"],
);

fn check(account: &Account) -> Result<String, String> {
    let how = account.secret("on").ok_or("Say how the power turns on")?;
    if how.starts_with("http://") || how.starts_with("https://") {
        fetch(&how)?;
        Ok("The charger answered and is on".to_owned())
    } else {
        Ok(format!("Uses the command {how}"))
    }
}

fn fetch(address: &str) -> Result<(), String> {
    ureq::get(address)
        .config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .header("User-Agent", "Slate")
        .call()
        .map(drop)
        .map_err(|error| match error {
            ureq::Error::StatusCode(code) => format!("The charger answered {code}"),
            _ => "The charger could not be reached".to_owned(),
        })
}

fn supply(config: &Config, on: bool) -> Result<(), String> {
    let account = config
        .account(CHARGER.id)
        .ok_or("No charger is set up on the PC")?;
    let how = account
        .secret(if on { "on" } else { "off" })
        .ok_or("The charger is not set up fully")?;
    if how.starts_with("http://") || how.starts_with("https://") {
        fetch(&how)
    } else {
        actions::command(config, &how).map(drop)
    }
}

#[derive(Default)]
struct Charger {
    off: bool,
    switched: Option<Instant>,
    heard: Option<Instant>,
    watched: bool,
    leaving: Option<Instant>,
}

#[derive(Debug, PartialEq)]
struct Report {
    level: u64,
    plugged: bool,
    low: u64,
    high: u64,
}

fn report(message: &Value) -> Result<Report, String> {
    let level = |key: &str| {
        message[key]
            .as_u64()
            .filter(|level| *level <= 100)
            .ok_or_else(|| format!("The device sent no {key} level"))
    };
    let report = Report {
        level: level("level")?,
        plugged: message["plugged"] == true,
        low: level("low")?,
        high: level("high")?,
    };
    if report.low < report.high {
        Ok(report)
    } else {
        Err("The lower level has to be under the upper one".to_owned())
    }
}

fn decide(report: &Report, off: bool, since: Option<Duration>) -> Option<bool> {
    let again = since.is_none_or(|since| since > RETRY);
    if report.level >= report.high && report.plugged && (!off || again) {
        Some(false)
    } else if report.level <= report.low && !report.plugged && (off || again) {
        Some(true)
    } else {
        None
    }
}

fn guard(config: Arc<Config>, charger: Arc<Mutex<Charger>>) {
    loop {
        if config.allows(TABLET_CHARGER.id) {
            config.pause(TABLET_CHARGER.id, Duration::from_secs(60));
        } else {
            thread::sleep(Duration::from_secs(60));
        }
        let mut known = charger.lock().unwrap();
        let unheard = known.heard.is_none_or(|heard| heard.elapsed() > SILENT);
        if known.off && (unheard || !config.allows(TABLET_CHARGER.id)) {
            match supply(&config, true) {
                Ok(()) => known.off = false,
                Err(why) => crate::log::write(&format!("charger: {why}")),
            }
        }
        if !known.off {
            known.watched = false;
            return;
        }
    }
}

pub fn power_on() {
    let Some((config, charger)) = PLUG.get() else {
        return;
    };
    if config.account(CHARGER.id).is_none() {
        return;
    }
    let switching = thread::spawn(move || {
        let mut known = charger.lock().unwrap();
        if known.off || config.allows(TABLET_CHARGER.id) {
            known.leaving = Some(Instant::now());
            match supply(config, true) {
                Ok(()) => known.off = false,
                Err(why) => crate::log::write(&format!("charger: {why}")),
            }
        }
    });
    until(Duration::from_millis(1_500), || switching.is_finished());
}

fn battery(
    config: &Arc<Config>,
    charger: &Arc<Mutex<Charger>>,
    message: &Value,
) -> Result<Value, String> {
    let report = report(message)?;
    if config.account(CHARGER.id).is_none() {
        return Ok(json!({"plug": false}));
    }
    let mut known = charger.lock().unwrap();
    known.heard = Some(Instant::now());
    let since = known.switched.map(|switched| switched.elapsed());
    let leaving = known.leaving.is_some_and(|at| at.elapsed() < HELD_ON);
    let Some(on) = decide(&report, known.off, since).filter(|on| *on || !leaving) else {
        return Ok(json!({"plug": true}));
    };
    known.switched = Some(Instant::now());
    supply(config, on)?;
    known.off = !on;
    if known.off && !known.watched {
        known.watched = true;
        let (config, charger) = (config.clone(), charger.clone());
        thread::spawn(move || guard(config, charger));
    }
    let did = if on {
        "Turned the device's charger on"
    } else {
        "Turned the device's charger off"
    };
    Ok(json!({"plug": true, "did": did}))
}

fn balloon(app: &str, title: &str, text: &str) -> String {
    let body = [title, text]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(": ");
    format!("{app}\n{body}").chars().take(NOTICE).collect()
}

fn notice(message: &Value) -> Result<Value, String> {
    let part = |key: &str| message[key].as_str().unwrap_or_default().trim();
    let (app, title, text) = (part("app"), part("title"), part("text"));
    if app.is_empty() || title.is_empty() && text.is_empty() {
        return Err("The notification is empty".to_owned());
    }
    let mut said = balloon(app, title, text);
    let mut copied = false;
    if message["copy"] == true
        && let Some(code) = codes::find(title, text)
    {
        clipboard::copy(&code)?;
        copied = true;
        said = format!("Code copied\n{said}")
            .chars()
            .take(NOTICE)
            .collect();
    }
    overlay::tell(Tone::News, &said);
    Ok(if copied {
        "The code is on the PC's clipboard".into()
    } else {
        Value::Null
    })
}

pub fn register(registry: &mut Registry) {
    registry.service(&CHARGER);
    registry.integration(&TABLET_CHARGER);
    registry.integration(&DEVICE_NOTICES);
    let config = registry.config.clone();
    let used = config.account(CHARGER.id).is_some();
    let charger = Arc::new(Mutex::new(Charger {
        off: used,
        watched: used,
        ..Charger::default()
    }));
    if used {
        let (config, charger) = (config.clone(), charger.clone());
        thread::spawn(move || guard(config, charger));
    }
    PLUG.get_or_init(|| (config.clone(), charger.clone()));
    registry.family("tablet", &[], move |message| {
        match message["act"].as_str().unwrap_or_default() {
            "tablet.battery" => battery(&config, &charger, message),
            "tablet.notice" => notice(message),
            other => Err(format!("unknown device action {other}")),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(level: u64, plugged: bool) -> Report {
        Report {
            level,
            plugged,
            low: 40,
            high: 80,
        }
    }

    #[test]
    fn the_charger_is_switched_only_at_the_two_levels() {
        assert_eq!(decide(&at(80, true), false, None), Some(false));
        assert_eq!(decide(&at(40, false), true, None), Some(true));
        assert_eq!(decide(&at(60, true), false, None), None);
        assert_eq!(decide(&at(60, false), true, None), None);
        let soon = Some(Duration::from_secs(30));
        assert_eq!(decide(&at(81, true), true, soon), None);
        assert_eq!(decide(&at(81, true), true, Some(RETRY * 2)), Some(false));
    }

    #[test]
    fn a_report_without_sense_switches_nothing() {
        assert!(report(&json!({"level": 50, "low": 80, "high": 40})).is_err());
        assert!(report(&json!({"level": 500, "low": 40, "high": 80})).is_err());
        assert!(report(&json!({"low": 40, "high": 80})).is_err());
    }

    #[test]
    fn a_notification_is_cut_to_what_windows_shows() {
        assert_eq!(balloon("Chat", "Ann", "Hi"), "Chat\nAnn: Hi");
        assert_eq!(balloon("Chat", "", "Hi"), "Chat\nHi");
        assert_eq!(
            balloon("Chat", &"a".repeat(500), "").chars().count(),
            NOTICE
        );
        assert!(notice(&json!({"app": "", "text": "x"})).is_err());
    }
}
