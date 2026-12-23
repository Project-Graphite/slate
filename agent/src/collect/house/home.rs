use super::assist;
use super::entities::{self, domain, name_of};
use super::web::{self, Address};
use super::{followed, tell};
use crate::config::Config;
use crate::hub::Hub;
use crate::services::{Account, Ask, Field, Service};
use crate::socket::Socket;
use crate::wait::until;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TOPIC: &str = "home";
const READ_BACK: Duration = Duration::from_secs(4);
const WORKING: Duration = Duration::from_secs(13);
const REPLY: Duration = Duration::from_secs(30);
const TIGHTEST: Duration = Duration::from_millis(300);
const HEARTBEAT: Duration = Duration::from_secs(30);

pub static SERVICE: Service = Service {
    id: "homeassistant",
    name: "Home Assistant",
    about: "Lights, switches, climate, locks, scenes and your voice assistant",
    group: "Home",
    help: "In Home Assistant open your profile, then Security, and create a long-lived access token",
    page: "https://my.home-assistant.io/redirect/profile_security/",
    many: false,
    fields: &[
        Field {
            key: "address",
            title: "the address",
            ask: Ask::Text("http://homeassistant.local:8123"),
            needed: true,
        },
        Field {
            key: "token",
            title: "the long-lived access token",
            ask: Ask::Secret("From your Home Assistant profile"),
            needed: true,
        },
        Field {
            key: "tablet",
            title: "another address for the device",
            ask: Ask::Text("Only if the device needs a different one"),
            needed: false,
        },
    ],
    topics: &[TOPIC],
    check: |account| {
        let about = Assistant::of(account)?.get("/api/config")?;
        Ok(format!(
            "Connected to Home Assistant {}",
            about["version"].as_str().unwrap_or_default()
        ))
    },
};

pub struct Assistant {
    account: Account,
    address: Address,
    token: String,
}

impl Assistant {
    pub fn of(account: &Account) -> Result<Self, String> {
        Ok(Self {
            account: account.clone(),
            address: Address::parse(account.text("address"), 8123)?,
            token: account
                .secret("token")
                .ok_or("Add your Home Assistant token in Slate on the PC, under Mods")?,
        })
    }

    pub(super) fn configured(config: &Config) -> Result<Self, String> {
        Self::of(
            &config.account(SERVICE.id).ok_or(
                "Add your Home Assistant address and token in Slate on the PC, under Mods",
            )?,
        )
    }

    fn request(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let bearer = format!("Bearer {}", self.token);
        let (status, answer) = web::ask(
            &self.account,
            &self.address,
            method,
            path,
            &[("Authorization", &bearer)],
            body,
            if method == "POST" {
                WORKING
            } else {
                web::PATIENCE
            },
        )?;
        match status {
            200 | 201 => serde_json::from_slice(&answer)
                .map_err(|_| "Something answered, but not Home Assistant".to_owned()),
            401 | 403 => Err("Home Assistant refused the token".to_owned()),
            404 => Err("Home Assistant does not have that".to_owned()),
            other => Err(format!("Home Assistant answered {other}")),
        }
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        self.request("GET", path, None)
    }

    pub(super) fn download(&self, path: &str) -> Result<Vec<u8>, String> {
        let bearer = format!("Bearer {}", self.token);
        let (status, answer) = web::ask(
            &self.account,
            &self.address,
            "GET",
            path,
            &[("Authorization", &bearer)],
            None,
            web::PATIENCE,
        )?;
        match status {
            200 => Ok(answer),
            other => Err(format!(
                "Home Assistant answered {other} for the spoken answer"
            )),
        }
    }

