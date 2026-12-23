mod act;
mod clock;
mod due;
mod prayer;
mod ring;
mod state;
mod store;
mod strata;
mod view;

use crate::actions::Actions;
use crate::collect::calendar;
use crate::config::Config;
use crate::hub::Hub;
use crate::icons;
use crate::mods::{CONTROL, Mod, TIME, WORK};
use crate::registry::Registry;
use crate::server::now_ms;
use clock::Zone;
use due::{Allowed, News, When};
use serde_json::{Value, json};
use state::{Pad, Ring};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};

static MODS: [Mod; 5] = [
    Mod::new(
        TIME,
        "timers",
        "Timers and alarms",
        "Timers, alarms, stopwatch, Pomodoro, meeting timers and days until",
        icons::CLOCK,
        &["timers"],
        &[],
    ),
    Mod::new(
        WORK,
        "notes",
        "Notes",
        "Notes and checklists, kept on this PC or in Strata",
        icons::CLIPBOARD,
        &["notes"],
        &[],
    ),
    Mod::new(
        TIME,
        "habits",
        "Habits and water",
        "Habits, water, counters and focus history",
        icons::STAR,
        &["habits"],
        &[],
    ),
    Mod::new(
        TIME,
        "prayer",
        "Prayer times",
        "Worked out on this PC, with a notice at each time",
        icons::BELL,
        &["prayers"],
        &[],
    ),
    Mod::new(
        CONTROL,
        "keyson",
        "On and off keys",
        "Which on and off keys are lit, the same on every device",
        icons::BOLT,
        &["keyson"],
        &[],
    ),
];

static BOOK: OnceLock<Arc<Book>> = OnceLock::new();

pub struct Book {
    config: Arc<Config>,
    hub: Arc<Hub>,
    pad: Mutex<Pad>,
    changed: isize,
    sync: Sender<()>,
    problem: Mutex<String>,
}

fn feature_of(part: &str) -> Option<&'static str> {
    match part {
        "timer" | "pomodoro" | "stopwatch" | "meeting" | "alarm" | "ring" | "date" => {
            Some("timers")
        }
        "note" => Some("notes"),
        "water" | "count" | "focus" | "habit" => Some("habits"),
        "prayer" => Some("prayer"),
        "key" => Some("keyson"),
        _ => None,
    }
}

fn unconnected() -> String {
    "Add your Strata access token in Slate on the PC, under Mods".to_owned()
}

impl Book {
    fn open(config: Arc<Config>, hub: Arc<Hub>) -> std::io::Result<(Arc<Self>, Receiver<()>)> {
        let changed = unsafe { CreateEventW(None, false, false, None) }?;
        let (sync, synced) = channel();
        let book = Arc::new(Self {
            pad: Mutex::new(store::load(config.folder())?),
            changed: changed.0 as isize,
            config,
            hub,
            sync,
            problem: Mutex::default(),
        });
        book.publish();
        Ok((book, synced))
    }

    fn changed(&self) -> HANDLE {
        HANDLE(self.changed as _)
    }

    fn signal(&self) {
        if let Err(error) = unsafe { SetEvent(self.changed()) } {
            crate::log::write(&format!("alarms: {error}"));
        }
    }

    fn place(&self, pad: &Pad) -> Option<prayer::Place> {
        prayer::place_of(&pad.prayer.place).or_else(|| {
            self.config.read(|settings| {
                settings.weather.as_ref().map(|place| prayer::Place {
                    latitude: place.latitude,
                    longitude: place.longitude,
                    name: place.name.clone(),
                })
            })
        })
    }

    fn allowed(&self) -> Allowed {
        Allowed {
            timers: self.config.allows("timers"),
            habits: self.config.allows("habits"),
            prayer: self.config.allows("prayer"),
        }
    }

    fn kept_in_strata_allowed(&self) -> bool {
        self.config.allows("strata")
            && (self.config.allows("notes") || self.config.allows("habits"))
    }

