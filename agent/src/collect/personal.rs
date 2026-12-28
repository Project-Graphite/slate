use super::program::{self, Program};
use crate::actions::Actions;
use crate::config::Config;
use crate::icons;
use crate::mods::{BUILT_IN, EXTRA, Health, Mod, PERSONAL};
use crate::registry::Registry;
use crate::services::{Ask, Field};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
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
#[serde(rename_all = "PascalCase")]
struct Offered {
    id: String,
    title: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    group: String,
    on: Option<bool>,
    #[serde(default)]
    choice: bool,
    monitor: Option<String>,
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

type Stamp = Option<(SystemTime, usize)>;

fn stamp(folder: &Path, works: bool) -> Stamp {
    let changed = fs::metadata(folder.join("mod.json"))
        .ok()?
        .modified()
        .ok()?;
    let files = if works {
        0
    } else {
        fs::read_dir(folder).ok()?.count()
    };
    Some((changed, files))
}

pub struct Personal {
    pub id: String,
    manifest: &'static Manifest,
    program: Option<Program>,
    problem: Option<String>,
    stamp: Stamp,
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
                "set run to a program to use widgets, settings, boards, calendar or voice"
                    .to_owned()
            });
        }
        if !self.address.is_empty() || !self.state.is_empty() || !self.press.is_empty() {
            return Err(
                "choose either run or address. Use state and press only with address".to_owned(),
            );
        }
        if self.run.contains(['/', '\\', ':']) || !folder.join(&self.run).is_file() {
            return Err(format!("{} is missing from the mod folder", self.run));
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
                "The name {id} is already in use. Rename the folder"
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
            stamp: stamp(folder, problem.is_none()),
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

    pub fn works(&self) -> bool {
        self.problem.is_none()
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
            ureq::Error::Timeout(_) => format!("{} takes longer than usual to answer", self.name()),
            _ => format!("{} is not running on the PC", self.name()),
        }
    }

    fn understood(&self, body: &str) -> Result<Value, String> {
        serde_json::from_str(body)
            .map_err(|error| format!("Unexpected response from {}: {error}", self.name()))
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

    fn offered(&self, state: &Value) -> Vec<Offered> {
        let own = self.manifest.keys.iter().map(|key| key.id.clone());
        let mut ids = own.collect::<HashSet<_>>();
        state["Keys"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|key| Offered::deserialize(key).ok())
            .filter(|key| plain(&key.id) && !key.title.is_empty() && ids.insert(key.id.clone()))
            .collect()
    }

    fn lit(&self, id: &str) -> Result<bool, String> {
        let state = self.state()?;
        let own = self.manifest.keys.iter().find(|key| key.id == id);
        let (title, lit) = match own {
            Some(key) => (key.title.clone(), state[&key.on].as_bool()),
            None => {
                let mut offered = self.offered(&state).into_iter();
                let key = offered
                    .find(|key| key.id == id)
                    .ok_or_else(|| format!("{} has no key {id}", self.name()))?;
                (key.title, key.on)
            }
        };
        lit.ok_or_else(|| format!("{} did not report whether {title} is on", self.name()))
    }

    fn changes(&self, id: &str, on: bool, back: bool) -> Result<bool, String> {
        let lit = self.lit(id)?;
        let mut switched_off = self.switched_off.lock().unwrap();
        Ok(match (back, on) {
            (false, _) => lit != on,
            (true, true) => switched_off.remove(id) && !lit,
            (true, false) => {
                if lit {
                    switched_off.insert(id.to_owned());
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
        let id = act.rsplit_once('.').map_or(act, |(_, id)| id);
        if !self.manifest.keys.iter().any(|key| key.id == id) {
            let state = self.state().unwrap_or_default();
            let mut offered = self.offered(&state).into_iter();
            let key = offered.find(|key| key.id == id).ok_or_else(|| {
                format!(
                    "{} has no key named {act}. Check that the mod is open and the key still exists",
                    self.name()
                )
            })?;
            if key.choice && message["on"] == false {
                return Err(format!(
                    "{} cannot be switched off. Choose another one",
                    key.title
                ));
            }
        }
        if let Some(on) = message["on"].as_bool()
            && !self.changes(id, on, message["back"] == true)?
        {
            return Ok(Value::Null);
        }
        match &self.program {
            Some(program) => program.ask("key", &json!({"key": id})),
            None => Ok(self.ask(&self.manifest.press, id.to_owned())?["Say"].take()),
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
        keys.extend(one.offered(&state).into_iter().map(|key| {
            let mut shown = json!({
                "act": format!("{}.{}", one.id, key.id),
                "mod": one.name(),
                "title": key.title,
                "icon": key.icon,
                "group": key.group,
                "on": key.on,
            });
            if let Some(monitor) = key.monitor {
                shown["monitor"] = monitor.into();
            }
            shown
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
    let found = opened(folders(&registry.config), &taken);
    add(registry, &found);
    registry.config.install(found);
}

pub fn watch(registry: &mut Registry) {
    let config = registry.config.clone();
    registry.topic(TOPIC, move |hub| {
        hub.collect(TOPIC, Duration::from_secs(1), move || Some(shown(&config)))
    });
}

fn folders(config: &Config) -> Vec<(String, PathBuf)> {
    fs::read_dir(config.folder().join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().join("mod.json").is_file())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect()
}

fn opened(folders: Vec<(String, PathBuf)>, taken: &HashSet<&str>) -> Vec<&'static Personal> {
    folders
        .into_iter()
        .map(|(id, place)| &*Box::leak(Box::new(Personal::open(&place, id, taken))))
        .collect()
}

fn add(registry: &mut Registry, found: &[&'static Personal]) {
    for &one in found {
        registry.integration(Box::leak(Box::new(one.listed())));
        if one.works() {
            registry.family(&one.id, &[TOPIC], move |message| one.act(message));
        }
    }
    program::register(
        registry,
        found
            .iter()
            .filter(|one| one.works())
            .filter_map(|one| one.program.as_ref())
            .collect(),
    );
}

static SETTLING: Mutex<()> = Mutex::new(());

pub fn refresh(actions: &Actions) {
    let _settling = SETTLING.lock().unwrap();
    settle(actions);
}

pub fn swap<T>(actions: &Actions, id: &str, work: impl FnOnce() -> T) -> T {
    let _settling = SETTLING.lock().unwrap();
    let (gone, stay) = actions
        .config()
        .personal()
        .into_iter()
        .partition::<Vec<_>, _>(|one| one.id == id);
    actions.config().install(stay);
    for one in gone {
        actions.abandon(&one.id);
    }
    let done = work();
    settle(actions);
    done
}

fn settle(actions: &Actions) {
    let config = actions.config();
    let mut folders = folders(config);
    let (mut stay, gone) = config.personal().into_iter().partition::<Vec<_>, _>(|one| {
        folders
            .iter()
            .any(|(id, place)| *id == one.id && stamp(place, one.works()) == one.stamp)
    });
    folders.retain(|(id, _)| stay.iter().all(|one| one.id != *id));
    if gone.is_empty() && folders.is_empty() {
        return;
    }
    let left = gone
        .iter()
        .map(|one| one.id.as_str())
        .filter(|gone| folders.iter().all(|(id, _)| id != *gone))
        .collect::<Vec<_>>();
    if !left.is_empty()
        && let Err(error) = config.update(|settings| {
            for id in &left {
                settings.introduced.remove(*id);
                settings.offered.get_or_insert_default().remove(*id);
            }
        })
    {
        crate::log::write(&format!("The settings were not saved: {error}"));
    }
    for one in &gone {
        actions.abandon(&one.id);
    }
    let mut registry = Registry::new(actions.hub().clone(), config.clone());
    let found = opened(folders, &actions.names());
    add(&mut registry, &found);
    stay.extend(found);
    config.install(stay);
    actions.adopt(registry);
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
    fn an_app_adds_keys_while_it_runs() {
        let state = r#"{"Lights":true,"Keys":[
            {"Id":"blue","Title":"Blue lights","Icon":"droplet","Group":"Look","On":true,"Choice":true},
            {"Id":"red","Title":"Red lights","On":false,"Choice":true},
            {"Id":"music","Title":"Follow the music","On":false,"Monitor":"a screen"},
            {"Id":"lights","Title":"Something else","On":false},
            {"Id":"Not plain","Title":"No"},
            {"Title":"No id"}
        ]}"#;
        let done = ("press", 200, r#"{"Say":"Done"}"#);
        static SEEN: std::sync::OnceLock<Vec<(&str, u16, &str)>> = std::sync::OnceLock::new();
        let state = ("state", 200, &*state.to_owned().leak());
        let replies = SEEN.get_or_init(|| {
            vec![
                state, state, done, state, state, state, state, state, done, state,
            ]
        });
        let (helper, heard) = helper_that(replies);
        let (folder, config) = self::helper("added");
        drop(config);
        let config = Config::at(folder.clone()).unwrap();
        config.install(vec![helper]);
        let told = shown(&config)["keys"].take();
        let titles = told.as_array().unwrap().iter().map(|key| &key["title"]);
        assert_eq!(
            titles.collect::<Vec<_>>(),
            [
                "Lights",
                "Everything off",
                "Wave",
                "Blue lights",
                "Red lights",
                "Follow the music"
            ]
        );
        assert_eq!(
            told[3],
            json!({"act": "helper.blue", "mod": "Helper", "title": "Blue lights", "icon": "droplet", "group": "Look", "on": true})
        );
        assert_eq!(told[5]["monitor"], "a screen");
        let press =
            |key: &str, on: Value| helper.act(&json!({"act": format!("helper.{key}"), "on": on}));
        assert_eq!(press("red", Value::Null), Ok(json!("Done")));
        assert!(
            press("blue", json!(false))
                .unwrap_err()
                .contains("another one")
        );
        assert_eq!(press("blue", json!(true)), Ok(Value::Null));
        assert_eq!(press("music", json!(true)), Ok(json!("Done")));
        assert!(press("doors", Value::Null).unwrap_err().contains("no key"));
        let sent = heard
            .try_iter()
            .filter(|line| line.starts_with("POST"))
            .collect::<Vec<_>>();
        assert_eq!(sent, ["POST /shortcut red", "POST /shortcut music"]);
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
            assert_eq!(keys(&config.personal()).count(), 0, "{name}");
            fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn a_mod_comes_changes_and_leaves_while_slate_runs() {
        let folder = std::env::temp_dir().join(format!("slate-live-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let actions = Actions::new(Registry::new(Arc::default(), config.clone()));
        let place = folder.join("mods").join("candles");
        let write = |name: &str| {
            let manifest = json!({
                "name": name,
                "about": "Candles in the room",
                "run": "candles.exe",
                "arguments": ["--exact", "collect::program::tests::a_mod_that_only_answers", "--ignored", "--nocapture"],
            });
            fs::write(place.join("mod.json"), manifest.to_string()).unwrap();
        };
        let named = || actions.mods.find("candles").map(|one| one.name);
        let ask = || {
            actions.run(
                &json!({"act": "candles.open"}),
                &mut crate::input::Held::default(),
            )
        };
        let offered = || actions.mods.offers().iter().any(|one| one.id == "candles");
        refresh(&actions);
        assert!(named().is_err());

        fs::create_dir_all(&place).unwrap();
        write("Candles");
        refresh(&actions);
        assert!(!offered() && !config.allows("candles"));
        fs::copy(std::env::current_exe().unwrap(), place.join("candles.exe")).unwrap();
        refresh(&actions);
        assert_eq!(named(), Ok("Candles"));
        assert!(offered() && !config.allows("candles"));
        assert_eq!(
            ask(),
            Err("Candles is switched off in Slate on the PC".to_owned())
        );
        actions.turn("candles", true).unwrap();
        assert!(!offered());
        assert_eq!(ask(), Ok(json!("open")));

        std::thread::sleep(Duration::from_millis(20));
        write("Tall candles");
        refresh(&actions);
        assert_eq!(named(), Ok("Tall candles"));
        assert_eq!(ask(), Ok(json!("open")));

        swap(&actions, "candles", || {
            fs::rename(&place, folder.join("gone"))
        })
        .unwrap();
        assert!(named().is_err() && ask().is_err());
        assert!(config.personal().is_empty());

        fs::rename(folder.join("gone"), &place).unwrap();
        refresh(&actions);
        assert_eq!(ask(), Ok(json!("open")));
        actions.turn("candles", false).unwrap();
        let stopped = std::time::Instant::now();
        while fs::remove_dir_all(&place).is_err() {
            assert!(stopped.elapsed() < Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(50));
        }
        refresh(&actions);
        assert!(named().is_err());
        fs::create_dir_all(&place).unwrap();
        fs::write(place.join("candles.exe"), "").unwrap();
        write("Other candles");
        refresh(&actions);
        assert!(offered() && !config.allows("candles"));
        drop(actions);
        fs::remove_dir_all(folder).unwrap();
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
