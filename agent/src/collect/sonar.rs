use crate::apps;
use crate::collect::policy::Policy;
use crate::collect::sensors::abilities::{self, under};
use crate::wait::until;
use serde_json::{Value, json};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use ureq::Agent;
use ureq::tls::TlsConfig;

const GG: &str = "127.0.0.1:6327";
const PLACES: &str = r"SteelSeries\SteelSeries Engine 3\coreProps.json";
const SHORTCUT: &str =
    r"Microsoft\Windows\Start Menu\Programs\SteelSeries\SteelSeries GG\SteelSeries GG.lnk";
const CHANNELS: [(&str, &str, &str); 6] = [
    ("master", "master", "Master"),
    ("game", "game", "Game"),
    ("chat", "chatRender", "Chat"),
    ("media", "media", "Media"),
    ("aux", "aux", "Aux"),
    ("mic", "chatCapture", "Mic"),
];
const OUTPUTS: [&str; 4] = ["game", "chat", "media", "aux"];
const EVERY_LIST: [&str; 2] = ["game", "chatCapture"];
const MIXES: [&str; 2] = ["streaming", "monitoring"];
const PRESET_AGE: Duration = Duration::from_secs(300);
const LISTS_AGE: Duration = Duration::from_secs(30);
const SELECTED_AGE: Duration = Duration::from_secs(5);
const MODE_AGE: Duration = Duration::from_secs(5);
const MOST_FOUND: usize = 80;
const MOST_FAVORITES: usize = 9;

