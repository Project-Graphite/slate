use crate::wait::until;
use serde_json::{Value, json};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use ureq::Agent;
use ureq::tls::TlsConfig;

const GG: &str = "https://127.0.0.1:6327/subApps";
const CHANNELS: [(&str, &str, &str); 6] = [
    ("master", "master", "Master"),
    ("game", "game", "Game"),
    ("chat", "chatRender", "Chat"),
    ("media", "media", "Media"),
    ("aux", "aux", "Aux"),
    ("mic", "chatCapture", "Mic"),
];
const OUTPUTS: [&str; 4] = ["game", "chat", "media", "aux"];

pub struct Sonar {
    agent: Mutex<Agent>,
    address: Mutex<Option<String>>,
    routes: Mutex<HashMap<u64, String>>,
    reads: AtomicU32,
}

impl Sonar {
    pub fn new() -> Self {
        Self {
            agent: Mutex::new(
                Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(2)))
                    .tls_config(TlsConfig::builder().disable_verification(true).build())
                    .build()
                    .into(),
            ),
            address: Mutex::new(None),
            routes: Mutex::default(),
            reads: AtomicU32::new(0),
        }
    }

    pub fn address(&self) -> Result<String, String> {
        let mut address = self.address.lock().unwrap();
        if let Some(address) = &*address {
            return Ok(address.clone());
        }
        let found = self
            .get(GG)?
            .pointer("/subApps/sonar/metadata/webServerAddress")
            .and_then(Value::as_str)
            .filter(|found| found.starts_with("http://127.0.0.1:"))
            .ok_or("Sonar is not running")?
            .to_owned();
        *address = Some(found.clone());
        Ok(found)
    }

    fn get(&self, url: &str) -> Result<Value, String> {
        serde_json::from_str(&self.fetch(url)?)
            .map_err(|error| format!("Sonar answered something else: {error}"))
    }

    fn fetch(&self, url: &str) -> Result<String, String> {
        self.agent
            .lock()
            .unwrap()
            .get(url)
            .call()
            .and_then(|mut reply| reply.body_mut().read_to_string())
            .map_err(unanswered)
    }

    fn assigned(&self, process: u64) -> Result<String, String> {
        self.fetch(&format!(
            "{}/AudioDeviceRouting/render/{process}",
            self.address()?
        ))
        .inspect_err(|_| self.forget())
    }

    fn ask(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}/{path}", self.address()?);
        self.get(&url).inspect_err(|_| self.forget())
    }

    fn put(&self, path: &str) -> Result<(), String> {
        let url = format!("{}/{path}", self.address()?);
        let sent = self.agent.lock().unwrap().put(&url).send_empty();
        sent.map(|_| ())
            .map_err(unanswered)
            .inspect_err(|_| self.forget())
    }

    fn forget(&self) {
        *self.address.lock().unwrap() = None;
    }

    pub fn state(&self) -> Value {
        self.read().unwrap_or_else(|_| json!({"running": false}))
    }

    fn read(&self) -> Result<Value, String> {
        let levels = self.ask("volumeSettings/classic")?;
        let selected = self.ask("configs/selected")?;
        let presets = self.ask("configs")?;
        let routes = self.ask("classicRedirections")?;
        let devices = self.ask("audioDevices")?;
        let routing = self.ask("audioDeviceRouting")?;
        for (_, session) in apps(&routing) {
            crate::apps::remember_process(
                app_name(session),
                session["processId"].as_u64().unwrap_or_default() as u32,
            );
        }
        let apps = apps_by_channel(&routing, &self.assignments(&routing));
        let channels = CHANNELS
            .iter()
            .map(|(id, api, name)| {
                let level = level(&levels, api);
                let own = |presets: &Value| {
                    list(presets)
                        .filter(|preset| preset["virtualAudioDevice"] == *api)
                        .map(|preset| json!({"id": preset["id"], "name": preset["name"], "favorite": preset["isFavorite"]}))
                        .collect::<Vec<_>>()
                };
                let current = own(&selected).into_iter().next();
                json!({
                    "id": id,
                    "name": name,
                    "volume": (level["volume"].as_f64().unwrap_or_default() * 100.).round(),
                    "muted": level["muted"],
                    "preset": current.as_ref().map(|preset| preset["name"].clone()),
                    "presetId": current.as_ref().map(|preset| preset["id"].clone()),
                    "presets": own(&presets),
                    "takesApps": OUTPUTS.contains(id) && device_of(&routing, api).is_some(),
                    "apps": apps
                        .iter()
                        .filter(|(_, (channel, _))| channel == id)
                        .map(|(name, (_, active))| json!({"name": name, "active": active}))
                        .collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({
            "running": true,
            "channels": channels,
            "outputs": physical(&devices, "render"),
            "inputs": physical(&devices, "capture"),
            "routes": by_channel(&routes),
        }))
    }

    fn swap(&self, channel: &str) -> Result<Value, String> {
        let (flow, leader) = if channel == "mic" {
            ("capture", "mic")
        } else {
            ("render", OUTPUTS[0])
        };
        let devices = physical(&self.ask("audioDevices")?, flow);
        if devices.len() < 2 {
            return Err("Sonar has no other device to swap to".to_owned());
        }
        let routes = by_channel(&self.ask("classicRedirections")?);
        let next = devices
            .iter()
            .position(|device| Some(&device["id"]) == routes.get(leader))
            .map_or(0, |at| (at + 1) % devices.len());
        self.route(channel, devices[next]["id"].as_str().unwrap_or_default())
    }

    fn route(&self, channel: &str, device: &str) -> Result<Value, String> {
        let (targets, flow): (&[&str], _) = match channel {
            "output" => (&OUTPUTS, "render"),
            "mic" => (&["mic"], "capture"),
            _ => return Err("unknown Sonar channel".to_owned()),
        };
        let name = physical(&self.ask("audioDevices")?, flow)
            .into_iter()
            .find(|known| known["id"] == device)
            .map(|known| known["name"].clone())
            .ok_or("That device is gone")?;
        let id = encode(device);
        targets.iter().try_for_each(|target| {
            self.put(&format!("classicRedirections/{target}/deviceId/{id}"))
        })?;
        let routes = by_channel(&self.ask("classicRedirections")?);
        if targets
            .iter()
            .all(|target| routes.get(*target).is_some_and(|now| now == device))
        {
            Ok(name)
        } else {
            Err("Sonar kept the old device".to_owned())
        }
    }

    fn move_app(&self, app: &str, channel: &str) -> Result<Value, String> {
        let (_, role, name) = CHANNELS
            .iter()
            .find(|(id, _, _)| *id == channel && OUTPUTS.contains(id))
            .ok_or("Apps can only be moved to an output channel")?;
        let routing = self.ask("audioDeviceRouting")?;
        let device = device_of(&routing, role)
            .ok_or_else(|| format!("{name} is turned off in SteelSeries GG"))?;
        let processes = apps(&routing)
            .filter(|(_, session)| app_name(session) == app)
            .filter_map(|(_, session)| session["processId"].as_u64())
            .collect::<BTreeSet<_>>();
        if processes.is_empty() {
            return Err(format!("{app} makes no sound now"));
        }
        for process in &processes {
            self.put(&format!(
                "AudioDeviceRouting/render/{}/{process}",
                encode(device)
            ))?;
            if self.assigned(*process)? != device {
                return Err(format!("Sonar left {app} where it was"));
            }
        }
        self.routes.lock().unwrap().clear();
        let moved = until(Duration::from_millis(1_500), || {
            self.ask("audioDeviceRouting").is_ok_and(|routing| {
                apps(&routing)
                    .filter(|(_, session)| app_name(session) == app && session["state"] == "active")
                    .all(|(on, _)| on == *role)
            })
        });
        Ok(if moved {
            format!("{app} plays on {name}")
        } else {
            format!("{app} is set to {name} and moves with its next sound")
        }
        .into())
    }

    fn assignments(&self, routing: &Value) -> HashMap<u64, String> {
        let mut routes = self.routes.lock().unwrap();
        let running = apps(routing)
            .filter_map(|(_, session)| session["processId"].as_u64())
            .collect::<BTreeSet<_>>();
        if self
            .reads
            .fetch_add(1, Ordering::Relaxed)
            .is_multiple_of(20)
        {
            routes.clear();
        }
        routes.retain(|process, _| running.contains(process));
        for process in running {
            if let Entry::Vacant(unknown) = routes.entry(process)
                && let Ok(device) = self.assigned(process)
            {
                unknown.insert(device);
            }
        }
        routes.clone()
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let side = message["channel"].as_str().unwrap_or_default();
        let channel = || {
            CHANNELS
                .iter()
                .find(|(id, _, _)| *id == side)
                .ok_or("unknown Sonar channel")
        };
        let id = |what: &str| message["id"].as_str().ok_or(format!("{what} is needed"));
        match message["act"].as_str().unwrap_or_default() {
            "sonar.volume" => {
                let wanted = message["value"].as_f64().ok_or("volume needs a value")?;
                self.put(&format!(
                    "volumeSettings/classic/{}/Volume/{:.2}",
                    channel()?.1,
                    wanted.clamp(0., 100.) / 100.
                ))
                .map(|()| Value::Null)
            }
            "sonar.mute" => {
                let (_, api, name) = channel()?;
                let muted = || {
                    level(&self.ask("volumeSettings/classic")?, api)["muted"]
                        .as_bool()
                        .ok_or("Sonar did not say whether it is muted".to_owned())
                };
                let wanted = !muted()?;
                self.put(&format!("volumeSettings/classic/{api}/Mute/{wanted}"))?;
                if muted()? != wanted {
                    return Err(format!("Sonar left {name} as it was"));
                }
                Ok(format!("{name} is {}", if wanted { "muted" } else { "on" }).into())
            }
            "sonar.preset" => {
                let id = id("a preset")?;
                if !id
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
                {
                    return Err("that is not a preset".to_owned());
                }
                self.put(&format!("configs/{id}/select"))?;
                list(&self.ask("configs/selected")?)
                    .find(|preset| preset["id"] == id)
                    .map(|preset| preset["name"].clone())
                    .ok_or_else(|| "Sonar kept the old preset".to_owned())
            }
            "sonar.route" => self.route(side, id("a device")?),
            "sonar.swap" => self.swap(side),
            "sonar.move" => self.move_app(id("an app")?, side),
            other => Err(format!("unknown Sonar action {other}")),
        }
    }
}

fn list(of: &Value) -> impl Iterator<Item = &Value> {
    of.as_array().into_iter().flatten()
}

fn app_name(session: &Value) -> &str {
    session["displayName"].as_str().unwrap_or_default()
}

fn apps(routing: &Value) -> impl Iterator<Item = (&str, &Value)> {
    list(routing)
        .filter(|device| device["dataFlow"] == "render")
        .flat_map(|device| {
            let role = device["role"].as_str().unwrap_or_default();
            list(&device["audioSessions"]).map(move |session| (role, session))
        })
        .filter(|(_, session)| {
            session["isSystemSound"] == false
                && session["state"] != "expired"
                && session["processId"] != 0
        })
}

fn device_of<'a>(routing: &'a Value, role: &str) -> Option<&'a str> {
    list(routing)
        .find(|device| device["role"] == role && device["dataFlow"] == "render")?["deviceId"]
        .as_str()
}

