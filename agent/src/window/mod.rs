pub mod http;
mod pc;
mod serve;
#[cfg(test)]
mod tests;

use crate::server::now_ms;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub use serve::{open, show};

const REMEMBERED: usize = 50;
const LINGER: Duration = Duration::from_secs(5);
pub const SHARE: &str = "{\"t\":\"share\",\"on\":true}\n";
const UNSHARE: &str = "{\"t\":\"share\",\"on\":false}\n";

#[derive(Default)]
pub struct Window {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    session: Option<serve::Session>,
    closed: Option<Instant>,
    sessions: u64,
    pc: u64,
    desk: u64,
    turned: u64,
    pictured: u64,
    unwatched: bool,
    pictures: HashMap<String, Arc<str>>,
    pairing: Option<(String, String)>,
    wanted: Option<(String, u64)>,
    done: VecDeque<Value>,
}

impl Window {
    fn change(&self, edit: impl FnOnce(&mut State)) {
        edit(&mut self.state.lock().unwrap());
        self.changed.notify_all();
    }

    pub fn sharing(&self) -> bool {
        let state = self.state.lock().unwrap();
        !state.unwatched
            && (state.session.is_some() || state.closed.is_some_and(|at| at.elapsed() < LINGER))
    }

    fn watching(&self, on: bool) -> bool {
        let mut state = self.state.lock().unwrap();
        let changed = state.session.is_some() && state.unwatched == on;
        if changed {
            state.unwatched = !on;
        }
        changed
    }

    pub fn tablets_changed(&self) {
        self.change(|state| {
            state.pc += 1;
            state.desk += 1;
        });
    }

    pub fn boards_changed(&self) {
        self.change(|state| state.desk += 1);
    }

    pub fn turned(&self) {
        self.change(|state| state.turned += 1);
    }

    pub fn left(&self) {
        self.change(|state| state.pictures.clear());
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
        let picture = json!({"device": device, "jpeg": message["jpeg"].take()});
        self.change(|state| {
            state
                .pictures
                .insert(device.to_owned(), picture.to_string().into());
            state.pictured += 1;
        });
    }
}
