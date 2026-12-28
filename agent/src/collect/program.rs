use super::personal::Manifest;
use super::routines::{self, Tree};
use super::voice;
use crate::actions::CREATE_NO_WINDOW;
use crate::config::Config;
use crate::hub::Hub;
use crate::log;
use crate::registry::Registry;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock, RwLock};
use std::thread;
use std::time::{Duration, Instant};

const API: u8 = 1;
const MODS: &str = "mods";
const ASKING: &str = "asking";
const OFFER: &str = "offer";
const DATA: &str = "mods-data";
const DEVICES_ONLY: &str = "downloads";
const PICTURES: &str = "windowpart";
const PATIENCE: Duration = Duration::from_secs(15);
const READS: Duration = Duration::from_secs(5);
const STARTS: Duration = Duration::from_secs(3);
const LEAVES: Duration = Duration::from_secs(5);
const SHORTEST: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(60);
const UNREAD: usize = 256;
const LINE: usize = 400;
const LONGEST_LINE: u64 = 8 * 1024 * 1024;

pub type Answer = Result<Value, String>;
type Told = Box<dyn Fn(&str) -> Value + Send + Sync>;
type Change = Box<dyn Fn(&str, &Value) -> Answer + Send + Sync>;
type Hides = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct Door {
    pub told: Told,
    pub change: Change,
    pub hides: Hides,
}

#[derive(Clone)]
struct Out {
    lines: Sender<String>,
    unread: Arc<AtomicUsize>,
}

impl Out {
    fn say(&self, message: &Value) -> bool {
        self.unread.fetch_add(1, Ordering::Relaxed);
        self.lines.send(message.to_string()).is_ok()
    }
}

#[derive(Default)]
struct State {
    wanted: bool,
    out: Option<Out>,
    tree: Option<Arc<Tree>>,
    next: u64,
    waiting: HashMap<u64, Sender<Answer>>,
    lights: Value,
    asking: Vec<Value>,
    trouble: Option<String>,
    unheard: bool,
    warned: bool,
    dropped: bool,
    ended: bool,
}

pub struct Program {
    id: &'static str,
    manifest: &'static Manifest,
    folder: PathBuf,
    fields: &'static [Field],
    topics: Vec<&'static str>,
    state: Mutex<State>,
    changed: Condvar,
    settled: AtomicU64,
}

static DOOR: OnceLock<Door> = OnceLock::new();
static ALL: RwLock<Vec<&'static Program>> = RwLock::new(Vec::new());

pub fn open(door: Door) {
    let _ = DOOR.set(door);
}

pub fn register(registry: &mut Registry, all: Vec<&'static Program>) {
    registry.hub.know(MODS);
    registry.hub.know(ASKING);
    for &one in &all {
        for topic in &one.topics {
            registry.hub.know(topic);
        }
        if !one.fields.is_empty() {
            registry.service(Box::leak(Box::new(one.service())));
        }
        let (hub, config) = (registry.hub.clone(), registry.config.clone());
        registry.switched(one.id, move |on| {
            one.state.lock().unwrap().warned = false;
            if let Err(why) = one.turn(on) {
                log::write(&why);
            }
            publish_mods(&hub, &config);
        });
        let config = registry.config.clone();
        registry.always(one.id, move |hub| one.keep(&hub, &config));
    }
    let config = registry.config.clone();
    registry.always(MODS, move |hub| publish_mods(&hub, &config));
    ALL.write().unwrap().extend(all);
}

fn check(account: &Account) -> Result<String, String> {
    let one = all()
        .find(|one| one.id == account.service())
        .ok_or("That mod is no longer installed")?;
    one.say(&json!({"t": "settings", "settings": one.settings(Some(account))}));
    one.ask("check", &json!({}))
        .map(|said| said.as_str().unwrap_or("Ready").to_owned())
}

fn all() -> impl Iterator<Item = &'static Program> {
    ALL.read().unwrap().clone().into_iter()
}

pub fn end(hub: &Hub, config: &Config, id: &str) {
    let Some(one) = all().find(|one| one.id == id) else {
        return;
    };
    ALL.write().unwrap().retain(|other| other.id != id);
    one.end();
    publish_mods(hub, config);
    publish_asking(hub);
    for topic in &one.topics {
        hub.publish(topic, &Value::Null);
    }
}

