use serde_json::{Value, json};
use std::sync::Mutex;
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
        }
    }

    fn address(&self) -> Result<String, String> {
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
        self.agent
            .lock()
            .unwrap()
            .get(url)
            .call()
            .and_then(|mut reply| reply.body_mut().read_json())
            .map_err(unanswered)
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
        let channels = CHANNELS
            .iter()
            .map(|(id, api, name)| {
                let level = level(&levels, api);
                let own = |list: &Value| {
                    list.as_array()
                        .into_iter()
                        .flatten()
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
        self.route(channel, devices[next]["id"].as_str().unwrap_or_default())?;
        Ok(devices[next]["name"].clone())
    }

    fn route(&self, channel: &str, device: &str) -> Result<(), String> {
        let targets: &[&str] = match channel {
            "output" => &OUTPUTS,
            "mic" => &["mic"],
            _ => return Err("unknown Sonar channel".to_owned()),
        };
        let id = encode(device);
        targets
            .iter()
            .try_for_each(|target| self.put(&format!("classicRedirections/{target}/deviceId/{id}")))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let channel = || {
            CHANNELS
                .iter()
                .find(|(id, _, _)| message["channel"] == *id)
                .map(|(_, api, _)| *api)
                .ok_or("unknown Sonar channel")
        };
        let side = message["channel"].as_str().unwrap_or_default();
        match message["act"].as_str().unwrap_or_default() {
            "sonar.volume" => {
                let level = message["value"].as_f64().ok_or("volume needs a value")?;
                self.put(&format!(
                    "volumeSettings/classic/{}/Volume/{:.2}",
                    channel()?,
                    level.clamp(0., 100.) / 100.
                ))
            }
            "sonar.mute" => {
                let channel = channel()?;
                let levels = self.ask("volumeSettings/classic")?;
                let muted = level(&levels, channel)["muted"]
                    .as_bool()
                    .ok_or("Sonar did not say whether it is muted")?;
                self.put(&format!("volumeSettings/classic/{channel}/Mute/{}", !muted))
            }
            "sonar.preset" => {
                let id = message["id"].as_str().ok_or("a preset is needed")?;
                if !id
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
                {
                    return Err("that is not a preset".to_owned());
                }
                self.put(&format!("configs/{id}/select"))
            }
            "sonar.route" => {
                let id = message["id"].as_str().ok_or("a device is needed")?;
                self.route(side, id)
            }
            "sonar.swap" => return self.swap(side),
            other => Err(format!("unknown Sonar action {other}")),
        }
        .map(|()| Value::Null)
    }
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
    devices
        .as_array()
        .into_iter()
        .flatten()
        .filter(|device| device["role"] == "none" && device["dataFlow"] == flow)
        .map(|device| json!({"id": device["id"], "name": device["friendlyName"]}))
        .collect()
}

fn by_channel(routes: &Value) -> serde_json::Map<String, Value> {
    routes
        .as_array()
        .into_iter()
        .flatten()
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
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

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
