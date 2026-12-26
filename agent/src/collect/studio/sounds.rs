use super::key;
use super::player::{Player, Source, Wanted, now_ms};
use super::radio;
use crate::collect::audio;
use crate::config::Config;
use crate::hub::Hub;
use crate::services::{Account, Ask, Entry, Field, Service};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

const USUAL_VOLUME: u32 = 80;
const TITLE_AGE: Duration = Duration::from_secs(20);

fn outputs() -> Vec<(String, String)> {
    audio::prepare();
    super::devices::endpoints(windows::Win32::Media::Audio::eRender)
        .unwrap_or_default()
        .into_iter()
        .map(|device| (device.id, device.name))
        .collect()
}

fn icons() -> Vec<(String, String)> {
    [
        ("music", "Music"),
        ("bell", "Bell"),
        ("sparkle", "Sparkle"),
        ("star", "Star"),
        ("heart", "Heart"),
        ("check", "Tick"),
        ("close", "Cross"),
        ("game", "Game"),
        ("mic", "Microphone"),
        ("speaker", "Speaker"),
        ("bolt", "Bolt"),
    ]
    .map(|(id, name)| (id.to_owned(), name.to_owned()))
    .to_vec()
}

pub static SOUND: Service = Service {
    id: "sound",
    name: "Sound",
    about: "A sound file for the soundboard",
    group: "Studio",
    help: "Give the whole path of an audio file on this PC, such as an MP3 or WAV.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "a name",
            ask: Ask::Text("Applause"),
            needed: true,
        },
        Field {
            key: "file",
            title: "the file",
            ask: Ask::Text(r"D:\Sounds\applause.mp3"),
            needed: true,
        },
        Field {
            key: "volume",
            title: "the volume, 0 to 100",
            ask: Ask::Text("80"),
            needed: false,
        },
        Field {
            key: "output",
            title: "Play through (empty for the default output)",
            ask: Ask::Pick(outputs),
            needed: false,
        },
        Field {
            key: "icon",
            title: "an icon",
            ask: Ask::Pick(icons),
            needed: false,
        },
    ],
    topics: &["players"],
    check: |account| {
        audio::prepare();
        let source = Source::open(file(account)).map_err(|error| error.message())?;
        Ok(match source.length {
            Some(length) => format!("It plays for {} s", length.div_ceil(1_000)),
            None => "It can be played".to_owned(),
        })
    },
};

pub static RADIO: Service = Service {
    id: "radio",
    name: "Radio station",
    about: "Internet radio played on this PC. You can also search for stations on the device",
    group: "Studio",
    help: "Give the address of the audio stream itself, not of a web page.",
    page: "https://www.radio-browser.info",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "a name",
            ask: Ask::Text("Jazz"),
            needed: true,
        },
        Field {
            key: "address",
            title: "the stream address",
            ask: Ask::Text("https://example.org/stream.mp3"),
            needed: true,
        },
        Field {
            key: "volume",
            title: "the volume, 0 to 100",
            ask: Ask::Text("80"),
            needed: false,
        },
        Field {
            key: "output",
            title: "Play through (empty for the default output)",
            ask: Ask::Pick(outputs),
            needed: false,
        },
        Field {
            key: "picture",
            title: "the address of its picture",
            ask: Ask::Text(""),
            needed: false,
        },
        Field {
            key: "pictures",
            title: "Fetch the picture from that address",
            ask: Ask::Switch,
            needed: false,
        },
    ],
    topics: &["players"],
    check: |account| {
        audio::prepare();
        let address = account.text("address");
        if !radio::web(address) {
            return Err("The stream address starts with http or https".to_owned());
        }
        Source::open(address)
            .map(|_| "The station answers".to_owned())
            .map_err(|error| format!("The station did not play: {}", error.message()))
    },
};

fn file(account: &Account) -> &str {
    account.text("file").trim_matches('"')
}

fn volume(account: &Account) -> u32 {
    account
        .text("volume")
        .parse()
        .map_or(USUAL_VOLUME, |volume: u32| volume.min(100))
}

struct Title {
    station: String,
    text: Option<String>,
    read: Instant,
}

pub struct Sounds {
    config: Arc<Config>,
    player: Player,
}

