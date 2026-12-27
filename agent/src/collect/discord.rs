mod login;
mod picker;
mod rpc;

use crate::collect::clipboard::copy;
use crate::collect::{monitors, openwindows};
use crate::config::{Config, Room};
use crate::hub::Hub;
use crate::mods::on_the_pc;
use crate::overlay::{self, Tone};
use crate::wait::until;
use crate::{apps, credentials};
use login::{Saved, Step};
use picker::Picker;
use rpc::{Failure, Rpc};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

const ROOM_EVENTS: [&str; 5] = [
    "VOICE_STATE_CREATE",
    "VOICE_STATE_UPDATE",
    "VOICE_STATE_DELETE",
    "SPEAKING_START",
    "SPEAKING_STOP",
];
const TOGGLES: [(&str, &str); 5] = [
    ("noise_suppression", "Noise suppression"),
    ("echo_cancellation", "Echo cancellation"),
    ("automatic_gain_control", "Automatic gain control"),
    ("qos", "Quality of service priority"),
    ("silence_warning", "The silence warning"),
];
const TICK: Duration = Duration::from_millis(500);
const HELD: Duration = Duration::from_secs(3);
const CONFIRM: Duration = Duration::from_secs(4);
const LINGER: Duration = Duration::from_secs(10 * 60);
const RECENT: usize = 5;
const APPLICATIONS: &str = "https://discord.com/developers/applications";
const REDIRECT: &str = "http://127.0.0.1";
const NOTIFICATIONS: usize = 20;

pub enum Source {
    Typed { id: String, secret: String },
    Saved,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Member {
    id: String,
    name: String,
    avatar: Option<String>,
    mute: bool,
    deaf: bool,
    volume: u32,
    silenced: bool,
}

impl Member {
    fn read(state: &Value) -> Option<Self> {
        let user = &state["user"];
        let voice = &state["voice_state"];
        let any = |keys: &[&str]| keys.iter().any(|key| voice[*key] == true);
        Some(Self {
            id: user["id"].as_str()?.to_owned(),
            name: [&state["nick"], &user["global_name"], &user["username"]]
                .into_iter()
                .find_map(Value::as_str)
                .unwrap_or("Someone")
                .to_owned(),
            avatar: user["avatar"].as_str().map(str::to_owned),
            mute: any(&["mute", "self_mute", "suppress"]),
            deaf: any(&["deaf", "self_deaf"]),
            volume: state["volume"].as_f64().unwrap_or(100.).round() as u32,
            silenced: state["mute"] == true,
        })
    }
}

#[derive(Clone, Debug)]
struct Call {
    id: String,
    name: String,
    server: Option<String>,
    place: Option<String>,
    voice: bool,
    people: Vec<Member>,
}

struct Held {
    client: u64,
    until: Instant,
    previous: Value,
}

#[derive(Default)]
struct Live {
    status: &'static str,
    problem: Option<String>,
    me: String,
    user: String,
    sharing_allowed: bool,
    chat_allowed: bool,
    voice: Value,
    call: Option<Call>,
    speaking: HashSet<String>,
    notifications: VecDeque<Value>,
    sharing: Option<bool>,
    servers: Vec<Value>,
    sounds: Vec<Value>,
    held: Option<Held>,
}

impl Live {
    fn disconnected(&mut self) {
        self.call = None;
        self.speaking.clear();
        self.sharing = None;
        self.voice = Value::Null;
        self.held = None;
        self.sharing_allowed = false;
        self.chat_allowed = false;
    }

    fn apply(&mut self, event: &str, data: &Value) {
        match event {
            "VOICE_SETTINGS_UPDATE" => self.voice = data.clone(),
            "VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE" => {
                if let (Some(call), Some(member)) = (&mut self.call, Member::read(data)) {
                    match call.people.iter_mut().find(|known| known.id == member.id) {
                        Some(known) => *known = member,
                        None => call.people.push(member),
                    }
                }
            }
            "VOICE_STATE_DELETE" => {
                if let (Some(call), Some(id)) = (&mut self.call, data["user"]["id"].as_str()) {
                    call.people.retain(|member| member.id != id);
                    self.speaking.remove(id);
                }
            }
            "SPEAKING_START" | "SPEAKING_STOP" => {
                let here = self.call.as_ref().map(|call| call.id.as_str());
                if let Some(user) = data["user_id"].as_str()
                    && here.is_some()
                    && data["channel_id"]
                        .as_str()
                        .is_none_or(|id| Some(id) == here)
                {
                    if event == "SPEAKING_START" {
                        self.speaking.insert(user.to_owned());
                    } else {
                        self.speaking.remove(user);
                    }
                }
            }
            "NOTIFICATION_CREATE" => {
                let text = data["body"]
                    .as_str()
                    .or_else(|| data["message"]["content"].as_str());
                self.notifications.push_front(json!({
                    "at": login::now() * 1_000,
                    "channel": data["channel_id"],
                    "title": data["title"],
                    "body": text,
                }));
                self.notifications.truncate(NOTIFICATIONS);
            }
            "SCREENSHARE_STATE_UPDATE" => self.sharing = data["active"].as_bool(),
            _ => {}
        }
    }

    fn state(&self) -> Value {
        let voice = &self.voice;
        let call = self.call.as_ref().map(|call| {
            let people = call
                .people
                .iter()
                .map(|member| {
                    let mut person = json!(member);
                    person["speaking"] = self.speaking.contains(&member.id).into();
                    person["me"] = (member.id == self.me).into();
                    person
                })
                .collect::<Vec<_>>();
            json!({"id": call.id, "name": call.name, "server": call.server, "place": call.place, "people": people})
        });
        let devices = |side: &str| {
            json!({
                "volume": voice[side]["volume"].as_f64().map(|volume| volume.round() as u32),
                "device": voice[side]["device_id"],
                "devices": voice[side]["available_devices"],
            })
        };
        json!({
            "state": self.status,
            "problem": self.problem,
            "user": self.user,
            "mute": voice["mute"] == true || voice["deaf"] == true,
            "deaf": voice["deaf"],
            "mode": voice["mode"]["type"],
            "input": devices("input"),
            "output": devices("output"),
            "toggles": TOGGLES
                .iter()
                .filter_map(|(key, _)| Some(((*key).to_owned(), voice[*key].as_bool()?)))
                .collect::<HashMap<_, _>>(),
            "talking": self.held.is_some(),
            "call": call,
            "canShare": self.sharing_allowed,
            "canChat": self.chat_allowed,
            "noKey": voice["mode"]["type"] == "PUSH_TO_TALK"
                && voice["mode"]["shortcut"].as_array().is_some_and(Vec::is_empty),
            "sharing": self.sharing,
            "notifications": self.notifications,
        })
    }
}

pub struct Discord {
    hub: Arc<Hub>,
    config: Arc<Config>,
    live: Mutex<Live>,
    link: Mutex<Option<Arc<Rpc>>>,
    asked: AtomicBool,
    peeked: AtomicBool,
    kept: AtomicBool,
    changed: AtomicU64,
    app: AtomicBool,
    talking: Mutex<()>,
    pictures: Mutex<HashMap<String, String>>,
    begun: Mutex<Option<String>>,
}

fn mending(status: &str, app: bool, problem: Option<&str>) -> (Option<String>, Value) {
    let fix = |title: &str, act: &str| json!({"title": title, "act": act});
    let why = |usual: &str| Some(problem.unwrap_or(usual).to_owned());
    match status {
        "ready" => (None, Value::Null),
        _ if !app => (
            Some("Discord is not set up".to_owned()),
            on_the_pc("discord"),
        ),
        "login" => (
            Some("Sign in, then press Authorize in Discord on the PC".to_owned()),
            fix("Sign in", "discord.connect"),
        ),
        "refused" => (
            why("Discord refused the sign-in"),
            fix("Try again", "discord.connect"),
        ),
        "off" if problem == Some(Failure::Gone.to_string().as_str()) => (
            Some("Discord is closed".to_owned()),
            fix("Open Discord", "discord.open"),
        ),
        "off" if problem.is_some() => (
            problem.map(str::to_owned),
            fix("Try again", "discord.connect"),
        ),
        _ => (why("Connecting to Discord"), Value::Null),
    }
}

impl Discord {
    pub fn new(hub: Arc<Hub>, config: Arc<Config>) -> Self {
        Self {
            hub,
            config,
            live: Mutex::new(Live {
                status: "off",
                ..Default::default()
            }),
            link: Mutex::new(None),
            asked: AtomicBool::new(false),
            peeked: AtomicBool::new(false),
            kept: AtomicBool::new(false),
            changed: AtomicU64::new(0),
            app: AtomicBool::new(saved().is_some()),
            talking: Mutex::new(()),
            pictures: Mutex::default(),
            begun: Mutex::default(),
        }
    }