fn apps_by_channel(
    routing: &Value,
    assigned: &HashMap<u64, String>,
) -> BTreeMap<String, (&'static str, bool)> {
    let mut found = BTreeMap::<String, (u8, &'static str, bool)>::new();
    for (id, role, _) in CHANNELS.iter().filter(|(id, _, _)| OUTPUTS.contains(id)) {
        let device = device_of(routing, role);
        for (on, session) in apps(routing) {
            let active = session["state"] == "active";
            let wanted = session["processId"]
                .as_u64()
                .and_then(|process| assigned.get(&process))
                .filter(|device| !device.is_empty());
            let certainty = match wanted {
                Some(wanted) if Some(wanted.as_str()) == device => 3,
                _ if on != *role => continue,
                _ => 1 + u8::from(active),
            };
            let known = found
                .entry(app_name(session).to_owned())
                .or_insert((certainty, id, false));
            if certainty > known.0 {
                (known.0, known.1) = (certainty, id);
            }
            known.2 |= active;
        }
    }
    found
        .into_iter()
        .map(|(name, (_, channel, active))| (name, (channel, active)))
        .collect()
}

fn unanswered(error: ureq::Error) -> String {
    format!("Sonar did not answer: {error}")
}

fn level<'a>(levels: &'a Value, channel: &str) -> &'a Value {
    if channel == "master" {
        &levels["masters"]["classic"]
    } else {
        &levels["devices"][channel]["classic"]
    }
}

