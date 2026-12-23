pub mod strata;

use crate::collect::people::feeds;
use crate::collect::people::when::{date, day_of, epoch};
use crate::config::{self, Config};
use crate::credentials;
use crate::hub::Hub;
use crate::overlay::{self, Tone};
use crate::registry::Registry;
use crate::services::{Account, Ask, Entry, Field, Service};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use strata::Strata;
use windows::Win32::System::SystemInformation::GetLocalTime;

const FRESH: Duration = Duration::from_secs(300);
const FURTHEST: i64 = 7 * 24 * 60;
const COLOURS: [(&str, &str); 7] = [
    ("", "No colour"),
    ("#8fa3b8", "Steel"),
    ("#8fb89a", "Sage"),
    ("#c2b280", "Sand"),
    ("#c29a80", "Clay"),
    ("#b88f9e", "Rose"),
    ("#a293c2", "Violet"),
];

pub static SERVICE: Service = Service {
    id: "strata",
    name: "Strata",
    about: "Calendar events and tasks, with your Google and followed calendars",
    group: "Work and people",
    help: "In Strata, open Settings, then Developer, and make an access token. Tick items:read to show calendars and tasks, and items:write to change them. Connect Google Calendar and follow other calendars inside Strata. Leave the address empty unless you run your own Strata.",
    page: "https://strata.project-graphite.com/settings/developer",
    many: false,
    fields: &[
        Field {
            key: "token",
            title: "Access token",
            ask: Ask::Secret("strata_pat_"),
            needed: true,
        },
        Field {
            key: "address",
            title: "Strata address",
            ask: Ask::Text(strata::ADDRESS),
            needed: false,
        },
    ],
    topics: &["calendar"],
    check: |account| {
        Strata::of(account)
            .ok_or("Fill in the access token")?
            .check(&day_from_today(-37), &day_from_today(45))
    },
};

pub fn connection(config: &Config) -> Option<Strata> {
    config
        .account(SERVICE.id)
        .filter(|_| config.allows("strata"))
        .and_then(|account| Strata::of(&account))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub hidden: BTreeSet<String>,
    pub colours: BTreeMap<String, String>,
    pub lead: i64,
    pub sound: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            hidden: BTreeSet::new(),
            colours: BTreeMap::new(),
            lead: 10,
            sound: true,
        }
    }
}

#[derive(Clone)]
struct Known {
    state: &'static str,
    writable: bool,
    from: String,
    to: String,
    events: Vec<Value>,
    followed: Vec<Value>,
    google: Vec<Value>,
    problem: Option<String>,
}

impl Known {
    fn nothing(state: &'static str) -> Self {
        Self {
            state,
            writable: false,
            from: String::new(),
            to: String::new(),
            events: Vec::new(),
            followed: Vec::new(),
            google: Vec::new(),
            problem: None,
        }
    }
}

struct Book {
    config: Arc<Config>,
    kept: Mutex<(Option<Instant>, Known)>,
    changes: AtomicU64,
}