    pub fn told(&self) -> Value {
        let live = self.live.lock().unwrap();
        let app = self.app.load(Ordering::SeqCst);
        let (why, fix) = mending(live.status, app, live.problem.as_deref());
        json!({
            "app": app,
            "begun": self.begun.lock().unwrap().is_some(),
            "why": why,
            "fix": fix,
        })
    }

    fn publish(&self) {
        let mut state = self.live.lock().unwrap().state();
        let told = self.told();
        for key in ["app", "why", "fix"] {
            state[key] = told[key].clone();
        }
        self.config.read(|settings| {
            state["favourites"] = json!(settings.discord_favourites);
            state["recent"] = json!(settings.discord_recent);
        });
        self.hub.publish("discord", &state);
    }

    fn publish_lists(&self) {
        let lists = {
            let live = self.live.lock().unwrap();
            json!({"servers": live.servers, "sounds": live.sounds})
        };
        self.hub.publish("discordlist", &lists);
    }

    fn update(&self, change: impl FnOnce(&mut Live)) {
        change(&mut self.live.lock().unwrap());
        self.publish();
    }

    pub fn check(&self) -> Result<(), String> {
        let live = self.live.lock().unwrap();
        match live.status {
            "ready" | "asleep" => Ok(()),
            _ => Err(live
                .problem
                .clone()
                .unwrap_or_else(|| "Not connected yet".to_owned())),
        }
    }

    fn status(&self) -> &'static str {
        self.live.lock().unwrap().status
    }

    pub fn call(&self) -> Option<Option<String>> {
        let live = self.live.lock().unwrap();
        (live.status == "ready").then(|| live.call.as_ref().map(|call| call.name.clone()))
    }

    pub fn deafened(&self) -> Option<bool> {
        let live = self.live.lock().unwrap();
        (live.status == "ready").then(|| live.voice["deaf"] == true)
    }

    pub fn asked_deafened(&self) -> Result<bool, String> {
        self.rpc()?;
        self.deafened()
            .ok_or_else(|| "Discord is not connected".to_owned())
    }

    fn problem(&self) -> Option<String> {
        self.live.lock().unwrap().problem.clone()
    }

    pub fn restart(&self) {
        self.changed.fetch_add(1, Ordering::SeqCst);
        let link = self.link.lock().unwrap().take();
        if let Some(link) = link {
            self.let_go(&link);
            link.close();
        }
        self.hub.poke("discord");
    }

    pub fn run(&self) -> ! {
        let mut failures = 0u64;
        let mut logged = None;
        loop {
            self.config.wait_allowed("discord");
            self.hub.wait_for("discord", Duration::MAX, |watched| {
                watched || self.asked.load(Ordering::SeqCst) || self.peeked.load(Ordering::SeqCst)
            });
            if !self.config.allows("discord") {
                continue;
            }
            self.peeked.store(false, Ordering::SeqCst);
            let version = self.changed.load(Ordering::SeqCst);
            let asked = self.asked.swap(false, Ordering::SeqCst);
            let Some(app) = saved() else {
                self.idle("off", None, version);
                continue;
            };
            match login::step(&app, asked) {
                Step::Refused => {
                    self.idle("refused", Some("Discord refused the sign-in"), version);
                    continue;
                }
                Step::NeedsLogin => {
                    self.idle("login", None, version);
                    continue;
                }
                Step::Resume | Step::Authorize => {}
            }
            let done = self.session(app, asked, version);
            if self.changed.load(Ordering::SeqCst) != version {
                failures = 0;
                continue;
            }
            match done {
                Ok(()) => {
                    failures = 0;
                    self.update(|live| live.status = "asleep");
                }
                Err(failure) => {
                    if self.status() == "ready" {
                        failures = 0;
                        logged = None;
                    }
                    let after = saved().map(|app| login::step(&app, false));
                    let problem = failure.to_string();
                    if logged.as_ref() != Some(&problem) {
                        crate::log::write(&format!("discord: {problem}"));
                        logged = Some(problem.clone());
                    }
                    if asked {
                        overlay::tell(Tone::Problem, &problem);
                    }
                    self.update(|live| {
                        live.status = match after {
                            Some(Step::Refused) => "refused",
                            Some(Step::NeedsLogin) => "login",
                            _ => "off",
                        };
                        live.problem = Some(problem);
                    });
                    failures = if failure == Failure::Gone {
                        1
                    } else {
                        (failures + 1).min(6)
                    };
                    self.hub
                        .wait_for("discord", Duration::from_secs(5 * failures), |watched| {
                            !watched
                                || self.asked.load(Ordering::SeqCst)
                                || self.peeked.load(Ordering::SeqCst)
                                || self.changed.load(Ordering::SeqCst) != version
                        });
                }
            }
        }
    }

    fn idle(&self, status: &'static str, problem: Option<&str>, version: u64) {
        self.update(|live| {
            live.status = status;
            if let Some(problem) = problem {
                live.problem = Some(problem.to_owned());
            } else if status == "off" {
                live.problem = None;
            }
        });
        self.hub.wait_for("discord", Duration::MAX, |_| {
            self.changed.load(Ordering::SeqCst) != version
                || self.asked.load(Ordering::SeqCst)
                || self.peeked.load(Ordering::SeqCst)
        });
    }

    fn session(&self, app: Saved, asked: bool, version: u64) -> Result<(), Failure> {
        self.update(|live| {
            live.status = "connecting";
            live.problem = (login::step(&app, asked) == Step::Authorize)
                .then(|| "Press Authorize in Discord on the PC".to_owned());
        });
        let pipes = (0..10)
            .map(|number| format!(r"\\.\pipe\discord-ipc-{number}"))
            .collect::<Vec<_>>();
        let (rpc, events) = Rpc::connect(&pipes, &app.id)?;
        let rpc = Arc::new(rpc);
        *self.link.lock().unwrap() = Some(rpc.clone());
        if self.changed.load(Ordering::SeqCst) != version {
            self.link.lock().unwrap().take();
            return Ok(());
        }
        let mut next = app.clone();
        let signed = next.log_in(&rpc, asked, &login::exchange);
        if next != app && self.changed.load(Ordering::SeqCst) == version {
            store(&next);
        }
        let done = signed.and_then(|signed| self.follow(&rpc, &events, &signed, asked, version));
        self.let_go(&rpc);
        rpc.close();
        self.link.lock().unwrap().take();
        self.kept.store(false, Ordering::SeqCst);
        self.live.lock().unwrap().disconnected();
        done
    }