struct Solo {
    channel: &'static str,
    before: Vec<(&'static str, bool)>,
}

type Kept = Mutex<Option<(Instant, Value)>>;

pub struct Sonar {
    agent: Mutex<Agent>,
    writer: Mutex<Agent>,
    address: Mutex<Option<String>>,
    routes: Mutex<HashMap<u64, String>>,
    reads: AtomicU32,
    missed: AtomicBool,
    presets: Mutex<(Option<Instant>, Vec<Value>)>,
    last_mode: Kept,
    lists: Kept,
    chosen: Kept,
    solo: Mutex<Option<Solo>>,
}

impl Sonar {
    pub fn new() -> Self {
        let agent = || {
            Mutex::new(
                Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(2)))
                    .tls_config(TlsConfig::builder().disable_verification(true).build())
                    .build()
                    .into(),
            )
        };
        Self {
            agent: agent(),
            writer: agent(),
            address: Mutex::new(None),
            routes: Mutex::default(),
            reads: AtomicU32::new(0),
            missed: AtomicBool::new(true),
            presets: Mutex::default(),
            last_mode: Mutex::default(),
            lists: Mutex::default(),
            chosen: Mutex::default(),
            solo: Mutex::default(),
        }
    }

    pub fn address(&self) -> Result<String, String> {
        let mut address = self.address.lock().unwrap();
        if let Some(address) = &*address {
            return Ok(address.clone());
        }
        let found = self
            .get(&gg())?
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
            .map_err(|error| format!("Unexpected response from Sonar: {error}"))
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
        let device = self
            .fetch(&format!(
                "{}/AudioDeviceRouting/render/{process}",
                self.address()?
            ))
            .inspect_err(|_| self.forget())?;
        if !device.is_empty() {
            return Ok(device);
        }
        Ok(Policy::new()
            .ok()
            .and_then(|policy| policy.output(process as u32))
            .unwrap_or_default())
    }

    fn ask(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}/{path}", self.address()?);
        self.get(&url).inspect_err(|_| self.forget())
    }

    fn put(&self, path: &str) -> Result<(), String> {
        let url = format!("{}/{path}", self.address()?);
        let sent = self.writer.lock().unwrap().put(&url).send_empty();
        self.sent(sent)
    }

    fn post(&self, path: &str) -> Result<(), String> {
        let url = format!("{}/{path}", self.address()?);
        let sent = self.writer.lock().unwrap().post(&url).send_empty();
        self.sent(sent)
    }

    fn save(&self, config: &Value) -> Result<(), String> {
        let url = format!("{}/configs", self.address()?);
        let sent = self.writer.lock().unwrap().put(&url).send_json(config);
        *self.chosen.lock().unwrap() = None;
        self.sent(sent)
    }

    fn sent<T>(&self, sent: Result<T, ureq::Error>) -> Result<(), String> {
        sent.map(|_| ())
            .map_err(unanswered)
            .inspect_err(|_| self.forget())
    }

    fn forget(&self) {
        *self.address.lock().unwrap() = None;
    }

    pub fn state(&self) -> Option<Value> {
        match self.read() {
            Ok(state) => {
                self.missed.store(false, Ordering::Relaxed);
                Some(state)
            }
            Err(_) => self.missed.swap(true, Ordering::Relaxed).then(|| {
                let (why, fix) = self.missing();
                json!({"running": false, "why": why, "fix": fix})
            }),
        }
    }

    pub fn missing(&self) -> (&'static str, Value) {
        let open = under("ProgramData", SHORTCUT)
            .then(|| json!({"title": "Open SteelSeries GG", "act": "sonar.open"}));
        if !abilities::sonar_found() {
            ("SteelSeries GG is not installed on this PC", Value::Null)
        } else if self.fetch(&gg()).is_ok() {
            ("Sonar is off in SteelSeries GG", open.into())
        } else {
            ("SteelSeries GG is closed", open.into())
        }
    }

    fn recent(&self, kept: &Kept, age: Duration, path: &str) -> Result<Value, String> {
        let mut kept = kept.lock().unwrap();
        if let Some((at, value)) = &*kept
            && at.elapsed() < age
        {
            return Ok(value.clone());
        }
        Ok(kept.insert((Instant::now(), self.ask(path)?)).1.clone())
    }

    fn mode(&self) -> Result<String, String> {
        let mode = self.ask("mode")?;
        *self.last_mode.lock().unwrap() = Some((Instant::now(), mode.clone()));
        named_mode(&mode)
    }

    fn levels(&self, mode: &str) -> Result<Value, String> {
        self.ask(if mode == "stream" {
            "volumeSettings/streamer"
        } else {
            "volumeSettings/classic"
        })
    }

    fn devices(&self, flow: &str, lists: &[&str]) -> Result<Vec<Value>, String> {
        Ok(physical(
            &self.ask("audioDevices")?,
            &excluded(&self.ask("fallbackSettings/lists")?, lists),
            flow,
        ))
    }

    fn routing(&self) -> Result<Value, String> {
        self.ask("audioDeviceRouting").map(named)
    }

    fn presets(&self, selected: &Value) -> Result<Vec<Value>, String> {
        let mut cache = self.presets.lock().unwrap();
        let known = list(selected).all(|chosen| {
            cache
                .1
                .iter()
                .any(|preset| preset["id"] == chosen["id"] && preset["name"] == chosen["name"])
        });
        if cache.0.is_none_or(|at| at.elapsed() >= PRESET_AGE) || !known {
            cache.1 = list(&self.ask("configs")?)
                .map(|preset| {
                    json!({
                        "id": preset["id"],
                        "name": preset["name"],
                        "favorite": preset["isFavorite"],
                        "position": preset["favoritePosition"],
                        "on": preset["virtualAudioDevice"],
                    })
                })
                .collect();
            cache.1.sort_by_key(|preset| preset["position"].as_i64());
            cache.0 = Some(Instant::now());
        }
        Ok(cache.1.clone())
    }

    fn read(&self) -> Result<Value, String> {
        let mode = self.mode()?;
        let levels = self.levels(&mode)?;
        let selected = self.recent(&self.chosen, SELECTED_AGE, "configs/selected")?;
        let presets = self.presets(&selected)?;
        let routes = self.ask("classicRedirections")?;
        let devices = self.ask("audioDevices")?;
        let known = self.recent(&self.lists, LISTS_AGE, "fallbackSettings/lists")?;
        let excluded = excluded(&known, &EVERY_LIST);
        let routing = self.routing()?;
        let mix = self.ask("v1/chatMix")?;
        let linked = self.ask("linkAll/isRenderLinkAllEnabled")?;
        let streaming = (mode == "stream")
            .then(|| {
                Ok::<_, String>((
                    self.ask("streamRedirections")?,
                    self.ask("streamRedirections/isStreamMonitoringEnabled")?,
                ))
            })
            .transpose()?;
        let apps = apps_by_channel(&routing, &self.assignments(&routing));
        let channels = CHANNELS
            .iter()
            .map(|(id, api, name)| {
                let heard = level(&levels, api, &mode, None);
                let current = list(&selected).find(|preset| preset["virtualAudioDevice"] == *api);
                let mixes = streaming.as_ref().map(|(streams, _)| {
                    MIXES
                        .iter()
                        .map(|mix| {
                            let level = level(&levels, api, &mode, Some(mix));
                            let sent = stream(streams, mix).and_then(|stream| {
                                list(&stream["status"]).find(|status| status["role"] == *api)
                            });
                            (
                                (*mix).to_owned(),
                                json!({
                                    "volume": percent(level),
                                    "muted": level["muted"],
                                    "on": sent.map(|status| status["isEnabled"].clone()),
                                }),
                            )
                        })
                        .collect::<serde_json::Map<_, _>>()
                });
                json!({
                    "id": id,
                    "name": name,
                    "volume": percent(heard),
                    "muted": heard["muted"],
                    "mixes": mixes,
                    "preset": current.map(|preset| preset["name"].clone()),
                    "presetId": current.map(|preset| preset["id"].clone()),
                    "presets": presets
                        .iter()
                        .filter(|preset| preset["on"] == *api)
                        .filter(|preset| preset["favorite"] == true || current.is_some_and(|current| current["id"] == preset["id"]))
                        .map(|preset| json!({"id": preset["id"], "name": preset["name"], "favorite": preset["favorite"]}))
                        .collect::<Vec<_>>(),
                    "effects": current.map(|preset| effects(&preset["data"])),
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
            "mode": mode,
            "mix": {"balance": mix["balance"], "enabled": mix["state"] == "enabled"},
            "linked": linked,
            "solo": self.solo.lock().unwrap().as_ref().map(|solo| solo.channel),
            "monitoring": streaming.as_ref().map(|(_, monitoring)| monitoring.clone()),
            "streams": streaming.as_ref().map(|(streams, _)| list(streams)
                .filter_map(|stream| Some((stream["streamRedirectionId"].as_str()?.to_owned(), stream["deviceId"].clone())))
                .collect::<serde_json::Map<_, _>>()),
            "channels": channels,
            "outputs": physical(&devices, &excluded, "render"),
            "inputs": physical(&devices, &excluded, "capture"),
            "routes": by_channel(&routes),
        }))
    }

    fn swap(&self, channel: &str) -> Result<Value, String> {
        let (flow, leader) = match channel {
            "mic" => ("capture", "mic"),
            "output" => ("render", OUTPUTS[0]),
            one => ("render", one),
        };
        let devices = self.devices(flow, &[found(leader)?.1])?;
        let monitored = flow == "render" && self.mode()? == "stream";
        let routes = if monitored {
            let heard = stream(&self.ask("streamRedirections")?, MIXES[1])
                .map(|stream| stream["deviceId"].clone());
            heard
                .map(|device| (leader.to_owned(), device))
                .into_iter()
                .collect()
        } else {
            by_channel(&self.ask("classicRedirections")?)
        };
        let after = devices
            .iter()
            .position(|device| Some(&device["id"]) == routes.get(leader))
            .map_or(0, |at| at + 1);
        let next = devices
            .iter()
            .cycle()
            .skip(after)
            .take(devices.len())
            .find(|device| device["excluded"] == false && Some(&device["id"]) != routes.get(leader))
            .ok_or_else(|| {
                let others = devices
                    .iter()
                    .filter(|device| Some(&device["id"]) != routes.get(leader))
                    .filter_map(|device| device["name"].as_str())
                    .collect::<Vec<_>>();
                if others.is_empty() {
                    format!(
                        "There is no other {}",
                        if flow == "capture" {
                            "microphone"
                        } else {
                            "output"
                        }
                    )
                } else {
                    format!(
                        "Sonar excludes {}. Allow one in SteelSeries GG",
                        others.join(", ")
                    )
                }
            })?;
        let next = next["id"].as_str().unwrap_or_default();
        if monitored {
            self.route_stream(MIXES[1], next)
        } else {
            self.route(channel, next)
        }
    }

    fn device(&self, flow: &str, id: &str) -> Result<String, String> {
        self.devices(flow, &EVERY_LIST)?
            .iter()
            .find(|known| known["id"] == id)
            .and_then(|known| known["name"].as_str())
            .map(str::to_owned)
            .ok_or_else(|| "That device is no longer available".to_owned())
    }

    fn route(&self, channel: &str, device: &str) -> Result<Value, String> {
        let (targets, flow, label): (Vec<&str>, _, _) = match channel {
            "output" => (OUTPUTS.to_vec(), "render", "Output"),
            "mic" => (vec!["mic"], "capture", "Microphone"),
            one => {
                let (id, _, name) = found(one)
                    .ok()
                    .filter(|(id, _, _)| OUTPUTS.contains(id))
                    .ok_or("unknown Sonar channel")?;
                (vec![id], "render", *name)
            }
        };
        let name = self.device(flow, device)?;
        if targets.len() == 1 && flow == "render" {
            self.put("linkAll/unlink")?;
        }
        let id = encode(device);
        targets.iter().try_for_each(|target| {
            self.put(&format!("classicRedirections/{target}/deviceId/{id}"))
        })?;
        let routes = by_channel(&self.ask("classicRedirections")?);
        if targets
            .iter()
            .all(|target| routes.get(*target).is_some_and(|now| now == device))
        {
            Ok(format!("{label} is {name}").into())
        } else {
            Err("Sonar could not switch devices".to_owned())
        }
    }

    fn route_stream(&self, mix: &str, device: &str) -> Result<Value, String> {
        let mix = named_mix(mix)?;
        let name = self.device("render", device)?;
        self.put(&format!(
            "streamRedirections/{mix}/deviceId/{}",
            encode(device)
        ))?;
        if stream(&self.ask("streamRedirections")?, mix)
            .is_some_and(|stream| stream["deviceId"] == device)
        {
            Ok(format!("The {mix} mix is {name}").into())
        } else {
            Err("Sonar could not switch devices".to_owned())
        }
    }

    fn set_volume(
        &self,
        api: &str,
        mode: &str,
        mix: Option<&str>,
        value: f64,
    ) -> Result<(), String> {
        self.put(&format!(
            "{}/{:.2}",
            level_path(api, mode, mix, false),
            value.clamp(0., 100.) / 100.
        ))
    }

    fn set_muted(
        &self,
        api: &str,
        mode: &str,
        mix: Option<&str>,
        muted: bool,
    ) -> Result<(), String> {
        self.put(&format!("{}/{muted}", level_path(api, mode, mix, true)))
    }

    fn muted(&self, api: &str, mode: &str, mix: Option<&str>) -> Result<bool, String> {
        level(&self.levels(mode)?, api, mode, mix)["muted"]
            .as_bool()
            .ok_or_else(|| "Sonar did not say whether it is muted".to_owned())
    }

    fn solo(&self, channel: &str) -> Result<Value, String> {
        let (id, api, name) = found(channel)?;
        if !OUTPUTS.contains(id) {
            return Err("Only output channels support solo mode".to_owned());
        }
        let mode = self.mode()?;
        let mut solo = self.solo.lock().unwrap();
        let before = solo.take();
        if let Some(solo) = &before {
            solo.before
                .iter()
                .try_for_each(|(api, muted)| self.set_muted(api, &mode, None, *muted))?;
        }
        if before.is_some_and(|before| before.channel == *id) {
            return Ok("Restored previous mute settings".into());
        }
        let others = CHANNELS
            .iter()
            .filter(|(other, _, _)| OUTPUTS.contains(other));
        let mut changed = Vec::new();
        for (other, other_api, _) in others {
            let was = self.muted(other_api, &mode, None)?;
            let wanted = other != id;
            if was != wanted {
                self.set_muted(other_api, &mode, None, wanted)?;
                changed.push((*other_api, was));
            }
        }
        *solo = Some(Solo {
            channel: id,
            before: changed,
        });
        if self.muted(api, &mode, None)? {
            Err(format!("Sonar left {name} muted"))
        } else {
            Ok(format!("Only {name} plays").into())
        }
    }

    fn chat_mix(&self, message: &Value) -> Result<Value, String> {
        let balance_to =
            |balance: f64| self.put(&format!("v1/chatMix?balance={:.2}", balance.clamp(-1., 1.)));
        let now = self.ask("v1/chatMix")?;
        if now["state"] != "enabled" {
            return Err("Chat mix is off in SteelSeries GG".to_owned());
        }
        let Some(by) = message["by"].as_f64() else {
            balance_to(message["value"].as_f64().ok_or("chat mix needs a value")? / 100.)?;
            return Ok(Value::Null);
        };
        balance_to(now["balance"].as_f64().unwrap_or_default() + by / 100.)?;
        let balance = self.ask("v1/chatMix")?["balance"]
            .as_f64()
            .unwrap_or_default();
        Ok(match (balance * 100.).round() as i64 {
            0 => "Chat mix is centred".to_owned(),
            chat if chat > 0 => format!("Chat mix is {chat}% to chat"),
            game => format!("Chat mix is {}% to game", -game),
        }
        .into())
    }

    fn selected(&self, api: &str) -> Result<Value, String> {
        list(&self.ask("configs/selected")?)
            .find(|preset| preset["virtualAudioDevice"] == api)
            .cloned()
            .ok_or_else(|| "Sonar has no preset on that channel".to_owned())
    }

    fn change(&self, channel: &str, patch: &Value) -> Result<Value, String> {
        let (_, api, name) = found(channel)?;
        let mut preset = self.selected(api)?;
        merge(&mut preset["data"], patch, "")?;
        self.save(&preset)?;
        if holds(&self.selected(api)?["data"], patch) {
            Ok(format!("{name} is updated").into())
        } else {
            Err(format!("Sonar could not update {name}"))
        }
    }

    fn reset(&self, channel: &str) -> Result<Value, String> {
        let (_, api, name) = found(channel)?;
        let mut preset = self.selected(api)?;
        let original = preset["defaultData"].clone();
        if !original.is_object() {
            return Err("No default settings available for this preset".to_owned());
        }
        preset["data"] = original.clone();
        self.save(&preset)?;
        if holds(&self.selected(api)?["data"], &original) {
            Ok(format!("Restored default settings for {name}").into())
        } else {
            Err(format!("Sonar could not update {name}"))
        }
    }

    fn favorites(&self) -> Result<Value, String> {
        self.presets.lock().unwrap().0 = None;
        let presets = self.presets(&Value::Null)?;
        Ok(CHANNELS
            .iter()
            .flat_map(|(_, api, name)| {
                presets
                    .iter()
                    .filter(move |preset| preset["on"] == *api && preset["favorite"] == true)
                    .map(move |preset| json!({"id": preset["id"], "name": format!("{name}: {}", preset["name"].as_str().unwrap_or_default())}))
            })
            .collect())
    }

    fn search(&self, channel: &str, query: &str) -> Result<Value, String> {
        let (_, api, _) = found(channel)?;
        let query = query.to_lowercase();
        let mut matching = self
            .presets(&Value::Null)?
            .into_iter()
            .filter(|preset| preset["on"] == *api)
            .filter(|preset| {
                preset["name"]
                    .as_str()
                    .is_some_and(|name| name.to_lowercase().contains(&query))
            })
            .collect::<Vec<_>>();
        matching.sort_by_key(|preset| {
            (
                preset["favorite"] != true,
                preset["name"].as_str().map(str::to_lowercase),
            )
        });
        Ok(matching
            .into_iter()
            .take(MOST_FOUND)
            .map(|preset| json!({"id": preset["id"], "name": preset["name"], "favorite": preset["favorite"]}))
            .collect())
    }

    fn favorite(&self, id: &str) -> Result<Value, String> {
        let find = || {
            self.presets.lock().unwrap().0 = None;
            let presets = self.presets(&Value::Null)?;
            let preset = presets
                .iter()
                .find(|preset| preset["id"] == id)
                .cloned()
                .ok_or("That preset is no longer available")?;
            let taken = presets
                .iter()
                .filter(|other| other["on"] == preset["on"] && other["favorite"] == true)
                .count();
            Ok::<_, String>((preset, taken))
        };
        let (preset, taken) = find()?;
        let wanted = preset["favorite"] != true;
        if wanted && taken >= MOST_FAVORITES {
            return Err(format!(
                "Sonar keeps {MOST_FAVORITES} favourites per channel. Remove one first"
            ));
        }
        self.post(&format!("configs/{id}/isFavorite/{wanted}"))?;
        let (now, _) = find()?;
        let name = now["name"].as_str().unwrap_or_default();
        match (now["favorite"] == true, wanted) {
            (true, true) => Ok(format!("{name} is a favourite").into()),
            (false, false) => Ok(format!("{name} is no longer a favourite").into()),
            _ => Err(format!("Sonar could not update {name}")),
        }
    }

    fn enable(&self, channel: &str, on: bool) -> Result<Value, String> {
        let (id, api, name) = found(channel)?;
        if !matches!(*id, "media" | "aux") {
            return Err("Only Media and Aux can be turned on or off".to_owned());
        }
        self.put(&format!("AudioInitialization/{api}/isEnabled/{on}"))?;
        let word = if on { "on" } else { "off" };
        if until(Duration::from_secs(6), || {
            self.routing()
                .is_ok_and(|routing| device_of(&routing, api).is_some() == on)
        }) {
            Ok(format!("{name} is {word}").into())
        } else {
            Err(format!(
                "Sonar did not turn {name} {word}. Do it in SteelSeries GG"
            ))
        }
    }

    fn switch_mode(&self, mode: &str) -> Result<Value, String> {
        if !matches!(mode, "classic" | "stream") {
            return Err("unknown Sonar mode".to_owned());
        }
        let alone = self.solo.lock().unwrap().as_ref().map(|solo| solo.channel);
        if let Some(channel) = alone {
            self.solo(channel)?;
        }
        self.put(&format!("mode/{mode}"))?;
        if !until(Duration::from_secs(5), || {
            self.mode().is_ok_and(|now| now == mode)
        }) {
            return Err("Sonar could not switch modes".to_owned());
        }
        Ok(if mode == "stream" {
            "Streamer mode is on"
        } else {
            "Streamer mode is off"
        }
        .into())
    }

    fn monitor(&self, on: bool) -> Result<Value, String> {
        self.put(&format!(
            "streamRedirections/isStreamMonitoringEnabled/{on}"
        ))?;
        if self.ask("streamRedirections/isStreamMonitoringEnabled")? != on {
            return Err("Sonar could not change stream monitoring".to_owned());
        }
        Ok(format!("Stream monitoring is {}", if on { "on" } else { "off" }).into())
    }

    fn send_to_stream(&self, channel: &str, mix: &str, on: bool) -> Result<Value, String> {
        let (_, api, name) = found(channel)?;
        let mix = named_mix(mix)?;
        self.put(&format!(
            "streamRedirections/{mix}/redirections/{api}/isEnabled/{on}"
        ))?;
        let streams = self.ask("streamRedirections")?;
        let now = stream(&streams, mix)
            .and_then(|stream| list(&stream["status"]).find(|status| status["role"] == *api));
        if now.is_none_or(|status| status["isEnabled"] != on) {
            return Err(format!("Sonar could not update {name}"));
        }
        Ok(format!(
            "{name} is {} the {mix} mix",
            if on { "in" } else { "out of" }
        )
        .into())
    }

    fn move_app(&self, app: &str, channel: &str) -> Result<Value, String> {
        let (_, role, name) = CHANNELS
            .iter()
            .find(|(id, _, _)| *id == channel && OUTPUTS.contains(id))
            .ok_or("Apps can only be moved to an output channel")?;
        let routing = self.routing()?;
        let device = device_of(&routing, role)
            .ok_or_else(|| format!("{name} is turned off in SteelSeries GG"))?;
        let processes = apps(&routing)
            .filter(|(_, session)| app_name(session) == app)
            .filter_map(|(_, session)| session["processId"].as_u64())
            .collect::<BTreeSet<_>>();
        if processes.is_empty() {
            return Err(format!("No audio from {app} right now"));
        }
        for process in &processes {
            self.put(&format!(
                "AudioDeviceRouting/render/{}/{process}",
                encode(device)
            ))?;
            if self.assigned(*process)? != device {
                Policy::new()
                    .and_then(|policy| policy.set_output(*process as u32, device))
                    .map_err(|error| error.message())?;
                if self.assigned(*process)? != device {
                    return Err(format!("Could not move {app} to another channel"));
                }
            }
        }
        self.routes.lock().unwrap().clear();
        let moved = until(Duration::from_millis(1_500), || {
            self.routing().is_ok_and(|routing| {
                apps(&routing)
                    .filter(|(_, session)| app_name(session) == app && session["state"] == "active")
                    .all(|(on, _)| on == *role)
            })
        });
        Ok(if moved {
            format!("{app} plays on {name}")
        } else {
            format!("{app} will switch to {name} when it next plays audio")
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
        let id = |what: &str| message["id"].as_str().ok_or(format!("{what} is needed"));
        let preset = || {
            id("a preset").and_then(|id| {
                id.bytes()
                    .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
                    .then_some(id)
                    .ok_or_else(|| "that is not a preset".to_owned())
            })
        };
        let on = || {
            message["on"]
                .as_bool()
                .ok_or("on or off is needed".to_owned())
        };
        let mix = || message["mix"].as_str().map(named_mix).transpose();
        match message["act"].as_str().unwrap_or_default() {
            "sonar.open" => {
                let shortcut = program_data().join(SHORTCUT);
                apps::execute(&shortcut.to_string_lossy())?;
                Ok("SteelSeries GG is opening".into())
            }
            "sonar.volume" => {
                let wanted = message["value"].as_f64().ok_or("volume needs a value")?;
                let last = self.last_mode.lock().unwrap().clone();
                let mode = match last.filter(|(at, _)| at.elapsed() < MODE_AGE) {
                    Some((_, mode)) => named_mode(&mode)?,
                    None => self.mode()?,
                };
                self.set_volume(found(side)?.1, &mode, mix()?, wanted)
                    .map(|()| Value::Null)
            }
            "sonar.step" => {
                let by = message["by"].as_f64().ok_or("a step is needed")?;
                let (_, api, name) = found(side)?;
                let (mode, mix) = (self.mode()?, mix()?);
                let now = || {
                    self.levels(&mode)
                        .map(|levels| percent(level(&levels, api, &mode, mix)))
                };
                let wanted = (now()? + by).clamp(0., 100.);
                self.set_volume(api, &mode, mix, wanted)?;
                let got = now()?;
                if (got - wanted).abs() > 1. {
                    return Err(format!("Sonar left {name} at {got}%"));
                }
                Ok(format!("{name} is at {got}%").into())
            }
            "sonar.mute" => {
                let (_, api, name) = found(side)?;
                let (mode, mix) = (self.mode()?, mix()?);
                let wanted = match message["on"].as_bool() {
                    Some(on) => on,
                    None => !self.muted(api, &mode, mix)?,
                };
                let mixes = if mode == "stream" && mix.is_none() && *api == "chatCapture" {
                    MIXES.map(Some).to_vec()
                } else {
                    vec![mix]
                };
                for mix in mixes {
                    self.set_muted(api, &mode, mix, wanted)?;
                    if self.muted(api, &mode, mix)? != wanted {
                        return Err(format!("Sonar could not update {name}"));
                    }
                }
                Ok(format!("{name} is {}", if wanted { "muted" } else { "on" }).into())
            }
            "sonar.solo" => self.solo(side),
            "sonar.mix" => self.chat_mix(message),
            "sonar.preset" => {
                let id = preset()?;
                self.put(&format!("configs/{id}/select"))?;
                *self.chosen.lock().unwrap() = None;
                list(&self.ask("configs/selected")?)
                    .find(|preset| preset["id"] == id)
                    .map(|preset| preset["name"].clone())
                    .ok_or_else(|| "Sonar could not switch presets".to_owned())
            }
            "sonar.presets" => self.search(side, message["query"].as_str().unwrap_or_default()),
            "sonar.favorite" => self.favorite(preset()?),
            "sonar.favorites" => self.favorites(),
            "sonar.effect" => self.change(side, &message["set"]),
            "sonar.reset" => self.reset(side),
            "sonar.route" => match message["mix"].as_str() {
                Some(mix) => self.route_stream(mix, id("a device")?),
                None => self.route(side, id("a device")?),
            },
            "sonar.swap" => self.swap(side),
            "sonar.move" => self.move_app(id("an app")?, side),
            "sonar.enable" => self.enable(side, on()?),
            "sonar.mode" => self.switch_mode(id("a mode")?),
            "sonar.monitor" => self.monitor(on()?),
            "sonar.stream" => {
                self.send_to_stream(side, message["mix"].as_str().unwrap_or_default(), on()?)
            }
            other => Err(format!("unknown Sonar action {other}")),
        }
    }
}

fn found(channel: &str) -> Result<&'static (&'static str, &'static str, &'static str), String> {
    CHANNELS
        .iter()
        .find(|(id, _, _)| *id == channel)
        .ok_or_else(|| "unknown Sonar channel".to_owned())
}

fn named_mode(mode: &Value) -> Result<String, String> {
    mode.as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Sonar did not report its mode".to_owned())
}

fn named_mix(mix: &str) -> Result<&'static str, String> {
    MIXES
        .into_iter()
        .find(|known| *known == mix)
        .ok_or_else(|| "unknown stream mix".to_owned())
}

