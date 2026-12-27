use super::key;
use crate::apps;
use crate::collect::games::{STEAM, registry_text};
use crate::collect::{processes, startup};
use crate::config::{self, Config};
use crate::hub::Hub;
use crate::services::{Account, Ask, Field, Service};
use crate::socket::{self, Socket};
use crate::wait::until;
use ring::digest::{SHA256, digest};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

const HERE: &str = "127.0.0.1:4455";
const PATIENCE: Duration = Duration::from_secs(4);
const EVERYTHING: u64 = 0x7ff;
const METERS: u64 = 1 << 16;
const NOT_THERE: &str =
    "OBS does not answer. Open it and turn on its WebSocket server, under Tools";
const ON_STEAM: &str = "1905180";

pub static SERVICE: Service = Service {
    id: "obs",
    name: "OBS on another PC",
    about: "Not needed for OBS on this PC. Slate finds that by itself",
    group: "Studio",
    help: "On the other PC, open Tools in OBS, then WebSocket Server Settings, and turn the server on. Its address and password are shown there.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "address",
            title: "the address",
            ask: Ask::Text("192.168.1.5:4455"),
            needed: true,
        },
        Field {
            key: "password",
            title: "the server password",
            ask: Ask::Secret(""),
            needed: false,
        },
    ],
    topics: &["obs"],
    check: |account| {
        let mut link = Link::open(
            account.text("address"),
            account.secret("password").as_deref(),
            0,
        )
        .map_err(Failure::said)?;
        let version = link
            .request("GetVersion", json!({}))
            .map_err(Failure::said)?;
        Ok(format!(
            "OBS {} answered",
            version["obsVersion"].as_str().unwrap_or_default()
        ))
    },
};

#[derive(Debug)]
pub enum Failure {
    Lost(String),
    Refused(String),
}

impl Failure {
    pub fn said(self) -> String {
        match self {
            Self::Lost(why) | Self::Refused(why) => why,
        }
    }
}

fn lost(_: std::io::Error) -> Failure {
    Failure::Lost(NOT_THERE.to_owned())
}

pub struct Link {
    socket: Socket,
    sent: u64,
    events: Vec<Value>,
}

fn place(address: &str) -> String {
    let address = address
        .trim()
        .trim_start_matches("ws://")
        .trim_end_matches('/');
    match address {
        "" => HERE.to_owned(),
        port if port.parse::<u16>().is_ok() => format!("127.0.0.1:{port}"),
        host if !host.contains(':') => format!("{host}:4455"),
        whole => whole.to_owned(),
    }
}

fn loopback(place: &str) -> bool {
    place.starts_with("127.") || place.starts_with("localhost:")
}

struct Kept {
    serves: bool,
    port: u16,
    password: Option<String>,
}

fn own_settings() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
        .join(r"obs-studio\plugin_config\obs-websocket\config.json")
}

fn kept(file: &Path) -> Option<Kept> {
    let kept = serde_json::from_slice::<Value>(&fs::read(file).ok()?).ok()?;
    Some(Kept {
        serves: kept["server_enabled"] == true,
        port: kept["server_port"]
            .as_u64()
            .and_then(|port| port.try_into().ok())
            .unwrap_or(4455),
        password: kept["server_password"]
            .as_str()
            .filter(|_| kept["auth_required"] != false)
            .map(str::to_owned),
    })
}

fn serve(file: &Path) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("OBS's settings were not changed: {error}");
    let mut kept = match fs::read(file) {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
            .ok()
            .filter(Value::is_object)
            .ok_or("OBS's settings could not be read, so they were left alone")?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(error) => return Err(failed(error)),
    };
    kept["server_enabled"] = true.into();
    fs::create_dir_all(file.parent().unwrap_or(file))
        .and_then(|()| config::write(file, kept.to_string().as_bytes()))
        .map_err(failed)
}

fn program() -> Option<(String, String)> {
    let folder = PathBuf::from(std::env::var_os("ProgramFiles")?).join(r"obs-studio\bin\64bit");
    let installed = folder.join("obs64.exe");
    if installed.is_file() {
        return Some((installed.to_str()?.to_owned(), folder.to_str()?.to_owned()));
    }
    let app = format!(r"{STEAM}\Apps\{ON_STEAM}");
    let there = startup::registry(HKEY_CURRENT_USER, &app, "Installed", RRF_RT_REG_DWORD)
        .is_some_and(|bytes| startup::number(&bytes) == 1);
    (there && registry_text(HKEY_CURRENT_USER, STEAM, "SteamPath").is_some())
        .then(|| (format!("steam://rungameid/{ON_STEAM}"), String::new()))
}

pub fn found() -> bool {
    program().is_some()
}

