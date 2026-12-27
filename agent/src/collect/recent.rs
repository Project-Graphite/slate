use super::audio::prepare;
use super::games::unix;
use super::openwindows;
use super::routines::in_use;
use super::startup;
use crate::config::{self, Config};
use crate::icons;
use crate::mods::{Mod, PC};
use crate::registry::Registry;
use crate::server::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY};

const LOOK: Duration = Duration::from_secs(4);
const SAVED: Duration = Duration::from_secs(60);
const HOUR: u64 = 3_600;
const KEPT_HOURS: u64 = 28 * 24;
const ENOUGH: usize = 3;
const STARTED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\Count";

static MOD: Mod = Mod::new(
    PC,
    "recent",
    "Recent apps",
    "Remembers on this PC which apps you use and in which hours, for the last four weeks. Switching it off forgets them",
    icons::CLOCK,
    &[],
    &[],
);

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Use {
    last: u64,
    hours: BTreeSet<u64>,
}

type Uses = BTreeMap<String, Use>;

static USES: Mutex<Uses> = Mutex::new(Uses::new());

pub fn register(registry: &mut Registry) {
    registry.integration(&MOD);
    let kept = registry.config.clone();
    registry.always("recent", move |_| run(&kept));
    let kept = registry.config.clone();
    registry.switched(MOD.id, move |on| {
        if !on {
            let mut uses = USES.lock().unwrap();
            uses.clear();
            keep(&kept, &uses);
        }
    });
}

fn run(config: &Config) -> ! {
    prepare();
    if let Ok(bytes) = fs::read(config.folder().join("recent.json")) {
        match serde_json::from_slice(&bytes) {
            Ok(uses) => *USES.lock().unwrap() = uses,
            Err(error) => crate::log::write(&format!("recent apps are unreadable: {error}")),
        }
    }
    let mut before = None;
    let mut saved = Instant::now();
    loop {
        config.wait_allowed(MOD.id);
        let front = openwindows::front_entry().filter(|_| in_use());
        if front.is_some() && front == before {
            let mut uses = USES.lock().unwrap();
            if config.allows(MOD.id) {
                note(&mut uses, front.as_deref().unwrap_or_default(), now());
                if saved.elapsed() > SAVED {
                    keep(config, &uses);
                    saved = Instant::now();
                }
            }
        }
        before = front;
        thread::sleep(LOOK);
    }
}

fn now() -> u64 {
    now_ms() / 1_000
}

fn keep(config: &Config, uses: &Uses) {
    let written = serde_json::to_vec(uses)
        .map_err(std::io::Error::from)
        .and_then(|bytes| config::write(&config.folder().join("recent.json"), &bytes));
    if let Err(error) = written {
        crate::log::write(&format!("recent apps were not kept: {error}"));
    }
}

fn note(uses: &mut Uses, app: &str, now: u64) {
    let hour = now / HOUR;
    let used = uses.entry(app.to_owned()).or_default();
    used.last = now;
    if used.hours.insert(hour) {
        uses.retain(|_, used| {
            used.hours = used.hours.split_off(&(hour.saturating_sub(KEPT_HOURS)));
            !used.hours.is_empty()
        });
    }
}

fn days(used: &Use, hour: u64) -> BTreeSet<u64> {
    used.hours
        .iter()
        .map(|then| (hour + 1).saturating_sub(*then))
        .filter(|back| *back >= 24 && back % 24 <= 2)
        .map(|back| back / 24)
        .collect()
}

fn likely(uses: &Uses, front: Option<&str>, now: u64) -> HashMap<String, usize> {
    let hour = now / HOUR;
    let all = uses
        .values()
        .flat_map(|used| days(used, hour))
        .collect::<BTreeSet<_>>()
        .len();
    let front = front.and_then(|front| Some((front, uses.get(front)?)));
    let share = |part: usize, whole: usize| {
        if part < ENOUGH { 0 } else { part * 100 / whole }
    };
    uses.iter()
        .filter(|(app, _)| front.is_none_or(|(front, _)| front != app.as_str()))
        .map(|(app, used)| {
            let beside = front.map_or(0, |(_, front)| {
                share(
                    used.hours.intersection(&front.hours).count(),
                    front.hours.len(),
                )
            });
            (app.clone(), share(days(used, hour).len(), all).max(beside))
        })
        .filter(|(_, score)| *score >= 40)
        .collect()
}

