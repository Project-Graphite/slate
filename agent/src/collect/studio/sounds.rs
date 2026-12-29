use super::call::{self, Way};
use super::folder::{Folder, Sound};
use super::key;
use super::player::{Player, Wanted};
use crate::board::unbase64;
use crate::collect::audio;
use crate::collect::discord::Discord;
use crate::config::Config;
use crate::hub::Hub;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const WAY_AGE: Duration = Duration::from_secs(5);

fn outputs() -> Vec<(String, String)> {
    audio::prepare();
    super::devices::endpoints(windows::Win32::Media::Audio::eRender)
        .unwrap_or_default()
        .into_iter()
        .map(|device| (device.id, device.name))
        .collect()
}

pub struct Sounds {
    player: Player,
    folder: Arc<Folder>,
    discord: Arc<Discord>,
    way: Mutex<Option<(Instant, Option<Way>)>>,
}

impl Sounds {
    pub fn new(config: Arc<Config>, discord: Arc<Discord>) -> Self {
        let told = discord.clone();
        Self {
            folder: Arc::new(Folder::new(config)),
            player: Player::new(move |now| told.sounding(now)),
            discord,
            way: Mutex::default(),
        }
    }

    pub fn hush(&self) {
        self.player.stop(|_| true);
    }

    fn way(&self) -> Option<Way> {
        let mut known = self.way.lock().unwrap();
        if let Some((at, way)) = known.as_ref()
            && at.elapsed() < WAY_AGE
        {
            return way.clone();
        }
        let way = call::found();
        *known = Some((Instant::now(), way.clone()));
        way
    }

    fn state(&self) -> Value {
        let playing = self.player.playing();
        let sounds = self.folder.sounds();
        let mut groups = sounds
            .iter()
            .map(|sound| sound.group.as_str())
            .filter(|group| !group.is_empty())
            .collect::<Vec<_>>();
        groups.sort_unstable();
        groups.dedup();
        json!({
            "sounds": sounds
                .iter()
                .map(|sound| {
                    let now = playing.get(&sound.id);
                    json!({
                        "id": sound.id,
                        "name": sound.name,
                        "icon": sound.icon,
                        "volume": sound.volume,
                        "group": sound.group,
                        "linked": sound.linked,
                        "bad": sound.level.is_some_and(|level| level.gain.is_none()),
                        "playing": now.is_some(),
                        "since": now.map(|now| now.since),
                        "length": now
                            .and_then(|now| now.length)
                            .or_else(|| sound.level.and_then(|level| level.length)),
                    })
                })
                .collect::<Vec<_>>(),
            "groups": groups,
            "undo": self.folder.undoable(),
        })
    }