fn stream<'a>(streams: &'a Value, mix: &str) -> Option<&'a Value> {
    list(streams).find(|stream| stream["streamRedirectionId"] == mix)
}

fn named(mut routing: Value) -> Value {
    crate::collect::audio::prepare();
    for device in routing.as_array_mut().into_iter().flatten() {
        for session in device["audioSessions"].as_array_mut().into_iter().flatten() {
            let process = session["processId"].as_u64().unwrap_or_default() as u32;
            if process != 0
                && let Some(path) = crate::collect::audio::process_path(process)
            {
                let name = crate::apps::title(&path);
                crate::apps::remember_program(&name, &path);
                session["displayName"] = name.into();
            }
        }
    }
    routing
}

fn effects(data: &Value) -> Value {
    let mut data = data.clone();
    if let Some(data) = data.as_object_mut() {
        data.remove("virtualSurroundChannels");
    }
    data
}

fn limits(parent: &str, key: &str) -> (f64, f64) {
    match (parent, key) {
        (_, "gain" | "generalGain") => (-12., 12.),
        (_, "frequency") => (20., 20_000.),
        (_, "qFactor") => (0.2, 10.),
        ("bassBoostState" | "trebleBoostState" | "voiceClarityState", "value") => (-12., 12.),
        ("noiseGateState", "value") => (-60., -10.),
        _ => (0., 1.),
    }
}