    fn state(&self, entity: &str) -> Result<Value, String> {
        if entity.is_empty()
            || !entity
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || "._".contains(letter))
        {
            return Err("That is not an entity".to_owned());
        }
        self.get(&format!("/api/states/{entity}"))
    }

    pub(super) fn live(&self) -> Result<Live, String> {
        let mut live = Live {
            socket: web::socket(&self.account, &self.address, "api/websocket")?,
            asked: 0,
        };
        live.next(web::PATIENCE)?;
        live.write(&json!({"type": "auth", "access_token": self.token}))?;
        match live.next(web::PATIENCE)?["type"].as_str() {
            Some("auth_ok") => Ok(live),
            _ => Err("Home Assistant refused the token".to_owned()),
        }
    }

    pub fn act(&self, entity: &str, verb: &str, message: &Value) -> Result<String, String> {
        let before = self.state(entity)?;
        let call = entities::plan(&before, verb, message)?;
        self.request(
            "POST",
            &format!("/api/services/{}/{}", call.domain, call.service),
            Some(&call.data),
        )?;
        let mut after = before.clone();
        let mut failed = None;
        let stateless = matches!(
            domain(entity),
            "scene" | "script" | "button" | "input_button"
        );
        if !stateless {
            until(READ_BACK, || match self.state(entity) {
                Ok(state) => {
                    let done = if call.expect.is_empty() {
                        state["last_updated"] != before["last_updated"]
                    } else {
                        call.expect.iter().any(|wanted| state["state"] == *wanted)
                    };
                    after = state;
                    done
                }
                Err(error) => {
                    failed = Some(error);
                    true
                }
            });
        }
        match failed {
            Some(error) => Err(error),
            None => entities::describe(&after, &call),
        }
    }

    fn entities(&self) -> Result<Value, String> {
        let states = self.get("/api/states")?;
        let mut live = self.live()?;
        let areas = live.call(json!({"type": "config/area_registry/list"}))?;
        let devices = live.call(json!({"type": "config/device_registry/list"}))?;
        let registry = live.call(json!({"type": "config/entity_registry/list"}))?;
        Ok(listed(&states, &areas, &devices, &registry))
    }

    fn history(&self, entity: &str) -> Result<Value, String> {
        self.state(entity)?;
        let found = self.get(&format!(
            "/api/history/period?filter_entity_id={entity}&minimal_response&no_attributes"
        ))?;
        Ok(points(&found))
    }

    fn dashboards(&self) -> Result<Value, String> {
        let shown = match self.account.text("tablet") {
            "" => self.address.clone(),
            other => Address::parse(other, 8123)?,
        };
        let mut live = self.live()?;
        let mut boards = vec![(None, "Overview".to_owned())];
        let mut problem = None;
        match live.call(json!({"type": "lovelace/dashboards/list"})) {
            Ok(list) => {
                for board in list.as_array().into_iter().flatten() {
                    let Some(path) = board["url_path"].as_str() else {
                        continue;
                    };
                    let title = board["title"].as_str().unwrap_or(path).to_owned();
                    if path == "lovelace" {
                        boards[0].1 = title;
                    } else {
                        boards.push((Some(path.to_owned()), title));
                    }
                }
            }
            Err(error) => problem = Some(error),
        }
        let mut views = Vec::new();
        for (path, title) in boards {
            let mut command = json!({"type": "lovelace/config"});
            if let Some(path) = &path {
                command["url_path"] = path.as_str().into();
            }
            let root = path.as_deref().unwrap_or("lovelace");
            let found = live.call(command).unwrap_or_default();
            let listed = found["views"].as_array().map_or(&[][..], Vec::as_slice);
            for (at, view) in listed.iter().enumerate() {
                let key = view["path"]
                    .as_str()
                    .map_or_else(|| at.to_string(), str::to_owned);
                let name = view["title"].as_str().unwrap_or(&key).to_owned();
                views.push(
                    json!({"path": format!("{root}/{key}"), "name": format!("{title}, {name}")}),
                );
            }
            if listed.is_empty() {
                views.push(json!({"path": root, "name": title}));
            }
        }
        Ok(json!({
            "address": shown.url(),
            "print": web::pin(&self.account, &self.address.place()),
            "views": views,
            "problem": problem,
        }))
    }

    fn converse(&self, message: &Value) -> Result<Value, String> {
        let text = spoken(message["text"].as_str().unwrap_or_default());
        if text.is_empty() {
            return Err("Nothing was heard".to_owned());
        }
        if text.chars().count() > 1_000 {
            return Err("That was too long for Home Assistant".to_owned());
        }
        let mut body = json!({"text": text});
        for (key, from) in [
            ("language", "language"),
            ("conversation_id", "conversation"),
        ] {
            if let Some(value) = message[from].as_str().filter(|value| !value.is_empty()) {
                body[key] = value.into();
            }
        }
        let answer = self.request("POST", "/api/conversation/process", Some(&body))?;
        let reply = spoken(
            answer["response"]["speech"]["plain"]["speech"]
                .as_str()
                .unwrap_or_default(),
        );
        if reply.is_empty() {
            return Err("Home Assistant answered without any words".to_owned());
        }
        let mut said = json!({"reply": reply, "conversation": answer["conversation_id"]});
        if message["speak"] == true
            && let Err(why) = assist::aloud(
                self,
                message["assistant"].as_str().unwrap_or_default(),
                &mut said,
            )
        {
            said["silent"] = why.into();
        }
        Ok(said)
    }
}