impl Sounds {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            player: Player::default(),
        }
    }

    pub fn hush(&self) {
        self.player.stop(|_, _| true);
    }

    fn state(&self, title: Option<&Title>) -> Value {
        let playing = self.player.playing();
        let listed = |service: &str| {
            self.config
                .accounts(service)
                .iter()
                .map(|account| {
                    let now = playing.get(&account.id);
                    json!({
                        "id": account.id,
                        "name": account.text("name"),
                        "icon": account.text("icon"),
                        "volume": volume(account),
                        "playing": now.is_some(),
                        "since": now.map(|now| now.since),
                        "length": now.and_then(|now| now.length),
                        "title": title
                            .filter(|title| now.is_some() && title.station == account.id)
                            .and_then(|title| title.text.clone()),
                        "picture": account.on("pictures") && !account.text("picture").is_empty(),
                    })
                })
                .collect::<Vec<_>>()
        };
        json!({
            "sounds": listed(SOUND.id),
            "radios": listed(RADIO.id),
            "ends": self
                .player
                .ends()
                .filter(|_| playing.values().any(|playing| playing.radio)),
        })
    }

    pub fn run(&self, hub: &Hub) -> ! {
        audio::prepare();
        let mut title = None::<Title>;
        hub.collect("players", Duration::from_millis(500), || {
            let station = self
                .player
                .playing()
                .into_iter()
                .find(|(_, playing)| playing.radio)
                .map(|(id, _)| id);
            title = station.and_then(|station| match title.take() {
                Some(known) if known.station == station && known.read.elapsed() < TITLE_AGE => {
                    Some(known)
                }
                _ => {
                    let account = self
                        .config
                        .accounts(RADIO.id)
                        .into_iter()
                        .find(|account| account.id == station)?;
                    Some(Title {
                        text: radio::now_playing(account.text("address")),
                        station,
                        read: Instant::now(),
                    })
                }
            });
            Some(self.state(title.as_ref()))
        })
    }

    fn account(&self, service: &str, id: &str) -> Result<Account, String> {
        self.config
            .accounts(service)
            .into_iter()
            .find(|account| account.id == id)
            .ok_or_else(|| "That is no longer set up".to_owned())
    }

    fn start(&self, service: &str, id: &str) -> Result<Value, String> {
        let account = self.account(service, id)?;
        let radio = service == RADIO.id;
        if radio && !self.player.playing().values().any(|playing| playing.radio) {
            self.player.end_at(0);
        }
        let source = if radio {
            account.text("address")
        } else {
            file(&account)
        };
        if radio && !radio::web(source) {
            return Err("The stream address starts with http or https".to_owned());
        }
        let name = account.text("name");
        self.player
            .start(Wanted {
                id: account.id.clone(),
                source: source.to_owned(),
                output: account.text("output").to_owned(),
                volume: volume(&account),
                radio,
            })
            .map_err(|why| format!("{name} did not play: {why}"))?;
        Ok(format!("{name} is playing").into())
    }

    fn add(&self, message: &Value) -> Result<Value, String> {
        let text = |key: &str| message[key].as_str().unwrap_or_default().trim().to_owned();
        let (id, name, address) = (text("id"), text("name"), text("address"));
        if id.is_empty() || name.is_empty() || !radio::web(&address) {
            return Err("That station cannot be saved".to_owned());
        }
        let entry = Entry {
            id: format!("station-{id}"),
            values: [
                ("name", name.clone()),
                ("address", address),
                ("picture", text("picture")),
            ]
            .map(|(key, value)| (key.to_owned(), value))
            .into(),
        };
        self.config
            .update(|settings| {
                let stations = settings.services.entry(RADIO.id.to_owned()).or_default();
                if stations.iter().all(|known| known.id != entry.id) {
                    stations.push(entry);
                }
            })
            .map_err(|error| format!("The station was not saved: {error}"))?;
        Ok(format!("{name} is in your stations").into())
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        audio::prepare();
        let action = message["act"].as_str().unwrap_or_default();
        let id = message["id"].as_str().unwrap_or_default();
        let (service, verb) = action.split_once('.').unwrap_or_default();
        match action {
            "sound.keys" | "radio.keys" => Ok(self
                .config
                .accounts(service)
                .iter()
                .map(|account| {
                    let with = json!({"id": account.id, "name": account.text("name")});
                    key(&format!("{service}.toggle"), with)
                })
                .collect()),
            "sound.toggle" | "radio.toggle" => {
                if self.player.stop(|one, _| one == id) > 0 {
                    Ok("Stopped".into())
                } else {
                    self.start(service, id)
                }
            }
            "radio.timer" => {
                let minutes = message["value"]
                    .as_u64()
                    .ok_or("how many minutes is needed")?
                    .min(720);
                if minutes == 0 {
                    self.player.end_at(0);
                    Ok("The radio timer is off".into())
                } else if self.player.playing().values().any(|playing| playing.radio) {
                    self.player.end_at(now_ms() + minutes * 60_000);
                    Ok(format!("The radio stops in {minutes} min").into())
                } else {
                    Err("Play a station first".to_owned())
                }
            }
            "sound.stop" | "radio.stop" => {
                let radio = service == RADIO.id;
                if radio && id.is_empty() {
                    self.player.end_at(0);
                }
                self.player
                    .stop(|one, playing| playing.radio == radio && (id.is_empty() || one == id));
                Ok("Stopped".into())
            }
            "radio.next" | "radio.previous" => {
                let stations = self.config.accounts(RADIO.id);
                let playing = self.player.playing();
                let at = stations
                    .iter()
                    .position(|station| playing.contains_key(&station.id));
                let next = neighbour(at, stations.len(), verb == "next")
                    .ok_or("Add a radio station first")?;
                self.start(RADIO.id, &stations[next].id)
            }
            "sound.volume" | "radio.volume" => {
                let level = message["value"]
                    .as_u64()
                    .ok_or("a volume is needed")?
                    .min(100) as u32;
                let account = self.account(service, id)?;
                self.player.volume(id, level);
                self.config
                    .remember(&account, "volume", &level.to_string())?;
                Ok(Value::Null)
            }
            "radio.search" => radio::search(
                message["query"]
                    .as_str()
                    .map(str::trim)
                    .filter(|query| !query.is_empty())
                    .ok_or("Type a station name")?,
            ),
            "radio.add" => self.add(message),
            "radio.forget" => {
                let account = self.account(RADIO.id, id)?;
                self.player.stop(|one, _| one == id);
                self.config
                    .update(|settings| {
                        if let Some(stations) = settings.services.get_mut(RADIO.id) {
                            stations.retain(|station| station.id != account.id);
                        }
                    })
                    .map_err(|error| format!("The station was not removed: {error}"))?;
                Ok(format!("{} is removed", account.text("name")).into())
            }
            "radio.picture" => {
                let account = self.account(RADIO.id, id)?;
                if !account.on("pictures") {
                    return Err("Pictures are off for this station".to_owned());
                }
                radio::picture(account.text("picture")).map(Value::from)
            }
            other => Err(format!("unknown sound action {other}")),
        }
    }
}

