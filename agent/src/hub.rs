use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const TOPICS: [&str; 38] = [
    "pc",
    "stats",
    "processes",
    "media",
    "art",
    "audio",
    "peaks",
    "sonar",
    "batteries",
    "agents",
    "lattice",
    "quotas",
    "weather",
    "calendar",
    "drives",
    "capture",
    "windows",
    "docker",
    "dockerstats",
    "github",
    "monitors",
    "network",
    "privacy",
    "clipboard",
    "games",
    "discord",
    "discordlist",
    "cores",
    "graphics",
    "memory",
    "adapters",
    "health",
    "startup",
    "machine",
    "spotify",
    "lyrics",
    "power",
    "front",
];

pub struct Client {
    pub id: u64,
    pub device: String,
    pub name: String,
    watch: HashMap<&'static str, u32>,
    out: Sender<Arc<str>>,
}

#[derive(Default)]
struct State {
    topics: HashMap<&'static str, Arc<str>>,
    pokes: HashMap<&'static str, u64>,
    known: Vec<&'static str>,
    clients: Vec<Client>,
    next: u64,
}

impl State {
    fn interval(&self, topic: &str) -> Option<u32> {
        self.clients
            .iter()
            .filter_map(|client| client.watch.get(topic).copied())
            .min()
    }
}

#[derive(Default)]
pub struct Hub {
    state: Mutex<State>,
    changed: Condvar,
}

impl Hub {
    pub fn know(&self, topic: &'static str) {
        self.state.lock().unwrap().known.push(topic);
    }

    pub fn join(&self, device: String, name: String, out: Sender<Arc<str>>) -> u64 {
        let mut state = self.state.lock().unwrap();
        state.next += 1;
        let id = state.next;
        state.clients.push(Client {
            id,
            device,
            name,
            watch: HashMap::new(),
            out,
        });
        id
    }

    pub fn leave(&self, id: u64) {
        self.state
            .lock()
            .unwrap()
            .clients
            .retain(|client| client.id != id);
        self.changed.notify_all();
    }

    pub fn drop_device(&self, device: &str) {
        self.state
            .lock()
            .unwrap()
            .clients
            .retain(|client| client.device != device);
        self.changed.notify_all();
    }

    pub fn connected(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .clients
            .iter()
            .filter(|client| !client.device.is_empty())
            .map(|client| client.name.clone())
            .collect()
    }

    pub fn devices(&self) -> HashSet<String> {
        self.state
            .lock()
            .unwrap()
            .clients
            .iter()
            .filter(|client| !client.device.is_empty())
            .map(|client| client.device.clone())
            .collect()
    }

    pub fn rename(&self, device: &str, name: &str) {
        for client in &mut self.state.lock().unwrap().clients {
            if client.device == device {
                name.clone_into(&mut client.name);
            }
        }
    }

    pub fn send(&self, device: &str, line: Arc<str>) -> bool {
        self.state
            .lock()
            .unwrap()
            .clients
            .iter()
            .rev()
            .find(|client| client.device == device)
            .is_some_and(|client| client.out.send(line).is_ok())
    }

    pub fn broadcast(&self, line: Arc<str>) {
        for client in &self.state.lock().unwrap().clients {
            let _ = client.out.send(line.clone());
        }
    }

    pub fn last(&self, topic: &str) -> Option<Value> {
        let line = self.state.lock().unwrap().topics.get(topic)?.clone();
        serde_json::from_str::<Value>(&line)
            .ok()
            .map(|mut message| message["v"].take())
    }

    pub fn watch(&self, id: u64, wanted: &Value) {
        let mut state = self.state.lock().unwrap();
        let State {
            topics,
            clients,
            known,
            ..
        } = &mut *state;
        let Some(client) = clients.iter_mut().find(|client| client.id == id) else {
            return;
        };
        let next = TOPICS
            .into_iter()
            .chain(known.iter().copied())
            .filter_map(|topic| {
                let interval = wanted.get(topic)?.as_u64()?;
                Some((topic, interval.clamp(50, 3_600_000) as u32))
            })
            .collect::<HashMap<_, _>>();
        for topic in next.keys() {
            if !client.watch.contains_key(topic)
                && let Some(line) = topics.get(topic)
            {
                let _ = client.out.send(line.clone());
            }
        }
        client.watch = next;
        drop(state);
        self.changed.notify_all();
    }

    pub fn publish(&self, topic: &'static str, value: &Value) {
        let line: Arc<str> = format!("{}\n", json!({"t": "topic", "k": topic, "v": value})).into();
        let mut state = self.state.lock().unwrap();
        if state.topics.get(topic) == Some(&line) {
            return;
        }
        for client in &state.clients {
            if client.watch.contains_key(topic) {
                let _ = client.out.send(line.clone());
            }
        }
        state.topics.insert(topic, line);
    }

    pub fn watched(&self, topic: &str) -> bool {
        self.state.lock().unwrap().interval(topic).is_some()
    }

    pub fn wait_watched(&self, topic: &str) -> Duration {
        let mut state = self.state.lock().unwrap();
        loop {
            if let Some(interval) = state.interval(topic) {
                return Duration::from_millis(interval.into());
            }
            state = self.changed.wait(state).unwrap();
        }
    }

    pub fn first_watched(&self, topics: &[&'static str]) -> usize {
        let mut state = self.state.lock().unwrap();
        loop {
            if let Some(at) = topics
                .iter()
                .position(|topic| state.interval(topic).is_some())
            {
                return at;
            }
            state = self.changed.wait(state).unwrap();
        }
    }

    pub fn wait_for(&self, topic: &str, patience: Duration, ready: impl Fn(bool) -> bool) {
        let state = self.state.lock().unwrap();
        drop(
            self.changed
                .wait_timeout_while(state, patience, |state| {
                    !ready(state.interval(topic).is_some())
                })
                .unwrap(),
        );
    }

    pub fn poke(&self, topic: &'static str) {
        *self.state.lock().unwrap().pokes.entry(topic).or_default() += 1;
        self.changed.notify_all();
    }

    pub fn rest(&self, topic: &str, time: Duration) {
        let until = Instant::now() + time;
        let mut state = self.state.lock().unwrap();
        let before = state.pokes.get(topic).copied();
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero()
                || state.interval(topic).is_none()
                || state.pokes.get(topic).copied() != before
            {
                return;
            }
            state = self.changed.wait_timeout(state, left).unwrap().0;
        }
    }

    pub fn collect(
        &self,
        topic: &'static str,
        at_least: Duration,
        mut read: impl FnMut() -> Option<Value>,
    ) -> ! {
        loop {
            let interval = self.wait_watched(topic);
            if let Some(value) = read() {
                self.publish(topic, &value);
            }
            self.rest(topic, interval.max(at_least));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_client_gets_only_what_it_watches_and_only_when_it_changes() {
        let hub = Hub::default();
        let (out, lines) = channel();
        let id = hub.join("a".into(), "Tablet".into(), out);
        hub.publish("media", &json!({"title": "One"}));
        assert!(lines.try_recv().is_err());
        hub.watch(id, &json!({"media": 500, "nonsense": 1}));
        assert!(lines.try_recv().unwrap().contains("One"));
        hub.publish("media", &json!({"title": "One"}));
        assert!(lines.try_recv().is_err());
        hub.publish("media", &json!({"title": "Two"}));
        hub.publish("stats", &json!({"cpu": 1}));
        assert!(lines.try_recv().unwrap().contains("Two"));
        assert!(lines.try_recv().is_err());
        assert!(hub.watched("media") && !hub.watched("stats"));
        hub.leave(id);
        assert!(!hub.watched("media"));
    }
}