    fn follow(
        &self,
        rpc: &Rpc,
        events: &Receiver<Value>,
        signed: &Value,
        asked: bool,
        version: u64,
    ) -> Result<(), Failure> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        for event in [
            "VOICE_SETTINGS_UPDATE",
            "VOICE_CHANNEL_SELECT",
            "NOTIFICATION_CREATE",
            "GUILD_CREATE",
            "CHANNEL_CREATE",
        ] {
            rpc.subscribe(true, event, json!({}))?;
        }
        let granted = |wanted: &str| {
            signed["scopes"]
                .as_array()
                .is_some_and(|scopes| scopes.iter().any(|scope| scope == wanted))
        };
        let sharing = granted("rpc.screenshare.write")
            && rpc
                .subscribe(true, "SCREENSHARE_STATE_UPDATE", json!({}))
                .is_ok();
        let voice = rpc.ask("GET_VOICE_SETTINGS", json!({}))?;
        {
            let mut live = self.live.lock().unwrap();
            live.me = text(&signed["user"]["id"]);
            live.user = text(
                signed["user"]
                    .get("global_name")
                    .filter(|name| name.is_string())
                    .unwrap_or(&signed["user"]["username"]),
            );
            live.sharing_allowed = sharing;
            live.chat_allowed = granted("messages.read");
            live.voice = voice;
        }
        self.read_lists(rpc)?;
        self.read_call(rpc)?;
        self.update(|live| {
            live.status = "ready";
            live.problem = None;
        });
        if asked {
            overlay::tell(Tone::Done, "Discord is connected");
        }
        let mut followed: Option<String> = None;
        let mut used = Instant::now();
        loop {
            if self.changed.load(Ordering::SeqCst) != version {
                return Ok(());
            }
            let watched = self.hub.watched("discord");
            let (held, call) = {
                let live = self.live.lock().unwrap();
                (
                    live.held.as_ref().map(|held| held.until),
                    live.call.as_ref().map(|call| call.id.clone()),
                )
            };
            if watched || held.is_some() || self.kept.load(Ordering::SeqCst) {
                used = Instant::now();
            } else if used.elapsed() > LINGER {
                return Ok(());
            }
            if held.is_some_and(|until| until < Instant::now()) {
                self.let_go_if_expired(rpc);
            }
            let wanted = call.filter(|_| watched);
            if wanted != followed {
                if let Some(old) = &followed {
                    for event in ROOM_EVENTS {
                        if rpc.subscribe(false, event, json!({"channel_id": old}))
                            == Err(Failure::Gone)
                        {
                            return Err(Failure::Gone);
                        }
                    }
                    for event in events.try_iter() {
                        if !ROOM_EVENTS.iter().any(|room| event["evt"] == *room) {
                            self.event(rpc, &event)?;
                        }
                    }
                }
                self.live.lock().unwrap().speaking.clear();
                if let Some(new) = &wanted {
                    for event in ROOM_EVENTS {
                        rpc.subscribe(true, event, json!({"channel_id": new}))?;
                    }
                    self.read_call(rpc)?;
                }
                self.publish();
                followed = wanted;
                continue;
            }
            match events.recv_timeout(TICK) {
                Ok(first) => {
                    for event in std::iter::once(first).chain(events.try_iter()) {
                        self.event(rpc, &event)?;
                    }
                    self.publish();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::Gone),
            }
        }
    }

    fn event(&self, rpc: &Rpc, event: &Value) -> Result<(), Failure> {
        match event["evt"].as_str().unwrap_or_default() {
            "VOICE_CHANNEL_SELECT" => self.read_call(rpc)?,
            "GUILD_CREATE" | "CHANNEL_CREATE" => self.read_lists(rpc)?,
            _ if event["cmd"] == "CLOSE" => return Err(Failure::Gone),
            name => self.live.lock().unwrap().apply(name, &event["data"]),
        }
        Ok(())
    }

    fn read_lists(&self, rpc: &Rpc) -> Result<(), Failure> {
        let servers = servers(&rpc.ask("GET_GUILDS", json!({}))?);
        let sounds = match rpc.ask("GET_SOUNDBOARD_SOUNDS", json!({})) {
            Ok(found) => sounds(&found),
            Err(Failure::Gone) => return Err(Failure::Gone),
            Err(_) => Vec::new(),
        };
        let mut live = self.live.lock().unwrap();
        live.servers = servers;
        live.sounds = sounds;
        drop(live);
        self.publish_lists();
        Ok(())
    }

    fn read_call(&self, rpc: &Rpc) -> Result<(), Failure> {
        let found = rpc.ask("GET_SELECTED_VOICE_CHANNEL", json!({}))?;
        let mut live = self.live.lock().unwrap();
        let call = call(&found, &live.servers);
        let before = live.call.as_ref().map(|call| call.id.clone());
        let joined = call
            .as_ref()
            .filter(|call| before.as_ref() != Some(&call.id) && call.voice)
            .map(room);
        if before != call.as_ref().map(|call| call.id.clone()) {
            live.speaking.clear();
        }
        live.call = call;
        drop(live);
        if let Some(joined) = joined {
            self.remember(joined);
        }
        Ok(())
    }

    fn remember(&self, joined: Room) {
        let saved = self.config.update(|settings| {
            settings.discord_recent.retain(|room| room.id != joined.id);
            settings.discord_recent.insert(0, joined);
            settings.discord_recent.truncate(RECENT);
        });
        if let Err(error) = saved {
            crate::log::write(&format!("discord: {error}"));
        }
    }

    pub fn connect(&self, source: Source) -> Result<String, String> {
        let old = saved();
        let app = match source {
            Source::Saved => old.clone().ok_or("Set Discord up on the PC first")?,
            Source::Typed { id, secret } => Saved {
                id,
                secret,
                ..Default::default()
            },
        };
        if !snowflake(&app.id) || app.secret.is_empty() {
            return Err("The application id or secret does not look right".to_owned());
        }
        let same = old.filter(|old| old.id == app.id && old.secret == app.secret);
        if same.is_some() && self.status() == "ready" {
            return Ok("Discord is connected".to_owned());
        }
        if !store(&Saved {
            refused: false,
            ..same.unwrap_or(app)
        }) {
            return Err("Windows would not save the Discord app".to_owned());
        }
        self.app.store(true, Ordering::SeqCst);
        self.update(|live| {
            live.status = "connecting";
            live.problem = None;
        });
        self.asked.store(true, Ordering::SeqCst);
        self.restart();
        until(CONFIRM, || {
            !self.asked.load(Ordering::SeqCst) && self.status() != "connecting"
        });
        match self.status() {
            "ready" | "asleep" => Ok("Discord is connected".to_owned()),
            "connecting" => Ok(self
                .problem()
                .unwrap_or_else(|| "Discord is slow to answer, Slate keeps waiting".to_owned())),
            _ => Err(self
                .problem()
                .unwrap_or_else(|| "Discord did not connect".to_owned())),
        }
    }

    pub fn take(&self, text: &str) -> Result<String, String> {
        let text = text.trim();
        if let Some(both) = from_text(text) {
            return self.connect(both);
        }
        if is_application(text) {
            copy(REDIRECT)?;
            apps::open_link(&format!("{APPLICATIONS}/{text}/oauth2"))?;
            *self.begun.lock().unwrap() = Some(text.to_owned());
            return Ok(format!(
                "{REDIRECT} is on the clipboard. Add it as a redirect"
            ));
        }
        let begun = self.begun.lock().unwrap().clone();
        let id = begun.ok_or("The clipboard holds no application ID. Copy it on the page first")?;
        if !is_secret(text) {
            return Err("The clipboard holds no client secret. Copy it on the page first".into());
        }
        let done = self.connect(Source::Typed {
            id,
            secret: text.to_owned(),
        })?;
        *self.begun.lock().unwrap() = None;
        Ok(done)
    }

    pub fn page() -> Result<String, String> {
        apps::open_link(&format!("{APPLICATIONS}?new_application=true"))
    }

    pub fn disconnect(&self) -> Result<String, String> {
        self.changed.fetch_add(1, Ordering::SeqCst);
        if saved().is_some() {
            credentials::delete(credentials::DISCORD).map_err(|error| error.message())?;
        }
        self.app.store(false, Ordering::SeqCst);
        self.restart();
        self.update(|live| {
            live.disconnected();
            live.status = "off";
            live.problem = None;
            live.notifications.clear();
            live.servers.clear();
            live.sounds.clear();
        });
        self.publish_lists();
        Ok("Discord is disconnected".to_owned())
    }

    fn rpc(&self) -> Result<Arc<Rpc>, String> {
        self.wake();
        let link = self.link.lock().unwrap().clone();
        link.filter(|_| self.status() == "ready").ok_or_else(|| {
            self.told()["why"]
                .as_str()
                .unwrap_or("Discord is not connected")
                .to_owned()
        })
    }

    fn set_voice(&self, rpc: &Rpc, wanted: Value) -> Result<Value, String> {
        let voice = rpc.ask("SET_VOICE_SETTINGS", wanted)?;
        self.kept.store(true, Ordering::SeqCst);
        self.update(|live| live.voice = voice.clone());
        Ok(voice)
    }

    fn release(&self, rpc: &Rpc, client: Option<u64>) -> Result<bool, String> {
        let Some(previous) = self
            .live
            .lock()
            .unwrap()
            .held
            .as_ref()
            .filter(|held| client.is_none_or(|client| client == held.client))
            .map(|held| held.previous.clone())
        else {
            return Ok(false);
        };
        let now = self.set_voice(rpc, previous.clone())?;
        if now["mute"] != previous["mute"] || now["mode"]["type"] != previous["mode"]["type"] {
            return Err("Discord did not put your mic back".to_owned());
        }
        self.update(|live| live.held = None);
        Ok(true)
    }

    fn let_go(&self, rpc: &Rpc) {
        let _one = self.talking.lock().unwrap();
        if let Err(error) = self.release(rpc, None) {
            crate::log::write(&format!("discord: {error}"));
        }
    }

    fn let_go_if_expired(&self, rpc: &Rpc) {
        let _one = self.talking.lock().unwrap();
        let expired = self
            .live
            .lock()
            .unwrap()
            .held
            .as_ref()
            .is_some_and(|held| held.until < Instant::now());
        if expired && let Err(error) = self.release(rpc, None) {
            crate::log::write(&format!("discord: {error}"));
            if let Some(held) = &mut self.live.lock().unwrap().held {
                held.until = Instant::now() + HELD;
            }
        }
    }

    fn talk(&self, message: &Value) -> Result<Value, String> {
        let client = message["client"].as_u64().unwrap_or_default();
        match message["act"].as_str().unwrap_or_default() {
            "talk.start" => {
                let rpc = self.rpc()?;
                let _one = self.talking.lock().unwrap();
                {
                    let mut live = self.live.lock().unwrap();
                    if let Some(held) = live.held.as_mut().filter(|held| held.client == client) {
                        held.until = Instant::now() + HELD;
                        return Ok(Value::Null);
                    }
                    if live.held.is_some() {
                        return Err("Someone is already talking".to_owned());
                    }
                    if live.voice["deaf"] == true {
                        return Err("You are deafened. Undeafen first".to_owned());
                    }
                    let previous = json!({
                        "mute": live.voice["mute"],
                        "mode": {"type": live.voice["mode"]["type"]},
                    });
                    live.held = Some(Held {
                        client,
                        until: Instant::now() + HELD,
                        previous,
                    });
                }
                let opened = self.set_voice(
                    &rpc,
                    json!({"mute": false, "mode": {"type": "VOICE_ACTIVITY"}}),
                );
                match opened {
                    Ok(voice) if voice["mute"] == false => Ok("Your mic is open".into()),
                    opened => {
                        self.release(&rpc, Some(client))?;
                        Err(opened
                            .err()
                            .unwrap_or_else(|| "Discord kept you muted".to_owned()))
                    }
                }
            }
            stop @ ("talk.stop" | "talk.gone") => {
                if self.live.lock().unwrap().held.is_none() {
                    return Ok(Value::Null);
                }
                let rpc = self.rpc()?;
                let _one = self.talking.lock().unwrap();
                let released = self.release(&rpc, Some(client))?;
                Ok(if released && stop == "talk.stop" {
                    "Your mic is back to how it was".into()
                } else {
                    Value::Null
                })
            }
            other => Err(format!("unknown action {other}")),
        }
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        let id = |key: &str| {
            message[key]
                .as_str()
                .filter(|id| snowflake(id))
                .ok_or_else(|| format!("{action} needs {key}"))
        };
        if action.starts_with("talk.") {
            return self.talk(message);
        }
        match action {
            "discord.connect" => self.connect(Source::Saved).map(Value::from),
            "discord.open" => {
                apps::execute("discord://")?;
                self.hub.poke("discord");
                Ok("Discord is opening".into())
            }
            "discord.clear" => {
                self.update(|live| live.notifications.clear());
                Ok("Notifications cleared".into())
            }
            "discord.disconnect" => self.disconnect().map(Value::from),
            "discord.favourite" => self
                .favourite(id("channel")?, message["on"].as_bool().unwrap_or(true))
                .map(Value::from),
            _ => self.command(&*self.rpc()?, message),
        }
    }

    fn command(&self, rpc: &Rpc, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        let id = |key: &str| {
            message[key]
                .as_str()
                .filter(|id| snowflake(id))
                .ok_or_else(|| format!("{action} needs {key}"))
        };
        let number = || {
            message["value"]
                .as_f64()
                .ok_or_else(|| format!("{action} needs value"))
        };
        let voice = self.live.lock().unwrap().voice.clone();
        let next = |now: &Value| message["value"].as_bool().unwrap_or(now != &json!(true));
        let refused = |what: &str| format!("Discord did not change {what}");
        match action {
            "discord.mute" => {
                let on = message["value"]
                    .as_bool()
                    .unwrap_or(voice["mute"] != true && voice["deaf"] != true);
                let mut wanted = json!({"mute": on});
                if !on && voice["deaf"] == true {
                    wanted["deaf"] = false.into();
                }
                let now = self.set_voice(rpc, wanted)?;
                (now["mute"] == on)
                    .then(|| {
                        if on {
                            "You are muted"
                        } else {
                            "You are unmuted"
                        }
                        .into()
                    })
                    .ok_or_else(|| refused("your mute"))
            }
            "discord.deafen" => {
                let on = next(&voice["deaf"]);
                let now = self.set_voice(rpc, json!({"deaf": on}))?;
                (now["deaf"] == on)
                    .then(|| {
                        if on {
                            "You are deafened"
                        } else {
                            "You can hear again"
                        }
                        .into()
                    })
                    .ok_or_else(|| refused("your deafen"))
            }
            "discord.mode" => {
                let mode = message["mode"].as_str().unwrap_or_else(|| {
                    if voice["mode"]["type"] == "PUSH_TO_TALK" {
                        "VOICE_ACTIVITY"
                    } else {
                        "PUSH_TO_TALK"
                    }
                });
                let now = self.set_voice(rpc, json!({"mode": {"type": mode}}))?;
                (now["mode"]["type"] == mode)
                    .then(|| {
                        if mode == "PUSH_TO_TALK" {
                            "Discord uses push to talk"
                        } else {
                            "Discord uses voice activity"
                        }
                        .into()
                    })
                    .ok_or_else(|| refused("the input mode"))
            }
            "discord.toggle" => {
                let (key, name) = TOGGLES
                    .iter()
                    .find(|(key, _)| message["what"] == *key)
                    .ok_or("unknown voice setting")?;
                let on = next(&voice[*key]);
                let now = self.set_voice(rpc, json!({*key: on}))?;
                (now[*key] == on)
                    .then(|| format!("{name} is {}", if on { "on" } else { "off" }).into())
                    .ok_or_else(|| refused(&name.to_lowercase()))
            }
            "discord.device" => {
                let side = side(message)?;
                let device = message["device"].as_str().ok_or("a device is needed")?;
                let now = self.set_voice(rpc, json!({side: {"device_id": device}}))?;
                let name = now[side]["available_devices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|known| known["id"] == device)
                    .and_then(|known| known["name"].as_str())
                    .unwrap_or("that device");
                (now[side]["device_id"] == device)
                    .then(|| format!("Discord uses {name}").into())
                    .ok_or_else(|| refused("the device"))
            }
            "discord.volume" if message["side"] == "user" => {
                self.person(rpc, id("channel")?, "volume", number()?.round().into())?;
                Ok(Value::Null)
            }
            "discord.volume" => {
                let side = side(message)?;
                let value = number()?.round();
                let now = self.set_voice(rpc, json!({side: {"volume": value}}))?;
                now[side]["volume"]
                    .as_f64()
                    .filter(|now| (now - value).abs() <= 1.)
                    .map(|_| Value::Null)
                    .ok_or_else(|| refused("the volume"))
            }
            "discord.person" => {
                let on = message["mute"].as_bool().ok_or("a choice is needed")?;
                let name = self.person(rpc, id("user")?, "mute", on.into())?;
                Ok(format!("{name} is {}", if on { "muted for you" } else { "audible" }).into())
            }
            "discord.join" => {
                let channel = id("channel")?;
                rpc.ask(
                    "SELECT_VOICE_CHANNEL",
                    json!({"channel_id": channel, "force": true}),
                )?;
                let joined = self.becomes(rpc, Some(channel))?;
                Ok(format!("Joined {}", joined.unwrap_or_default()).into())
            }
            "discord.leave" => {
                rpc.ask("SELECT_VOICE_CHANNEL", json!({"channel_id": null}))?;
                self.becomes(rpc, None)?;
                Ok("Left the call".into())
            }
            "discord.open" => {
                let channel = id("channel")?;
                let found = rpc.ask("GET_CHANNEL", json!({"channel_id": channel}))?;
                rpc.ask("SELECT_TEXT_CHANNEL", json!({"channel_id": channel}))?;
                apps::execute(&format!(
                    "discord://-/channels/{}/{channel}",
                    found["guild_id"].as_str().unwrap_or("@me")
                ))?;
                Ok(
                    match found["name"].as_str().filter(|name| !name.is_empty()) {
                        Some(name) => format!("{name} is open on the PC"),
                        None => "The chat is open on the PC".to_owned(),
                    }
                    .into(),
                )
            }
            "discord.sound" => {
                let sound = id("sound")?;
                let name = self
                    .live
                    .lock()
                    .unwrap()
                    .sounds
                    .iter()
                    .find(|known| known["id"] == sound)
                    .and_then(|known| known["name"].as_str().map(str::to_owned))
                    .ok_or("That sound is no longer there")?;
                rpc.ask(
                    "PLAY_SOUNDBOARD_SOUND",
                    json!({"sound_id": sound, "guild_id": message["server"].as_str().unwrap_or("0")}),
                )?;
                Ok(format!("Played {name}").into())
            }
            "discord.share" => self.share(rpc, message),
            other => Err(format!("unknown action {other}")),
        }
    }

    fn person(&self, rpc: &Rpc, user: &str, field: &str, value: Value) -> Result<String, String> {
        let now = rpc.ask(
            "SET_USER_VOICE_SETTINGS",
            json!({"user_id": user, field: value}),
        )?;
        self.kept.store(true, Ordering::SeqCst);
        let mut name = "They".to_owned();
        self.update(|live| {
            let member = live
                .call
                .iter_mut()
                .flat_map(|call| &mut call.people)
                .find(|member| member.id == user);
            if let Some(member) = member {
                if let Some(volume) = now["volume"].as_f64() {
                    member.volume = volume.round() as u32;
                }
                if let Some(muted) = now["mute"].as_bool() {
                    member.silenced = muted;
                }
                name.clone_from(&member.name);
            }
        });
        let done = match (now[field].as_f64(), value.as_f64()) {
            (Some(now), Some(value)) => (now - value).abs() <= 1.,
            _ => now[field] == value,
        };
        done.then_some(name)
            .ok_or_else(|| "Discord did not change that person".to_owned())
    }

    fn becomes(&self, rpc: &Rpc, wanted: Option<&str>) -> Result<Option<String>, String> {
        let there = until(CONFIRM, || {
            self.read_call(rpc).is_ok()
                && self
                    .live
                    .lock()
                    .unwrap()
                    .call
                    .as_ref()
                    .map(|call| call.id.as_str())
                    == wanted
        });
        self.publish();
        there
            .then(|| {
                let live = self.live.lock().unwrap();
                live.call.as_ref().map(|call| call.name.clone())
            })
            .ok_or_else(|| {
                if wanted.is_some() {
                    "Discord did not join that channel".to_owned()
                } else {
                    "Discord did not leave the call".to_owned()
                }
            })
    }

    fn share(&self, rpc: &Rpc, message: &Value) -> Result<Value, String> {
        let (allowed, sharing, calling) = {
            let live = self.live.lock().unwrap();
            (
                live.sharing_allowed,
                live.sharing == Some(true),
                live.call.is_some(),
            )
        };
        if !allowed {
            return Err("Discord has not allowed screen sharing for this app".to_owned());
        }
        let on = message["value"].as_bool().unwrap_or(!sharing);
        if on == sharing {
            return Ok(if on {
                "You are already sharing"
            } else {
                "You are not sharing"
            }
            .into());
        }
        if on && !calling {
            return Err("Join a voice channel first".to_owned());
        }
        let program = message["pid"].as_u64().filter(|_| on);
        let picker = if on && program.is_none() {
            crate::collect::audio::prepare();
            let mut window = openwindows::shown("discord");
            if window.is_none() {
                apps::execute("discord://-/")?;
                until(CONFIRM, || {
                    window = openwindows::shown("discord");
                    window.is_some()
                });
            }
            let window = window.ok_or("Discord's window did not open")?;
            let picker = Picker::open(window.handle)?;
            let Some(tile) = message["screen"]
                .as_u64()
                .and_then(|place| monitors::shared_tile(place as usize))
            else {
                openwindows::front_of(&window)?;
                return Ok("Choose what to share on the PC".into());
            };
            picker.choose(tile, monitors::choices().len())?;
            Some(picker)
        } else {
            rpc.ask(
                "TOGGLE_SCREENSHARE",
                program.map_or_else(|| json!({}), |pid| json!({"pid": pid})),
            )?;
            None
        };
        if until(CONFIRM, || {
            if let Some(picker) = &picker {
                picker.confirm();
            }
            (self.live.lock().unwrap().sharing == Some(true)) == on
        }) {
            Ok(if on {
                "Your screen share started"
            } else {
                "Your screen share stopped"
            }
            .into())
        } else if on {
            Err("Discord can't share that one directly. Choose on the PC".to_owned())
        } else {
            Err("Discord is still sharing".to_owned())
        }
    }

    fn favourite(&self, channel: &str, on: bool) -> Result<String, String> {
        let room = if on {
            let rpc = self.rpc()?;
            let found = rpc.ask("GET_CHANNEL", json!({"channel_id": channel}))?;
            let server = found["guild_id"].as_str().map(str::to_owned);
            Some(Room {
                id: channel.to_owned(),
                name: found["name"].as_str().unwrap_or("Channel").to_owned(),
                place: place(&self.live.lock().unwrap().servers, server.as_deref()),
                server,
            })
        } else {
            None
        };
        let said = room.as_ref().map_or_else(
            || "Removed from favourites".to_owned(),
            |room| format!("{} is a favourite", room.name),
        );
        self.config
            .update(|settings| {
                settings
                    .discord_favourites
                    .retain(|room| room.id != channel);
                settings.discord_favourites.extend(room);
            })
            .map_err(|error| error.to_string())?;
        self.publish();
        Ok(said)
    }

    fn wake(&self) {
        if self.status() != "ready" && set_up() == Some(true) {
            self.update(|live| live.status = "connecting");
            self.peeked.store(true, Ordering::SeqCst);
            self.hub.poke("discord");
        }
        until(CONFIRM, || self.status() != "connecting");
    }

    fn choices(&self) -> Value {
        self.wake();
        let (mut rooms, recent) = self.config.read(|settings| {
            (
                settings.discord_favourites.clone(),
                settings.discord_recent.clone(),
            )
        });
        let new = recent
            .into_iter()
            .filter(|room| rooms.iter().all(|known| known.id != room.id))
            .collect::<Vec<_>>();
        rooms.extend(new);
        json!({"rooms": rooms, "sounds": self.live.lock().unwrap().sounds})
    }

    pub fn browse(&self, message: &Value) -> Result<Value, String> {
        match message["act"].as_str().unwrap_or_default() {
            "browse.keys" => Ok(self.choices()),
            "browse.windows" => Ok(windows()),
            "browse.screens" => Ok(monitors::choices().into()),
            "browse.chat" => self.chat(message["channel"].as_str()),
            "browse.server" => {
                let server = message["server"]
                    .as_str()
                    .filter(|id| snowflake(id))
                    .ok_or("a server is needed")?;
                let rpc = self.rpc()?;
                let found = rpc.ask("GET_CHANNELS", json!({"guild_id": server}))?;
                let channels = found["channels"].as_array().cloned().unwrap_or_default();
                let voice = channels
                    .iter()
                    .filter(|channel| matches!(channel["type"].as_u64(), Some(2 | 13)))
                    .enumerate()
                    .map(|(index, channel)| {
                        let people = (index < 25)
                            .then(|| {
                                rpc.ask("GET_CHANNEL", json!({"channel_id": channel["id"]}))
                                    .ok()
                            })
                            .flatten()
                            .map(|found| people(&found))
                            .unwrap_or_default();
                        json!({
                            "id": channel["id"],
                            "name": channel["name"],
                            "people": people.iter().map(|member| &member.name).collect::<Vec<_>>(),
                        })
                    })
                    .collect::<Vec<_>>();
                let text = channels
                    .iter()
                    .filter(|channel| matches!(channel["type"].as_u64(), Some(0 | 5)))
                    .map(|channel| json!({"id": channel["id"], "name": channel["name"]}))
                    .collect::<Vec<_>>();
                Ok(json!({"voice": voice, "text": text}))
            }
            other => Err(format!("unknown action {other}")),
        }
    }

    fn chat(&self, chosen: Option<&str>) -> Result<Value, String> {
        let rpc = self.rpc()?;
        let (allowed, me, call) = {
            let live = self.live.lock().unwrap();
            (
                live.chat_allowed,
                live.me.clone(),
                live.call.as_ref().map(|call| call.id.clone()),
            )
        };
        if !allowed {
            return Err(
                "To read chat, disconnect Discord on the PC and connect it again".to_owned(),
            );
        }
        let channel = chosen
            .map(str::to_owned)
            .or(call)
            .filter(|id| snowflake(id))
            .ok_or("Join a voice channel or choose a text channel")?;
        let found = rpc.ask("GET_CHANNEL", json!({"channel_id": channel}))?;
        Ok(json!({
            "channel": channel,
            "name": found["name"],
            "messages": chat(&found, &me),
        }))
    }

    pub fn picture(&self, message: &Value) -> Result<Value, String> {
        let user = message["user"].as_str().filter(|id| snowflake(id));
        let hash = message["avatar"].as_str().filter(|hash| {
            !hash.is_empty() && hash.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        });
        let server = message["server"].as_str().filter(|id| snowflake(id));
        let key = match (user, hash, server) {
            (Some(user), Some(hash), _) => format!("avatars/{user}/{hash}"),
            (_, _, Some(server)) => format!("icons/{server}"),
            _ => return Err("a picture is needed".to_owned()),
        };
        if let Some(known) = self.pictures.lock().unwrap().get(&key) {
            return Ok(known.clone().into());
        }
        let address = match server.filter(|_| user.is_none()) {
            Some(server) => self.rpc()?.ask("GET_GUILD", json!({"guild_id": server}))?["icon_url"]
                .as_str()
                .filter(|url| url.starts_with("https://cdn.discordapp.com/"))
                .ok_or("That server has no icon")?
                .to_owned(),
            None => format!("https://cdn.discordapp.com/{key}.png?size=64"),
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .user_agent("slate")
            .build()
            .into();
        let picture = agent
            .get(&address)
            .call()
            .and_then(|mut reply| {
                reply
                    .body_mut()
                    .with_config()
                    .limit(256 * 1024)
                    .read_to_vec()
            })
            .map(|bytes| apps::base64(&bytes))
            .map_err(|error| format!("Discord's picture did not load: {error}"))?;
        let mut pictures = self.pictures.lock().unwrap();
        if pictures.len() >= 200 {
            pictures.clear();
        }
        pictures.insert(key, picture.clone());
        Ok(picture.into())
    }
}

fn snowflake(id: &str) -> bool {
    !id.is_empty() && id.len() <= 24 && id.bytes().all(|b| b.is_ascii_digit())
}

fn side(message: &Value) -> Result<&'static str, String> {
    match message["side"].as_str() {
        Some("input") => Ok("input"),
        Some("output") => Ok("output"),
        _ => Err("a side is needed".to_owned()),
    }
}