    fn views(&self, pad: &Pad) -> [(&'static str, Value); 5] {
        let place = self.place(pad);
        view::topics(
            pad,
            &view::Seen {
                zone: Zone::Local,
                now: now_ms() as i64,
                place: place.as_ref(),
                wake_problem: pad.wake.then(ring::wake_problem).flatten(),
                strata: if self.config.allows("strata") {
                    json!({
                        "on": pad.strata,
                        "connected": self.kept_in_strata_allowed()
                            && calendar::connection(&self.config).is_some(),
                        "problem": *self.problem.lock().unwrap(),
                    })
                } else {
                    Value::Null
                },
            },
        )
    }

    fn publish(&self) {
        let pad = self.pad.lock().unwrap();
        for (topic, value) in self.views(&pad) {
            self.hub.publish(topic, &value);
        }
    }

    fn change<T>(&self, edit: impl FnOnce(&mut Pad) -> Result<T, String>) -> Result<T, String> {
        let mut pad = self.pad.lock().unwrap();
        let mut draft = pad.clone();
        let done = edit(&mut draft)?;
        if draft != *pad {
            store::save(self.config.folder(), &draft)
                .map_err(|error| format!("It was not saved on the PC: {error}"))?;
            *pad = draft;
        }
        Ok(done)
    }

    fn tick(&self, now: i64, zone: Zone) -> (Vec<News>, Vec<Ring>, Option<i64>, i64) {
        let place = self.place(&self.pad.lock().unwrap());
        let when = When {
            zone,
            place: place.as_ref(),
            allowed: self.allowed(),
        };
        let news = {
            let mut pad = self.pad.lock().unwrap();
            let mut draft = pad.clone();
            let news = due::due(&mut draft, now, &when);
            if draft != *pad {
                if let Err(error) = store::save(self.config.folder(), &draft) {
                    crate::log::write(&format!("alarms: {error}"));
                }
                *pad = draft;
            }
            news
        };
        self.publish();
        let pad = self.pad.lock().unwrap();
        let ringing = if when.allowed.timers {
            pad.ringing.clone()
        } else {
            Vec::new()
        };
        let wake = (pad.wake && when.allowed.timers)
            .then(|| due::alarms_at(&pad))
            .flatten();
        (news, ringing, wake, due::next(&pad, now, &when))
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        let act = message["act"].as_str().unwrap_or_default();
        let part = act.split('.').nth(1).unwrap_or_default();
        if part == "state" {
            let pad = self.pad.lock().unwrap();
            return Ok(Value::Object(
                self.views(&pad)
                    .into_iter()
                    .map(|(topic, value)| (topic.to_owned(), value))
                    .collect(),
            ));
        }
        if let Some(feature) = feature_of(part).filter(|feature| !self.config.allows(feature)) {
            let name = MODS
                .iter()
                .find(|known| known.id == feature)
                .map_or(feature, |known| known.name);
            return Err(format!("{name} is switched off in Slate on the PC"));
        }
        let said = if part == "strata" {
            if !self.config.allows("strata") {
                return Err("Strata is switched off in Slate on the PC".to_owned());
            }
            let on = message["on"].as_bool().ok_or("Say on or off")?;
            if on && calendar::connection(&self.config).is_none() {
                return Err(unconnected());
            }
            self.problem.lock().unwrap().clear();
            self.change(|pad| {
                pad.strata = on;
                Ok(if on {
                    "Notes and habits are kept in Strata too"
                } else {
                    "Notes and habits stay on this PC"
                }
                .to_owned())
            })?
        } else {
            self.change(|pad| act::apply(pad, message, now_ms() as i64, Zone::Local))?
        };
        self.publish();
        self.signal();
        if matches!(part, "note" | "habit" | "strata" | "adopt") {
            let _ = self.sync.send(());
        }
        Ok(said.into())
    }
}

pub fn refresh() {
    if let Some(book) = BOOK.get() {
        book.publish();
        book.signal();
    }
}

pub fn ringing() -> Vec<(String, String, bool)> {
    BOOK.get().map_or_else(Vec::new, |book| {
        book.pad
            .lock()
            .unwrap()
            .ringing
            .iter()
            .map(|ring| (ring.id.clone(), ring.title.clone(), ring.insists))
            .collect()
    })
}

pub fn sounding() -> bool {
    BOOK.get().is_some_and(|book| {
        book.config.allows("timers") && ring::looping(&book.pad.lock().unwrap().ringing).is_some()
    })
}

pub fn run(hub: &Arc<Hub>, actions: &Arc<Actions>) {
    if let Some(book) = BOOK.get() {
        ring::run(book, hub, actions);
    }
}

pub fn register(registry: &mut Registry) {
    MODS.iter().for_each(|one| registry.integration(one));
    MODS.iter()
        .flat_map(|one| one.topics)
        .for_each(|topic| registry.hub.know(topic));
    let (book, synced) = match Book::open(registry.config.clone(), registry.hub.clone()) {
        Ok(opened) => opened,
        Err(error) => return crate::log::write(&format!("timers and notes are off: {error}")),
    };
    let held = BOOK.get_or_init(|| book).clone();
    let acting = held.clone();
    registry.family("pad", &[], move |message| acting.act(message));
    registry.always("notes in Strata", move |_| strata::run(&held, &synced));
}

#[cfg(test)]
mod tests {
    use super::*;
    use state::Alarm;

    #[test]
    fn an_alarm_rings_even_when_it_cannot_be_saved() {
        let folder = std::env::temp_dir().join(format!("slate-pad-full-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let (book, _synced) = Book::open(config, Arc::new(Hub::default())).unwrap();
        let now = 1_797_930_000_000;
        book.pad.lock().unwrap().alarms.push(Alarm {
            hour: 9,
            at: now,
            ..Alarm::default()
        });
        std::fs::create_dir_all(folder.join("pad.tmp")).unwrap();
        let (news, ringing, _, after) = book.tick(now, Zone::Fixed(0));
        assert_eq!((news.len(), ringing.len()), (1, 1));
        assert!(after > now);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