pub fn expect(config: &Config, id: &str) {
    if let Some(one) = all().find(|one| one.id == id) {
        one.state.lock().unwrap().wanted = config.allows(id);
    }
}

pub fn offer(hub: &Hub, offer: Option<Value>) {
    hub.publish(OFFER, &json!(offer));
    publish_asking(hub);
}

pub fn that(config: &Config, does: fn(&Manifest) -> bool) -> Option<&'static Program> {
    all().find(|one| does(one.manifest) && config.allows(one.id))
}

pub fn settings_changed(config: &Config, id: &str) {
    if let Some(one) = all().find(|one| one.id == id) {
        one.settled.fetch_add(1, Ordering::Relaxed);
        one.say(&json!({"t": "settings", "settings": one.settings(config.account(id).as_ref())}));
    }
}

pub fn leave(id: &str) -> Result<(), String> {
    let Some(one) = all().find(|one| one.id == id) else {
        return Ok(());
    };
    let state = one.state.lock().unwrap();
    let (on, left) = (state.wanted, state.trouble.is_some());
    drop(state);
    if !on && left {
        one.turn(true)?;
    }
    let done = if on || left { one.turn(false) } else { Ok(()) };
    let mut state = one.state.lock().unwrap();
    let unheard = state.unheard;
    let warned = std::mem::replace(&mut state.warned, unheard);
    drop(state);
    if warned && unheard {
        return Ok(());
    }
    if on && done.is_err() {
        one.turn(true)?;
    }
    done.map_err(|why| {
        if unheard {
            format!("{why}. Select Remove again to continue anyway")
        } else {
            why
        }
    })
}

pub fn leave_all(hub: &Arc<Hub>, config: &Arc<Config>) -> Vec<(&'static str, String)> {
    let leaving = all()
        .filter(|one| config.allows(one.id))
        .map(|one| {
            one.state.lock().unwrap().wanted = true;
            let (hub, config) = (hub.clone(), config.clone());
            thread::spawn(move || one.keep(&hub, &config));
            (one.id, thread::spawn(move || one.turn(false)))
        })
        .collect::<Vec<_>>();
    leaving
        .into_iter()
        .filter_map(|(id, leaving)| Some((id, leaving.join().ok()?.err()?)))
        .collect()
}

fn may(rights: &[String], name: &str) -> bool {
    rights.iter().any(|right| right == "*" || right == name)
}

fn write_all(mut to: ChildStdin, lines: &Receiver<String>, unread: &AtomicUsize) {
    for line in lines {
        unread.fetch_sub(1, Ordering::Relaxed);
        if writeln!(to, "{line}").is_err() {
            return;
        }
    }
}

fn lines_of(from: impl Read) -> impl Iterator<Item = String> {
    let mut from = BufReader::new(from);
    std::iter::from_fn(move || {
        let mut line = Vec::new();
        let read = (&mut from)
            .take(LONGEST_LINE)
            .read_until(b'\n', &mut line)
            .ok()?;
        (read > 0 && (line.ends_with(b"\n") || (read as u64) < LONGEST_LINE))
            .then(|| String::from_utf8_lossy(&line).into_owned())
    })
}

fn log_all(name: &str, from: impl Read) {
    for line in lines_of(from) {
        let line = line.trim();
        if !line.is_empty() {
            let end = line.floor_char_boundary(LINE);
            log::write(&format!("{name}: {}", &line[..end]));
        }
    }
}

impl Program {
    pub fn new(id: &'static str, manifest: &'static Manifest, folder: &Path) -> Self {
        Self {
            id,
            manifest,
            folder: folder.to_owned(),
            fields: manifest.fields().collect::<Vec<_>>().leak(),
            topics: manifest
                .widgets
                .iter()
                .map(|widget| &*format!("mod.{id}.{}", widget.id).leak())
                .collect(),
            state: Mutex::default(),
            changed: Condvar::new(),
            settled: AtomicU64::new(0),
        }
    }

    pub fn settled(&self) -> u64 {
        self.settled.load(Ordering::Relaxed)
    }