impl Book {
    fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            kept: Mutex::new((None, Known::nothing("off"))),
            changes: AtomicU64::new(0),
        }
    }

    fn strata(&self) -> Option<Strata> {
        connection(&self.config)
    }

    fn prefs(&self) -> Prefs {
        self.config.read(|settings| settings.calendar.clone())
    }

    fn known(&self, age: Duration) -> Known {
        let strata = self.strata();
        let mut kept = self.kept.lock().unwrap();
        match strata {
            None => *kept = (None, Known::nothing("off")),
            Some(strata) if kept.0.is_none_or(|at| at.elapsed() >= age) => {
                *kept = (Some(Instant::now()), fetch(&strata, &kept.1));
            }
            Some(_) => {}
        }
        kept.1.clone()
    }

    fn stale(&self) {
        self.kept.lock().unwrap().0 = None;
        self.changes.fetch_add(1, Ordering::Relaxed);
    }

    fn links(&self) -> Vec<Account> {
        if self.config.allows("calendar") {
            self.config.accounts(feeds::SERVICE.id)
        } else {
            Vec::new()
        }
    }

    fn feeds(&self, from: &str, to: &str) -> (Vec<Value>, Vec<String>) {
        if self.config.allows("calendar") {
            feeds::events(from, to)
        } else {
            Default::default()
        }
    }

    fn value(&self, age: Duration) -> Value {
        let known = self.known(age);
        let (feeds, problems) = self.feeds(&day_from_today(-37), &day_from_today(45));
        let links = self
            .links()
            .iter()
            .map(|account| (account.id.clone(), account.text("name").to_owned()))
            .collect::<Vec<_>>();
        compose(&self.prefs(), known, feeds, problems, &links)
    }

    fn range(&self, message: &Value) -> Result<Value, String> {
        let from = strata::day(message, "from")?;
        let to = strata::day(message, "to")?;
        if day_of(from)
            .zip(day_of(to))
            .is_none_or(|(from, to)| !(1..=100).contains(&(to - from)))
        {
            return Err("Those dates do not look right".to_owned());
        }
        let mut known = self.known(FRESH);
        if let Some(strata) = self.strata() {
            known.events = strata.agenda(from, to)?;
            (known.from, known.to) = (from.to_owned(), to.to_owned());
        }
        let (feeds, problems) = self.feeds(from, to);
        Ok(compose(&self.prefs(), known, feeds, problems, &[]))
    }

    fn look(&self, message: &Value) -> Result<Value, String> {
        match message["act"].as_str() {
            Some("agenda.range") => self.range(message),
            Some("agenda.details") => self.strata().ok_or_else(unconnected)?.look(message),
            Some("agenda.calendars") => {
                let value = self.value(FRESH);
                Ok(json!({
                    "lead": value["lead"],
                    "sound": value["sound"],
                    "calendars": value["calendars"],
                    "goesTo": value["goesTo"],
                    "problems": value["problems"],
                    "colours": value["colours"],
                }))
            }
            _ => Err("unknown agenda action".to_owned()),
        }
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        let done = self.strata().ok_or_else(unconnected)?.act(message);
        self.stale();
        done.map(Value::from)
    }

    fn set(&self, message: &Value) -> Result<Value, String> {
        let calendar = || {
            message["calendar"]
                .as_str()
                .filter(|calendar| !calendar.is_empty())
                .map(str::to_owned)
                .ok_or("Choose a calendar")
        };
        let change: Box<dyn FnOnce(&mut Prefs)> = match message["act"].as_str() {
            Some("calendar.show") => {
                let calendar = calendar()?;
                let shown = message["shown"].as_bool().ok_or("Say shown or not")?;
                Box::new(move |prefs| {
                    if shown {
                        prefs.hidden.remove(&calendar);
                    } else {
                        prefs.hidden.insert(calendar);
                    }
                })
            }
            Some("calendar.colour") => {
                let calendar = calendar()?;
                let colour = message["colour"].as_str().unwrap_or_default().to_owned();
                if !colour.is_empty() && !is_colour(&colour) {
                    return Err("A colour looks like #8899aa".to_owned());
                }
                Box::new(move |prefs| {
                    if colour.is_empty() {
                        prefs.colours.remove(&calendar);
                    } else {
                        prefs.colours.insert(calendar, colour);
                    }
                })
            }
            Some("calendar.lead") => {
                let lead = message["minutes"]
                    .as_i64()
                    .filter(|lead| (-1..=FURTHEST).contains(lead))
                    .ok_or("Choose how long before")?;
                Box::new(move |prefs| prefs.lead = lead)
            }
            Some("calendar.sound") => {
                let on = message["on"].as_bool().ok_or("Say on or off")?;
                Box::new(move |prefs| prefs.sound = on)
            }
            _ => return Err("unknown calendar action".to_owned()),
        };
        self.config
            .update(|settings| change(&mut settings.calendar))
            .map_err(|error| format!("The settings were not saved: {error}"))?;
        self.changes.fetch_add(1, Ordering::Relaxed);
        Ok("Saved on the PC".into())
    }

    fn remind(&self, hub: &Hub) -> ! {
        let kept = self.config.folder().join("reminded.json");
        let mut fired = load(&kept);
        let mut read: Option<(Instant, u64, Value)> = None;
        loop {
            std::thread::sleep(Duration::from_secs(15));
            let lead = self.prefs().lead;
            let connected = self.strata().is_some() || !self.links().is_empty();
            if lead < 0 || !connected {
                continue;
            }
            let changes = self.changes.load(Ordering::Relaxed);
            if read
                .as_ref()
                .is_none_or(|(at, seen, _)| at.elapsed() >= FRESH || *seen != changes)
            {
                read = Some((Instant::now(), changes, self.value(Duration::ZERO)));
            }
            let Some((_, _, value)) = &read else {
                continue;
            };
            let now = now();
            let rings = due(value, now, lead, &mut fired);
            if rings.is_empty() {
                continue;
            }
            if let Err(error) = save(&kept, &mut fired, now) {
                crate::log::write(&format!("reminders: {error}"));
            }
            let sound = self.prefs().sound;
            for (text, mut message) in rings {
                message["sound"] = sound.into();
                overlay::tell(Tone::News, &text);
                hub.broadcast(format!("{message}\n").into());
            }
        }
    }
}