fn place(servers: &[Value], server: Option<&str>) -> Option<String> {
    servers
        .iter()
        .find(|known| known["id"].as_str() == server)
        .and_then(|known| known["name"].as_str())
        .map(str::to_owned)
}

fn people(channel: &Value) -> Vec<Member> {
    channel["voice_states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Member::read)
        .collect()
}

fn call(channel: &Value, servers: &[Value]) -> Option<Call> {
    let kind = channel["type"].as_u64();
    let server = channel["guild_id"].as_str().map(str::to_owned);
    Some(Call {
        id: channel["id"].as_str()?.to_owned(),
        name: channel["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .unwrap_or(if kind == Some(1) {
                "Direct call"
            } else {
                "Call"
            })
            .to_owned(),
        place: place(servers, server.as_deref()),
        voice: server.is_some() && matches!(kind, Some(2 | 13)),
        server,
        people: people(channel),
    })
}

fn room(call: &Call) -> Room {
    Room {
        id: call.id.clone(),
        name: call.name.clone(),
        server: call.server.clone(),
        place: call.place.clone(),
    }
}

fn servers(found: &Value) -> Vec<Value> {
    found["guilds"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|server| json!({"id": server["id"], "name": server["name"]}))
        .collect()
}

fn readable(message: &Value) -> String {
    let content = message["content"].as_str().unwrap_or_default();
    let names = message["mentions"].as_array();
    let mut out = String::new();
    let mut rest = content;
    while let Some((before, after)) = rest.split_once('<') {
        out.push_str(before);
        let Some((inside, after)) = after.split_once('>') else {
            out.push('<');
            rest = after;
            break;
        };
        if let Some(id) = inside.strip_prefix('@') {
            let id = id.trim_start_matches('!');
            let user = names.into_iter().flatten().find(|user| user["id"] == id);
            out.push('@');
            out.push_str(
                user.and_then(|user| {
                    user["global_name"]
                        .as_str()
                        .or_else(|| user["username"].as_str())
                })
                .unwrap_or(if id.starts_with('&') {
                    "role"
                } else {
                    "someone"
                }),
            );
        } else if inside.starts_with('#') {
            out.push_str("#channel");
        } else if let Some(name) = inside
            .strip_prefix("a:")
            .or_else(|| inside.strip_prefix(':'))
            .and_then(|emoji| emoji.split(':').next())
        {
            out.push_str(&format!(":{name}:"));
        } else {
            out.push_str(&format!("<{inside}>"));
        }
        rest = after;
    }
    out.push_str(rest);
    out.chars().take(2_000).collect()
}

