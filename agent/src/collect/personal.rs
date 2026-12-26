use super::program::{self, Program};
use crate::config::Config;
use crate::icons;
use crate::mods::{BUILT_IN, EXTRA, Health, Mod, PERSONAL};
use crate::registry::Registry;
use crate::services::{Ask, Field};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;
use ureq::Agent;

const TOPIC: &str = "personal";

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    about: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    get: String,
    #[serde(default)]
    help: String,
    #[serde(default)]
    pub run: String,
    #[serde(default)]
    pub arguments: Vec<String>,
    #[serde(default)]
    settings: Vec<Setting>,
    #[serde(default)]
    pub widgets: Vec<Widget>,
    #[serde(default)]
    pub reads: Vec<String>,
    #[serde(default)]
    pub does: Vec<String>,
    #[serde(default)]
    pub boards: bool,
    #[serde(default)]
    pub calendar: bool,
    #[serde(default)]
    pub voice: bool,
    #[serde(default)]
    address: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    press: String,
    #[serde(default)]
    keys: Vec<Key>,
    #[serde(default)]
    dark: String,
    spotify: Option<Player>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    id: String,
    pub title: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    on: String,
    #[serde(default)]
    title_on: String,
    #[serde(default)]
    pub say: String,
    #[serde(skip)]
    pub act: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Text,
    Secret,
    Switch,
    Lines,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Setting {
    key: String,
    title: String,
    ask: Kind,
    #[serde(default)]
    hint: String,
    #[serde(default)]
    needed: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Widget {
    pub id: String,
    name: String,
    #[serde(default)]
    about: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    width: u8,
    #[serde(default)]
    height: u8,
    #[serde(default)]
    filters: Vec<Filter>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    key: String,
    title: String,
    all: String,
    choices: Vec<(String, String)>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Player {
    state: String,
    ask: String,
}

pub struct Personal {
    pub id: String,
    manifest: &'static Manifest,
    program: Option<Program>,
    problem: Option<String>,
    agent: Agent,
    switched_off: Mutex<HashSet<String>>,
}

pub fn plain(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || one == '-')
}

fn on_this_pc(address: &str) -> bool {
    ["http://localhost:", "http://127.0.0.1:"]
        .iter()
        .find_map(|start| address.strip_prefix(start))
        .is_some_and(|port| port.parse::<u16>().is_ok())
}

impl Manifest {
    fn read(folder: &Path, id: &str) -> Result<Self, String> {
        let mut manifest = fs::read_to_string(folder.join("mod.json"))
            .map_err(|error| error.to_string())
            .and_then(|text| {
                serde_json::from_str::<Self>(text.trim_start_matches('\u{feff}'))
                    .map_err(|error| error.to_string())
            })
            .map_err(|error| format!("mod.json cannot be read: {error}"))?;
        manifest.fits(folder)?;
        if !manifest.get.is_empty() && !manifest.get.starts_with("https://") {
            return Err("get has to start with https://".to_owned());
        }
        let mut ids = match manifest.run.as_str() {
            "" => HashSet::new(),
            _ => HashSet::from(["open", "press"].map(str::to_owned)),
        };
        for key in &mut manifest.keys {
            if !plain(&key.id) || !ids.insert(key.id.clone()) {
                return Err(format!(
                    "the key id “{}” has to be its own, in small letters, digits and hyphens",
                    key.id
                ));
            }
            if key.on.is_empty() && !(key.title_on.is_empty() && key.say.is_empty()) {
                return Err(format!(
                    "the key {} needs on, the name in state that says whether it is on",
                    key.id
                ));
            }
            key.act = format!("{id}.{}", key.id);
        }
        if manifest.run.is_empty()
            && manifest.state.is_empty()
            && (!manifest.dark.is_empty() || manifest.keys.iter().any(|key| !key.on.is_empty()))
        {
            return Err("on and dark need state, the path they are read from".to_owned());
        }
        Ok(manifest)
    }

    fn fits(&self, folder: &Path) -> Result<(), String> {
        if self.run.is_empty() {
            if !on_this_pc(&self.address) {
                return Err(
                    "address has to be http://localhost: with a port. A mod only talks to this PC"
                        .to_owned(),
                );
            }
            if !self.keys.is_empty() && self.press.is_empty() {
                return Err("keys need press, the path a pressed key is sent to".to_owned());
            }
            let more = [
                !self.widgets.is_empty(),
                !self.settings.is_empty(),
                self.boards,
                self.calendar,
                self.voice,
            ];
            return (!more.contains(&true)).then_some(()).ok_or_else(|| {
                "widgets, settings, boards, calendar and voice need run, a program".to_owned()
            });
        }
        if !self.address.is_empty() || !self.state.is_empty() || !self.press.is_empty() {
            return Err(
                "run and address exclude each other, and state and press belong to address"
                    .to_owned(),
            );
        }
        if self.run.contains(['/', '\\', ':']) || !folder.join(&self.run).is_file() {
            return Err(format!("{} is not in the folder of the mod", self.run));
        }
        let mut ids = HashSet::new();
        for id in self.widgets.iter().map(|widget| &widget.id) {
            if !plain(id) || !ids.insert(id) {
                return Err(format!(
                    "the widget id “{id}” has to be its own, in small letters, digits and hyphens"
                ));
            }
        }
        Ok(())
    }

    pub fn help(&self) -> &str {
        &self.help
    }

    pub fn fields(&self) -> impl Iterator<Item = Field> + '_ {
        self.settings.iter().map(|setting| {
            let hint = || &*setting.hint.clone().leak();
            Field {
                key: setting.key.clone().leak(),
                title: setting.title.clone().leak(),
                ask: match setting.ask {
                    Kind::Text => Ask::Text(hint()),
                    Kind::Secret => Ask::Secret(hint()),
                    Kind::Switch => Ask::Switch,
                    Kind::Lines => Ask::Lines(hint()),
                },
                needed: setting.needed,
            }
        })
    }
}