fn running() -> bool {
    processes::names()
        .values()
        .any(|name| name.eq_ignore_ascii_case("obs64.exe"))
}

fn missing(running: bool, serves: bool, found: bool) -> Option<(&'static str, Value)> {
    let open = |title: &str| json!({"title": title, "act": "obs.open"});
    Some(match (running, serves) {
        (true, true) => return None,
        (true, false) => (
            "The WebSocket server of OBS is off. Turn it on in OBS, under Tools, or close OBS and Slate can do it",
            Value::Null,
        ),
        _ if !found => ("OBS is not installed on this PC", Value::Null),
        (false, true) => ("OBS is closed", open("Open OBS")),
        (false, false) => (
            "OBS is closed, and the WebSocket server that Slate talks to is off",
            open("Turn it on and open OBS"),
        ),
    })
}

fn answer(password: &str, salt: &str, challenge: &str) -> String {
    let hashed = |text: String| crate::apps::base64(digest(&SHA256, text.as_bytes()).as_ref());
    hashed(hashed(format!("{password}{salt}")) + challenge)
}

impl Link {
    pub fn open(address: &str, password: Option<&str>, events: u64) -> Result<Self, Failure> {
        let place = place(address);
        let (host, port) = place
            .rsplit_once(':')
            .and_then(|(host, port)| Some((host, port.parse().ok()?)))
            .ok_or_else(|| Failure::Lost(NOT_THERE.to_owned()))?;
        let dialled = if loopback(&place) {
            Duration::from_millis(300)
        } else {
            PATIENCE
        };
        let stream = socket::dial(host, port, dialled).map_err(lost)?;
        stream
            .set_read_timeout(Some(PATIENCE))
            .and_then(|()| stream.set_write_timeout(Some(PATIENCE)))
            .map_err(lost)?;
        let socket = Socket::greet(stream, &place, "").map_err(lost)?;
        let mut link = Self {
            socket,
            sent: 0,
            events: Vec::new(),
        };
        let hello = link
            .next(PATIENCE)?
            .ok_or(Failure::Lost(NOT_THERE.to_owned()))?;
        let mut identify = json!({"rpcVersion": 1, "eventSubscriptions": events});
        let wanted = &hello["d"]["authentication"];
        if wanted.is_object() {
            let password = password.ok_or_else(|| {
                Failure::Refused(
                    "OBS asks for a password. Give it in Slate on the PC, under Mods, OBS"
                        .to_owned(),
                )
            })?;
            identify["authentication"] = answer(
                password,
                wanted["salt"].as_str().unwrap_or_default(),
                wanted["challenge"].as_str().unwrap_or_default(),
            )
            .into();
        }
        link.send(1, identify)?;
        match link.next(PATIENCE) {
            Ok(Some(message)) if message["op"] == 2 => Ok(link),
            _ => Err(Failure::Refused("OBS refused the password".to_owned())),
        }
    }

    fn send(&mut self, op: u8, data: Value) -> Result<(), Failure> {
        self.socket
            .send(&json!({"op": op, "d": data}).to_string())
            .map_err(lost)
    }

    pub fn next(&mut self, patience: Duration) -> Result<Option<Value>, Failure> {
        match self.socket.receive(patience).map_err(lost)? {
            Some(text) => serde_json::from_str(&text)
                .map(Some)
                .map_err(|_| Failure::Lost("OBS sent something else".to_owned())),
            None => Ok(None),
        }
    }

    pub fn request(&mut self, kind: &str, data: Value) -> Result<Value, Failure> {
        self.sent += 1;
        let id = self.sent.to_string();
        self.send(
            6,
            json!({"requestType": kind, "requestId": id, "requestData": data}),
        )?;
        let end = Instant::now() + PATIENCE;
        while Instant::now() < end {
            let Some(mut message) = self.next(end - Instant::now())? else {
                break;
            };
            if message["op"] == 5 {
                self.events.push(message["d"].take());
            } else if message["op"] == 7 && message["d"]["requestId"] == id.as_str() {
                let status = &message["d"]["requestStatus"];
                if status["result"] == true {
                    return Ok(message["d"]["responseData"].take());
                }
                return Err(Failure::Refused(
                    status["comment"]
                        .as_str()
                        .map_or_else(|| "OBS refused that".to_owned(), str::to_owned),
                ));
            }
        }
        Err(Failure::Lost("OBS did not answer".to_owned()))
    }