    fn told(&self) -> Value {
        let mut state = self.state();
        let (others, more) = self.folder.left_out();
        state["folder"] = self.folder.place().to_string_lossy().into();
        state["usual"] = self.folder.is_usual().into();
        state["others"] = others.into();
        state["more"] = more.into();
        for (shown, sound) in state["sounds"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .zip(self.folder.sounds())
        {
            shown["output"] = sound.output.into();
            shown["file"] = sound.path.to_string_lossy().into();
        }
        state
    }

    pub fn run(&self, hub: &Hub) -> ! {
        audio::prepare();
        hub.collect("players", Duration::from_millis(500), || {
            self.folder.measure(&self.folder.look());
            let mut state = self.state();
            state["call"] = self.call();
            Some(state)
        })
    }

    fn call(&self) -> Value {
        self.way().map_or(Value::Null, |way| {
            let on = self.folder.in_call();
            if on {
                self.discord.stand_by();
            }
            json!({
                "on": on,
                "microphone": way.microphone,
                "another": self.discord.hears(&way) == Some(false),
            })
        })
    }

    fn play(&self, sound: &Sound, alone: bool) -> Result<Value, String> {
        let way = (!alone && self.folder.in_call())
            .then(|| self.way())
            .flatten();
        if way.is_some() && self.discord.is_usable() {
            self.discord.rouse();
        }
        let name = &sound.name;
        let started = self
            .player
            .start(Wanted {
                id: sound.id.clone(),
                source: sound.path.to_string_lossy().into_owned(),
                output: sound.output.clone(),
                call: way.as_ref().map(|way| way.output.clone()),
                volume: sound.volume,
                level: sound.level.and_then(|level| level.gain).unwrap_or(1.),
            })
            .map_err(|why| format!("{name} did not play: {why}"))?;
        if let Some(way) = way {
            let why = if started.in_call {
                self.discord.unheard(&way)
            } else {
                Some("Not played in call")
            };
            if let Some(why) = why {
                return Err(format!("Only you can hear {name}. {why}"));
            }
        }
        Ok(format!("{name} is playing").into())
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        audio::prepare();
        let text = |key: &str| message[key].as_str().unwrap_or_default().trim();
        let id = text("id");
        let known = || {
            self.folder.look();
            self.folder.find(id)
        };
        match text("act") {
            "sound.keys" => Ok(self
                .folder
                .look()
                .iter()
                .map(|sound| key("sound.toggle", json!({"id": sound.id, "name": sound.name})))
                .collect()),
            "sound.toggle" if self.player.stop(|one| one == id) > 0 => Ok("Stopped".into()),
            "sound.toggle" | "sound.play" => self.play(&known()?, message["alone"] == true),
            "sound.stop" => {
                self.player.stop(|one| id.is_empty() || one == id);
                Ok("Stopped".into())
            }
            "sound.volume" => {
                let level = level(message)?;
                known()?;
                self.player.volume(id, level);
                self.folder.set(id, "volume", &level.to_string())?;
                Ok(Value::Null)
            }
            "sound.state" => {
                self.folder.measure(&self.folder.look());
                let mut state = self.told();
                state["call"] = self.call();
                Ok(state)
            }
            "sound.outputs" => Ok(json!(outputs())),
            "sound.change" => {
                known()?;
                for key in ["name", "icon", "output"] {
                    if let Some(value) = message[key].as_str() {
                        self.folder.set(id, key, value.trim())?;
                    }
                }
                Ok(Value::Null)
            }
            "sound.before" => {
                known()?;
                self.folder.place_before(id, text("other"))?;
                Ok(Value::Null)
            }
            "sound.group" => {
                known()?;
                self.player.stop(|one| one == id);
                self.folder.group(id, text("group")).map(Value::from)
            }
            "sound.delete" => {
                known()?;
                self.player.stop(|one| one == id);
                self.folder.remove(id).map(Value::from)
            }
            "sound.undo" => self.folder.undo().map(Value::from),
            "sound.add" => {
                let bytes = unbase64(text("data"))
                    .filter(|bytes| !bytes.is_empty())
                    .ok_or("The file did not arrive")?;
                self.folder
                    .add(text("name"), text("group"), &bytes)
                    .map(Value::from)
            }
            "sound.starters" => self.folder.start().map(Value::from),
            "sound.folder" => self.folder.open().map(Value::from),
            "sound.choose" => self.folder.choose().map(Value::from),
            "sound.usual" => self.folder.use_folder(None).map(Value::from),
            "sound.call" => {
                self.folder.hear_in_call(message["on"] == true)?;
                Ok(Value::Null)
            }
            "sound.microphone" => self
                .discord
                .use_microphone(&self.way().ok_or("No virtual microphone")?),
            other => Err(format!("unknown sound action {other}")),
        }
    }
}

fn level(message: &Value) -> Result<u32, String> {
    Ok(message["value"]
        .as_u64()
        .ok_or("a volume is needed")?
        .min(100) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_the_folder_are_listed_and_offered_as_keys() {
        let root = std::env::temp_dir().join(format!("slate-board-{}", std::process::id()));
        let config = Arc::new(Config::at(root.join("settings")).unwrap());
        let discord = Arc::new(Discord::new(Arc::default(), config.clone()));
        let sounds = Sounds::new(config, discord);
        let party = root.join("sounds").join("Party");
        std::fs::create_dir_all(&party).unwrap();
        std::fs::write(party.join("horn.mp3"), "horn").unwrap();
        sounds.folder.use_folder(Some(root.join("sounds"))).unwrap();
        let state = sounds.state();
        assert_eq!(state["groups"], json!(["Party"]));
        assert_eq!(state["sounds"][0]["name"], "horn");
        assert_eq!(state["sounds"][0]["volume"], 80);
        let id = &state["sounds"][0]["id"];
        let keys = sounds.act(&json!({"act": "sound.keys"})).unwrap();
        assert_eq!(
            keys,
            json!([{"act": "sound.toggle", "with": {"id": id, "name": "horn"}}])
        );
        sounds
            .act(&json!({"act": "sound.change", "id": id, "name": "Goal!", "icon": "star"}))
            .unwrap();
        sounds
            .act(&json!({"act": "sound.volume", "id": id, "value": 250}))
            .unwrap();
        let changed = &sounds.state()["sounds"][0];
        assert_eq!(
            (&changed["name"], &changed["icon"], &changed["volume"]),
            (&json!("Goal!"), &json!("star"), &json!(100))
        );
        assert!(
            sounds
                .act(&json!({"act": "sound.play", "id": "none"}))
                .is_err()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
