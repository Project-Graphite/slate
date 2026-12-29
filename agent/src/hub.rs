use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const LAST: &str = "";
pub const TOPICS: [&str; 34] = [
    "pc",
    "off",
    "stats",
    "processes",
    "media",
    "art",
    "audio",
    "peaks",
    "sonar",
    "batteries",
    "weather",
    "calendar",
    "drives",
    "capture",
    "windows",
    "monitors",
    "network",
    "privacy",
    "call",
    "clipboard",
    "games",
    "discord",
    "discordlist",
    "discordchat",
    "cores",
    "graphics",
    "memory",
    "adapters",
    "health",
    "machine",
    "spotify",
    "lyrics",
    "power",
    "front",
];

const RECENT: Duration = Duration::from_millis(500);
const QUIET: Duration = Duration::from_millis(800);

const TOPIC: &str = "{\"t\":\"topic\",\"k\":\"";

pub struct Client {
    pub id: u64,
    pub device: String,
    pub name: String,
    by: &'static str,
    app: Option<u64>,
    watch: HashMap<&'static str, u32>,
    wanted: Value,
    out: Sender<Arc<str>>,
}

#[derive(Default)]
struct State {
    topics: HashMap<&'static str, Arc<str>>,
    poked: HashSet<&'static str>,
    paced: HashSet<&'static str>,
    sleepy: HashSet<String>,
    read: HashMap<&'static str, Instant>,
    readers: usize,
    known: Vec<&'static str>,
    off: HashSet<&'static str>,
    clients: Vec<Client>,
    next: u64,
}

impl State {
    fn sleeps(&mut self, topic: &str) {
        if !self.sleepy.contains(topic) {
            self.sleepy.insert(topic.to_owned());
        }
    }

    fn interval(&self, topic: &str) -> Option<u32> {
        if self.off.contains(topic) {
            return None;
        }
        self.clients
            .iter()
            .filter_map(|client| client.watch.get(topic).copied())
            .min()
    }

    fn tell(&self, topic: &str, line: &Arc<str>) {
        for client in &self.clients {
            if client.watch.contains_key(topic) {
                let _ = client.out.send(line.clone());
            }
        }
    }
}

fn interval(wanted: &Value, topic: &str) -> Option<u32> {
    Some(wanted.get(topic)?.as_u64()?.clamp(50, 3_600_000) as u32)
}

fn topic_line(topic: &str, value: &Value) -> Arc<str> {
    format!("{TOPIC}{topic}\",\"v\":{value}}}\n").into()
}

fn topic_of(line: &str) -> Option<&str> {
    let (topic, _) = line.strip_prefix(TOPIC)?.split_once('"')?;
    Some(topic)
}

pub fn newest(lines: &[Arc<str>]) -> impl Iterator<Item = &Arc<str>> {
    lines.iter().enumerate().filter_map(|(at, line)| {
        let topic = topic_of(line);
        let replaced =
            topic.is_some() && lines[at + 1..].iter().any(|later| topic_of(later) == topic);
        (!replaced).then_some(line)
    })
}

#[derive(Default)]
pub struct Hub {
    state: Mutex<State>,
    changed: Condvar,
}

impl Hub {
    pub fn know(&self, topic: &'static str) {
        let mut state = self.state.lock().unwrap();
        if state.known.contains(&topic) {
            return;
        }
        state.known.push(topic);
        for client in &mut state.clients {
            if let Some(interval) = interval(&client.wanted, topic) {
                client.watch.insert(topic, interval);
            }
        }
        drop(state);
        self.changed.notify_all();
    }