fn chat(channel: &Value, me: &str) -> Vec<Value> {
    let mut found = channel["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|message| {
            let id = message["id"].as_str()?;
            let author = &message["author"];
            Some(json!({
                "id": id,
                "author": ([&message["nick"], &author["global_name"], &author["username"]]
                    .into_iter()
                    .find_map(Value::as_str)),
                "text": readable(message),
                "at": message["timestamp"],
                "mine": author["id"] == me,
                "files": message["attachments"].as_array().map_or(0, Vec::len),
            }))
        })
        .collect::<Vec<_>>();
    found.sort_by_key(|message| message["id"].as_str().and_then(|id| id.parse::<u64>().ok()));
    found.split_off(found.len().saturating_sub(30))
}

fn sounds(found: &Value) -> Vec<Value> {
    found
        .as_array()
        .or_else(|| found["sounds"].as_array())
        .into_iter()
        .flatten()
        .filter(|sound| sound["available"] != false)
        .filter_map(|sound| {
            Some(json!({
                "id": sound["sound_id"].as_str()?,
                "name": sound["name"].as_str()?,
                "server": sound["guild_id"].as_str().unwrap_or("0"),
                "emoji": sound["emoji_name"].as_str().filter(|_| sound["emoji_id"].is_null()),
            }))
        })
        .collect()
}