fn turned(name: &str) -> String {
    name.chars()
        .map(|letter| match letter {
            'a'..='m' | 'A'..='M' => char::from(letter as u8 + 13),
            'n'..='z' | 'N'..='Z' => char::from(letter as u8 - 13),
            other => other,
        })
        .collect()
}

fn started() -> HashMap<String, u64> {
    startup::values(HKEY_CURRENT_USER, STARTED)
        .into_iter()
        .filter_map(|name| {
            let bytes = startup::registry(HKEY_CURRENT_USER, STARTED, &name, RRF_RT_REG_BINARY)?;
            let at = unix(u64::from_le_bytes(bytes.get(60..68)?.try_into().ok()?));
            (at > 0).then(|| (turned(&name).to_lowercase(), at))
        })
        .collect()
}

pub fn mark(config: &Config, apps: &mut Value) {
    if !config.allows(MOD.id) {
        return;
    }
    prepare();
    let front = openwindows::front_entry();
    let started = started();
    let uses = USES.lock().unwrap();
    let likely = likely(&uses, front.as_deref(), now());
    for app in apps.as_array_mut().into_iter().flatten() {
        let id = app["id"].as_str().unwrap_or_default().to_owned();
        let last = uses
            .get(&id)
            .map(|used| used.last)
            .max(started.get(&id.to_lowercase()).copied());
        if let Some(last) = last {
            app["used"] = json!(last);
        }
        if let Some(score) = likely.get(&id) {
            app["likely"] = json!(score);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * HOUR;
    const NOW: u64 = 20_000 * DAY + 9 * HOUR;

    fn used(uses: &mut Uses, app: &str, at: impl IntoIterator<Item = u64>) {
        at.into_iter().for_each(|at| note(uses, app, at));
    }

    #[test]
    fn an_app_opened_at_this_time_on_most_days_is_likely_now() {
        let mut uses = Uses::new();
        used(&mut uses, "mail", (1..=8).rev().map(|day| NOW - day * DAY));
        used(
            &mut uses,
            "music",
            (1..=8).rev().map(|day| NOW - day * DAY + 9 * HOUR),
        );
        used(&mut uses, "tax", [NOW - 2 * DAY, NOW - DAY]);
        let morning = likely(&uses, None, NOW);
        assert_eq!(morning, HashMap::from([("mail".to_owned(), 100)]));
        let evening = likely(&uses, None, NOW + 9 * HOUR);
        assert_eq!(evening, HashMap::from([("music".to_owned(), 100)]));
    }

    #[test]
    fn an_app_used_along_with_the_one_in_front_is_likely_too() {
        let mut uses = Uses::new();
        let hours = [100, 80, 60, 40, 30].map(|back| NOW - back * HOUR);
        used(&mut uses, "editor", hours);
        used(&mut uses, "terminal", hours[1..].iter().copied());
        assert_eq!(
            likely(&uses, Some("editor"), NOW),
            HashMap::from([("terminal".to_owned(), 80)])
        );
        assert!(!likely(&uses, Some("something new"), NOW).contains_key("editor"));
    }

    #[test]
    fn what_was_not_used_for_four_weeks_is_forgotten() {
        let mut uses = Uses::new();
        used(&mut uses, "old", [NOW - 29 * DAY]);
        used(&mut uses, "both", [NOW - 29 * DAY, NOW - DAY]);
        used(&mut uses, "new", [NOW, NOW + 5]);
        assert_eq!(uses.keys().collect::<Vec<_>>(), ["both", "new"]);
        assert_eq!(uses["both"].hours.len(), 1);
        assert_eq!((uses["new"].last, uses["new"].hours.len()), (NOW + 5, 1));
    }

    #[test]
    fn windows_keeps_the_names_of_started_apps_turned_by_thirteen_letters() {
        assert_eq!(
            turned("Zvpebfbsg.Cnvag_8jrxlo3q8oojr!Ncc"),
            "Microsoft.Paint_8wekyb3d8bbwe!App"
        );
    }

    #[test]
    #[ignore = "reads which apps were started on this PC"]
    fn count_the_apps_windows_knows_a_last_start_of() {
        let config = Config::load().unwrap();
        let mut apps = crate::apps::grouped(|_| false).unwrap();
        let began = Instant::now();
        mark(&config, &mut apps);
        println!("marked in {} ms", began.elapsed().as_millis());
        let apps = apps.as_array().unwrap();
        println!(
            "{} apps, {} with a last use, {} starts known to Windows, one in front: {}",
            apps.len(),
            apps.iter().filter(|app| app["used"].is_u64()).count(),
            started().len(),
            openwindows::front_entry().is_some(),
        );
    }
}
