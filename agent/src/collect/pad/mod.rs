mod act;
pub mod clock;
mod due;
mod focus;
mod prayer;
mod ring;
mod state;
mod store;
mod view;

use crate::actions::Actions;
use crate::config::Config;
use crate::hub::Hub;
use crate::icons;
use crate::mods::{CONTROL, Mod, TIME, WORK};
use crate::registry::Registry;
use crate::server::now_ms;
use clock::Zone;
use due::{Allowed, News, When};
use serde_json::Value;
use state::{Pad, Pomodoro, Ring};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};

static MODS: [Mod; 4] = [
    Mod::new(
        TIME,
        "timers",
        "Timers and alarms",
        "Timers, alarms, stopwatch, focus sessions and days until",
        icons::CLOCK,
        &["timers"],
        &[],
    ),
    Mod::new(
        WORK,
        "notes",
        "Notes",
        "Notes and checklists, kept on this PC",
        icons::CLIPBOARD,
        &["notes"],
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
}

fn feature_of(part: &str) -> Option<&'static str> {
    match part {
        "timer" | "pomodoro" | "stopwatch" | "alarm" | "ring" | "date" => Some("timers"),
        "note" => Some("notes"),
        "prayer" => Some("prayer"),
        "key" => Some("keyson"),
        _ => None,
    }
}

impl Book {
    fn open(config: Arc<Config>, hub: Arc<Hub>) -> std::io::Result<Arc<Self>> {
        let changed = unsafe { CreateEventW(None, false, false, None) }?;
        let mut pad = store::load(config.folder())?;
        if pad.book.is_empty() {
            pad.book = act::fresh();
        }
        let untouched = pad.pomodoro == Pomodoro::default();
        pad.pomodoro.breaks.get_or_insert(!untouched);
        let book = Arc::new(Self {
            pad: Mutex::new(pad),
            changed: changed.0 as isize,
            config,
            hub,
        });
        book.publish();
        Ok(book)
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
            prayer: self.config.allows("prayer"),
        }
    }

    fn views(&self, pad: &Pad) -> [(&'static str, Value); 4] {
        let place = self.place(pad);
        view::topics(
            pad,
            &view::Seen {
                zone: Zone::Local,
                now: now_ms() as i64,
                place: place.as_ref(),
                wake_problem: pad.wake.then(ring::wake_problem).flatten(),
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
        let said = self.change(|pad| act::apply(pad, message, now_ms() as i64, Zone::Local))?;
        self.publish();
        self.signal();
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

pub fn waits(text: &str) -> bool {
    BOOK.get().is_some_and(|book| {
        let kept = book.change(|pad| Ok(pad.quiet.keep(text)));
        kept.unwrap_or_else(|why| {
            crate::log::write(&format!("focus: {why}"));
            false
        })
    })
}

pub fn run(hub: &Arc<Hub>, actions: &Arc<Actions>) {
    if let Some(book) = BOOK.get() {
        let acting = actions.clone();
        let focus = thread::spawn(move || focus::run(book, &acting));
        ring::run(book, hub, actions, focus.thread());
    }
}

pub fn register(registry: &mut Registry) {
    MODS.iter().for_each(|one| registry.integration(one));
    MODS.iter()
        .flat_map(|one| one.topics)
        .for_each(|topic| registry.hub.know(topic));
    let book = match Book::open(registry.config.clone(), registry.hub.clone()) {
        Ok(opened) => opened,
        Err(error) => return crate::log::write(&format!("timers and notes are off: {error}")),
    };
    let held = BOOK.get_or_init(|| book).clone();
    registry.family("pad", &[], move |message| held.act(message));
}

#[cfg(test)]
mod tests {
    use super::*;
    use state::Alarm;

    #[test]
    fn breaks_stay_for_whoever_set_up_a_pomodoro_and_are_off_for_everyone_else() {
        for (kept, breaks) in [
            ("{}", false),
            (r#"{"pomodoro":{"rounds":4}}"#, false),
            (r#"{"pomodoro":{"work":45}}"#, true),
            (r#"{"pomodoro":{"sequence":"25, 5"}}"#, true),
            (r#"{"pomodoro":{"breaks":false,"work":45}}"#, false),
        ] {
            let folder = std::env::temp_dir().join(format!("slate-breaks-{}", std::process::id()));
            let config = Arc::new(Config::at(folder.clone()).unwrap());
            std::fs::write(folder.join("pad.json"), kept).unwrap();
            let book = Book::open(config, Arc::default()).unwrap();
            assert_eq!(
                book.pad.lock().unwrap().pomodoro.breaks,
                Some(breaks),
                "{kept}"
            );
            std::fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn an_alarm_rings_even_when_it_cannot_be_saved() {
        let folder = std::env::temp_dir().join(format!("slate-pad-full-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let book = Book::open(config, Arc::new(Hub::default())).unwrap();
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