fn fetch(strata: &Strata, last: &Known) -> Known {
    if let Err(refused) = strata.refresh() {
        crate::log::write(&format!(
            "calendar: Strata kept its last copy: {}",
            refused.why
        ));
    }
    let (from, to) = (day_from_today(-37), day_from_today(45));
    let read = || {
        Ok::<_, strata::Refused>(Known {
            state: "on",
            events: strata.agenda(&from, &to)?,
            followed: strata.followed()?,
            google: strata.google()?,
            writable: strata.writable(),
            from: from.clone(),
            to: to.clone(),
            problem: None,
        })
    };
    match read() {
        Ok(known) => known,
        Err(refused) if matches!(refused.status, 401 | 403) => Known {
            problem: Some(refused.why),
            ..Known::nothing("refused")
        },
        Err(refused) => {
            crate::log::write(&format!("calendar: {}", refused.why));
            Known {
                state: "away",
                writable: false,
                problem: Some(if last.events.is_empty() {
                    "Strata did not answer".to_owned()
                } else {
                    "Strata did not answer. This is what it said last".to_owned()
                }),
                ..last.clone()
            }
        }
    }
}

fn compose(
    prefs: &Prefs,
    known: Known,
    feeds: Vec<Value>,
    mut problems: Vec<String>,
    links: &[(String, String)],
) -> Value {
    let shown = |key: String, mut entry: Value| {
        if prefs.hidden.contains(&key) {
            return None;
        }
        if let Some(colour) = prefs.colours.get(&key) {
            entry["colour"] = colour.as_str().into();
        }
        Some(entry)
    };
    let calendar = |key: String, name: &str, about: &str| {
        json!({
            "id": key,
            "name": name,
            "about": about,
            "shown": !prefs.hidden.contains(&key),
            "colour": prefs.colours.get(&key),
        })
    };
    let mut calendars = Vec::new();
    if matches!(known.state, "on" | "away") {
        calendars.push(calendar(
            "strata".to_owned(),
            "Strata",
            if known.google.is_empty() {
                "Your events and tasks"
            } else {
                "Your events and tasks, with Google Calendar"
            },
        ));
    }
    for followed in &known.followed {
        let name = followed["name"].as_str().unwrap_or_default();
        calendars.push(calendar(
            format!("followed:{}", followed["id"].as_str().unwrap_or_default()),
            name,
            "Followed in Strata, read only",
        ));
        if let Some(why) = followed["lastError"].as_str() {
            problems.push(format!("{name}: {why}"));
        }
    }
    for (id, name) in links {
        calendars.push(calendar(
            format!("link:{id}"),
            name,
            "Calendar link, read only",
        ));
    }
    let events = known
        .events
        .into_iter()
        .filter_map(|entry| {
            let key = match entry["calendarId"].as_str() {
                Some(id) => format!("followed:{id}"),
                None => "strata".to_owned(),
            };
            shown(key, entry)
        })
        .collect::<Vec<_>>();
    let feeds = feeds
        .into_iter()
        .filter_map(|entry| {
            let key = format!("link:{}", entry["calendarId"].as_str().unwrap_or_default());
            shown(key, entry)
        })
        .collect::<Vec<_>>();
    problems.extend(known.problem);
    let mut value = json!({
        "strata": known.state,
        "writable": known.writable,
        "events": events,
        "feeds": feeds,
        "problems": problems,
        "calendars": calendars,
        "goesTo": known.google,
        "lead": prefs.lead,
        "sound": prefs.sound,
        "colours": COLOURS,
    });
    if !known.from.is_empty() {
        value["from"] = known.from.into();
        value["to"] = known.to.into();
    }
    value
}