    pub fn topics(&self) -> &[&'static str] {
        &self.topics
    }

    fn reads(&self, topic: &str) -> bool {
        topic != DEVICES_ONLY && may(&self.manifest.reads, topic)
    }

    fn does(&self, act: &str) -> bool {
        let family = act.split('.').next().unwrap_or_default();
        family != PICTURES && may(&self.manifest.does, family)
    }

    pub fn lights(&self) -> Answer {
        let state = self.state.lock().unwrap();
        match (&state.trouble, &state.out) {
            (Some(why), _) => Err(why.clone()),
            (None, None) => Err(format!("{} is starting on the PC", self.manifest.name)),
            (None, Some(_)) => Ok(state.lights.clone()),
        }
    }

    pub fn runs(&self) -> bool {
        self.state.lock().unwrap().out.is_some()
    }

    fn service(&self) -> Service {
        Service {
            id: self.id,
            name: &self.manifest.name,
            about: "",
            group: "",
            help: self.manifest.help(),
            page: "",
            many: false,
            fields: self.fields,
            topics: if self.manifest.calendar {
                &["calendar"]
            } else {
                &[]
            },
            check,
        }
    }

    fn settings(&self, account: Option<&Account>) -> Value {
        self.fields
            .iter()
            .map(|field| {
                let value = account.map_or(Value::Null, |account| match field.ask {
                    Ask::Switch => account.on(field.key).into(),
                    Ask::Secret(_) => account.secret(field.key).into(),
                    _ => account.text(field.key).into(),
                });
                (field.key.to_owned(), value)
            })
            .collect::<Map<_, _>>()
            .into()
    }

    fn say(&self, message: &Value) -> bool {
        let out = self.state.lock().unwrap().out.clone();
        out.is_some_and(|out| out.say(message))
    }

    fn follows(&self) -> bool {
        let state = self.state.lock().unwrap();
        let out = state.out.as_ref();
        out.is_some_and(|out| out.unread.load(Ordering::Relaxed) < UNREAD)
    }

    pub fn ask(&self, what: &str, message: &Value) -> Answer {
        self.reach(what, message)?
    }

    fn reach(&self, what: &str, message: &Value) -> Result<Answer, String> {
        let patience = if what == "off" { LEAVES } else { PATIENCE };
        let (answer, answered) = channel();
        let state = self.state.lock().unwrap();
        let mut state = self
            .changed
            .wait_timeout_while(state, STARTS, |state| {
                state.wanted && state.out.is_none() && state.trouble.is_none()
            })
            .unwrap()
            .0;
        let name = &self.manifest.name;
        if state.out.is_none() {
            let why = state.trouble.clone();
            return Err(why.unwrap_or_else(|| format!("{name} is not running on the PC")));
        }
        state.next += 1;
        let id = state.next;
        state.waiting.insert(id, answer);
        drop(state);
        let mut message = message.clone();
        message["t"] = "ask".into();
        message["id"] = id.into();
        message["what"] = what.into();
        let said = self.say(&message);
        let came = said.then(|| answered.recv_timeout(patience));
        self.state.lock().unwrap().waiting.remove(&id);
        match came {
            Some(Ok(answer)) => Ok(answer),
            _ => Err(format!("{name} did not answer")),
        }
    }

    pub fn turn(&'static self, on: bool) -> Result<(), String> {
        let ran = self.state.lock().unwrap().wanted;
        let answer = (!on && ran).then(|| self.reach("off", &json!({})));
        let unheard = matches!(answer, Some(Err(_)));
        let left = match answer {
            Some(Err(_)) => Some(format!(
                "{} did not respond. Its changes may still be active on this PC",
                self.manifest.name
            )),
            Some(Ok(answer)) => answer.err(),
            None => None,
        };
        let mut state = self.state.lock().unwrap();
        if !on {
            state.unheard = unheard;
        }
        state.wanted = on;
        state.trouble.clone_from(&left);
        state.out = None;
        if let Some(tree) = state.tree.take() {
            thread::spawn(move || {
                thread::sleep(LEAVES);
                let _ = tree.end();
            });
        }
        self.changed.notify_all();
        left.map_or(Ok(()), Err)
    }