    #[cfg(test)]
    pub fn known(&self) -> Vec<&'static str> {
        let known = self.state.lock().unwrap().known.clone();
        TOPICS.into_iter().chain(known).collect()
    }

    pub fn join(&self, device: String, name: String, out: Sender<Arc<str>>) -> u64 {
        let mut state = self.state.lock().unwrap();
        state.next += 1;
        let id = state.next;
        state.clients.push(Client {
            id,
            device,
            name,
            by: "",
            app: None,
            watch: HashMap::new(),
            wanted: Value::Null,
            out,
        });
        id
    }

    pub fn came(&self, id: u64, by: &'static str, app: Option<u64>) {
        for client in &mut self.state.lock().unwrap().clients {
            if client.id == id {
                client.by = by;
                client.app = app;
            }
        }
    }

    pub fn routes(&self) -> HashMap<String, (&'static str, Option<u64>)> {
        self.state
            .lock()
            .unwrap()
            .clients
            .iter()
            .map(|client| (client.device.clone(), (client.by, client.app)))
            .collect()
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
        self.state.lock().unwrap().clients.retain(|client| {
            let stays = client.device != device;
            if !stays {
                let _ = client.out.send(LAST.into());
            }
            stays
        });
        self.changed.notify_all();
    }

    pub fn connected(&self) -> Vec<(String, &'static str)> {
        self.state
            .lock()
            .unwrap()
            .clients
            .iter()
            .filter(|client| !client.device.is_empty())
            .map(|client| (client.name.clone(), client.by))
            .collect()
    }

    pub fn present(&self) -> Vec<(String, String)> {
        self.state
            .lock()
            .unwrap()
            .clients
            .iter()
            .filter(|client| !client.device.is_empty())
            .map(|client| (client.device.clone(), client.name.clone()))
            .collect::<HashMap<_, _>>()
            .into_iter()
            .collect()
    }

    pub fn who(&self, id: u64) -> Option<String> {
        self.state
            .lock()
            .unwrap()
            .clients
            .iter()
            .find(|client| client.id == id && !client.device.is_empty())
            .map(|client| client.device.clone())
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
        let state = self.state.lock().unwrap();
        if state.off.contains(topic) {
            return None;
        }
        let line = state.topics.get(topic)?.clone();
        drop(state);
        serde_json::from_str::<Value>(&line)
            .ok()
            .map(|mut message| message["v"].take())
    }

    pub fn withhold(&self, device: &str, topic: &str, instead: &Value) {
        let line = topic_line(topic, instead);
        let mut state = self.state.lock().unwrap();
        for client in &mut state.clients {
            if client.device == device {
                client.watch.remove(topic);
                let _ = client.out.send(line.clone());
            }
        }
        drop(state);
        self.changed.notify_all();
    }

    pub fn watch(&self, id: u64, wanted: &Value) {
        let mut state = self.state.lock().unwrap();
        let State {
            topics,
            clients,
            known,
            off,
            ..
        } = &mut *state;
        let Some(client) = clients.iter_mut().find(|client| client.id == id) else {
            return;
        };
        let next = TOPICS
            .into_iter()
            .chain(known.iter().copied())
            .filter_map(|topic| Some((topic, interval(wanted, topic)?)))
            .collect::<HashMap<_, _>>();
        for topic in next.keys() {
            if client.watch.contains_key(topic) {
                continue;
            }
            if off.contains(topic) {
                let _ = client.out.send(topic_line(topic, &Value::Null));
            } else if let Some(line) = topics.get(topic) {
                let _ = client.out.send(line.clone());
            }
        }
        client.watch = next;
        client.wanted = wanted.clone();
        drop(state);
        self.changed.notify_all();
    }

    pub fn publish(&self, topic: &'static str, value: &Value) {
        let line = topic_line(topic, value);
        let mut state = self.state.lock().unwrap();
        state.read.insert(topic, Instant::now());
        if state.readers > 0 {
            self.changed.notify_all();
        }
        if state.topics.get(topic) == Some(&line) {
            return;
        }
        if !state.off.contains(topic) {
            state.tell(topic, &line);
        }
        state.topics.insert(topic, line);
    }

    pub fn shown(
        &self,
        id: u64,
        topics: &[&'static str],
        last: &BTreeSet<&'static str>,
    ) -> Option<BTreeSet<&'static str>> {
        let mut state = self.state.lock().unwrap();
        loop {
            if !state.clients.iter().any(|client| client.id == id) {
                return None;
            }
            let shown = topics
                .iter()
                .copied()
                .filter(|topic| state.interval(topic).is_some())
                .collect();
            if shown != *last {
                return Some(shown);
            }
            state = self.changed.wait(state).unwrap();
        }
    }

    pub fn read_now(&self, wanted: &BTreeSet<&str>, patience: Duration) {
        let start = Instant::now();
        let mut state = self.state.lock().unwrap();
        let wanted = TOPICS
            .into_iter()
            .chain(state.known.iter().copied())
            .filter(|topic| wanted.contains(topic) && !state.off.contains(topic))
            .filter(|topic| {
                !state.topics.contains_key(topic)
                    || state.sleepy.contains(*topic)
                        && state.read.get(topic).is_none_or(|at| at.elapsed() > RECENT)
                        && (state.paced.contains(topic) || state.interval(topic).is_none())
            })
            .collect::<HashSet<_>>();
        if wanted.is_empty() {
            return;
        }
        state.next += 1;
        let id = state.next;
        state.clients.push(Client {
            id,
            device: String::new(),
            name: String::new(),
            by: "",
            app: None,
            wanted: Value::Null,
            watch: wanted.iter().map(|topic| (*topic, 1_000)).collect(),
            out: channel().0,
        });
        state.poked.extend(&wanted);
        state.readers += 1;
        self.changed.notify_all();
        loop {
            let waited = start.elapsed();
            let waits = |topic: &&'static str| {
                state.read.get(topic).is_none_or(|at| *at < start)
                    && (waited < QUIET
                        || state.paced.contains(topic)
                        || !state.topics.contains_key(topic))
            };
            if waited >= patience || !wanted.iter().any(waits) {
                break;
            }
            let until = if waited < QUIET { QUIET } else { patience };
            state = self
                .changed
                .wait_timeout(state, until.min(patience) - waited)
                .unwrap()
                .0;
        }
        state.readers -= 1;
        state.clients.retain(|client| client.id != id);
        self.changed.notify_all();
    }

    pub fn turn_off(&self, topics: HashSet<&'static str>) {
        let mut state = self.state.lock().unwrap();
        for topic in topics.difference(&state.off) {
            state.tell(topic, &topic_line(topic, &Value::Null));
        }
        for topic in state.off.difference(&topics) {
            if let Some(line) = state.topics.get(topic) {
                state.tell(topic, line);
            }
        }
        state.off = topics;
        drop(state);
        self.changed.notify_all();
    }

    pub fn off(&self, topic: &str) -> bool {
        self.state.lock().unwrap().off.contains(topic)
    }

    pub fn watched(&self, topic: &str) -> bool {
        let mut state = self.state.lock().unwrap();
        state.sleeps(topic);
        state.interval(topic).is_some()
    }

    pub fn wait_watched(&self, topic: &str) -> Duration {
        let mut state = self.state.lock().unwrap();
        state.sleeps(topic);
        loop {
            if let Some(interval) = state.interval(topic) {
                state.poked.remove(topic);
                return Duration::from_millis(interval.into());
            }
            state = self.changed.wait(state).unwrap();
        }
    }

    pub fn first_watched(&self, topics: &[&'static str]) -> usize {
        let mut state = self.state.lock().unwrap();
        for topic in topics {
            state.sleeps(topic);
        }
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
        let mut state = self.state.lock().unwrap();
        state.sleeps(topic);
        drop(
            self.changed
                .wait_timeout_while(state, patience, |state| {
                    !ready(state.interval(topic).is_some())
                })
                .unwrap(),
        );
    }

    pub fn poke(&self, topic: &'static str) {
        self.state.lock().unwrap().poked.insert(topic);
        self.changed.notify_all();
    }

    pub fn rest(&self, topic: &'static str, time: Duration) {
        self.rest_while(topic, time, time, || true);
    }

    pub fn rest_while(
        &self,
        topic: &'static str,
        time: Duration,
        look: Duration,
        still: impl Fn() -> bool,
    ) {
        let until = Instant::now() + time;
        let mut state = self.state.lock().unwrap();
        state.paced.insert(topic);
        if state.topics.contains_key(topic) {
            state.read.insert(topic, Instant::now());
            if state.readers > 0 {
                self.changed.notify_all();
            }
        }
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if state.poked.remove(topic) || left.is_zero() || state.interval(topic).is_none() {
                return;
            }
            state = self.changed.wait_timeout(state, left.min(look)).unwrap().0;
            if !still() {
                return;
            }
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
    use serde_json::json;
    use std::sync::mpsc::channel;

    #[test]
    fn a_topic_that_comes_later_reaches_who_asked_for_it_before() {
        let hub = Hub::default();
        let (out, lines) = channel();
        let tablet = hub.join("t".to_owned(), "Tablet".to_owned(), out);
        hub.watch(tablet, &serde_json::json!({"mod.lamps.room": 1000}));
        hub.publish("mod.lamps.room", &serde_json::json!(1));
        assert!(lines.try_recv().is_err());
        hub.know("mod.lamps.room");
        hub.know("mod.lamps.room");
        hub.publish("mod.lamps.room", &serde_json::json!(2));
        assert_eq!(topic_of(&lines.try_recv().unwrap()), Some("mod.lamps.room"));
        assert!(lines.try_recv().is_err());
    }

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

    #[test]
    fn a_device_that_fell_behind_gets_only_the_newest_of_each_topic() {
        let lines = [
            topic_line("stats", &json!({"cpu": 1})),
            topic_line("media", &json!({"title": "One"})),
            "{\"t\":\"done\",\"ask\":1}\n".into(),
            topic_line("stats", &json!({"cpu": 2})),
            "{\"t\":\"done\",\"ask\":2}\n".into(),
        ];
        assert_eq!(
            newest(&lines).cloned().collect::<Vec<_>>(),
            [&lines[1], &lines[2], &lines[3], &lines[4]].map(Arc::clone)
        );
    }

    #[test]
    fn a_fresh_read_ends_as_soon_as_nothing_new_was_found() {
        let hub = Arc::new(Hub::default());
        let collecting = hub.clone();
        std::thread::spawn(move || {
            let mut news = Some(json!({"text": "One"}));
            collecting.collect("clipboard", Duration::from_secs(30), move || news.take())
        });
        let wanted = BTreeSet::from(["clipboard"]);
        hub.read_now(&wanted, Duration::from_secs(5));
        std::thread::sleep(RECENT * 2);
        let start = Instant::now();
        hub.read_now(&wanted, Duration::from_secs(5));
        assert!(start.elapsed() < QUIET);
        assert_eq!(hub.last("clipboard").unwrap()["text"], "One");
    }

    #[test]
    fn a_refresh_asked_for_during_a_read_ends_the_next_rest_once() {
        let hub = Hub::default();
        let (out, _lines) = channel();
        let id = hub.join("a".into(), "Tablet".into(), out);
        hub.watch(id, &json!({"sonar": 500}));
        hub.wait_watched("sonar");
        hub.poke("sonar");
        let started = Instant::now();
        hub.rest("sonar", Duration::from_secs(5));
        assert!(started.elapsed() < Duration::from_secs(1));
        hub.rest("sonar", Duration::from_millis(60));
        assert!(started.elapsed() >= Duration::from_millis(60));
    }

    #[test]
    fn a_rest_ends_soon_after_something_changed() {
        let hub = Hub::default();
        let (out, _lines) = channel();
        let id = hub.join("a".into(), "Tablet".into(), out);
        hub.watch(id, &json!({"games": 500}));
        let started = Instant::now();
        let (long, look) = (Duration::from_secs(5), Duration::from_millis(20));
        hub.rest_while("games", long, look, || {
            started.elapsed() < Duration::from_millis(60)
        });
        assert!(started.elapsed() < Duration::from_secs(2));
        hub.rest_while("games", look * 3, look, || true);
        assert!(started.elapsed() >= Duration::from_millis(120));
    }

    #[test]
    fn a_topic_that_is_off_goes_quiet_and_comes_back() {
        let hub = Hub::default();
        let (out, lines) = channel();
        let id = hub.join("a".into(), "Tablet".into(), out);
        hub.watch(id, &json!({"media": 500}));
        hub.publish("media", &json!({"title": "One"}));
        assert!(lines.try_recv().unwrap().contains("One"));
        hub.turn_off(HashSet::from(["media"]));
        assert!(lines.try_recv().unwrap().contains("null"));
        assert!(!hub.watched("media") && hub.last("media").is_none());
        hub.publish("media", &json!({"title": "Two"}));
        assert!(lines.try_recv().is_err());
        let (out, late) = channel();
        let other = hub.join("b".into(), "Phone".into(), out);
        hub.watch(other, &json!({"media": 500}));
        assert!(late.try_recv().unwrap().contains("null"));
        hub.turn_off(HashSet::new());
        assert!(lines.try_recv().unwrap().contains("Two"));
        assert!(hub.watched("media"));
    }
}