fn due(
    value: &Value,
    now: i64,
    lead: i64,
    fired: &mut BTreeMap<String, i64>,
) -> Vec<(String, Value)> {
    let mut rings = Vec::new();
    for (list, field) in [("events", "entry"), ("feeds", "feed")] {
        for entry in value[list].as_array().into_iter().flatten() {
            let Some(start) = entry["start"].as_str().and_then(epoch) else {
                continue;
            };
            if entry["allDay"] == true || start <= now - 60 || start > now + lead * 60 {
                continue;
            }
            let title = entry["title"].as_str().unwrap_or_default();
            let key = format!("{}@{start}", title.trim().to_lowercase());
            if fired.insert(key, start).is_some() {
                continue;
            }
            let minutes = (start - now + 59) / 60;
            let text = if minutes > 0 {
                format!("{title} starts in {minutes} min")
            } else {
                format!("{title} is starting")
            };
            let mut message = json!({"t": "reminder"});
            message[field] = entry.clone();
            rings.push((text, message));
        }
    }
    rings
}

fn load(path: &Path) -> BTreeMap<String, i64> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            crate::log::write(&format!("reminders: {error}"));
            BTreeMap::new()
        }),
        Err(_) => BTreeMap::new(),
    }
}

fn save(path: &Path, fired: &mut BTreeMap<String, i64>, now: i64) -> std::io::Result<()> {
    fired.retain(|_, start| *start > now - 86_400);
    config::write(path, &serde_json::to_vec(fired)?)
}

fn is_colour(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
}

fn unconnected() -> String {
    "Strata is not connected. Add it in Slate on the PC, under Mods".to_owned()
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64)
}

fn day_from_today(days: i64) -> String {
    let today = unsafe { GetLocalTime() };
    let text = format!("{:04}-{:02}-{:02}", today.wYear, today.wMonth, today.wDay);
    date(day_of(&text).unwrap_or_default() + days)
}

fn keep_connected(config: &Config) {
    if !config.allows("strata")
        || config.account(SERVICE.id).is_some()
        || credentials::read_named(credentials::STRATA).is_none()
    {
        return;
    }
    let entry = Entry {
        id: SERVICE.id.to_owned(),
        values: BTreeMap::new(),
    };
    if let Err(error) = config.update(|settings| {
        settings.services.insert(SERVICE.id.to_owned(), vec![entry]);
    }) {
        crate::log::write(&format!("calendar: {error}"));
    }
}

