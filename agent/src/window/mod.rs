pub mod http;
mod pc;
mod serve;
#[cfg(test)]
mod tests;

use crate::config;
use crate::hub::Hub;
use crate::server::now_ms;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub use serve::open;

const REMEMBERED: usize = 50;
const LINGER: Duration = Duration::from_secs(5);
const ANSWER: Duration = Duration::from_secs(6);
pub const SHARE: &str = "{\"t\":\"share\",\"on\":true}\n";
const UNSHARE: &str = "{\"t\":\"share\",\"on\":false}\n";

pub struct Window {
    state: Mutex<State>,
    changed: Condvar,
    kept: PathBuf,
}

#[derive(Default)]
struct State {
    session: Option<serve::Session>,
    closed: Option<Instant>,
    sessions: u64,
    pc: u64,
    desk: u64,
    pictured: u64,
    desks: BTreeMap<String, Value>,
    picture: Option<Arc<str>>,
    asked: u64,
    waiting: HashMap<u64, Sender<Value>>,
    pairing: Option<(String, String)>,
    done: VecDeque<Value>,
}

impl Window {
    pub fn new(folder: &Path) -> Self {
        let kept = folder.join("desk.json");
        let desks = match fs::read(&kept).map(|bytes| serde_json::from_slice(&bytes)) {
            Ok(Ok(desks)) => desks,
            Ok(Err(error)) => {
                crate::log::write(&format!("the last known board is unreadable: {error}"));
                BTreeMap::new()
            }
            Err(_) => BTreeMap::new(),
        };
        Self {
            state: Mutex::new(State {
                desks,
                ..State::default()
            }),
            changed: Condvar::new(),
            kept,
        }
    }

    fn change(&self, edit: impl FnOnce(&mut State)) {
        edit(&mut self.state.lock().unwrap());
        self.changed.notify_all();
    }

    pub fn sharing(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.session.is_some() || state.closed.is_some_and(|at| at.elapsed() < LINGER)
    }

    pub fn tablets_changed(&self) {
        self.change(|state| {
            state.pc += 1;
            state.desk += 1;
        });
    }

    pub fn left(&self) {
        self.change(|state| state.picture = None);
        self.tablets_changed();
    }

    pub fn forget(&self, device: &str) {
        self.change(|state| {
            state.desks.remove(device);
        });
        self.keep();
        self.tablets_changed();
    }

    pub fn asking(&self, pairing: Option<(String, String)>) {
        self.change(|state| {
            state.pairing = pairing;
            state.pc += 1;
        });
    }

    pub fn record(&self, action: &str, done: &Result<Value, String>) {
        let (ok, said) = match done {
            _ if matches!(
                action,
                "icon"
                    | "avatar"
                    | "game.cover"
                    | "clip.picture"
                    | "look.picture"
                    | "look.web"
                    | "look.icon"
            ) =>
            {
                return;
            }
            Ok(Value::String(said)) => (true, said),
            Err(error) => (false, error),
            Ok(_) => return,
        };
        self.change(|state| {
            state.done.truncate(REMEMBERED - 1);
            state
                .done
                .push_front(json!({"at": now_ms(), "act": action, "ok": ok, "said": said}));
            state.pc += 1;
        });
    }

    pub fn received(&self, device: &str, mut message: Value) {
        if !self.sharing() {
            return;
        }
        match message["t"].as_str() {
            Some("picture") => {
                let picture = json!({"device": device, "jpeg": message["jpeg"].take()});
                self.change(|state| {
                    state.picture = Some(picture.to_string().into());
                    state.pictured += 1;
                });
            }
            Some("desk") => {
                let desk = message["desk"].take();
                let new = !desk.is_null();
                self.change(|state| {
                    if new {
                        state.desks.insert(device.to_owned(), desk);
                        state.desk += 1;
                    }
                    if let Some(waiting) = message["id"]
                        .as_u64()
                        .and_then(|id| state.waiting.remove(&id))
                    {
                        let _ = waiting.send(message);
                    }
                });
                if new {
                    self.keep();
                }
            }
            _ => {}
        }
    }

    fn keep(&self) {
        let state = self.state.lock().unwrap();
        let written = serde_json::to_vec(&state.desks)
            .map_err(std::io::Error::from)
            .and_then(|bytes| config::write(&self.kept, &bytes));
        if let Err(error) = written {
            crate::log::write(&format!("the last known board was not kept: {error}"));
        }
    }

    pub fn edit(&self, hub: &Hub, device: &str, op: &Value) -> Result<Value, String> {
        let (reply, replies) = channel();
        let mut id = 0;
        self.change(|state| {
            state.asked += 1;
            id = state.asked;
            state.waiting.insert(id, reply);
        });
        let line = format!("{}\n", json!({"t": "edit", "id": id, "op": op}));
        let answer = if hub.send(device, line.into()) {
            replies.recv_timeout(ANSWER).map_err(|_| {
                "The tablet did not answer. Check that Slate is open on it and try again".to_owned()
            })
        } else {
            Err("The tablet is not connected. Changes wait until it is".to_owned())
        };
        self.change(|state| {
            state.waiting.remove(&id);
        });
        let mut answer = answer?;
        match answer["error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(answer["board"].take()),
        }
    }
}