fn spoken(text: &str) -> String {
    text.split(|letter: char| letter.is_whitespace() || letter.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) struct Live {
    socket: Socket,
    asked: u64,
}

impl Live {
    fn write(&mut self, message: &Value) -> Result<(), String> {
        self.socket
            .send(&message.to_string())
            .map_err(|error| web::why(&error))
    }

    pub(super) fn command(&mut self, mut command: Value) -> Result<u64, String> {
        self.asked += 1;
        command["id"] = self.asked.into();
        self.write(&command)?;
        Ok(self.asked)
    }

    pub(super) fn receive(&mut self, patience: Duration) -> Result<Option<Value>, String> {
        let message = self
            .socket
            .receive(patience)
            .map_err(|error| web::why(&error))?;
        Ok(message.and_then(|text| serde_json::from_str(&text).ok()))
    }

    fn next(&mut self, patience: Duration) -> Result<Value, String> {
        self.receive(patience)?
            .ok_or_else(|| "Home Assistant did not answer".to_owned())
    }

    pub(super) fn sound(&mut self, handler: u8, chunk: &[u8]) -> Result<(), String> {
        self.socket
            .send_bytes(&[&[handler], chunk].concat())
            .map_err(|error| web::why(&error))
    }

    pub(super) fn call(&mut self, command: Value) -> Result<Value, String> {
        let id = self.command(command)?;
        let end = Instant::now() + REPLY;
        loop {
            let mut answer = self.next(end.saturating_duration_since(Instant::now()))?;
            if answer["id"] == id {
                return if answer["success"] == true {
                    Ok(answer["result"].take())
                } else {
                    Err(answer["error"]["message"]
                        .as_str()
                        .unwrap_or("Home Assistant refused")
                        .to_owned())
                };
            }
        }
    }
}

fn listed(states: &Value, areas: &Value, devices: &Value, registry: &Value) -> Value {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let areas = list(areas)
        .iter()
        .filter_map(|area| Some((text(&area["area_id"])?, text(&area["name"])?)))
        .collect::<HashMap<_, _>>();
    let devices = list(devices)
        .iter()
        .filter_map(|device| Some((text(&device["id"])?, text(&device["area_id"])?)))
        .collect::<HashMap<_, _>>();
    let placed = list(registry)
        .iter()
        .filter_map(|entry| {
            let area = text(&entry["area_id"])
                .or_else(|| devices.get(entry["device_id"].as_str()?).cloned())?;
            Some((text(&entry["entity_id"])?, areas.get(&area)?.clone()))
        })
        .collect::<HashMap<_, _>>();
    let mut found = list(states)
        .iter()
        .filter_map(|state| {
            let id = state["entity_id"].as_str()?;
            Some(json!({
                "id": id,
                "name": name_of(state),
                "area": placed.get(id),
                "guarded": matches!(domain(id), "lock" | "alarm_control_panel" | "valve")
                    || (domain(id) == "cover" && entities::guarded(state)),
            }))
        })
        .collect::<Vec<_>>();
    found.sort_by_key(|entity| entity["name"].as_str().unwrap_or_default().to_lowercase());
    found.into()
}

fn points(history: &Value) -> Value {
    let values = history[0]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|point| point["state"].as_str()?.parse::<f64>().ok())
        .collect::<Vec<_>>();
    let step = values.len().div_ceil(120).max(1);
    values
        .chunks(step)
        .map(|chunk| chunk.iter().sum::<f64>() / chunk.len() as f64)
        .collect::<Vec<_>>()
        .into()
}