pub fn register(registry: &mut Registry) {
    keep_connected(&registry.config);
    registry.service(&SERVICE);
    let book = Arc::new(Book::new(registry.config.clone()));
    let read = book.clone();
    registry.topic("calendar", move |hub| {
        hub.collect("calendar", FRESH, move || Some(read.value(FRESH)))
    });
    let held = book.clone();
    registry.family("strata", &["calendar"], move |message| held.act(message));
    let held = book.clone();
    registry.family("agenda", &[], move |message| held.look(message));
    let held = book.clone();
    registry.family("calendar", &["calendar"], move |message| held.set(message));
    for id in ["calendar", "strata"] {
        let held = book.clone();
        registry.switched(id, move |_| held.stale());
    }
    registry.always("reminders", move |hub| book.remind(&hub));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_written_the_way_strata_reads_them() {
        let days = [-37, 0, 45].map(day_from_today);
        assert!(days.is_sorted());
        assert!(
            days.iter()
                .all(|day| day.len() == 10 && day.starts_with("20"))
        );
    }

    fn held(state: &'static str) -> Known {
        Known {
            events: vec![
                json!({"title": "Mine", "kind": "event"}),
                json!({"title": "Theirs", "kind": "external", "calendarId": "f"}),
            ],
            followed: vec![json!({"id": "f", "name": "Team", "lastError": "No answer"})],
            ..Known::nothing(state)
        }
    }

    #[test]
    fn hidden_calendars_are_left_out_and_colours_follow_their_calendar() {
        let prefs = Prefs {
            hidden: BTreeSet::from(["followed:f".to_owned()]),
            colours: BTreeMap::from([("link:a".to_owned(), "#112233".to_owned())]),
            ..Prefs::default()
        };
        let value = compose(
            &prefs,
            held("on"),
            vec![json!({"title": "Trip", "calendarId": "a"})],
            Vec::new(),
            &[("a".to_owned(), "Family".to_owned())],
        );
        assert_eq!(value["events"].as_array().unwrap().len(), 1);
        assert_eq!(value["feeds"][0]["colour"], "#112233");
        let shown = value["calendars"]
            .as_array()
            .unwrap()
            .iter()
            .map(|calendar| (calendar["id"].as_str().unwrap(), calendar["shown"] == true))
            .collect::<Vec<_>>();
        assert_eq!(
            shown,
            [("strata", true), ("followed:f", false), ("link:a", true)]
        );
        assert_eq!(value["problems"], json!(["Team: No answer"]));
    }

    #[test]
    fn feeds_and_the_last_known_events_stay_while_strata_is_away() {
        let strata = Strata::at("http://127.0.0.1:9", "strata_pat_test".to_owned());
        let away = fetch(&strata, &held("on"));
        assert_eq!(away.state, "away");
        let value = compose(
            &Prefs::default(),
            away,
            vec![json!({"title": "Trip"})],
            Vec::new(),
            &[],
        );
        assert_eq!(value["events"].as_array().unwrap().len(), 2);
        assert_eq!(value["feeds"][0]["title"], "Trip");
        assert_eq!(value["writable"], false);
        assert!(value["problems"].to_string().contains("said last"));
    }

    #[test]
    fn a_reminder_fires_once_even_after_a_restart() {
        let start = epoch("2026-12-22T14:00:00Z").unwrap();
        let value = json!({
            "events": [{"title": "Review", "start": "2026-12-22T14:00:00.000Z"}, {"title": "Day off", "allDay": true, "start": "2026-12-22"}],
            "feeds": [{"title": "review ", "start": "2026-12-22T14:00:00Z"}],
        });
        let mut fired = BTreeMap::new();
        assert!(due(&value, start - 660, 10, &mut fired).is_empty());
        let rings = due(&value, start - 600, 10, &mut fired);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].0, "Review starts in 10 min");
        assert_eq!(rings[0].1["entry"]["title"], "Review");
        let path = std::env::temp_dir().join(format!("slate-reminded-{}.json", std::process::id()));
        save(&path, &mut fired, start - 600).unwrap();
        assert!(due(&value, start - 300, 10, &mut load(&path)).is_empty());
        assert!(due(&value, start + 300, 10, &mut BTreeMap::new()).is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    #[ignore = "reads the connected Strata account"]
    fn prints_the_live_agenda() {
        let value = Book::new(Arc::new(Config::load().unwrap())).value(Duration::ZERO);
        println!(
            "{} writable {} entries {}",
            value["strata"],
            value["writable"],
            value["events"].as_array().map_or(0, Vec::len)
        );
    }

    #[test]
    fn calendar_settings_are_kept_on_the_pc_and_checked() {
        let folder = std::env::temp_dir().join(format!("slate-calendar-{}", std::process::id()));
        let book = Book::new(Arc::new(Config::at(folder.clone()).unwrap()));
        for message in [
            json!({"act": "calendar.lead", "minutes": 30}),
            json!({"act": "calendar.sound", "on": false}),
            json!({"act": "calendar.show", "calendar": "strata", "shown": false}),
            json!({"act": "calendar.colour", "calendar": "strata", "colour": "#aabbcc"}),
        ] {
            book.set(&message).unwrap();
        }
        assert!(
            book.set(&json!({"act": "calendar.lead", "minutes": -5}))
                .is_err()
        );
        assert!(
            book.set(&json!({"act": "calendar.colour", "calendar": "strata", "colour": "red"}))
                .is_err()
        );
        let prefs = Config::at(folder.clone())
            .unwrap()
            .read(|settings| settings.calendar.clone());
        assert_eq!((prefs.lead, prefs.sound), (30, false));
        assert!(prefs.hidden.contains("strata"));
        assert_eq!(prefs.colours["strata"], "#aabbcc");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