fn windows() -> Value {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            let mut title = [0; 512];
            let length = GetWindowTextW(window, &mut title) as usize;
            let found = &mut *(found.0 as *mut Vec<(u32, String)>);
            if IsWindowVisible(window).as_bool()
                && length > 0
                && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
                && found.iter().all(|(known, _)| *known != process)
            {
                found.push((process, String::from_utf16_lossy(&title[..length])));
            }
        }
        true.into()
    }
    crate::collect::audio::prepare();
    let mut found = Vec::<(u32, String)>::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM((&raw mut found) as isize));
    }
    found
        .into_iter()
        .filter(|(process, _)| *process != std::process::id())
        .filter_map(|(process, title)| {
            let path = crate::collect::audio::process_path(process)?;
            let file = path.rsplit('\\').next()?.to_ascii_lowercase();
            (!file.starts_with("discord")
                && !matches!(
                    file.as_str(),
                    "explorer.exe"
                        | "textinputhost.exe"
                        | "applicationframehost.exe"
                        | "shellexperiencehost.exe"
                        | "systemsettings.exe"
                ))
            .then(|| json!({"pid": process, "name": title, "app": apps::title(&path)}))
        })
        .collect()
}

fn saved() -> Option<Saved> {
    serde_json::from_str(&credentials::read(credentials::DISCORD)?).ok()
}