pub struct Home {
    config: Arc<Config>,
    shown: Mutex<BTreeSet<String>>,
    pub states: Mutex<HashMap<String, String>>,
}

impl Home {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            shown: Mutex::default(),
            states: Mutex::default(),
        }
    }

    fn wanted(&self) -> BTreeSet<String> {
        let mut wanted = self.shown.lock().unwrap().clone();
        wanted.extend(followed().home);
        wanted
    }

    pub fn run(&self, hub: &Hub) -> ! {
        let mut wait = Duration::from_secs(5);
        loop {
            self.config.wait_allowed("home");
            hub.wait_for(TOPIC, Duration::from_secs(3_600), |watched| {
                watched || !followed().home.is_empty()
            });
            if !self.config.allows("home") {
                continue;
            }
            if !hub.watched(TOPIC) {
                self.shown.lock().unwrap().clear();
                if followed().home.is_empty() {
                    continue;
                }
            }
            let began = Instant::now();
            let signature = self.signature();
            let done = self.follow(hub);
            self.states.lock().unwrap().clear();
            if let Err(why) = done {
                let state = if self.config.account(SERVICE.id).is_some() {
                    "error"
                } else {
                    "setup"
                };
                hub.publish(TOPIC, &json!({"state": state, "why": why}));
                if began.elapsed() > Duration::from_secs(60) {
                    wait = Duration::from_secs(5);
                }
                let end = Instant::now() + wait;
                while Instant::now() < end && self.signature() == signature {
                    hub.wait_for(TOPIC, Duration::from_secs(3), |_| false);
                }
                wait = (wait * 2).min(Duration::from_secs(60));
            }
        }
    }

    fn signature(&self) -> Option<(String, Option<String>)> {
        let account = self.config.account(SERVICE.id)?;
        Some((account.text("address").to_owned(), account.secret("token")))
    }

    fn follow(&self, hub: &Hub) -> Result<(), String> {
        let signature = self.signature();
        let mut live = Assistant::configured(&self.config)?.live()?;
        live.call(json!({"type": "subscribe_events", "event_type": "state_changed"}))?;
        let mut states = live
            .call(json!({"type": "get_states"}))?
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|state| Some((state["entity_id"].as_str()?.to_owned(), state.clone())))
            .collect::<HashMap<_, _>>();
        let mut shown = BTreeSet::new();
        let mut dirty = true;
        let mut published = Instant::now() - TIGHTEST;
        let mut checked = Instant::now();
        let mut heard = Instant::now();
        let mut pinged = Instant::now();
        loop {
            if !self.config.allows("home") {
                self.shown.lock().unwrap().clear();
                self.states.lock().unwrap().clear();
                return Ok(());
            }
            if !hub.watched(TOPIC) {
                self.shown.lock().unwrap().clear();
                if followed().home.is_empty() {
                    return Ok(());
                }
            }
            let wanted = self.wanted();
            if wanted != shown {
                shown = wanted;
                dirty = true;
            }
            if dirty && published.elapsed() >= TIGHTEST {
                let entities = shown
                    .iter()
                    .map(|id| {
                        let found = states
                            .get(id)
                            .map_or_else(|| json!({"state": "missing"}), entities::reduce);
                        (id.clone(), found)
                    })
                    .collect::<serde_json::Map<_, _>>();
                self.remember(&shown, &states);
                hub.publish(TOPIC, &json!({"state": "ok", "entities": entities}));
                dirty = false;
                published = Instant::now();
            }
            if let Some(mut message) = live.receive(Duration::from_millis(200))? {
                heard = Instant::now();
                if message["type"] == "event" {
                    let mut data = message["event"]["data"].take();
                    let Some(id) = data["entity_id"].as_str().map(str::to_owned) else {
                        continue;
                    };
                    let state = data["new_state"].take();
                    if followed().home.contains(&id)
                        && let Some(now) = state["state"].as_str()
                        && data["old_state"]["state"] != now
                    {
                        tell();
                    }
                    dirty |= shown.contains(&id);
                    if state.is_null() {
                        states.remove(&id);
                    } else {
                        states.insert(id, state);
                    }
                }
            }
            if pinged.elapsed() > HEARTBEAT {
                live.command(json!({"type": "ping"}))?;
                pinged = Instant::now();
            }
            if heard.elapsed() > HEARTBEAT * 3 {
                return Err("Home Assistant stopped answering".to_owned());
            }
            if checked.elapsed() > Duration::from_secs(3) {
                if self.signature() != signature {
                    return Ok(());
                }
                checked = Instant::now();
            }
        }
    }

    fn remember(&self, shown: &BTreeSet<String>, states: &HashMap<String, Value>) {
        *self.states.lock().unwrap() = shown
            .iter()
            .filter_map(|id| Some((id.clone(), states.get(id)?["state"].as_str()?.to_owned())))
            .collect();
    }

    pub fn answer(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        if action == "ha.show" {
            let ids = message["ids"].as_array().into_iter().flatten();
            self.shown
                .lock()
                .unwrap()
                .extend(ids.filter_map(Value::as_str).map(str::to_owned));
            return Ok(Value::Null);
        }
        if action == "ha.entities" && self.config.account(SERVICE.id).is_none() {
            return Ok(json!([]));
        }
        let assistant = Assistant::configured(&self.config)?;
        let entity = message["entity"].as_str().unwrap_or_default();
        let done = |verb: &str, entity: &str| assistant.act(entity, verb, message).map(Value::from);
        match action {
            "ha.toggle" => done("toggle", entity),
            "ha.do" => done(message["do"].as_str().unwrap_or_default(), entity),
            "ha.volume" => done(
                message["channel"].as_str().unwrap_or_default(),
                message["id"].as_str().unwrap_or_default(),
            ),
            "ha.entities" => assistant.entities(),
            "ha.history" => assistant.history(entity),
            "ha.dashboard" => assistant.dashboards(),
            "ha.ask" => assistant.converse(message),
            other => Err(format!("unknown action {other}")),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    pub(in crate::collect::house) fn assistant(port: u16) -> Assistant {
        let config = Config::at(std::env::temp_dir().join(format!("slate-ha-{port}"))).unwrap();
        config
            .update(|settings| {
                settings.services.insert(
                    SERVICE.id.to_owned(),
                    vec![crate::services::Entry {
                        id: "test".to_owned(),
                        values: std::collections::BTreeMap::new(),
                    }],
                );
            })
            .unwrap();
        std::fs::remove_dir_all(config.folder()).unwrap();
        Assistant {
            account: config.account(SERVICE.id).unwrap(),
            address: Address::parse(&format!("127.0.0.1:{port}"), 8123).unwrap(),
            token: "test-token".to_owned(),
        }
    }

    #[test]
    fn a_switch_answers_with_what_home_assistant_says_afterwards() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let mut asked = Vec::new();
            for state in ["off", "", "on"] {
                let mut stream = listener.accept().unwrap().0;
                let mut buffer = [0; 2048];
                let mut request = String::new();
                while !(request.contains("\r\n\r\n")
                    && (request.starts_with("GET") || request.ends_with('}')))
                {
                    let read = stream.read(&mut buffer).unwrap();
                    request.push_str(&String::from_utf8_lossy(&buffer[..read]));
                }
                let body = if state.is_empty() {
                    "[]".to_owned()
                } else {
                    json!({"entity_id": "switch.desk", "state": state, "attributes": {"friendly_name": "Desk"}}).to_string()
                };
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
                asked.push(request);
            }
            asked
        });
        let said = assistant(port).act("switch.desk", "toggle", &json!({}));
        assert_eq!(said.unwrap(), "Desk is on");
        let asked = server.join().unwrap();
        assert!(asked[1].starts_with("POST /api/services/switch/turn_on HTTP/1.1"));
        assert!(asked[1].contains("Authorization: Bearer test-token"));
        assert!(asked[1].ends_with(r#"{"entity_id":"switch.desk"}"#));
    }

    #[test]
    fn a_scene_that_takes_a_while_is_waited_for() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let _ = stream.read(&mut [0; 2048]).unwrap();
            thread::sleep(web::PATIENCE + Duration::from_millis(500));
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]");
        });
        let answer = assistant(port).request("POST", "/api/services/scene/turn_on", None);
        assert_eq!(answer, Ok(json!([])));
    }

    #[test]
    fn without_an_account_there_are_no_entities_to_pick() {
        let folder = std::env::temp_dir().join(format!("slate-home-none-{}", std::process::id()));
        let home = Home::new(Arc::new(Config::at(folder.clone()).unwrap()));
        assert_eq!(home.answer(&json!({"act": "ha.entities"})), Ok(json!([])));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn entities_carry_their_area_from_the_entity_or_its_device() {
        let list = listed(
            &json!([
                {"entity_id": "light.b", "state": "on", "attributes": {"friendly_name": "Bulb"}},
                {"entity_id": "lock.a", "state": "locked", "attributes": {"friendly_name": "Attic"}},
            ]),
            &json!([{"area_id": "k", "name": "Kitchen"}]),
            &json!([{"id": "d", "area_id": "k"}]),
            &json!([{"entity_id": "light.b", "area_id": null, "device_id": "d"}]),
        );
        assert_eq!(
            list[0],
            json!({"id": "lock.a", "name": "Attic", "area": null, "guarded": true})
        );
        assert_eq!(list[1]["area"], "Kitchen");
    }

    #[test]
    fn history_is_thinned_and_words_are_cleaned() {
        let history = json!([(0..300)
            .map(|n| json!({"state": n.to_string()}))
            .collect::<Vec<_>>()]);
        assert_eq!(points(&history).as_array().unwrap().len(), 100);
        assert_eq!(spoken(" turn\n on\tit "), "turn on it");
    }

    #[test]
    fn home_assistant_is_neither_called_nor_reported_while_off() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let folder = std::env::temp_dir().join(format!("slate-home-off-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        config
            .update(|settings| {
                settings.switch("home", false);
                settings.services.insert(
                    SERVICE.id.to_owned(),
                    vec![crate::services::Entry {
                        id: "off-test".to_owned(),
                        values: [("address".to_owned(), address)].into(),
                    }],
                );
            })
            .unwrap();
        let hub = Arc::new(Hub::default());
        hub.watch(1, &json!({"home": 1000}));
        let (watched, watching) = (hub.clone(), Home::new(config));
        std::thread::spawn(move || watching.run(&watched));
        std::thread::sleep(Duration::from_millis(400));
        assert!(listener.accept().is_err());
        assert!(hub.last("home").is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
