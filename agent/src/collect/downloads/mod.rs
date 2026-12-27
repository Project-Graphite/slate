mod browser;
mod epic;
mod steam;
mod store;

use crate::apps;
use crate::collect::audio::prepare;
use crate::collect::routines;
use crate::config::Config;
use crate::hub::Hub;
use crate::overlay::{self, Tone};
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Ask, Field, Service};
use serde::Serialize;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TOPIC: &str = "downloads";
const OFTEN: Duration = Duration::from_secs(2);
const SELDOM: Duration = Duration::from_secs(15);
const UNSEEN: Duration = Duration::from_secs(30);
const SPAN: u64 = 15_000;
const GAP: u64 = 3 * 60_000;
const SETTLE: u64 = 10_000;
const KEPT: u64 = 10 * 60_000;
const LARGE: u64 = 1 << 30;

pub static SERVICE: Service = Service {
    id: TOPIC,
    name: "Message when done",
    about: "One message when something of 1 GB or more is done",
    group: "Device and PC",
    help: "Slate notices Steam, Epic Games, the Microsoft Store and the files your browsers save in the Downloads folder by itself. There is nothing to set up.",
    page: "",
    many: false,
    fields: &[Field {
        key: "quiet",
        title: "Say nothing when something large is done",
        ask: Ask::Switch,
        needed: false,
    }],
    topics: &[TOPIC],
    check: |account| {
        Ok(if account.on("quiet") {
            "Says nothing"
        } else {
            "Says when something large is done"
        }
        .to_owned())
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Stage {
    Downloading,
    Installing,
    Verifying,
    Preparing,
    Still,
    Waiting,
    Paused,
    Failed,
    Done,
}

impl Stage {
    fn moves(self) -> bool {
        matches!(
            self,
            Self::Downloading | Self::Installing | Self::Verifying | Self::Preparing
        )
    }

    fn place(self) -> u8 {
        match self {
            Self::Downloading | Self::Installing | Self::Verifying | Self::Preparing => 0,
            Self::Done => 1,
            Self::Failed => 2,
            Self::Still => 3,
            Self::Waiting => 4,
            Self::Paused => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    Steam,
    Browser,
    Store,
    Epic,
}

impl Source {
    fn patience(self) -> u64 {
        match self {
            Self::Steam => 90_000,
            Self::Epic => 60_000,
            Self::Browser | Self::Store => 15_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Open {
    Nothing,
    Game,
    File(PathBuf),
    App(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Found {
    id: String,
    name: String,
    from: String,
    source: Source,
    stage: Stage,
    have: u64,
    full: u64,
    at: u64,
    rate: Option<u64>,
    why: &'static str,
    open: Open,
}

#[derive(Default)]
struct Pace(VecDeque<(u64, u64)>);

impl Pace {
    fn add(&mut self, at: u64, have: u64) {
        match self.0.back() {
            Some((_, last)) if *last == have => return,
            Some((then, last)) if *last > have || at.saturating_sub(*then) > GAP => self.0.clear(),
            _ => {}
        }
        self.0.push_back((at, have));
        while self.0.len() > 2 && at.saturating_sub(self.0[0].0) > SPAN {
            self.0.pop_front();
        }
    }

    fn speed(&self) -> Option<u64> {
        let ((from, had), (to, have)) = (*self.0.front()?, *self.0.back()?);
        (to > from).then(|| (have - had) * 1_000 / (to - from))
    }

    fn rests(&self, now: u64) -> u64 {
        self.0.back().map_or(0, |(at, _)| now.saturating_sub(*at))
    }
}

struct Known {
    found: Found,
    phase: Stage,
    pace: Pace,
    large: u64,
    moved: bool,
    missing: Option<u64>,
    over: Option<u64>,
}

impl Known {
    fn new(found: Found) -> Self {
        Self {
            phase: found.stage,
            found,
            pace: Pace::default(),
            large: 0,
            moved: false,
            missing: None,
            over: None,
        }
    }

    fn take(&mut self, found: Found, now: u64) {
        if found.stage != self.phase {
            self.pace = Pace::default();
            self.phase = found.stage;
        }
        self.pace.add(found.at, found.have);
        self.large = self.large.max(found.full).max(found.have);
        self.moved |= found.stage.moves();
        (self.missing, self.over) = (None, None);
        let counts = matches!(found.stage, Stage::Downloading | Stage::Installing)
            && (found.have > 0 || found.full > 0);
        self.found = found;
        if counts
            && self.found.rate.is_none()
            && self.pace.rests(now) > self.found.source.patience()
        {
            self.found.stage = Stage::Still;
        }
    }

    fn speed(&self) -> Option<u64> {
        (self.found.stage.moves() && self.found.have > 0)
            .then(|| self.pace.speed().or(self.found.rate))?
            .filter(|speed| *speed > 0)
    }

    fn left(&self) -> Option<u64> {
        let speed = self.speed().filter(|_| self.found.full > 0)?;
        Some(self.found.full.saturating_sub(self.found.have).max(1) / speed)
    }

    fn follows(&self) -> bool {
        self.found.stage.moves() && self.large >= LARGE
    }

    fn pauses(&self) -> Option<bool> {
        match self.found.stage {
            _ if self.found.source != Source::Store => None,
            Stage::Paused => Some(false),
            stage => {
                (stage.moves() || matches!(stage, Stage::Still | Stage::Waiting)).then_some(true)
            }
        }
    }

    fn shown(&self) -> Value {
        json!({
            "id": self.found.id,
            "name": self.found.name,
            "from": self.found.from,
            "stage": self.found.stage,
            "game": matches!(self.found.source, Source::Steam | Source::Epic),
            "have": self.found.have,
            "full": self.found.full,
            "speed": self.speed(),
            "left": self.left(),
            "why": self.found.why,
            "pauses": self.pauses(),
            "opens": self.found.stage == Stage::Done && self.found.open != Open::Nothing,
        })
    }
}

#[derive(Default)]
struct Tracker(Vec<Known>);

impl Tracker {
    fn look(
        &mut self,
        now: u64,
        found: Vec<Found>,
        ended: impl Fn(&Found) -> Option<Found>,
    ) -> Vec<Found> {
        for known in &mut self.0 {
            if found.iter().all(|one| one.id != known.found.id) {
                known.missing.get_or_insert(now);
            }
        }
        for one in found {
            let at = self
                .0
                .iter()
                .position(|known| known.found.id == one.id)
                .unwrap_or_else(|| {
                    self.0.push(Known::new(one.clone()));
                    self.0.len() - 1
                });
            self.0[at].take(one, now);
        }
        let mut news = Vec::new();
        self.0.retain_mut(|known| {
            let Some(since) = known.missing else {
                return true;
            };
            if known.found.stage != Stage::Done {
                match ended(&known.found).filter(|_| known.moved) {
                    Some(end) if end.stage == Stage::Failed && now < since + SETTLE => return true,
                    Some(end) => {
                        if end.stage == Stage::Done && known.large.max(end.have) >= LARGE {
                            news.push(end.clone());
                        }
                        if known.over.is_none() || end.stage == Stage::Done {
                            known.over = Some(now);
                        }
                        known.found = end;
                    }
                    None => return false,
                }
            }
            known.over.is_some_and(|over| now < over + KEPT)
        });
        news
    }

    fn moves(&self) -> bool {
        self.0.iter().any(|known| {
            known.found.stage.moves() || known.missing.is_some() && known.over.is_none()
        })
    }

    fn follows(&self) -> bool {
        self.0.iter().any(Known::follows)
    }

    fn pauses(&self, one: Option<&str>) -> Option<(bool, Vec<String>)> {
        let asked = self
            .0
            .iter()
            .filter(|known| one.is_none_or(|one| known.found.id == one))
            .filter_map(|known| Some((known.pauses()?, known.found.id.strip_prefix("store:")?)))
            .collect::<Vec<_>>();
        let pause = asked.iter().map(|(pause, _)| *pause).max()?;
        let products = asked
            .into_iter()
            .filter(|(each, _)| *each == pause)
            .map(|(_, product)| product.to_owned())
            .collect();
        Some((pause, products))
    }

    fn state(&self) -> Value {
        let mut known = self.0.iter().collect::<Vec<_>>();
        known.sort_by_key(|known| {
            (
                known.found.stage.place(),
                Reverse(known.over),
                known.left().map_or(u32::MAX, |left| (left + 30).ilog2()),
            )
        });
        json!({
            "pause": self.pauses(None).map(|(pause, _)| if pause { "pause" } else { "resume" }),
            "items": known.into_iter().map(Known::shown).collect::<Vec<_>>(),
        })
    }
}

struct Downloads {
    config: Arc<Config>,
    tracker: Mutex<Tracker>,
}

impl Downloads {
    fn run(&self, hub: &Hub) -> ! {
        prepare();
        let (mut steam, mut browsers, mut store, mut epic) = (
            steam::Steam::default(),
            browser::Browsers::default(),
            store::Store::default(),
            epic::Epic::default(),
        );
        loop {
            let follows = !self.quiet()
                && !hub.off(TOPIC)
                && !hub.watched(TOPIC)
                && !hub.devices().is_empty()
                && self.tracker.lock().unwrap().follows();
            let interval = if follows {
                hub.wait_for(TOPIC, UNSEEN, |watched| watched);
                OFTEN
            } else {
                hub.wait_watched(TOPIC)
            };
            let found = [steam.read(), browsers.read(), store.read(), epic.read()].concat();
            let mut tracker = self.tracker.lock().unwrap();
            let news = tracker.look(now_ms(), found, |known| match known.source {
                Source::Steam => steam.ended(known),
                Source::Browser => browser::ended(known),
                Source::Store => store::ended(known),
                Source::Epic => epic::ended(known, &epic::manifests()),
            });
            let (state, moves) = (tracker.state(), tracker.moves());
            drop(tracker);
            hub.publish(TOPIC, &state);
            if !self.quiet() {
                for done in &news {
                    let text = said(done);
                    overlay::tell_later(Tone::Done, &text);
                    hub.broadcast(format!("{}\n", json!({"t": "banner", "text": text})).into());
                }
            }
            hub.rest(TOPIC, interval.max(if moves { OFTEN } else { SELDOM }));
        }
    }

    fn quiet(&self) -> bool {
        self.config
            .account(SERVICE.id)
            .is_some_and(|account| account.on("quiet"))
    }

    fn find(&self, message: &Value) -> Result<Found, String> {
        self.tracker
            .lock()
            .unwrap()
            .0
            .iter()
            .map(|known| &known.found)
            .find(|found| message["id"] == found.id.as_str())
            .cloned()
            .ok_or_else(|| "That is no longer in the list".to_owned())
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        match message["act"].as_str().unwrap_or_default() {
            "downloads.open" => open(&self.find(message)?),
            "downloads.pause" => self.pause(message["id"].as_str()),
            other => Err(format!("unknown download action {other}")),
        }
    }

    fn pause(&self, one: Option<&str>) -> Result<Value, String> {
        let (asked, others) = {
            let tracker = self.tracker.lock().unwrap();
            (tracker.pauses(one), others(&tracker))
        };
        let Some((pause, products)) = asked else {
            return Err(others.unwrap_or_else(|| "Nothing is downloading".to_owned()));
        };
        prepare();
        store::switch(&products, pause)?;
        Ok(match others {
            _ if one.is_some() => Value::Null,
            Some(others) if pause => format!("The {} is paused. {others}", store::NAME).into(),
            _ if pause => format!("The {} is paused", store::NAME).into(),
            _ => format!("The {} goes on", store::NAME).into(),
        })
    }
}

fn others(tracker: &Tracker) -> Option<String> {
    let names = tracker
        .0
        .iter()
        .map(|known| &known.found)
        .filter(|found| found.source != Source::Store && found.stage.moves())
        .map(|found| found.from.as_str())
        .collect::<BTreeSet<_>>();
    let last = names.last()?;
    let first = names
        .iter()
        .take(names.len() - 1)
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    Some(if first.is_empty() {
        format!("{last} can only be paused in its own window")
    } else {
        format!("{first} and {last} can only be paused in their own windows")
    })
}

fn said(done: &Found) -> String {
    match done.open {
        Open::Game => format!("{} is ready to play", done.name),
        Open::File(_) => format!("{} is downloaded", done.name),
        _ => format!("{} is installed", done.name),
    }
}

fn open(found: &Found) -> Result<Value, String> {
    if found.stage != Stage::Done {
        return Err("That is not done yet".to_owned());
    }
    match &found.open {
        Open::Game => routines::ask(&json!({"act": "game.launch", "game": found.id})),
        Open::File(path) if path.exists() => {
            apps::execute(&path.display().to_string()).map(|()| "Opened on the PC".into())
        }
        Open::File(_) => Err("That file is no longer there".to_owned()),
        Open::App(id) => apps::open(id).map(Value::from),
        Open::Nothing => Err("There is nothing to open".to_owned()),
    }
}

fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

pub fn register(registry: &mut Registry) {
    let downloads = Arc::new(Downloads {
        config: registry.config.clone(),
        tracker: Mutex::default(),
    });
    let acting = downloads.clone();
    registry.service(&SERVICE);
    registry.topic(TOPIC, move |hub| downloads.run(&hub));
    registry.family(TOPIC, &[TOPIC], move |message| acting.act(message));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("slate-downloads-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        pub fn write(&self, name: &str, text: &str) {
            let file = self.0.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn found(id: &str, source: Source, stage: Stage, have: u64, full: u64, at: u64) -> Found {
        Found {
            id: id.to_owned(),
            name: format!("Name of {id}"),
            from: match source {
                Source::Steam => "Steam",
                Source::Browser => "Google Chrome",
                Source::Store => store::NAME,
                Source::Epic => "Epic Games",
            }
            .to_owned(),
            source,
            stage,
            have,
            full,
            at,
            rate: None,
            why: "",
            open: Open::Nothing,
        }
    }

    fn file(have: u64, at: u64) -> Found {
        found("file:1", Source::Browser, Stage::Downloading, have, 0, at)
    }

    fn game(have: u64, at: u64) -> Found {
        found(
            "steam:7",
            Source::Steam,
            Stage::Downloading,
            have,
            4 * LARGE,
            at,
        )
    }

    fn ids(tracker: &Tracker) -> Vec<String> {
        tracker.state()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn speed_and_time_left_come_from_two_readings() {
        let mut tracker = Tracker::default();
        let step = |tracker: &mut Tracker, have, at| {
            let one = found(
                "steam:7",
                Source::Steam,
                Stage::Downloading,
                have,
                10_000,
                at,
            );
            tracker.look(at, vec![one], |_| None);
            tracker.state()["items"][0].clone()
        };
        let first = step(&mut tracker, 1_000, 0);
        assert!(first["speed"].is_null() && first["left"].is_null());
        assert_eq!(first["stage"], "downloading");
        let second = step(&mut tracker, 3_000, 4_000);
        assert_eq!(
            (&second["speed"], &second["left"]),
            (&json!(500), &json!(14))
        );
        let same = step(&mut tracker, 3_000, 5_000);
        assert_eq!(same["speed"], 500);
        let much_later = step(&mut tracker, 9_000, 9_000_000);
        assert!(much_later["speed"].is_null());
    }

    #[test]
    fn a_file_of_unknown_size_has_no_time_left() {
        let mut tracker = Tracker::default();
        tracker.look(0, vec![file(100, 0)], |_| None);
        tracker.look(2_000, vec![file(300, 2_000)], |_| None);
        let item = &tracker.state()["items"][0];
        assert_eq!(
            (&item["have"], &item["full"], &item["speed"]),
            (&json!(300), &json!(0), &json!(100))
        );
        assert!(item["left"].is_null());
    }

    #[test]
    fn what_does_not_grow_stands_still_and_does_not_count_as_moving() {
        let mut tracker = Tracker::default();
        tracker.look(0, vec![file(100, 0)], |_| None);
        assert!(tracker.moves());
        tracker.look(16_000, vec![file(100, 16_000)], |_| None);
        assert_eq!(tracker.state()["items"][0]["stage"], "still");
        assert!(!tracker.moves());
        tracker.look(18_000, vec![file(200, 18_000)], |_| None);
        assert_eq!(tracker.state()["items"][0]["stage"], "downloading");
        let told = Found {
            rate: Some(9),
            ..game(5, 0)
        };
        tracker.look(200_000, vec![told], |_| None);
        assert_eq!(tracker.state()["items"][0]["speed"], 9);
    }

    #[test]
    fn a_large_game_is_announced_once_and_stays_for_a_while() {
        let mut tracker = Tracker::default();
        let done = |found: &Found| {
            Some(Found {
                stage: Stage::Done,
                open: Open::Game,
                ..found.clone()
            })
        };
        tracker.look(0, vec![game(LARGE, 0)], done);
        assert!(tracker.follows());
        let news = tracker.look(2_000, vec![], done);
        assert_eq!(
            news.iter().map(said).collect::<Vec<_>>(),
            ["Name of steam:7 is ready to play"]
        );
        assert!(tracker.look(4_000, vec![], done).is_empty());
        assert!(!tracker.follows());
        let item = &tracker.state()["items"][0];
        assert_eq!(
            (&item["stage"], &item["opens"]),
            (&json!("done"), &json!(true))
        );
        tracker.look(2_000 + KEPT, vec![], done);
        assert!(ids(&tracker).is_empty());
        tracker.look(0, vec![file(100, 0)], done);
        assert!(tracker.look(1, vec![], done).is_empty());
    }

    #[test]
    fn what_was_cancelled_or_never_moved_leaves_without_a_word() {
        let mut tracker = Tracker::default();
        let paused = found("steam:8", Source::Steam, Stage::Paused, 1, LARGE, 0);
        tracker.look(0, vec![game(LARGE, 0), paused], |_| None);
        let news = tracker.look(1, vec![], |found| {
            (found.id == "steam:8").then(|| Found {
                stage: Stage::Done,
                ..found.clone()
            })
        });
        assert!(news.is_empty() && ids(&tracker).is_empty());
    }

    #[test]
    fn a_file_that_stopped_says_so_after_a_moment_and_may_still_be_done() {
        let mut tracker = Tracker::default();
        let end = |stage| {
            move |found: &Found| {
                Some(Found {
                    stage,
                    ..found.clone()
                })
            }
        };
        let stage = |tracker: &Tracker| tracker.state()["items"][0]["stage"].clone();
        tracker.look(0, vec![file(100, 0)], |_| None);
        tracker.look(1_000, vec![], end(Stage::Failed));
        assert_eq!(stage(&tracker), "downloading");
        assert!(tracker.moves());
        tracker.look(12_000, vec![], end(Stage::Failed));
        assert_eq!(stage(&tracker), "failed");
        tracker.look(14_000, vec![], end(Stage::Done));
        assert_eq!(stage(&tracker), "done");
    }

    #[test]
    fn the_soonest_to_finish_comes_first_and_what_rests_comes_last() {
        let mut tracker = Tracker::default();
        let list = |at: u64| {
            vec![
                found("steam:paused", Source::Steam, Stage::Paused, 5, 9, 0),
                found(
                    "steam:long",
                    Source::Steam,
                    Stage::Downloading,
                    10 + at,
                    9_000_000,
                    at,
                ),
                found(
                    "steam:soon",
                    Source::Steam,
                    Stage::Downloading,
                    10 + at,
                    90_000,
                    at,
                ),
                found("steam:failed", Source::Steam, Stage::Failed, 5, 9, 0),
            ]
        };
        tracker.look(0, list(0), |_| None);
        tracker.look(10_000, list(10_000), |_| None);
        assert_eq!(
            ids(&tracker),
            ["steam:soon", "steam:long", "steam:failed", "steam:paused"]
        );
    }

    #[test]
    fn only_the_store_offers_to_pause_and_the_others_are_named() {
        let mut tracker = Tracker::default();
        tracker.look(0, vec![game(1, 0), file(1, 0)], |_| None);
        assert!(tracker.state()["pause"].is_null());
        assert_eq!(
            others(&tracker).unwrap(),
            "Google Chrome and Steam can only be paused in their own windows"
        );
        let app = |stage| found("store:9N", Source::Store, stage, 1, 2, 0);
        tracker.look(0, vec![app(Stage::Downloading), game(1, 0)], |_| None);
        assert_eq!(tracker.state()["pause"], "pause");
        assert_eq!(tracker.pauses(Some("steam:7")), None);
        assert_eq!(
            tracker.pauses(Some("store:9N")),
            Some((true, vec!["9N".to_owned()]))
        );
        assert_eq!(
            others(&tracker).unwrap(),
            "Steam can only be paused in its own window"
        );
        tracker.look(0, vec![app(Stage::Paused)], |_| None);
        assert_eq!(tracker.state()["pause"], "resume");
        assert_eq!(tracker.state()["items"][0]["pauses"], false);
        assert_eq!(others(&tracker), None);
        let other = found("store:8M", Source::Store, Stage::Waiting, 0, 0, 0);
        tracker.look(0, vec![app(Stage::Paused), other], |_| None);
        assert_eq!(tracker.pauses(None), Some((true, vec!["8M".to_owned()])));
    }

    #[test]
    fn an_answer_never_carries_a_name() {
        let folder = Folder::new("act");
        let config = Arc::new(Config::at(folder.0.join("settings")).unwrap());
        let downloads = Downloads {
            config,
            tracker: Mutex::default(),
        };
        let act = |act: &str| downloads.act(&json!({"act": act, "id": "file:1"}));
        assert_eq!(
            act("downloads.pause"),
            Err("Nothing is downloading".to_owned())
        );
        assert_eq!(
            act("downloads.open"),
            Err("That is no longer in the list".to_owned())
        );
        let gone = Found {
            open: Open::File(folder.0.join("private.zip")),
            ..file(5, 0)
        };
        let look = |found, end: Option<Found>| {
            downloads
                .tracker
                .lock()
                .unwrap()
                .look(0, found, |_| end.clone())
        };
        look(vec![gone.clone()], None);
        assert_eq!(
            act("downloads.open"),
            Err("That is not done yet".to_owned())
        );
        look(
            vec![],
            Some(Found {
                stage: Stage::Done,
                ..gone
            }),
        );
        assert_eq!(
            act("downloads.open"),
            Err("That file is no longer there".to_owned())
        );
        assert!(!downloads.quiet());
    }

    #[test]
    #[ignore = "reads what is downloading on this PC and prints it without names"]
    fn show_this_pc() {
        prepare();
        let mut steam = steam::Steam::default();
        let mut browsers = browser::Browsers::default();
        let mut store = store::Store::default();
        let mut epic = epic::Epic::default();
        for _ in 0..3 {
            let read = |name: &str, from: &mut dyn FnMut() -> Vec<Found>| {
                let begun = std::time::Instant::now();
                let found = from();
                println!("{name} {} us", begun.elapsed().as_micros());
                for one in found {
                    println!("{:?} {} of {}", one.stage, one.have, one.full);
                }
            };
            read("steam", &mut || steam.read());
            read("browser", &mut || browsers.read());
            read("store", &mut || store.read());
            read("epic", &mut || epic.read());
        }
    }
}
