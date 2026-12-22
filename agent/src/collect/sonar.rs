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
    agent: Agent,
    address: Mutex<Option<String>>,
}

impl Sonar {
    pub fn new() -> Self {
        Self {
            agent: Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(2)))
                .tls_config(TlsConfig::builder().disable_verification(true).build())
                .build()
                .into(),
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
            .get(url)
            .call()
            .and_then(|mut reply| reply.body_mut().read_json())
            .map_err(|error| error.to_string())
    }

    fn ask(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}/{path}", self.address()?);
        self.get(&url).inspect_err(|_| self.forget())
    }

    fn put(&self, path: &str) -> Result<(), String> {
        let url = format!("{}/{path}", self.address()?);
        self.agent
            .put(&url)
            .send_empty()
            .map(|_| ())
            .map_err(|error| error.to_string())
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
                let level = if *api == "master" {
                    &levels["masters"]["classic"]
                } else {
                    &levels["devices"][api]["classic"]
                };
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
        let physical = |flow: &str| {
            devices
                .as_array()
                .into_iter()
                .flatten()
                .filter(|device| device["role"] == "none" && device["dataFlow"] == flow)
                .map(|device| json!({"id": device["id"], "name": device["friendlyName"]}))
                .collect::<Vec<_>>()
        };
        let routes = routes
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|route| Some((route["id"].as_str()?.to_owned(), route["deviceId"].clone())))
            .collect::<serde_json::Map<_, _>>();
        Ok(json!({
            "running": true,
            "channels": channels,
            "outputs": physical("render"),
            "inputs": physical("capture"),
            "routes": routes,
        }))
    }

    pub fn act(&self, message: &Value) -> Result<(), String> {
        let channel = || {
            CHANNELS
                .iter()
                .find(|(id, _, _)| message["channel"] == *id)
                .map(|(_, api, _)| *api)
                .ok_or("unknown Sonar channel")
        };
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
                let muted = message["value"].as_bool().ok_or("mute needs on or off")?;
                self.put(&format!(
                    "volumeSettings/classic/{}/Mute/{muted}",
                    channel()?
                ))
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
                let id = encode(message["id"].as_str().ok_or("a device is needed")?);
                let targets: &[&str] = match message["channel"].as_str() {
                    Some("output") => &OUTPUTS,
                    Some("mic") => &["mic"],
                    Some(one) => OUTPUTS
                        .iter()
                        .position(|channel| *channel == one)
                        .map(|at| &OUTPUTS[at..=at])
                        .ok_or("unknown Sonar channel")?,
                    None => return Err("a channel is needed".to_owned()),
                };
                targets.iter().try_for_each(|channel| {
                    self.put(&format!("classicRedirections/{channel}/deviceId/{id}"))
                })
            }
            other => Err(format!("unknown Sonar action {other}")),
        }
    }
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