fn merge(into: &mut Value, patch: &Value, parent: &str) -> Result<(), String> {
    let patch = patch
        .as_object()
        .filter(|patch| !patch.is_empty())
        .ok_or("nothing to change")?;
    for (key, wanted) in patch {
        let now = into
            .get_mut(key)
            .ok_or_else(|| format!("That preset has no {key}"))?;
        if wanted.is_object() {
            merge(now, wanted, key)?;
            continue;
        }
        let fits = match (&*now, wanted) {
            (Value::Bool(_), Value::Bool(_)) | (Value::String(_), Value::String(_)) => true,
            (Value::Number(_), Value::Number(number)) => {
                let (least, most) = limits(parent, key);
                number
                    .as_f64()
                    .is_some_and(|number| (least..=most).contains(&number))
            }
            _ => false,
        };
        if !fits {
            return Err(format!("{key} cannot be {wanted}"));
        }
        *now = wanted.clone();
    }
    Ok(())
}

fn holds(now: &Value, wanted: &Value) -> bool {
    match wanted {
        Value::Object(wanted) => wanted.iter().all(|(key, value)| holds(&now[key], value)),
        Value::Number(number) => now
            .as_f64()
            .zip(number.as_f64())
            .is_some_and(|(now, wanted)| (now - wanted).abs() < 0.01),
        _ => now == wanted,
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

fn program_data() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default())
}