impl Personal {
    fn open(folder: &Path, id: String, taken: &HashSet<&str>) -> Self {
        let read = if !plain(&id) {
            Err("the folder's name has to be small letters, digits and hyphens".to_owned())
        } else if taken.contains(id.as_str()) {
            Err(format!(
                "Slate has something named {id} already. Give the folder another name"
            ))
        } else {
            Manifest::read(folder, &id)
        };
        let (manifest, problem) = match read {
            Ok(manifest) => (manifest, None),
            Err(why) => (
                Manifest {
                    name: id.clone(),
                    about: format!("This mod does not work: {why}"),
                    ..Manifest::default()
                },
                Some(why),
            ),
        };
        let manifest = &*Box::leak(Box::new(manifest));
        let program =
            (!manifest.run.is_empty()).then(|| Program::new(id.clone().leak(), manifest, folder));
        Self {
            id,
            manifest,
            program,
            problem,
            agent: Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(15)))
                .proxy(None)
                .max_redirects(0)
                .build()
                .into(),
            switched_off: Mutex::default(),
        }
    }

    pub fn name(&self) -> &str {
        &self.manifest.name
    }

    pub fn version(&self) -> &str {
        &self.manifest.version
    }

    pub fn is_program(&self) -> bool {
        self.program.is_some()
    }

    fn listed(&'static self) -> Mod {
        let topics = self.program.iter().flat_map(|program| program.topics());
        let one = Mod::new(
            if self.is_program() { EXTRA } else { PERSONAL },
            &self.id,
            &self.manifest.name,
            &self.manifest.about,
            icons::named(&self.manifest.icon),
            [TOPIC]
                .iter()
                .chain(topics)
                .copied()
                .collect::<Vec<_>>()
                .leak(),
            Box::leak(Box::new([self.id.as_str()])),
        );
        let settings = &self.manifest.settings;
        if settings.is_empty() {
            one
        } else {
            one.services(Box::leak(Box::new([self.id.as_str()])))
                .needing(settings.iter().any(|setting| setting.needed).into())
        }
        .personal(self)
        .from(&self.manifest.get)
        .off_at_first()
    }

    pub fn health(&self) -> Health {
        if let Some(why) = &self.problem {
            return Health::Trouble(why.clone());
        }
        if let Some(program) = &self.program {
            return match program.ask("check", &json!({})) {
                Ok(said) => Health::Ready(said.as_str().unwrap_or("Ready").to_owned()),
                Err(why) if program.runs() => Health::Setup(why),
                Err(why) => Health::Trouble(why),
            };
        }
        match self.state() {
            Ok(Value::Null) => Health::Ready("Ready".to_owned()),
            Ok(_) => Health::Ready(format!("{} is running", self.name())),
            Err(why) => Health::Setup(why),
        }
    }

    fn trouble(&self, error: &ureq::Error) -> String {
        match error {
            ureq::Error::StatusCode(404) => format!("Update {} on the PC to do this", self.name()),
            ureq::Error::StatusCode(code) => format!("{} answered {code}", self.name()),
            _ => format!("{} is not running on the PC", self.name()),
        }
    }

    fn understood(&self, body: &str) -> Result<Value, String> {
        serde_json::from_str(body)
            .map_err(|error| format!("{} answered something else: {error}", self.name()))
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        self.agent
            .get(format!("{}/{path}", self.manifest.address))
            .config()
            .timeout_global(Some(Duration::from_secs(1)))
            .build()
            .call()
            .and_then(|mut reply| reply.body_mut().read_to_string())
            .map_err(|error| self.trouble(&error))
            .and_then(|body| self.understood(&body))
    }

    fn ask(&self, path: &str, body: String) -> Result<Value, String> {
        let reply = self
            .agent
            .post(format!("{}/{path}", self.manifest.address))
            .send(body)
            .and_then(|mut reply| reply.body_mut().read_to_string())
            .map_err(|error| self.trouble(&error))
            .and_then(|body| self.understood(&body))?;
        match reply["Error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(reply),
        }
    }

    fn state(&self) -> Result<Value, String> {
        if let Some(program) = &self.program {
            return program.lights();
        }
        match self.manifest.state.as_str() {
            "" => Ok(Value::Null),
            path => self.get(path),
        }
    }

    pub fn controls_spotify(&self) -> bool {
        self.manifest.spotify.is_some()
    }

    pub fn playing(&self) -> Option<Value> {
        self.get(&self.manifest.spotify.as_ref()?.state).ok()
    }

    pub fn play(&self, request: &Value) -> Result<Value, String> {
        let player = self.manifest.spotify.as_ref();
        self.ask(player.map_or("", |one| &one.ask), request.to_string())
    }

    fn changes(&self, key: &Key, on: bool, back: bool) -> Result<bool, String> {
        let lit = self.state()?[&key.on]
            .as_bool()
            .ok_or_else(|| format!("{} does not say whether {} is on", self.name(), key.title))?;
        let mut switched_off = self.switched_off.lock().unwrap();
        Ok(match (back, on) {
            (false, _) => lit != on,
            (true, true) => switched_off.remove(&key.id) && !lit,
            (true, false) => {
                if lit {
                    switched_off.insert(key.id.clone());
                }
                lit
            }
        })
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        let act = message["act"].as_str().unwrap_or_default();
        if let Some(program) = &self.program
            && let Some((_, what @ ("open" | "press"))) = act.rsplit_once('.')
        {
            return program.ask(what, message);
        }
        let key = self
            .manifest
            .keys
            .iter()
            .find(|key| key.act == act)
            .ok_or_else(|| format!("{} has no key {act}", self.name()))?;
        if let Some(on) = message["on"].as_bool()
            && !self.changes(key, on, message["back"] == true)?
        {
            return Ok(Value::Null);
        }
        match &self.program {
            Some(program) => program.ask("key", &json!({"key": key.id})),
            None => Ok(self.ask(&self.manifest.press, key.id.clone())?["Say"].take()),
        }
    }
}