    fn maybe(&mut self, kind: &str, data: Value) -> Result<Option<Value>, Failure> {
        match self.request(kind, data) {
            Ok(value) => Ok(Some(value)),
            Err(Failure::Refused(_)) => Ok(None),
            Err(lost) => Err(lost),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

pub fn fader(volume: f64) -> u32 {
    (volume.max(0.).cbrt() * 100.).round().min(100.) as u32
}

fn gain(fader: f64) -> f64 {
    (fader.clamp(0., 100.) / 100.).powi(3)
}

fn names(list: &Value, key: &str) -> Vec<Value> {
    list.as_array()
        .into_iter()
        .flatten()
        .map(|one| {
            if key.is_empty() {
                one.clone()
            } else {
                one[key].clone()
            }
        })
        .collect()
}

fn output(link: &mut Link, request: &str) -> Result<Value, Failure> {
    Ok(match link.maybe(request, json!({}))? {
        Some(status) => json!({"there": true, "on": status["outputActive"]}),
        None => json!({"there": false, "on": false}),
    })
}

fn recorded(status: &Value) -> Value {
    let on = status["outputActive"] == true;
    let paused = status["outputPaused"] == true;
    let ms = status["outputDuration"].as_u64().unwrap_or_default();
    json!({
        "on": on,
        "paused": paused,
        "ms": ms,
        "since": (on && !paused).then(|| (now_ms().saturating_sub(ms)) / 1_000 * 1_000),
    })
}

#[derive(Default)]
struct Sent {
    bytes: u64,
    at: Option<Instant>,
    kbps: u64,
}

fn streamed(status: &Value, sent: &mut Sent) -> Value {
    let on = status["outputActive"] == true;
    let bytes = status["outputBytes"].as_u64().unwrap_or_default();
    if let Some(at) = sent.at.filter(|_| on && bytes >= sent.bytes) {
        let millis = at.elapsed().as_millis() as u64;
        if millis >= 500 {
            sent.kbps = (bytes - sent.bytes) * 8 / millis;
            (sent.bytes, sent.at) = (bytes, Some(Instant::now()));
        }
    } else {
        *sent = Sent {
            bytes,
            at: on.then(Instant::now),
            kbps: 0,
        };
    }
    let mut state = recorded(status);
    state["reconnecting"] = status["outputReconnecting"].clone();
    state["dropped"] = status["outputSkippedFrames"].clone();
    state["total"] = status["outputTotalFrames"].clone();
    state["kbps"] = sent.kbps.into();
    state
}

fn read(link: &mut Link, sent: &mut Sent) -> Result<Value, Failure> {
    let scenes = link.request("GetSceneList", json!({}))?;
    let program = scenes["currentProgramSceneName"].clone();
    let mut listed = names(&scenes["scenes"], "sceneName");
    listed.reverse();
    let studio = link.request("GetStudioModeEnabled", json!({}))?["studioModeEnabled"].clone();
    let items = link
        .maybe("GetSceneItemList", json!({"sceneName": program}))?
        .unwrap_or_default();
    let mut sources = items["sceneItems"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| {
            json!({"id": item["sceneItemId"], "name": item["sourceName"], "on": item["sceneItemEnabled"]})
        })
        .collect::<Vec<_>>();
    sources.reverse();
    let mut inputs = Vec::new();
    for name in names(
        &link.request("GetInputList", json!({}))?["inputs"],
        "inputName",
    ) {
        let asked = json!({"inputName": name});
        let Some(volume) = link.maybe("GetInputVolume", asked.clone())? else {
            continue;
        };
        let muted = link.maybe("GetInputMute", asked)?.unwrap_or_default();
        inputs.push(json!({
            "name": name,
            "volume": fader(volume["inputVolumeMul"].as_f64().unwrap_or_default()),
            "muted": muted["inputMuted"],
        }));
    }
    let transitions = link.request("GetSceneTransitionList", json!({}))?;
    let transition = link
        .maybe("GetCurrentSceneTransition", json!({}))?
        .unwrap_or_default();
    let record = recorded(&link.request("GetRecordStatus", json!({}))?);
    let stream = streamed(&link.request("GetStreamStatus", json!({}))?, sent);
    let replay = output(link, "GetReplayBufferStatus")?;
    let camera = output(link, "GetVirtualCamStatus")?;
    let collections = link
        .maybe("GetSceneCollectionList", json!({}))?
        .unwrap_or_default();
    let profiles = link.maybe("GetProfileList", json!({}))?.unwrap_or_default();
    Ok(json!({
        "connected": true,
        "scenes": listed,
        "program": program,
        "preview": scenes["currentPreviewSceneName"],
        "studio": studio,
        "sources": sources,
        "inputs": inputs,
        "transitions": names(&transitions["transitions"], "transitionName"),
        "transition": transitions["currentSceneTransitionName"],
        "duration": transition["transitionDuration"],
        "record": record,
        "stream": stream,
        "replay": replay,
        "camera": camera,
        "collections": names(&collections["sceneCollections"], ""),
        "collection": collections["currentSceneCollectionName"],
        "profiles": names(&profiles["profiles"], ""),
        "profile": profiles["currentProfileName"],
    }))
}

fn meters(event: &Value) -> Value {
    event["eventData"]["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|input| {
            let peak = input["inputLevelsMul"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|channel| channel[1].as_f64())
                .fold(0., f64::max);
            (
                input["inputName"].as_str().unwrap_or_default().to_owned(),
                fader(peak).into(),
            )
        })
        .collect::<Map<_, _>>()
        .into()
}

fn keys(state: &Value) -> Vec<Value> {
    [
        ("scenes", "obs.scene", ""),
        ("sources", "obs.source", "name"),
        ("inputs", "obs.mute", "name"),
        ("transitions", "obs.transition", ""),
        ("collections", "obs.collection", ""),
        ("profiles", "obs.profile", ""),
    ]
    .iter()
    .flat_map(|(list, act, field)| {
        state[*list].as_array().into_iter().flatten().map(|item| {
            let name = if field.is_empty() {
                item
            } else {
                &item[*field]
            };
            key(act, json!({"name": name}))
        })
    })
    .collect()
}

pub struct Obs {
    config: Arc<Config>,
    link: Mutex<Option<Link>>,
}

impl Obs {
    pub fn new(config: Arc<Config>) -> Self {
        let on_this_pc = |account: Account| account.text("address").is_empty();
        if config.account(SERVICE.id).is_some_and(on_this_pc) && own_settings().exists() {
            config.forget(SERVICE.id);
        }
        Self {
            config,
            link: Mutex::default(),
        }
    }

    fn elsewhere(&self) -> Option<Account> {
        self.config.account(SERVICE.id)
    }

    fn settings(&self) -> (String, Option<String>) {
        match self.elsewhere() {
            Some(account) => (
                account.text("address").to_owned(),
                account.secret("password"),
            ),
            None => kept(&own_settings()).map_or_else(Default::default, |kept| {
                (kept.port.to_string(), kept.password)
            }),
        }
    }

    fn missing(&self) -> Option<(&'static str, Value)> {
        if self.elsewhere().is_some() {
            return None;
        }
        missing(
            running(),
            kept(&own_settings()).is_some_and(|kept| kept.serves),
            found(),
        )
    }

    fn open(&self) -> Result<String, String> {
        if running() {
            return Ok("OBS is open".to_owned());
        }
        let (program, folder) = program().ok_or("OBS is not installed on this PC")?;
        let file = own_settings();
        if !kept(&file).is_some_and(|kept| kept.serves) {
            serve(&file)?;
        }
        apps::start(&program, "", &folder)?;
        Ok("OBS is opening".to_owned())
    }

    pub fn run(&self, hub: &Hub) -> ! {
        loop {
            hub.wait_watched("obs");
            let (address, password) = self.settings();
            if let Err(failure) = self.follow(hub, &address, password.as_deref()) {
                let (why, fix) = self.missing().map_or_else(
                    || (failure.said(), Value::Null),
                    |(why, fix)| (why.to_owned(), fix),
                );
                hub.publish("obs", &json!({"connected": false, "why": why, "fix": fix}));
                hub.rest("obs", Duration::from_secs(5));
            }
        }
    }

    fn follow(&self, hub: &Hub, address: &str, password: Option<&str>) -> Result<(), Failure> {
        let mut link = Link::open(address, password, EVERYTHING)?;
        let mut metering = false;
        let mut sent = Sent::default();
        let mut dirty = true;
        let mut read_at = Instant::now();
        let mut streaming = false;
        let mut published = Instant::now();
        while hub.watched("obs") {
            if hub.watched("obslevels") != metering {
                metering = !metering;
                let events = EVERYTHING | if metering { METERS } else { 0 };
                link.send(3, json!({"eventSubscriptions": events}))?;
            }
            if dirty && read_at.elapsed() >= Duration::from_millis(100)
                || streaming && read_at.elapsed() >= Duration::from_secs(2)
            {
                read_at = Instant::now();
                dirty = false;
                match read(&mut link, &mut sent) {
                    Ok(state) => {
                        streaming = state["stream"]["on"] == true;
                        hub.publish("obs", &state);
                    }
                    Err(Failure::Refused(_)) => dirty = true,
                    Err(lost) => return Err(lost),
                }
            }
            if let Some(mut message) = link.next(Duration::from_millis(100))?
                && message["op"] == 5
            {
                link.events.push(message["d"].take());
            }
            for event in std::mem::take(&mut link.events) {
                match event["eventType"].as_str() {
                    Some("InputVolumeMeters") => {
                        if published.elapsed() >= Duration::from_millis(100) {
                            published = Instant::now();
                            hub.publish("obslevels", &meters(&event));
                        }
                    }
                    Some("ExitStarted") => {
                        return Err(Failure::Lost("OBS is closed".to_owned()));
                    }
                    _ => dirty = true,
                }
            }
        }
        Ok(())
    }

    fn with<T>(&self, work: impl Fn(&mut Link) -> Result<T, Failure>) -> Result<T, String> {
        let mut held = self.link.lock().unwrap();
        if let Some(link) = held.as_mut() {
            match work(link) {
                Ok(done) => return Ok(done),
                Err(Failure::Refused(why)) => return Err(why),
                Err(Failure::Lost(_)) => *held = None,
            }
        }
        let (address, password) = self.settings();
        let mut link = Link::open(&address, password.as_deref(), 0).map_err(Failure::said)?;
        let done = work(&mut link).map_err(Failure::said);
        *held = Some(link);
        done
    }

    pub fn leave(&self) {
        self.link.lock().unwrap().take();
    }

    pub fn stop_camera(&self) -> Result<String, String> {
        if !self.config.allows("obs") {
            return Ok("OBS is switched off, so the camera was left alone".to_owned());
        }
        if loopback(&place(&self.settings().0)) && !running() {
            return Ok("OBS is not open, so its camera is off".to_owned());
        }
        self.with(|link| {
            if link.request("GetVirtualCamStatus", json!({}))?["outputActive"] != true {
                return Ok("The OBS virtual camera was already off".to_owned());
            }
            link.request("StopVirtualCam", json!({}))?;
            settle(link, "GetVirtualCamStatus", "outputActive", false)?;
            Ok("The OBS virtual camera is stopped".to_owned())
        })
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        if message["act"] == "obs.check" {
            return self
                .with(|link| link.request("GetVersion", json!({})))
                .map(|_| Value::Null)
                .map_err(|why| self.missing().map_or(why, |(why, _)| why.to_owned()));
        }
        if message["act"] == "obs.open" {
            return self.open().map(Value::from);
        }
        if message["act"] == "obs.keys" {
            return match self.with(|link| read(link, &mut Sent::default())) {
                Err(why) if why == NOT_THERE => Ok(json!([])),
                state => state.map(|state| keys(&state).into()),
            };
        }
        self.with(|link| act(link, message)).map(Value::from)
    }
}

fn settle(link: &mut Link, status: &str, key: &str, wanted: bool) -> Result<(), Failure> {
    let mut failure = None;
    let settled = until(PATIENCE, || match link.request(status, json!({})) {
        Ok(now) => now[key] == wanted,
        Err(why) => {
            failure = Some(why);
            true
        }
    });
    match failure {
        Some(failure) => Err(failure),
        None if settled => Ok(()),
        None => Err(Failure::Refused(format!(
            "OBS did not {} it",
            if wanted { "start" } else { "stop" }
        ))),
    }
}

fn toggle(
    link: &mut Link,
    value: Option<bool>,
    what: [&str; 3],
    words: [&str; 2],
) -> Result<String, Failure> {
    let [status, start, stop] = what;
    let on = link.request(status, json!({}))?["outputActive"] == true;
    let wanted = value.unwrap_or(!on);
    if wanted != on {
        link.request(if wanted { start } else { stop }, json!({}))?;
        settle(link, status, "outputActive", wanted)?;
    }
    Ok(words[usize::from(!wanted)].to_owned())
}

fn act(link: &mut Link, message: &Value) -> Result<String, Failure> {
    let action = message["act"].as_str().unwrap_or_default();
    let value = message["value"].as_bool();
    let needs = |key: &str| {
        message[key]
            .as_str()
            .filter(|text| !text.is_empty())
            .ok_or_else(|| Failure::Refused(format!("{action} needs {key}")))
    };
    let number = || {
        message["value"]
            .as_f64()
            .ok_or_else(|| Failure::Refused(format!("{action} needs a value")))
    };
    Ok(match action {
        "obs.scene" => {
            let name = needs("name")?;
            let studio =
                link.request("GetStudioModeEnabled", json!({}))?["studioModeEnabled"] == true;
            let preview = studio && message["live"] != true;
            let (set, get, key) = if preview {
                (
                    "SetCurrentPreviewScene",
                    "GetCurrentPreviewScene",
                    "currentPreviewSceneName",
                )
            } else {
                (
                    "SetCurrentProgramScene",
                    "GetCurrentProgramScene",
                    "currentProgramSceneName",
                )
            };
            link.request(set, json!({"sceneName": name}))?;
            let now = link.request(get, json!({}))?;
            if now[key] != name {
                return Err(Failure::Refused("OBS kept the old scene".to_owned()));
            }
            format!(
                "{name} is {}",
                if preview { "in the preview" } else { "live" }
            )
        }
        "obs.cut" => {
            link.request("TriggerStudioModeTransition", json!({}))?;
            "The preview is going live".to_owned()
        }
        "obs.studio" => {
            let on = link.request("GetStudioModeEnabled", json!({}))?["studioModeEnabled"] == true;
            let wanted = value.unwrap_or(!on);
            link.request("SetStudioModeEnabled", json!({"studioModeEnabled": wanted}))?;
            format!("Studio mode is {}", if wanted { "on" } else { "off" })
        }
        "obs.source" => {
            let name = needs("name")?;
            let scene =
                link.request("GetCurrentProgramScene", json!({}))?["currentProgramSceneName"]
                    .clone();
            let id = link.request(
                "GetSceneItemId",
                json!({"sceneName": scene, "sourceName": name}),
            )?["sceneItemId"]
                .clone();
            let asked = json!({"sceneName": scene, "sceneItemId": id});
            let on =
                link.request("GetSceneItemEnabled", asked.clone())?["sceneItemEnabled"] == true;
            let mut set = asked;
            set["sceneItemEnabled"] = value.unwrap_or(!on).into();
            link.request("SetSceneItemEnabled", set)?;
            format!(
                "{name} is {}",
                if value.unwrap_or(!on) {
                    "shown"
                } else {
                    "hidden"
                }
            )
        }
        "obs.volume" => {
            link.request(
                "SetInputVolume",
                json!({"inputName": needs("id")?, "inputVolumeMul": gain(number()?)}),
            )?;
            String::new()
        }
        "obs.mute" => {
            let name = needs("name")?;
            let asked = json!({"inputName": name});
            let muted = link.request("GetInputMute", asked.clone())?["inputMuted"] == true;
            let wanted = value.unwrap_or(!muted);
            link.request(
                "SetInputMute",
                json!({"inputName": name, "inputMuted": wanted}),
            )?;
            if link.request("GetInputMute", asked)?["inputMuted"] != wanted {
                return Err(Failure::Refused(format!("OBS left {name} as it was")));
            }
            format!("{name} is {}", if wanted { "muted" } else { "on" })
        }
        "obs.record" => toggle(
            link,
            value,
            ["GetRecordStatus", "StartRecord", "StopRecord"],
            ["Recording", "The recording is saved"],
        )?,
        "obs.stream" => toggle(
            link,
            value,
            ["GetStreamStatus", "StartStream", "StopStream"],
            ["The stream is live", "The stream has ended"],
        )?,
        "obs.replay" => toggle(
            link,
            value,
            [
                "GetReplayBufferStatus",
                "StartReplayBuffer",
                "StopReplayBuffer",
            ],
            ["The replay buffer is on", "The replay buffer is off"],
        )?,
        "obs.camera" => toggle(
            link,
            value,
            ["GetVirtualCamStatus", "StartVirtualCam", "StopVirtualCam"],
            ["The virtual camera is on", "The virtual camera is off"],
        )?,
        "obs.pause" => {
            let status = link.request("GetRecordStatus", json!({}))?;
            if status["outputActive"] != true {
                return Err(Failure::Refused("Nothing is being recorded".to_owned()));
            }
            let wanted = status["outputPaused"] != true;
            link.request(
                if wanted {
                    "PauseRecord"
                } else {
                    "ResumeRecord"
                },
                json!({}),
            )?;
            settle(link, "GetRecordStatus", "outputPaused", wanted)?;
            format!(
                "The recording is {}",
                if wanted { "paused" } else { "running again" }
            )
        }
        "obs.save" => {
            link.request("SaveReplayBuffer", json!({}))?;
            "The replay is saved".to_owned()
        }
        "obs.transition" => {
            let name = needs("name")?;
            link.request("SetCurrentSceneTransition", json!({"transitionName": name}))?;
            format!("Scenes now change with {name}")
        }
        "obs.duration" => {
            let millis = number()?.clamp(50., 20_000.) as u64;
            link.request(
                "SetCurrentSceneTransitionDuration",
                json!({"transitionDuration": millis}),
            )?;
            format!("A scene change takes {millis} ms")
        }
        "obs.collection" => {
            let name = needs("name")?;
            link.request(
                "SetCurrentSceneCollection",
                json!({"sceneCollectionName": name}),
            )?;
            format!("Scene collection {name}")
        }
        "obs.profile" => {
            let name = needs("name")?;
            link.request("SetCurrentProfile", json!({"profileName": name}))?;
            format!("OBS profile {name}")
        }
        other => return Err(Failure::Refused(format!("unknown OBS action {other}"))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Entry;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    fn say(stream: &mut TcpStream, value: &Value) {
        let body = value.to_string();
        let mut frame = vec![0x81, 126];
        frame.extend((body.len() as u16).to_be_bytes());
        frame.extend(body.bytes());
        stream.write_all(&frame).unwrap();
    }

    fn heard(stream: &mut TcpStream) -> Option<Value> {
        let mut head = [0; 2];
        stream.read_exact(&mut head).ok()?;
        let length = match head[1] & 0x7f {
            126 => {
                let mut more = [0; 2];
                stream.read_exact(&mut more).ok()?;
                u16::from_be_bytes(more).into()
            }
            short => usize::from(short),
        };
        let mut mask = [0; 4];
        stream.read_exact(&mut mask).ok()?;
        let mut body = vec![0; length];
        stream.read_exact(&mut body).ok()?;
        body.iter_mut()
            .zip(mask.iter().cycle())
            .for_each(|(byte, mask)| *byte ^= mask);
        serde_json::from_slice(&body).ok()
    }

    fn fake(
        reply: impl Fn(&str, &Value) -> Result<Value, &'static str> + Send + 'static,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut head = [0; 1024];
            let _ = stream.read(&mut head).unwrap();
            stream
                .write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")
                .unwrap();
            say(
                &mut stream,
                &json!({"op": 0, "d": {"rpcVersion": 1, "authentication": {"salt": "s", "challenge": "c"}}}),
            );
            let identify = heard(&mut stream).unwrap();
            if identify["d"]["authentication"] != answer("right", "s", "c").as_str() {
                return;
            }
            say(&mut stream, &json!({"op": 2, "d": {}}));
            while let Some(message) = heard(&mut stream) {
                let data = &message["d"];
                let done = reply(data["requestType"].as_str().unwrap(), &data["requestData"]);
                let status = match &done {
                    Ok(_) => json!({"result": true}),
                    Err(why) => json!({"result": false, "comment": why}),
                };
                say(&mut stream, &json!({"op": 5, "d": {"eventType": "Noise"}}));
                say(
                    &mut stream,
                    &json!({"op": 7, "d": {"requestId": data["requestId"], "requestStatus": status, "responseData": done.ok()}}),
                );
            }
        });
        address
    }

    #[test]
    fn the_password_is_answered_as_obs_websocket_asks() {
        assert_eq!(
            answer(
                "supersecretpassword",
                "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=",
                "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="
            ),
            "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4="
        );
    }

    #[test]
    fn an_address_may_be_empty_a_port_a_host_or_both() {
        assert_eq!(place(""), HERE);
        assert_eq!(place("4460"), "127.0.0.1:4460");
        assert_eq!(place("studio-pc"), "studio-pc:4455");
        assert_eq!(place("ws://10.0.0.2:4444/"), "10.0.0.2:4444");
    }

    #[test]
    fn obs_on_this_pc_is_found_through_its_own_settings() {
        let folder = std::env::temp_dir().join(format!("slate-obs-own-{}", std::process::id()));
        let file = folder.join("obs-websocket").join("config.json");
        assert!(kept(&file).is_none());
        serve(&file).unwrap();
        assert!(kept(&file).unwrap().serves);
        fs::write(
            &file,
            r#"{"alerts_enabled":true,"auth_required":true,"server_enabled":false,"server_password":"p","server_port":4460}"#,
        )
        .unwrap();
        assert!(!kept(&file).unwrap().serves);
        serve(&file).unwrap();
        let own = kept(&file).unwrap();
        assert!(own.serves);
        assert_eq!((own.port, own.password.as_deref()), (4460, Some("p")));
        let written = serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(written["alerts_enabled"], true);
        fs::write(&file, r#"{"auth_required":false,"server_password":"p"}"#).unwrap();
        assert!(kept(&file).unwrap().password.is_none());
        fs::write(&file, "not json").unwrap();
        assert!(serve(&file).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "not json");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_a_closed_obs_gets_its_server_turned_on() {
        let fix =
            |running, serves| missing(running, serves, true).map(|(_, fix)| fix["title"].clone());
        assert_eq!(fix(true, true), None);
        assert_eq!(fix(true, false), Some(Value::Null));
        assert_eq!(fix(false, true), Some(json!("Open OBS")));
        assert_eq!(fix(false, false), Some(json!("Turn it on and open OBS")));
        assert_eq!(missing(false, false, false).unwrap().1, Value::Null);
    }

    #[test]
    fn a_wrong_password_and_a_refusal_are_told_apart() {
        let address = fake(|_, _| Ok(Value::Null));
        assert!(
            matches!(Link::open(&address, Some("wrong"), 0), Err(Failure::Refused(why)) if why.contains("password"))
        );
        let address = fake(|_, _| Err("No such scene"));
        let mut link = Link::open(&address, Some("right"), 0).unwrap();
        assert!(
            matches!(link.request("SetCurrentProgramScene", json!({})), Err(Failure::Refused(why)) if why == "No such scene")
        );
        assert_eq!(link.events.len(), 1);
    }

    #[test]
    fn a_recording_is_read_back_and_a_stopped_camera_is_never_started() {
        let recording = std::sync::Mutex::new(false);
        let address = fake(move |kind, _| {
            let mut recording = recording.lock().unwrap();
            match kind {
                "GetRecordStatus" => Ok(json!({"outputActive": *recording})),
                "StartRecord" => {
                    *recording = true;
                    Ok(Value::Null)
                }
                "GetVirtualCamStatus" => Ok(json!({"outputActive": false})),
                _ => Err("Not expected"),
            }
        });
        let mut link = Link::open(&address, Some("right"), 0).unwrap();
        assert_eq!(
            act(&mut link, &json!({"act": "obs.record"})).unwrap(),
            "Recording"
        );
        assert_eq!(
            act(&mut link, &json!({"act": "obs.record", "value": true})).unwrap(),
            "Recording"
        );
        assert_eq!(
            act(&mut link, &json!({"act": "obs.camera", "value": false})).unwrap(),
            "The virtual camera is off"
        );
    }

    #[test]
    fn the_state_is_read_with_only_the_inputs_that_make_sound() {
        let address = fake(|kind, data| {
            Ok(match kind {
                "GetSceneList" => {
                    json!({"currentProgramSceneName": "Desk", "scenes": [{"sceneName": "Away"}, {"sceneName": "Desk"}]})
                }
                "GetStudioModeEnabled" => json!({"studioModeEnabled": false}),
                "GetInputList" => {
                    json!({"inputs": [{"inputName": "Voice"}, {"inputName": "Picture"}]})
                }
                "GetInputVolume" if data["inputName"] == "Picture" => return Err("No audio"),
                "GetInputVolume" => json!({"inputVolumeMul": 0.125}),
                "GetInputMute" => json!({"inputMuted": true}),
                "GetReplayBufferStatus" => return Err("Not enabled"),
                "GetRecordStatus" => {
                    json!({"outputActive": true, "outputDuration": 5_000, "outputPaused": false})
                }
                _ => json!({}),
            })
        });
        let mut link = Link::open(&address, Some("right"), 0).unwrap();
        let state = read(&mut link, &mut Sent::default()).unwrap();
        assert_eq!(state["scenes"], json!(["Desk", "Away"]));
        assert_eq!(
            state["inputs"],
            json!([{"name": "Voice", "volume": 50, "muted": true}])
        );
        assert_eq!(state["replay"]["there"], false);
        assert!(state["record"]["since"].as_u64().unwrap() <= now_ms() - 4_000);
    }

    #[test]
    fn meters_keep_the_loudest_channel_of_each_input() {
        let event = json!({"eventData": {"inputs": [{"inputName": "Voice", "inputLevelsMul": [[0.0, 0.001, 0.0], [0.0, 1.0, 0.0]]}]}});
        assert_eq!(meters(&event), json!({"Voice": 100}));
        assert_eq!(fader(gain(70.)), 70);
    }

    #[test]
    fn a_closed_obs_offers_no_keys_at_once_and_still_fails_its_check() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let folder = std::env::temp_dir().join(format!("slate-obs-closed-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        config
            .update(|settings| {
                settings.services.insert(
                    "obs".into(),
                    vec![Entry {
                        id: "obs".into(),
                        values: [("address".to_owned(), port.to_string())].into(),
                    }],
                );
            })
            .unwrap();
        let obs = Obs::new(config);
        let asked = Instant::now();
        assert_eq!(obs.act(&json!({"act": "obs.keys"})), Ok(json!([])));
        assert!(asked.elapsed() < Duration::from_millis(1_500));
        assert_eq!(
            obs.act(&json!({"act": "obs.check"})),
            Err(NOT_THERE.to_owned())
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn switching_obs_off_closes_the_link_and_leaves_the_camera_alone() {
        let (open, closed) = std::sync::mpsc::channel::<()>();
        let address = fake(move |_, _| {
            let _ = &open;
            Ok(Value::Null)
        });
        let folder = std::env::temp_dir().join(format!("slate-obs-off-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let obs = Obs::new(config.clone());
        *obs.link.lock().unwrap() = Some(Link::open(&address, Some("right"), 0).unwrap());
        config
            .update(|settings| settings.switch("obs", false))
            .unwrap();
        obs.leave();
        assert_eq!(
            closed.recv_timeout(Duration::from_secs(5)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        );
        assert_eq!(
            obs.stop_camera().unwrap(),
            "OBS is switched off, so the camera was left alone"
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