fn neighbour(now: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    let step = if forward { 1 } else { count.saturating_sub(1) };
    let from = now.unwrap_or(if forward { count.saturating_sub(1) } else { 0 });
    (count > 0).then(|| (from + step) % count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_station_found_in_the_directory_is_saved_once() {
        let folder = std::env::temp_dir().join(format!("slate-radio-{}", std::process::id()));
        let sounds = Sounds::new(Arc::new(Config::at(folder.clone()).unwrap()));
        let add =
            json!({"act": "radio.add", "id": "x", "name": "Jazz", "address": "https://a/jazz"});
        sounds.act(&add).unwrap();
        sounds.act(&add).unwrap();
        assert_eq!(sounds.state(None)["radios"].as_array().unwrap().len(), 1);
        assert_eq!(sounds.state(None)["radios"][0]["volume"], 80);
        assert!(
            sounds
                .act(
                    &json!({"act": "radio.add", "id": "y", "name": "File", "address": "file:///c"})
                )
                .is_err()
        );
        assert!(
            sounds
                .act(&json!({"act": "radio.picture", "id": "station-x"}))
                .is_err()
        );
        sounds
            .act(&json!({"act": "radio.forget", "id": "station-x"}))
            .unwrap();
        assert!(sounds.state(None)["radios"].as_array().unwrap().is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_stopped_radios_timer_does_not_stop_the_next_station() {
        let folder = std::env::temp_dir().join(format!("slate-timer-{}", std::process::id()));
        let sounds = Sounds::new(Arc::new(Config::at(folder.clone()).unwrap()));
        sounds
            .config
            .update(|settings| {
                settings.services.insert(
                    RADIO.id.to_owned(),
                    vec![Entry {
                        id: "bad".to_owned(),
                        values: [("address".to_owned(), "file:///c".to_owned())].into(),
                    }],
                );
            })
            .unwrap();
        sounds.player.end_at(now_ms() + 60_000);
        assert!(sounds.state(None)["ends"].is_null());
        assert!(
            sounds
                .act(&json!({"act": "radio.toggle", "id": "bad"}))
                .is_err()
        );
        assert_eq!(sounds.player.ends(), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn next_and_previous_go_round_the_stations() {
        assert_eq!(neighbour(Some(2), 3, true), Some(0));
        assert_eq!(neighbour(Some(0), 3, false), Some(2));
        assert_eq!(neighbour(None, 3, true), Some(0));
        assert_eq!(neighbour(None, 3, false), Some(2));
        assert_eq!(neighbour(None, 0, true), None);
    }
}
