mod collect;
mod conversation;
mod engine;
mod room;

use conversation::speak;
use engine::Models;
use engine::skills::Mind;
use room::Room;
use serde_json::{Value, json};
use slate_mod::{Mod, Slate};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const IDLE: Duration = Duration::from_secs(600);
const CHANGES: Duration = Duration::from_secs(20);
const WIDGET: &str = "ask";

struct Assistant(Arc<Room>);

pub fn models() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|program| Some(program.parent()?.join("models")))
        .unwrap_or_default()
}

impl Mod for Assistant {
    fn asked(&self, what: &str, message: &Value) -> Result<Value, String> {
        let room = &self.0;
        match what {
            "check" => {
                room.mind.check()?;
                Ok("Ready".into())
            }
            "wake" => {
                conversation::wake(room, message["device"].as_str().unwrap_or_default());
                Ok(Value::Null)
            }
            "foresee" => conversation::foresees(room, message),
            "hear" => conversation::heard(room, message),
            "mind" => conversation::asked(room, message),
            "open" => Ok(conversation::opened(room, &message["with"])),
            "press" => {
                let with = &message["with"];
                if with["silent"] == true {
                    room.silence(true)?;
                } else if let Some(voice) = with["voice"].as_str() {
                    room.choose_voice(voice)?;
                } else if let Some(said) = with["forget"].as_str() {
                    room.learn(|learned| drop(learned.remove(said)))?;
                } else if with["talk"] == false {
                    room.mind.drop_talk()?;
                } else if with["talk"] == true {
                    let room = room.clone();
                    thread::spawn(move || room.mind.fetch_talk());
                }
                Ok(json!({"view": conversation::opened(room, &Value::Null)}))
            }
            _ => Err(format!("The assistant cannot {what}")),
        }
    }
}

fn start(slate: Arc<Slate>) -> Arc<dyn Mod> {
    let mind = Models::new(&models(), &slate.folder);
    let room = Arc::new(Room::new(slate, Box::new(mind)));
    let learning = room.clone();
    thread::spawn(move || {
        if let Err(why) = learning.teach() {
            eprintln!("{why}");
        }
    });
    let resting = room.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(IDLE / 10);
            resting.mind.rest(IDLE);
            speak::rest(IDLE);
        }
    });
    let showing = room.clone();
    thread::spawn(move || {
        loop {
            showing.slate.wait_shown(&[WIDGET]);
            showing.slate.show(WIDGET, conversation::offered(&showing));
            thread::sleep(CHANGES);
        }
    });
    Arc::new(Assistant(room))
}

fn main() {
    if std::env::args().nth(1).as_deref() != Some("learn") {
        slate_mod::run(start);
    } else if let Err(why) =
        Models::new(&models(), &models()).views(&conversation::examples_of_all())
    {
        eprintln!("{why}");
        std::process::exit(1);
    }
}