fn store(app: &Saved) -> bool {
    let written = serde_json::to_string(app)
        .map_err(|error| error.to_string())
        .and_then(|text| {
            credentials::write(credentials::DISCORD, &text).map_err(|error| error.message())
        });
    written
        .inspect_err(|error| crate::log::write(&format!("discord: {error}")))
        .is_ok()
}

pub fn set_up() -> Option<bool> {
    saved().map(|app| login::step(&app, false) == Step::Resume)
}

fn is_application(text: &str) -> bool {
    snowflake(text) && text.len() >= 15
}

fn is_secret(text: &str) -> bool {
    text.len() >= 20
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

fn from_text(text: &str) -> Option<Source> {
    let mut words = text.split_whitespace();
    let (id, secret) = (words.next()?, words.next()?);
    (words.next().is_none() && is_application(id) && is_secret(secret)).then(|| Source::Typed {
        id: id.to_owned(),
        secret: secret.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::rpc::fake;
    use super::*;

    fn person(id: &str, muted: bool) -> Value {
        json!({"user": {"id": id, "username": id, "avatar": null}, "voice_state": {"self_mute": muted}, "volume": 100.0, "mute": false})
    }

    fn in_a_call() -> Live {
        Live {
            status: "ready",
            me: "1".to_owned(),
            call: call(
                &json!({"id": "9", "name": "General", "guild_id": "5", "type": 2, "voice_states": [person("1", false)]}),
                &[json!({"id": "5", "name": "Friends"})],
            ),
            ..Default::default()
        }
    }

    #[test]
    fn volumes_reach_the_device_as_whole_numbers() {
        let state = Live {
            voice: json!({"input": {"volume": 100.0}, "output": {"volume": 169.0441}}),
            ..Default::default()
        }
        .state();
        assert_eq!(state["input"]["volume"].to_string(), "100");
        assert_eq!(state["output"]["volume"].to_string(), "169");
    }

    #[test]
    fn whatever_keeps_discord_away_comes_with_its_way_out() {
        let act = |status, app, problem| {
            let (why, fix) = mending(status, app, problem);
            assert!(why.is_some(), "{status}");
            fix["act"].as_str().map(str::to_owned)
        };
        assert_eq!(act("off", false, None).as_deref(), Some("mods.show"));
        assert_eq!(act("login", true, None).as_deref(), Some("discord.connect"));
        assert_eq!(
            act("refused", true, None).as_deref(),
            Some("discord.connect")
        );
        let gone = Failure::Gone.to_string();
        assert_eq!(
            act("off", true, Some(&gone)).as_deref(),
            Some("discord.open")
        );
        assert_eq!(act("connecting", true, None), None);
        assert_eq!(mending("ready", true, None), (None, Value::Null));
    }

    #[test]
    fn a_connection_resting_while_unwatched_is_healthy() {
        let folder = std::env::temp_dir().join(format!("slate-asleep-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        let discord = Discord::new(Arc::default(), Arc::new(config));
        discord.live.lock().unwrap().status = "asleep";
        assert_eq!(discord.check(), Ok(()));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn events_keep_the_call_up_to_date() {
        let mut live = in_a_call();
        live.apply("VOICE_STATE_CREATE", &person("2", false));
        live.apply("VOICE_STATE_UPDATE", &person("2", true));
        live.apply(
            "SPEAKING_START",
            &json!({"user_id": "2", "channel_id": "9"}),
        );
        live.apply(
            "SPEAKING_START",
            &json!({"user_id": "1", "channel_id": "8"}),
        );
        let people = &live.state()["call"]["people"];
        assert_eq!(people[1]["mute"], true);
        assert_eq!(people[1]["speaking"], true);
        assert_eq!(people[0]["speaking"], false);
        assert_eq!(people[0]["me"], true);
        assert_eq!(live.state()["call"]["place"], "Friends");
        live.apply("VOICE_STATE_DELETE", &person("2", true));
        assert!(live.speaking.is_empty());
        assert_eq!(live.state()["call"]["people"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn chat_is_put_in_order_with_names_in_place_of_marks() {
        let channel = json!({"messages": [
            {"id": "20", "content": "<:wave:1> <@!5> see <#9> a < b", "author": {"id": "1", "username": "me"}, "mentions": [{"id": "5", "username": "sam"}]},
            {"id": "3", "content": "first", "author": {"id": "5", "global_name": "Sam"}, "attachments": [{}]},
        ]});
        let found = chat(&channel, "1");
        assert_eq!(found[0]["author"], "Sam");
        assert_eq!(found[0]["files"], 1);
        assert_eq!(found[1]["text"], ":wave: @sam see #channel a < b");
        assert_eq!(found[1]["mine"], true);
    }

    #[test]
    fn only_the_newest_notifications_are_kept() {
        let mut live = Live::default();
        for number in 0..30 {
            live.apply(
                "NOTIFICATION_CREATE",
                &json!({"channel_id": "9", "title": number, "message": {"content": "hi"}}),
            );
        }
        assert_eq!(live.notifications.len(), NOTIFICATIONS);
        assert_eq!(live.notifications[0]["title"], 29);
        assert_eq!(live.notifications[0]["body"], "hi");
    }

    #[test]
    fn sounds_and_the_clipboard_app_are_read_strictly() {
        let found = sounds(&json!([
            {"sound_id": "1", "name": "Quack", "emoji_name": "d", "emoji_id": null},
            {"sound_id": "2", "name": "Gone", "available": false},
        ]));
        assert_eq!(
            found,
            [json!({"id": "1", "name": "Quack", "server": "0", "emoji": "d"})]
        );
        assert!(from_text("123456789012345678 abcdefghijklmnopqrstuvwxyz012345").is_some());
        assert!(from_text("a shopping list").is_none());
    }

    fn connected(folder: &str) -> (Discord, fake::Heard) {
        let voice =
            Mutex::new(json!({"mute": true, "deaf": false, "mode": {"type": "PUSH_TO_TALK"}}));
        let (pipes, heard) = fake::discord(move |request| {
            let mut voice = voice.lock().unwrap();
            if request["cmd"] == "SET_VOICE_SETTINGS" {
                for (key, value) in request["args"].as_object().unwrap() {
                    voice[key] = value.clone();
                }
            }
            vec![fake::reply(request, voice.clone())]
        });
        let folder = std::env::temp_dir().join(format!("slate-{folder}-{}", std::process::id()));
        let discord = Discord::new(Arc::default(), Arc::new(Config::at(folder).unwrap()));
        let rpc = Rpc::connect(&pipes, "42").unwrap().0;
        *discord.live.lock().unwrap() = Live {
            voice: rpc.ask("GET_VOICE_SETTINGS", json!({})).unwrap(),
            ..in_a_call()
        };
        *discord.link.lock().unwrap() = Some(Arc::new(rpc));
        (discord, heard)
    }

    #[test]
    fn mute_says_what_discord_reports() {
        let (discord, _) = connected("mute");
        assert_eq!(
            discord.act(&json!({"act": "discord.mute"})),
            Ok("You are unmuted".into())
        );
        assert_eq!(
            discord.act(&json!({"act": "discord.mute"})),
            Ok("You are muted".into())
        );
        std::fs::remove_dir_all(discord.config.folder()).unwrap();
    }

    #[test]
    fn holding_to_talk_opens_the_mic_and_letting_go_puts_it_back() {
        let (discord, heard) = connected("talk");
        let talk = |act: &str, client: u64| discord.act(&json!({"act": act, "client": client}));
        assert_eq!(talk("talk.start", 1), Ok("Your mic is open".into()));
        assert_eq!(talk("talk.start", 1), Ok(Value::Null));
        assert!(talk("talk.start", 2).is_err());
        assert_eq!(talk("talk.gone", 2), Ok(Value::Null));
        assert!(discord.live.lock().unwrap().held.is_some());
        assert_eq!(talk("talk.gone", 1), Ok(Value::Null));
        assert!(discord.live.lock().unwrap().held.is_none());
        let heard = heard.lock().unwrap();
        let last = &heard.last().unwrap().1["args"];
        assert_eq!(
            *last,
            json!({"mute": true, "mode": {"type": "PUSH_TO_TALK"}})
        );
        std::fs::remove_dir_all(discord.config.folder()).unwrap();
    }

    #[test]
    #[ignore = "reads this PC's Discord setup"]
    fn show_the_discord_setup() {
        println!("app saved and signed in: {:?}", set_up());
        println!("windows that can be shared: {:#}", windows());
        println!("screens: {:#}", Value::from(monitors::choices()));
        let running = (0..10)
            .any(|number| std::fs::metadata(format!(r"\\.\pipe\discord-ipc-{number}")).is_ok());
        println!("Discord pipe: {running}");
    }

    #[test]
    #[ignore = "greets the Discord running on this PC, without signing in"]
    fn the_real_discord_answers_the_greeting() {
        let pipes = (0..10)
            .map(|number| format!(r"\\.\pipe\discord-ipc-{number}"))
            .collect::<Vec<_>>();
        let id = saved().expect("Discord is set up").id;
        let answered = Rpc::connect(&pipes, &id).map(|_| ());
        assert_eq!(answered, Ok(()));
    }

    #[test]
    fn discord_is_left_alone_while_off() {
        let folder = std::env::temp_dir().join(format!("slate-discord-off-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        config
            .update(|settings| settings.switch("discord", false))
            .unwrap();
        let hub = Arc::new(Hub::default());
        hub.watch(1, &json!({"discord": 1000}));
        let discord = Arc::new(Discord::new(hub.clone(), config));
        let running = discord.clone();
        std::thread::spawn(move || running.run());
        std::thread::sleep(Duration::from_millis(400));
        assert!(hub.last("discord").is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