fn physical(devices: &Value, flow: &str) -> Vec<Value> {
    list(devices)
        .filter(|device| device["role"] == "none" && device["dataFlow"] == flow)
        .map(|device| json!({"id": device["id"], "name": device["friendlyName"]}))
        .collect()
}

fn by_channel(routes: &Value) -> serde_json::Map<String, Value> {
    list(routes)
        .filter_map(|route| Some((route["id"].as_str()?.to_owned(), route["deviceId"].clone())))
        .collect()
}

pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;
    use std::thread;

    #[test]
    fn an_app_belongs_to_the_channel_it_plays_on() {
        let device = |id: &str, role: &str, state: &str| {
            json!({"deviceId": id, "role": role, "dataFlow": "render", "audioSessions": [
                {"displayName": "Discord", "processId": 7, "isSystemSound": false, "state": state}
            ]})
        };
        let on = |routing: Value, assigned: &str| {
            apps_by_channel(&routing, &HashMap::from([(7, assigned.to_owned())]))
                .get("Discord")
                .map(|(channel, _)| *channel)
        };
        let both = json!([
            device("a", "game", "inactive"),
            device("b", "chatRender", "active")
        ]);
        assert_eq!(on(both.clone(), ""), Some("chat"));
        assert_eq!(on(both, "a"), Some("game"));
        assert_eq!(on(json!([device("c", "media", "expired")]), ""), None);
    }

    #[test]
    fn sonar_is_asked_one_thing_at_a_time() {
        static OPEN: AtomicUsize = AtomicUsize::new(0);
        static MOST: AtomicUsize = AtomicUsize::new(0);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let sonar = Sonar::new();
        *sonar.address.lock().unwrap() = Some(format!("http://{}", listener.local_addr().unwrap()));
        thread::spawn(move || {
            for mut socket in listener.incoming().flatten() {
                thread::spawn(move || {
                    let _ = socket.read(&mut [0; 1024]);
                    MOST.fetch_max(OPEN.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(5));
                    OPEN.fetch_sub(1, Ordering::SeqCst);
                    let _ = socket.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    );
                });
            }
        });
        thread::scope(|scope| {
            for _ in 0..12 {
                scope.spawn(|| sonar.put("anything").unwrap());
            }
        });
        assert_eq!(MOST.load(Ordering::SeqCst), 1);
    }
}