    fn end(&self) {
        let mut state = self.state.lock().unwrap();
        (state.wanted, state.dropped, state.out) = (false, true, None);
        let tree = state.tree.take();
        self.changed.notify_all();
        let (state, waited) = self
            .changed
            .wait_timeout_while(state, LEAVES, |state| !state.ended)
            .unwrap();
        if waited.timed_out()
            && let Some(tree) = tree
        {
            let _ = tree.end();
        }
        drop(
            self.changed
                .wait_while(state, |state| !state.ended)
                .unwrap(),
        );
    }

    pub fn keep(&'static self, hub: &Arc<Hub>, config: &Arc<Config>) {
        self.state.lock().unwrap().wanted = config.allows(self.id);
        let mut pause = SHORTEST;
        loop {
            let state = self.state.lock().unwrap();
            let mut state = self
                .changed
                .wait_while(state, |state| !state.wanted && !state.dropped)
                .unwrap();
            if state.dropped {
                state.ended = true;
                self.changed.notify_all();
                return;
            }
            drop(state);
            let began = Instant::now();
            let ended = self.live(hub, config);
            let mut state = self.state.lock().unwrap();
            state.out = None;
            state.waiting.clear();
            state.lights = Value::Null;
            let asked = !std::mem::take(&mut state.asking).is_empty();
            let why = ended.unwrap_or_else(|why| why);
            if state.wanted {
                log::write(&why);
                state.trouble = Some(why.clone());
            }
            drop(state);
            if asked {
                publish_asking(hub);
            }
            for topic in &self.topics {
                hub.publish(topic, &json!({"problem": why}));
            }
            if began.elapsed() >= LONGEST {
                pause = SHORTEST;
            }
            let state = self.state.lock().unwrap();
            let mut state = self
                .changed
                .wait_timeout_while(state, pause, |state| state.wanted)
                .unwrap()
                .0;
            if state.wanted {
                state.trouble = None;
            }
            pause = (pause * 2).min(LONGEST);
        }
    }