pub fn keys(personal: &[&'static Personal]) -> impl Iterator<Item = &'static Key> {
    personal.iter().flat_map(|one| &one.manifest.keys)
}

fn shown(config: &Config) -> Value {
    let mut keys = Vec::new();
    let mut dark = false;
    for one in config
        .personal()
        .iter()
        .filter(|one| config.allows(&one.id))
    {
        let Ok(state) = one.state() else { continue };
        dark |= state[&one.manifest.dark] == true;
        keys.extend(one.manifest.keys.iter().map(|key| {
            json!({
                "act": key.act,
                "mod": one.name(),
                "title": key.title,
                "titleOn": key.title_on,
                "icon": key.icon,
                "on": state[&key.on].as_bool(),
            })
        }));
    }
    json!({"keys": keys, "dark": dark})
}

pub fn register(registry: &mut Registry) {
    let taken = BUILT_IN
        .iter()
        .chain(registry.mods.iter().copied())
        .flat_map(|one| one.actions.iter().copied().chain([one.id]))
        .chain(registry.families.keys().copied())
        .collect::<HashSet<_>>();
    let found = fs::read_dir(registry.config.folder().join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().join("mod.json").is_file())
        .map(|entry| {
            let id = entry.file_name().to_string_lossy().into_owned();
            &*Box::leak(Box::new(Personal::open(&entry.path(), id, &taken)))
        })
        .collect::<Vec<_>>();
    if found.is_empty() {
        return;
    }
    for &one in &found {
        registry.integration(Box::leak(Box::new(one.listed())));
        if one.problem.is_none() {
            registry.family(&one.id, &[TOPIC], move |message| one.act(message));
        }
    }
    program::register(
        registry,
        found
            .iter()
            .filter(|one| one.problem.is_none())
            .filter_map(|one| one.program.as_ref())
            .collect(),
    );
    registry.config.install(found);
    let config = registry.config.clone();
    registry.topic(TOPIC, move |hub| {
        hub.collect(TOPIC, Duration::from_secs(1), move || Some(shown(&config)))
    });
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, channel};

    fn manifest(address: &str) -> Value {
        json!({
            "name": "Helper",
            "about": "Lights and music",
            "get": "https://example.com/helper",
            "address": address,
            "state": "shortcuts",
            "press": "shortcut",
            "keys": [
                {"id": "lights", "title": "Lights", "icon": "sun", "on": "Lights", "say": "lights"},
                {"id": "everything", "title": "Everything off", "title_on": "Wake everything", "on": "EverythingOff"},
                {"id": "wave", "title": "Wave"},
            ],
            "dark": "EverythingOff",
            "spotify": {"state": "spotify-remote", "ask": "spotify-request"},
        })
    }

    pub fn with(name: &str, id: &str, manifest: &Value) -> (PathBuf, Arc<Config>, Registry) {
        let folder =
            std::env::temp_dir().join(format!("slate-personal-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("mods").join(id)).unwrap();
        fs::write(
            folder.join("mods").join(id).join("mod.json"),
            manifest.to_string(),
        )
        .unwrap();
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let mut registry = Registry::new(Arc::default(), config.clone());
        register(&mut registry);
        (folder, config, registry)
    }

    pub fn helper(name: &str) -> (PathBuf, Arc<Config>) {
        let (folder, config, _) = with(name, "helper", &manifest("http://127.0.0.1:1"));
        (folder, config)
    }

    pub fn helper_that(
        replies: &'static [(&str, u16, &str)],
    ) -> (&'static Personal, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (heard, requests) = channel();
        std::thread::spawn(move || {
            for (_, status, reply) in replies {
                let mut socket = BufReader::new(listener.accept().unwrap().0);
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    socket.read_line(&mut head).unwrap();
                }
                let length = head
                    .to_ascii_lowercase()
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: ")?.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0; length];
                socket.read_exact(&mut body).unwrap();
                let line = head.lines().next().unwrap().replace(" HTTP/1.1", " ");
                let _ = heard.send(line + &String::from_utf8(body).unwrap());
                write!(
                    socket.get_mut(),
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                )
                .unwrap();
            }
        });
        let name = format!("port-{}", address.port());
        let (folder, config, _) = with(&name, "helper", &manifest(&format!("http://{address}")));
        fs::remove_dir_all(folder).unwrap();
        (config.personal()[0], requests)
    }

    #[test]
    fn a_key_is_pressed_and_says_what_happened() {
        let (helper, heard) = helper_that(&[
            ("lights", 200, r#"{"Say":"The case lights are on"}"#),
            (
                "everything",
                200,
                r#"{"Error":"The screens did not change"}"#,
            ),
            ("wave", 404, ""),
        ]);
        let press = |name: &str| helper.act(&json!({"act": format!("helper.{name}")}));
        assert_eq!(press("lights"), Ok(json!("The case lights are on")));
        assert_eq!(heard.recv().unwrap(), "POST /shortcut lights");
        assert_eq!(
            press("everything"),
            Err("The screens did not change".to_owned())
        );
        assert_eq!(
            press("wave"),
            Err("Update Helper on the PC to do this".to_owned())
        );
        assert!(press("doors").unwrap_err().contains("no key"));
    }

    #[test]
    fn the_lights_come_back_only_when_leaving_switched_them_off() {
        let on = ("state", 200, r#"{"Lights":true}"#);
        let off = ("state", 200, r#"{"Lights":false}"#);
        let done = ("press", 200, r#"{"Say":"Done"}"#);
        static SEEN: std::sync::OnceLock<Vec<(&str, u16, &str)>> = std::sync::OnceLock::new();
        let replies = SEEN.get_or_init(|| {
            vec![
                off, on, done, off, done, off, off, off, on, done, on, on, on, done, off, done,
            ]
        });
        let (helper, _) = helper_that(replies);
        let presses = |on: bool, back: bool| {
            helper.act(&json!({"act": "helper.lights", "on": on, "back": back}))
                == Ok(json!("Done"))
        };
        assert!(!presses(true, true));
        assert!(presses(false, true));
        assert!(presses(true, true));
        assert!(!presses(true, true));
        assert!(!presses(false, true));
        assert!(!presses(true, true));
        assert!(presses(false, true));
        assert!(!presses(true, true));
        assert!(!presses(true, false));
        assert!(presses(false, false));
        assert!(presses(true, false));
    }

    #[test]
    fn the_devices_are_told_what_is_on_while_the_app_answers_and_the_mod_is_on() {
        let (helper, _) = helper_that(&[
            ("state", 200, r#"{"Lights":true,"EverythingOff":true}"#),
            ("state", 404, ""),
        ]);
        let (folder, config) = self::helper("told");
        let config = {
            drop(config);
            let config = Config::at(folder.clone()).unwrap();
            config.install(vec![helper]);
            config
        };
        let told = shown(&config);
        assert_eq!(told["dark"], true);
        assert_eq!(
            told["keys"][0],
            json!({"act": "helper.lights", "mod": "Helper", "title": "Lights", "titleOn": "", "icon": "sun", "on": true})
        );
        assert_eq!(told["keys"][1]["titleOn"], "Wake everything");
        assert!(told["keys"][2]["on"].is_null());
        assert_eq!(shown(&config), json!({"keys": [], "dark": false}));
        config
            .update(|settings| settings.switch("helper", false))
            .unwrap();
        assert_eq!(shown(&config), json!({"keys": [], "dark": false}));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_mod_that_cannot_work_is_listed_with_the_reason_and_does_nothing() {
        let good = manifest("http://localhost:47820");
        let changed = |field: &str, value: Value| {
            let mut manifest = good.clone();
            manifest[field] = value;
            manifest
        };
        let cases = [
            (
                "elsewhere",
                "helper",
                changed("address", json!("https://example.com")),
                "only talks",
            ),
            (
                "tricked",
                "helper",
                changed("address", json!("http://localhost:80@example.com")),
                "only talks",
            ),
            (
                "typo",
                "helper",
                changed("kyes", json!([])),
                "unknown field `kyes`",
            ),
            (
                "no-press",
                "helper",
                changed("press", json!("")),
                "keys need press",
            ),
            (
                "no-state",
                "helper",
                changed("state", json!("")),
                "need state",
            ),
            (
                "twice",
                "helper",
                changed(
                    "keys",
                    json!([{"id": "a", "title": "A"}, {"id": "a", "title": "B"}]),
                ),
                "has to be its own",
            ),
            (
                "no-on",
                "helper",
                changed("keys", json!([{"id": "a", "title": "A", "say": "lamp"}])),
                "needs on",
            ),
            ("taken", "media", good.clone(), "already"),
            ("odd-name", "My mod", good.clone(), "small letters"),
        ];
        for (name, id, manifest, why) in cases {
            let (folder, config, registry) = with(name, id, &manifest);
            let one = config.personal()[0];
            assert!(
                matches!(one.health(), Health::Trouble(said) if said.contains(why)),
                "{name}"
            );
            assert_eq!(registry.mods[0].id, id);
            assert!(registry.families.is_empty(), "{name}");
            assert_eq!(keys(config.personal()).count(), 0, "{name}");
            fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn without_a_mod_nothing_is_added() {
        let folder =
            std::env::temp_dir().join(format!("slate-personal-none-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let mut registry = Registry::new(Arc::default(), config.clone());
        register(&mut registry);
        assert!(registry.mods.is_empty() && registry.watched.is_empty());
        assert!(config.personal().is_empty());
        fs::remove_dir_all(folder).unwrap();
    }
}