fn gg() -> String {
    let told = std::fs::read(program_data().join(PLACES))
        .ok()
        .and_then(|bytes| served_at(&bytes));
    format!("https://{}/subApps", told.as_deref().unwrap_or(GG))
}

fn served_at(places: &[u8]) -> Option<String> {
    serde_json::from_slice::<Value>(places).ok()?["ggEncryptedAddress"]
        .as_str()
        .filter(|place| {
            place
                .strip_prefix("127.0.0.1:")
                .is_some_and(|port| port.parse::<u16>().is_ok())
        })
        .map(str::to_owned)
}

fn unanswered(error: ureq::Error) -> String {
    format!("Sonar did not answer: {error}")
}

fn level<'a>(levels: &'a Value, channel: &str, mode: &str, mix: Option<&str>) -> &'a Value {
    let channel = if channel == "master" {
        &levels["masters"]
    } else {
        &levels["devices"][channel]
    };
    if mode == "stream" {
        &channel["stream"][mix.unwrap_or(MIXES[1])]
    } else {
        &channel["classic"]
    }
}

fn level_path(channel: &str, mode: &str, mix: Option<&str>, mute: bool) -> String {
    if mode == "stream" {
        format!(
            "volumeSettings/streamer/{}/{channel}/{}",
            mix.unwrap_or(MIXES[1]),
            if mute { "isMuted" } else { "volume" }
        )
    } else {
        format!(
            "volumeSettings/classic/{channel}/{}",
            if mute { "Mute" } else { "Volume" }
        )
    }
}