    fn start(&self) -> Result<(Child, Tree), String> {
        let started = Command::new(self.folder.join(&self.manifest.run))
            .args(&self.manifest.arguments)
            .current_dir(&self.folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        started
            .map_err(|error| error.to_string())
            .and_then(|child| Tree::of(&child).map(|tree| (child, tree)))
            .map_err(|why| format!("{} did not start: {why}", self.manifest.name))
    }

    fn live(&'static self, hub: &Arc<Hub>, config: &Arc<Config>) -> Result<String, String> {
        let name = &self.manifest.name;
        let (mut child, tree) = self.start()?;
        let (Some(input), Some(output), Some(errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(format!("Could not communicate with {name}"));
        };
        let data = config.folder().join(DATA).join(self.id);
        std::fs::create_dir_all(&data)
            .map_err(|error| format!("{name} has no folder for its data: {error}"))?;
        let (lines, written) = channel();
        let unread = Arc::<AtomicUsize>::default();
        let out = Out {
            lines,
            unread: unread.clone(),
        };
        let hello = json!({
            "t": "hello",
            "api": API,
            "slate": env!("CARGO_PKG_VERSION"),
            "folder": data,
            "settings": self.settings(config.account(self.id).as_ref()),
        });
        out.say(&hello);
        thread::spawn(move || write_all(input, &written, &unread));
        thread::spawn(move || log_all(name, errors));
        let tree = Arc::new(tree);
        let mut state = self.state.lock().unwrap();
        if state.wanted {
            (state.out, state.tree) = (Some(out), Some(tree.clone()));
        } else {
            let _ = tree.end();
        }
        drop(state);
        self.changed.notify_all();
        let (heard, topics) = channel::<Arc<str>>();
        let client = hub.join(String::new(), String::new(), heard);
        thread::spawn(move || {
            for line in topics {
                if let Ok(mut line) = serde_json::from_str::<Value>(&line)
                    && line["t"] == "topic"
                    && self.follows()
                {
                    self.say(&json!({"t": "topic", "topic": line["k"], "value": line["v"].take()}));
                }
            }
        });
        let showing = hub.clone();
        thread::spawn(move || {
            let topics = [&*self.topics, &[ASKING]].concat();
            let mut last = BTreeSet::new();
            while let Some(shown) = showing.shown(client, &topics, &last) {
                let widgets = shown
                    .iter()
                    .filter_map(|topic| topic.splitn(3, '.').nth(2))
                    .collect::<Vec<_>>();
                let banners = shown.contains(ASKING);
                self.say(&json!({"t": "shown", "widgets": widgets, "banners": banners}));
                last = shown;
            }
        });
        for line in lines_of(output) {
            match serde_json::from_str::<Value>(&line) {
                Ok(message) => self.heard(hub, client, message),
                Err(why) => log::write(&format!("{name} said something else: {why}")),
            }
        }
        hub.leave(client);
        let mut state = self.state.lock().unwrap();
        (state.out, state.tree) = (None, None);
        drop(state);
        let _ = tree.end();
        let _ = child.wait();
        Ok(format!("{name} stopped on the PC"))
    }

    fn heard(&'static self, hub: &Arc<Hub>, client: u64, mut message: Value) {
        match message["t"].as_str().unwrap_or_default() {
            "answer" => {
                let id = message["id"].as_u64().unwrap_or_default();
                if let Some(waiting) = self.state.lock().unwrap().waiting.remove(&id) {
                    let _ = waiting.send(match message["error"].as_str() {
                        Some(why) => Err(why.to_owned()),
                        None => Ok(message["value"].take()),
                    });
                }
            }
            "show" => {
                let widget = message["widget"].as_str().unwrap_or_default();
                let at = self
                    .manifest
                    .widgets
                    .iter()
                    .position(|one| one.id == widget);
                if let Some(at) = at {
                    hub.publish(self.topics[at], &message["view"]);
                }
            }
            "asking" => {
                let Value::Array(mut asking) = message["asking"].take() else {
                    return;
                };
                asking.retain(Value::is_object);
                for one in &mut asking {
                    one["mod"] = self.id.into();
                }
                self.state.lock().unwrap().asking = asking;
                publish_asking(hub);
            }
            "state" => self.state.lock().unwrap().lights = message["state"].take(),
            "watch" => {
                if let Value::Object(topics) = &mut message["topics"] {
                    topics.retain(|topic, _| self.reads(topic));
                }
                hub.watch(client, &message["topics"]);
            }
            _ => {
                let Some(out) = self.state.lock().unwrap().out.clone() else {
                    return;
                };
                let hub = hub.clone();
                thread::spawn(move || {
                    let answer = match self.asked(&hub, &message) {
                        Ok(value) => json!({"t": "answer", "id": message["id"], "value": value}),
                        Err(why) => json!({"t": "answer", "id": message["id"], "error": why}),
                    };
                    out.say(&answer);
                });
            }
        }
    }

    fn asked(&self, hub: &Hub, message: &Value) -> Answer {
        let device = message["device"].as_str().unwrap_or_default();
        let door = DOOR.get().ok_or("Slate is still starting")?;
        if matches!(message["t"].as_str(), Some("boards" | "change")) && !self.manifest.boards {
            return Err("mod.json does not ask for boards".to_owned());
        }
        match message["t"].as_str().unwrap_or_default() {
            "read" => {
                let topics = message["topics"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|topic| self.reads(topic))
                    .collect::<BTreeSet<_>>();
                if message["fresh"] == true {
                    hub.read_now(&topics, READS);
                }
                let values = topics
                    .iter()
                    .filter_map(|topic| Some(((*topic).to_owned(), hub.last(topic)?)))
                    .collect::<Map<_, _>>();
                let off = topics
                    .iter()
                    .filter_map(|topic| Some(((*topic).to_owned(), (door.hides)(topic)?.into())))
                    .collect::<Map<_, _>>();
                Ok(json!({"values": values, "off": off}))
            }
            "do" => {
                let act = message["do"]["act"].as_str().unwrap_or_default();
                if !self.does(act) {
                    return Err(format!("mod.json does not ask to do {act}"));
                }
                routines::ask(&message["do"])
            }
            "boards" => {
                let mut told = (door.told)(device);
                if told.is_object() {
                    told["zone"] = voice::zone(device);
                    told["guarded"] = voice::guarded(device).into();
                }
                Ok(told)
            }
            "change" if voice::guarded(device) => {
                Err("Your PIN protects settings and editing. Change this on the device".to_owned())
            }
            "change" => (door.change)(device, &message["change"]),
            other => Err(format!("Slate does not know {other}")),
        }
    }
}

fn publish_mods(hub: &Hub, config: &Config) {
    let mods = all()
        .filter(|one| config.allows(one.id) && !one.manifest.widgets.is_empty())
        .map(|one| {
            json!({
                "id": one.id,
                "name": one.manifest.name,
                "icon": one.manifest.icon,
                "widgets": one.manifest.widgets,
            })
        })
        .collect::<Vec<_>>();
    hub.publish(MODS, &json!({"mods": mods}));
}

fn publish_asking(hub: &Hub) {
    let asking = all()
        .flat_map(|one| one.state.lock().unwrap().asking.clone())
        .chain(hub.last(OFFER).filter(Value::is_object))
        .collect::<Vec<_>>();
    hub.publish(ASKING, &json!({"asking": asking}));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::Health;

    #[test]
    #[ignore = "is the program that the test below starts"]
    fn a_mod_that_answers() {
        let say = |message: Value| println!("\n{message}");
        for line in std::io::stdin().lines().map_while(Result::ok) {
            let heard = serde_json::from_str::<Value>(&line).unwrap();
            match heard["t"].as_str().unwrap() {
                "hello" => {
                    say(json!({"t": "watch", "topics": {"stats": 0, "media": 0}}));
                    say(json!({"t": "state", "state": {"Lamp": true}}));
                    say(
                        json!({"t": "asking", "asking": [{"id": "a", "title": heard["settings"]["word"]}]}),
                    );
                }
                "shown" | "topic" | "settings" => {
                    say(json!({"t": "show", "widget": "room", "view": heard}));
                }
                "ask" if heard["what"] == "press" => {
                    let asks = heard["with"].clone();
                    say(
                        json!({"t": asks["t"], "id": heard["id"], "topics": asks["topics"], "do": asks["do"]}),
                    );
                }
                "ask" if heard["what"] == "key" => std::process::exit(1),
                "ask" => say(json!({"t": "answer", "id": heard["id"], "value": heard["what"]})),
                _ => say(json!({"t": "answer", "id": heard["id"], "value": heard})),
            }
        }
    }

    #[test]
    #[ignore = "is the program that a test of the folder starts"]
    fn a_mod_that_only_answers() {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            let heard = serde_json::from_str::<Value>(&line).unwrap();
            if heard["t"] == "ask" {
                println!(
                    "\n{}",
                    json!({"t": "answer", "id": heard["id"], "value": heard["what"]})
                );
            }
        }
    }

    #[test]
    fn a_program_is_started_heard_and_started_again() {
        let folder = std::env::temp_dir().join(format!("slate-program-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let place = folder.join("mods").join("lamps");
        std::fs::create_dir_all(&place).unwrap();
        let own = std::env::current_exe().unwrap();
        std::fs::hard_link(&own, place.join("lamps.exe"))
            .or_else(|_| std::fs::copy(&own, place.join("lamps.exe")).map(drop))
            .unwrap();
        let manifest = json!({
            "name": "Lamps",
            "about": "Lamps in the room",
            "run": "lamps.exe",
            "arguments": ["--exact", "collect::program::tests::a_mod_that_answers", "--ignored", "--nocapture"],
            "settings": [{"key": "word", "title": "Word", "ask": "text"}],
            "widgets": [{"id": "room", "name": "Room"}],
            "keys": [{"id": "all", "title": "All", "on": "Lamp"}],
            "reads": ["stats"],
            "does": ["windowpart"],
        });
        std::fs::write(place.join("mod.json"), manifest.to_string()).unwrap();
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let mut registry = Registry::new(Arc::default(), config.clone());
        super::super::personal::register(&mut registry);
        open(Door {
            told: Box::new(|_| json!({})),
            change: Box::new(|_, _| Ok(Value::Null)),
            hides: Box::new(|_| None),
        });
        let hub = registry.hub.clone();
        for (_, run) in std::mem::take(&mut registry.always) {
            let hub = hub.clone();
            thread::spawn(move || run(hub));
        }
        let act = |message: Value| (registry.families["lamps"].act)(&message);
        let until = |topic: &str, is: &dyn Fn(&Value) -> bool| {
            let since = Instant::now();
            loop {
                match hub.last(topic) {
                    Some(value) if is(&value) => return,
                    other => assert!(since.elapsed() < PATIENCE, "{topic}: {other:?}"),
                }
                thread::sleep(Duration::from_millis(10));
            }
        };
        until(ASKING, &|value| value["asking"][0]["mod"] == "lamps");
        assert_eq!(act(json!({"act": "lamps.open"})), Ok("open".into()));
        until(MODS, &|value| {
            value["mods"][0]["widgets"][0]["name"] == "Room"
        });
        let tablet = hub.join("t".to_owned(), "Tablet".to_owned(), channel().0);
        hub.watch(tablet, &json!({"mod.lamps.room": 0, "asking": 0}));
        until("mod.lamps.room", &|view| {
            view["widgets"] == json!(["room"]) && view["banners"] == true
        });
        hub.publish("media", &json!({"secret": 1}));
        hub.publish("stats", &json!({"cpu": 4}));
        until("mod.lamps.room", &|view| view["topic"] == "stats");
        let read = json!({"t": "read", "topics": ["stats", "media"]});
        assert_eq!(
            act(json!({"act": "lamps.press", "with": read})).unwrap()["value"]["values"],
            json!({"stats": {"cpu": 4}})
        );
        let refused = json!({"t": "do", "do": {"act": "process.end"}});
        assert_eq!(
            act(json!({"act": "lamps.press", "with": refused})).unwrap()["error"],
            "mod.json does not ask to do process.end"
        );
        let picture = json!({"t": "do", "do": {"act": "windowpart.picture", "window": 1}});
        assert_eq!(
            act(json!({"act": "lamps.press", "with": picture})).unwrap()["error"],
            "mod.json does not ask to do windowpart.picture"
        );
        let refused = act(json!({"act": "lamps.press", "with": {"t": "boards"}})).unwrap();
        assert_eq!(refused["error"], "mod.json does not ask for boards");
        let one = config.personal()[0];
        assert!(matches!(one.health(), Health::Ready(said) if said == "check"));
        assert!(act(json!({"act": "lamps.all"})).is_err());
        until(ASKING, &|value| value["asking"] == json!([]));
        until(ASKING, &|value| value["asking"][0]["mod"] == "lamps");
        for (_, turn) in &registry.switches {
            turn(false);
        }
        until("mod.lamps.room", &|view| view["problem"].is_string());
        assert_eq!(
            act(json!({"act": "lamps.open"})),
            Err("Lamps is not running on the PC".to_owned())
        );
        thread::sleep(Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_assistant_knows_every_topic_and_action_there_is() {
        let folder = std::env::temp_dir().join(format!("slate-known-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let mut registry = Registry::new(Arc::default(), config);
        crate::collect::register(&mut registry);
        let topics = registry
            .hub
            .known()
            .into_iter()
            .chain(["personal"])
            .collect::<BTreeSet<_>>();
        let handled = include_str!("../actions.rs")
            .split_once("match family(message) {")
            .and_then(|(_, arms)| arms.split_once("other =>"))
            .unwrap()
            .0
            .lines()
            .filter(|line| line.starts_with("            \"") && line.contains("=>"))
            .flat_map(|line| {
                line.split("=>")
                    .next()
                    .unwrap()
                    .split('"')
                    .skip(1)
                    .step_by(2)
            });
        let actions = registry
            .families
            .keys()
            .copied()
            .chain(handled)
            .collect::<BTreeSet<_>>();
        std::fs::remove_dir_all(folder).unwrap();
        let known = format!("{:#}\n", json!({"topics": topics, "actions": actions}));
        let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mods/assistant/src/slate.json");
        if std::env::var_os("SLATE_WRITE_KNOWN").is_some() {
            std::fs::write(&place, &known).unwrap();
        }
        assert_eq!(std::fs::read_to_string(place).unwrap(), known);
    }
}