fn percent(level: &Value) -> f64 {
    (level["volume"].as_f64().unwrap_or_default() * 100.).round()
}

fn excluded<'a>(lists: &'a Value, roles: &[&str]) -> BTreeSet<&'a str> {
    roles
        .iter()
        .flat_map(|role| list(&lists[role]))
        .filter(|device| device["isExcluded"] == true)
        .filter_map(|device| device["id"].as_str())
        .collect()
}

fn physical(devices: &Value, excluded: &BTreeSet<&str>, flow: &str) -> Vec<Value> {
    list(devices)
        .filter(|device| device["role"] == "none" && device["dataFlow"] == flow)
        .map(|device| {
            json!({
                "id": device["id"],
                "name": device["friendlyName"],
                "excluded": device["id"].as_str().is_some_and(|id| excluded.contains(id)),
            })
        })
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
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::channel;
    use std::thread;

    #[test]
    fn steelseries_tells_where_it_answers_and_only_this_pc_is_asked() {
        assert_eq!(
            served_at(br#"{"address":"127.0.0.1:1","ggEncryptedAddress":"127.0.0.1:6400"}"#)
                .as_deref(),
            Some("127.0.0.1:6400")
        );
        for other in ["192.168.1.4:6327", "127.0.0.1:6327/x", "127.0.0.1"] {
            assert!(
                served_at(json!({"ggEncryptedAddress": other}).to_string().as_bytes()).is_none()
            );
        }
    }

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

    fn fake(answer: impl Fn(&str, &str) -> String + Send + 'static) -> Sonar {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let sonar = Sonar::new();
        *sonar.address.lock().unwrap() = Some(format!("http://{}", listener.local_addr().unwrap()));
        thread::spawn(move || {
            for mut socket in listener.incoming().flatten() {
                let mut request = Vec::new();
                let mut part = [0; 4096];
                let body = loop {
                    let read = socket.read(&mut part).unwrap_or_default();
                    request.extend_from_slice(&part[..read]);
                    let text = String::from_utf8_lossy(&request).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .to_lowercase()
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length: ")?.parse().ok())
                            .unwrap_or(0);
                        if body.len() >= length || read == 0 {
                            break body.to_owned();
                        }
                    }
                    if read == 0 {
                        break String::new();
                    }
                };
                let line = String::from_utf8_lossy(&request)
                    .split(" HTTP/")
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                let reply = answer(&line, &body);
                let _ = write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        sonar
    }

    fn mixer() -> Sonar {
        let level = |muted: bool| json!({"classic": {"volume": 0.5, "muted": muted}});
        let levels = Mutex::new(json!({"masters": level(false), "devices": {
            "game": level(false), "chatRender": level(false), "media": level(true), "aux": level(false), "chatCapture": level(false)
        }}));
        fake(move |line, _| {
            let mut levels = levels.lock().unwrap();
            let parts = line.split('/').collect::<Vec<_>>();
            match parts.as_slice() {
                ["GET ", "mode"] => r#""classic""#.to_owned(),
                ["PUT ", "volumeSettings", "classic", channel, what, value] => {
                    let level = &mut levels["devices"][*channel]["classic"];
                    if *what == "Mute" {
                        level["muted"] = (*value == "true").into();
                    } else {
                        level["volume"] = value.parse::<f64>().unwrap().into();
                    }
                    "{}".to_owned()
                }
                _ => levels.to_string(),
            }
        })
    }

    fn muted(sonar: &Sonar) -> Vec<bool> {
        ["game", "chatRender", "media", "aux", "chatCapture"]
            .iter()
            .map(|channel| sonar.muted(channel, "classic", None).unwrap())
            .collect()
    }

    #[test]
    fn a_channel_plays_alone_and_the_others_come_back_as_they_were() {
        let sonar = mixer();
        let solo = |channel: &str| sonar.act(&json!({"act": "sonar.solo", "channel": channel}));
        assert_eq!(solo("chat").unwrap(), "Only Chat plays");
        assert_eq!(muted(&sonar), [true, false, true, true, false]);
        solo("media").unwrap();
        assert_eq!(muted(&sonar), [true, true, false, true, false]);
        solo("media").unwrap();
        assert_eq!(muted(&sonar), [false, false, true, false, false]);
        assert!(solo("mic").is_err());
    }

    #[test]
    fn a_swap_skips_what_sonar_excludes() {
        let route = Mutex::new("one".to_owned());
        let sonar = fake(move |line, _| {
            let mut route = route.lock().unwrap();
            let device = |id: &str| json!({"id": id, "friendlyName": id, "role": "none", "dataFlow": if id == "mic" { "capture" } else { "render" }});
            if let Some((_, id)) = line.split_once("/deviceId/") {
                id.clone_into(&mut route);
            }
            match line {
                "GET /mode" => json!("classic"),
                "GET /audioDevices" => json!([device("one"), device("two"), device("three"), device("mic")]),
                "GET /fallbackSettings/lists" => json!({"game": [{"id": "two", "isExcluded": true}, {"id": "three", "isExcluded": false}], "chatCapture": []}),
                _ => json!(["game", "chat", "media", "aux", "mic"].map(|id| json!({"id": id, "deviceId": if id == "mic" { "mic" } else { &route }}))),
            }
            .to_string()
        });
        assert_eq!(sonar.swap("output").unwrap(), "Output is three");
        assert_eq!(sonar.swap("output").unwrap(), "Output is one");
        assert_eq!(
            sonar.swap("mic").unwrap_err(),
            "There is no other microphone"
        );
    }

    #[test]
    fn a_mute_can_be_asked_for_by_name_of_the_state() {
        let sonar = mixer();
        let mute = |channel: &str, on: bool| {
            sonar.act(&json!({"act": "sonar.mute", "channel": channel, "on": on}))
        };
        assert_eq!(mute("game", true).unwrap(), "Game is muted");
        assert_eq!(mute("game", true).unwrap(), "Game is muted");
        assert_eq!(mute("media", false).unwrap(), "Media is on");
        assert_eq!(muted(&sonar), [true, false, false, false, false]);
    }

    #[test]
    fn in_streamer_mode_a_swap_and_a_mute_reach_what_is_heard() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let heard = asked.clone();
        let monitoring = Mutex::new("one".to_owned());
        let muted = Mutex::new(HashMap::new());
        let sonar = fake(move |line, _| {
            heard.lock().unwrap().push(line.to_owned());
            let device = |id: &str| json!({"id": id, "friendlyName": id, "role": "none", "dataFlow": "render"});
            let mut monitoring = monitoring.lock().unwrap();
            let mut muted = muted.lock().unwrap();
            let parts = line.split('/').collect::<Vec<_>>();
            match parts.as_slice() {
                ["GET ", "mode"] => json!("stream"),
                ["GET ", "audioDevices"] => json!([device("one"), device("two")]),
                ["GET ", "fallbackSettings", "lists"] => json!({}),
                ["GET ", "streamRedirections"] => {
                    json!([{"streamRedirectionId": "monitoring", "deviceId": *monitoring}])
                }
                ["PUT ", "streamRedirections", "monitoring", "deviceId", id] => {
                    (*id).clone_into(&mut monitoring);
                    json!({})
                }
                ["PUT ", "volumeSettings", "streamer", mix, channel, "isMuted", value] => {
                    muted.insert(format!("{mix} {channel}"), *value == "true");
                    json!({})
                }
                _ => {
                    let of = |channel: &str| {
                        let mix = |mix: &str| {
                            json!({"muted": muted.get(&format!("{mix} {channel}")) == Some(&true)})
                        };
                        json!({"stream": {"streaming": mix("streaming"), "monitoring": mix("monitoring")}})
                    };
                    json!({"devices": {"chatCapture": of("chatCapture"), "game": of("game")}})
                }
            }
            .to_string()
        });
        assert_eq!(sonar.swap("output").unwrap(), "The monitoring mix is two");
        let mute = |channel: &str| sonar.act(&json!({"act": "sonar.mute", "channel": channel}));
        asked.lock().unwrap().clear();
        assert_eq!(mute("mic").unwrap(), "Mic is muted");
        assert_eq!(mute("game").unwrap(), "Game is muted");
        let put = asked
            .lock()
            .unwrap()
            .iter()
            .filter(|line| line.starts_with("PUT"))
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(
            put,
            [
                "PUT /volumeSettings/streamer/streaming/chatCapture/isMuted/true",
                "PUT /volumeSettings/streamer/monitoring/chatCapture/isMuted/true",
                "PUT /volumeSettings/streamer/monitoring/game/isMuted/true",
            ]
        );
    }

    #[test]
    fn a_chat_mix_that_is_off_is_not_moved() {
        let sonar = fake(|line, _| {
            assert!(!line.starts_with("PUT"));
            json!({"balance": 0, "state": "disabled"}).to_string()
        });
        for wanted in [json!({"value": 20}), json!({"by": 10})] {
            let mut message = wanted;
            message["act"] = "sonar.mix".into();
            assert_eq!(
                sonar.act(&message).unwrap_err(),
                "Chat mix is off in SteelSeries GG"
            );
        }
    }

    #[test]
    fn a_fader_costs_one_request_once_the_mode_is_known() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let heard = asked.clone();
        let sonar = fake(move |line, _| {
            heard.lock().unwrap().push(line.to_owned());
            r#""classic""#.to_owned()
        });
        let turn = |value: u32| {
            sonar
                .act(&json!({"act": "sonar.volume", "channel": "game", "value": value}))
                .unwrap()
        };
        turn(10);
        asked.lock().unwrap().clear();
        turn(20);
        assert_eq!(
            *asked.lock().unwrap(),
            ["PUT /volumeSettings/classic/game/Volume/0.20"]
        );
    }

    #[test]
    fn a_change_does_not_wait_for_a_read() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let sonar = Sonar::new();
        *sonar.address.lock().unwrap() = Some(format!("http://{}", listener.local_addr().unwrap()));
        let (reading, began) = channel();
        thread::spawn(move || {
            let mut unanswered = Vec::new();
            for mut socket in listener.incoming().flatten() {
                let mut request = [0; 1024];
                let _ = socket.read(&mut request);
                if request.starts_with(b"GET") {
                    unanswered.push(socket);
                    let _ = reading.send(());
                } else {
                    let _ = socket.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    );
                }
            }
        });
        thread::scope(|scope| {
            scope.spawn(|| sonar.ask("anything"));
            began.recv().unwrap();
            let asked = Instant::now();
            sonar.put("anything").unwrap();
            assert!(asked.elapsed() < Duration::from_secs(1));
        });
    }

    #[test]
    fn a_swap_with_nowhere_to_go_names_what_sonar_excludes() {
        let sonar = fake(|line, _| {
            let mic = |id: &str| json!({"id": id, "friendlyName": id, "role": "none", "dataFlow": "capture"});
            match line {
                "GET /audioDevices" => json!([mic("Desk"), mic("Camera")]),
                "GET /fallbackSettings/lists" => {
                    json!({"chatCapture": [{"id": "Camera", "isExcluded": true}]})
                }
                _ => json!([{"id": "mic", "deviceId": "Desk"}]),
            }
            .to_string()
        });
        assert_eq!(
            sonar.swap("mic").unwrap_err(),
            "Sonar excludes Camera. Allow one in SteelSeries GG"
        );
    }

    #[test]
    fn one_missed_answer_does_not_take_the_faders_away() {
        let asked = AtomicUsize::new(0);
        let sonar = fake(move |line, _| match line {
            "GET /mode" => r#""classic""#.to_owned(),
            "GET /volumeSettings/classic" if asked.fetch_add(1, Ordering::SeqCst) == 1 => {
                "busy".to_owned()
            }
            _ => "{}".to_owned(),
        });
        assert_eq!(sonar.state().unwrap()["running"], true);
        assert!(sonar.state().is_none());
    }

    #[test]
    fn a_step_moves_the_volume_and_says_where_it_is() {
        let sonar = mixer();
        let step = |by: i32| sonar.act(&json!({"act": "sonar.step", "channel": "game", "by": by}));
        assert_eq!(step(10).unwrap(), "Game is at 60%");
        assert_eq!(step(-90).unwrap(), "Game is at 0%");
    }

    #[test]
    fn an_effect_is_saved_into_the_selected_preset_and_read_back() {
        let preset = Mutex::new(
            json!({"id": "a", "virtualAudioDevice": "game", "defaultData": {"generalGain": 0},
            "data": {"generalGain": 3, "parametricEQ": {"filter1": {"gain": 0, "frequency": 31.25, "type": "peakingEQ"}}}}),
        );
        let sonar = fake(move |line, body| {
            let mut preset = preset.lock().unwrap();
            if line == "PUT /configs" {
                *preset = serde_json::from_str(body).unwrap();
            }
            json!([*preset]).to_string()
        });
        let set =
            |set: Value| sonar.act(&json!({"act": "sonar.effect", "channel": "game", "set": set}));
        set(json!({"parametricEQ": {"filter1": {"gain": 4.5}}})).unwrap();
        let saved = sonar.selected("game").unwrap();
        assert_eq!(saved["data"]["parametricEQ"]["filter1"]["gain"], 4.5);
        assert_eq!(saved["data"]["parametricEQ"]["filter1"]["frequency"], 31.25);
        assert_eq!(saved["data"]["generalGain"], 3);
        assert!(set(json!({"parametricEQ": {"filter1": {"gain": 40}}})).is_err());
        assert!(set(json!({"parametricEQ": {"filter11": {"gain": 1}}})).is_err());
        assert!(set(json!({"generalGain": "loud"})).is_err());
        assert!(set(json!({})).is_err());
        sonar
            .act(&json!({"act": "sonar.reset", "channel": "game"}))
            .unwrap();
        assert_eq!(
            sonar.selected("game").unwrap()["data"],
            json!({"generalGain": 0})
        );
    }

    #[test]
    fn stream_mode_has_a_level_for_each_mix() {
        let levels = json!({"devices": {"game": {"classic": {"volume": 0.1},
            "stream": {"streaming": {"volume": 0.2}, "monitoring": {"volume": 0.3}}}}});
        let volume = |mode, mix| percent(level(&levels, "game", mode, mix));
        assert_eq!(volume("classic", None), 10.);
        assert_eq!(volume("stream", None), 30.);
        assert_eq!(volume("stream", Some("streaming")), 20.);
        assert_eq!(
            level_path("master", "stream", Some("streaming"), true),
            "volumeSettings/streamer/streaming/master/isMuted"
        );
    }

    #[test]
    #[ignore]
    fn show_sonar() {
        let mut state = Sonar::new().state().unwrap();
        for channel in state["channels"].as_array_mut().into_iter().flatten() {
            channel["effects"] = channel["effects"].is_object().into();
        }
        println!("{state:#}");
        println!(
            "{}",
            Sonar::new()
                .act(&json!({"act": "sonar.presets", "channel": "game", "query": "bass"}))
                .unwrap()
        );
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
