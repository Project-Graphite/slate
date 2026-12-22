use super::{agent, identifier, said, text, web_address};
use crate::apps::base64;
use crate::config::Config;
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use crate::wait::until;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TICKS: u64 = 10_000;
const LISTS: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(6);
const LARGEST_PICTURE: u64 = 3 * 1024 * 1024;

pub static SERVICE: Service = Service {
    id: "jellyfin",
    name: "Jellyfin",
    about: "Play, browse and control your Jellyfin players from the tablet",
    group: "Media",
    help: "In Jellyfin, open Dashboard, then API keys, and add one. The user decides whose continue watching and libraries are shown.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "address",
            title: "Server address",
            ask: Ask::Text("http://server:8096"),
            needed: true,
        },
        Field {
            key: "key",
            title: "API key",
            ask: Ask::Secret(""),
            needed: true,
        },
        Field {
            key: "user",
            title: "User name",
            ask: Ask::Text("Empty for the first user"),
            needed: false,
        },
    ],
    topics: &["jellyfin"],
    check,
};

fn check(account: &Account) -> Result<String, String> {
    let server = Server::of(account)?;
    server.user()?;
    let about = server.get("/System/Info")?;
    Ok(format!("Connected to {}", text(&about["ServerName"])))
}

struct Server {
    address: String,
    key: String,
    name: String,
}

impl Server {
    fn of(account: &Account) -> Result<Self, String> {
        Ok(Self {
            address: web_address(account, "address")?,
            key: account
                .secret("key")
                .ok_or("The Jellyfin API key is missing")?,
            name: account.text("user").to_owned(),
        })
    }

    fn header(&self) -> String {
        format!("MediaBrowser Token=\"{}\"", self.key)
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        agent()
            .get(format!("{}{path}", self.address))
            .header("Authorization", self.header())
            .call()
            .and_then(|mut reply| reply.body_mut().read_json())
            .map_err(|error| said("Jellyfin", error))
    }

    fn post(&self, path: &str, body: Value) -> Result<(), String> {
        agent()
            .post(format!("{}{path}", self.address))
            .header("Authorization", self.header())
            .send_json(body)
            .map(drop)
            .map_err(|error| said("Jellyfin", error))
    }

    fn user(&self) -> Result<String, String> {
        self.get("/Users")?
            .as_array()
            .into_iter()
            .flatten()
            .find(|user| {
                self.name.is_empty()
                    || user["Name"]
                        .as_str()
                        .is_some_and(|name| name.eq_ignore_ascii_case(&self.name))
            })
            .map(|user| text(&user["Id"]))
            .ok_or_else(|| "Jellyfin has no user with that name".to_owned())
    }

    fn items(&self, path: &str) -> Result<Vec<Value>, String> {
        let reply = self.get(path)?;
        Ok(reply
            .as_array()
            .or_else(|| reply["Items"].as_array())
            .into_iter()
            .flatten()
            .filter(|found| found["LocationType"] != "Virtual")
            .map(item)
            .collect())
    }

    fn sessions(&self) -> Result<Vec<Value>, String> {
        Ok(self
            .get("/Sessions?activeWithinSeconds=960")?
            .as_array()
            .cloned()
            .unwrap_or_default())
    }

    fn confirm(&self, session: &str, ready: impl Fn(&Value) -> bool) -> bool {
        until(PATIENCE, || {
            self.sessions().is_ok_and(|sessions| {
                sessions
                    .iter()
                    .any(|now| now["Id"] == session && ready(now))
            })
        })
    }
}

fn named(found: &Value) -> (String, String) {
    let name = text(&found["Name"]);
    match found["Type"].as_str() {
        Some("Episode") => (
            text(&found["SeriesName"]),
            format!(
                "S{} E{} · {name}",
                text(&found["ParentIndexNumber"]),
                text(&found["IndexNumber"])
            ),
        ),
        Some("Audio" | "MusicAlbum") => (name, text(&found["AlbumArtist"])),
        _ => (name, text(&found["ProductionYear"])),
    }
}

fn art(found: &Value) -> String {
    if found["SeriesId"].is_string() {
        text(&found["SeriesId"])
    } else if found["ImageTags"]["Primary"].is_string() {
        text(&found["Id"])
    } else {
        text(&found["AlbumId"])
    }
}

fn item(found: &Value) -> Value {
    let (title, sub) = named(found);
    let kind = found["Type"].as_str().unwrap_or_default();
    json!({
        "id": text(&found["Id"]),
        "title": title,
        "sub": sub,
        "art": art(found),
        "open": found["IsFolder"] == true,
        "play": kind != "CollectionFolder" && kind != "UserView",
        "progress": found["UserData"]["PlayedPercentage"].as_f64().filter(|at| *at > 0.).map(|at| at / 100.),
    })
}

fn playing(session: &Value) -> Option<Value> {
    let now = session.get("NowPlayingItem")?;
    let play = &session["PlayState"];
    let (title, sub) = named(now);
    let streams = |kind: &str, chosen: &Value| {
        now["MediaStreams"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|stream| stream["Type"] == kind)
            .map(|stream| {
                json!({
                    "id": text(&stream["Index"]),
                    "title": text(&stream["DisplayTitle"]),
                    "on": stream["Index"] == *chosen,
                })
            })
            .collect::<Vec<_>>()
    };
    let paused = play["IsPaused"] == true;
    Some(json!({
        "player": text(&session["Id"]),
        "name": text(&session["DeviceName"]),
        "user": text(&session["UserName"]),
        "state": if paused { "paused" } else { "playing" },
        "title": title,
        "sub": sub,
        "item": text(&now["Id"]),
        "art": art(now),
        "position": play["PositionTicks"].as_u64().unwrap_or_default() / TICKS,
        "duration": now["RunTimeTicks"].as_u64().unwrap_or_default() / TICKS,
        "at": (!paused).then(now_ms),
        "control": session["SupportsRemoteControl"] == true,
        "volume": play["VolumeLevel"].as_u64(),
        "audio": streams("Audio", &play["AudioStreamIndex"]),
        "subtitles": streams("Subtitle", &play["SubtitleStreamIndex"]),
        "queue": session["NowPlayingQueueFullItems"].as_array().into_iter().flatten().map(|track| {
            let (title, sub) = named(track);
            json!({"id": text(&track["Id"]), "title": title, "sub": sub, "art": art(track), "on": track["Id"] == now["Id"]})
        }).collect::<Vec<_>>(),
    }))
}

fn reduce(sessions: &[Value]) -> (Vec<Value>, Vec<Value>) {
    let players = sessions
        .iter()
        .filter(|session| session["SupportsRemoteControl"] == true)
        .map(|session| {
            json!({
                "id": text(&session["Id"]),
                "name": text(&session["DeviceName"]),
                "product": text(&session["Client"]),
                "control": true,
            })
        })
        .collect();
    (players, sessions.iter().filter_map(playing).collect())
}

#[derive(Default)]
struct Lists(Mutex<Option<(Instant, String, [Value; 3])>>);

impl Lists {
    fn read(&self, server: &Server) -> Result<[Value; 3], String> {
        let mut known = self.0.lock().unwrap();
        let by = format!("{} {}", server.address, server.name);
        if let Some((at, of, lists)) = known.as_ref()
            && at.elapsed() < LISTS
            && *of == by
        {
            return Ok(lists.clone());
        }
        let user = server.user()?;
        let lists = [
            server.items(&format!(
                "/Users/{user}/Items/Resume?Limit=20&MediaTypes=Video"
            ))?,
            server.items(&format!("/Shows/NextUp?UserId={user}&Limit=20"))?,
            server.items(&format!("/Users/{user}/Items/Latest?Limit=20"))?,
        ]
        .map(Value::from);
        *known = Some((Instant::now(), by, lists.clone()));
        Ok(lists)
    }
}

fn state(server: &Server, lists: &Lists) -> Result<Value, String> {
    let (players, playing) = reduce(&server.sessions()?);
    let [continuing, next, latest] = lists.read(server)?;
    Ok(json!({
        "ready": true,
        "players": players,
        "playing": playing,
        "continuing": continuing,
        "next": next,
        "latest": latest,
    }))
}

fn browse(server: &Server, message: &Value) -> Result<Value, String> {
    let user = server.user()?;
    let path = match message["at"].as_str().unwrap_or_default() {
        "" => format!("/Users/{user}/Views"),
        _ => format!(
            "/Users/{user}/Items?ParentId={}&SortBy=IsFolder,SortName&SortOrder=Ascending&Limit=300",
            identifier(message, "at")?
        ),
    };
    Ok(json!({"items": server.items(&path)?}))
}

fn picture(server: &Server, message: &Value) -> Result<Value, String> {
    let id = identifier(message, "art")?;
    let bytes = agent()
        .get(format!(
            "{}/Items/{id}/Images/Primary?fillWidth=300&quality=80&format=Jpg",
            server.address
        ))
        .header("Authorization", server.header())
        .call()
        .and_then(|mut reply| {
            reply
                .body_mut()
                .with_config()
                .limit(LARGEST_PICTURE)
                .read_to_vec()
        })
        .map_err(|error| said("Jellyfin", error))?;
    Ok(base64(&bytes).into())
}

fn change(server: &Server, action: &str, message: &Value) -> Result<String, String> {
    let player = identifier(message, "player").or_else(|_| identifier(message, "id"))?;
    let number = |key: &str| {
        message[key]
            .as_i64()
            .or_else(|| message[key].as_str()?.parse().ok())
            .ok_or_else(|| "A number is needed".to_owned())
    };
    let session = server
        .sessions()?
        .into_iter()
        .find(|session| session["Id"] == player)
        .ok_or("That player is gone")?;
    if session["SupportsRemoteControl"] != true {
        return Err("That player does not allow remote control".to_owned());
    }
    let done = |done: bool, said: &str| {
        done.then(|| said.to_owned())
            .ok_or_else(|| "The player did not change".to_owned())
    };
    let command = |name: &str, arguments: Value| {
        server.post(
            &format!("/Sessions/{player}/Command"),
            json!({"Name": name, "Arguments": arguments}),
        )
    };
    let transport =
        |what: &str| server.post(&format!("/Sessions/{player}/Playing/{what}"), json!({}));
    let start = |query: String, item: &str| {
        server.post(
            &format!("/Sessions/{player}/Playing?playCommand=PlayNow&{query}"),
            json!({}),
        )?;
        done(
            server.confirm(player, |now| {
                ["Id", "SeriesId", "AlbumId"]
                    .iter()
                    .any(|key| now["NowPlayingItem"][*key] == item)
            }),
            "Playing it",
        )
    };
    match action {
        "start" => {
            let item = identifier(message, "item")?;
            start(format!("itemIds={item}"), item)
        }
        "jump" => {
            let entry = identifier(message, "entry")?;
            let queue = session["NowPlayingQueue"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|track| text(&track["Id"]))
                .collect::<Vec<_>>();
            let at = queue
                .iter()
                .position(|id| id == entry)
                .ok_or("That is no longer in the queue")?;
            start(
                format!("itemIds={}&startIndex={at}", queue.join(",")),
                entry,
            )
        }
        "control" => match message["what"].as_str().unwrap_or_default() {
            what @ ("play" | "pause" | "toggle") => {
                let pause =
                    what == "pause" || what == "toggle" && session["PlayState"]["IsPaused"] != true;
                transport(if pause { "Pause" } else { "Unpause" })?;
                done(
                    server.confirm(player, |now| {
                        (now["PlayState"]["IsPaused"] == true) == pause
                    }),
                    if pause { "Paused" } else { "Playing" },
                )
            }
            what @ ("next" | "previous") => {
                let next = what == "next";
                transport(if next { "NextTrack" } else { "PreviousTrack" })?;
                let before = session["PlayState"]["PositionTicks"].as_u64();
                done(
                    server.confirm(player, |now| {
                        now["NowPlayingItem"]["Id"] != session["NowPlayingItem"]["Id"]
                            || !next && now["PlayState"]["PositionTicks"].as_u64() < before
                    }),
                    if next { "Skipped" } else { "Went back" },
                )
            }
            "stop" => {
                transport("Stop")?;
                done(
                    server.confirm(player, |now| now.get("NowPlayingItem").is_none()),
                    "Stopped",
                )
            }
            _ => Err("unknown control".to_owned()),
        },
        "seek" => {
            let wanted = number("value")?.max(0) as u64;
            transport(&format!("Seek?seekPositionTicks={}", wanted * TICKS))?;
            done(
                server.confirm(player, |now| {
                    now["PlayState"]["PositionTicks"]
                        .as_u64()
                        .is_some_and(|at| (at / TICKS).abs_diff(wanted) < 15_000)
                }),
                "Moved",
            )
        }
        "volume" => {
            command(
                "SetVolume",
                json!({"Volume": number("value")?.clamp(0, 100).to_string()}),
            )?;
            Ok(String::new())
        }
        "audio" | "subtitle" => {
            let stream = number("stream")?;
            let (name, key) = if action == "audio" {
                ("SetAudioStreamIndex", "AudioStreamIndex")
            } else {
                ("SetSubtitleStreamIndex", "SubtitleStreamIndex")
            };
            command(name, json!({"Index": stream.to_string()}))?;
            done(
                server.confirm(player, |now| now["PlayState"][key].as_i64() == Some(stream)),
                "Changed",
            )
        }
        _ => Err(format!("unknown jellyfin action {action}")),
    }
}

fn server(config: &Config) -> Result<Server, String> {
    Server::of(
        &config
            .account("jellyfin")
            .ok_or("Add Jellyfin in Slate on the PC, under Connections")?,
    )
}

pub fn register(registry: &mut Registry) {
    registry.service(&SERVICE);
    let config = registry.config.clone();
    registry.topic("jellyfin", move |hub| {
        let lists = Lists::default();
        hub.collect("jellyfin", Duration::from_secs(1), move || {
            Some(
                server(&config)
                    .and_then(|server| state(&server, &lists))
                    .unwrap_or_else(|why| json!({"ready": false, "why": why})),
            )
        })
    });
    let (hub, config) = (registry.hub.clone(), registry.config.clone());
    registry.family("jellyfin", &[], move |message| {
        let server = server(&config)?;
        match message["act"].as_str().unwrap_or_default() {
            "jellyfin.browse" => browse(&server, message),
            "jellyfin.art" => picture(&server, message),
            act => {
                let done = change(&server, act.trim_start_matches("jellyfin."), message);
                hub.poke("jellyfin");
                done.map(|said| match said.as_str() {
                    "" => Value::Null,
                    _ => said.into(),
                })
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::fake;
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn at(address: String) -> Server {
        Server {
            address,
            key: "k".to_owned(),
            name: String::new(),
        }
    }

    #[test]
    fn sessions_become_players_and_what_they_play() {
        let (players, playing) = reduce(&[
            json!({"Id": "a", "DeviceName": "TV", "SupportsRemoteControl": true}),
            json!({"Id": "b", "DeviceName": "Web", "SupportsRemoteControl": false,
                "NowPlayingItem": {"Id": "i", "Name": "Pilot", "Type": "Episode", "SeriesName": "Show", "SeriesId": "s",
                    "ParentIndexNumber": 1, "IndexNumber": 1, "RunTimeTicks": 600_000_000u64,
                    "MediaStreams": [{"Type": "Audio", "Index": 1, "DisplayTitle": "English"}]},
                "PlayState": {"PositionTicks": 100_000_000u64, "IsPaused": true, "AudioStreamIndex": 1}}),
        ]);
        assert_eq!(players.len(), 1);
        assert_eq!(playing[0]["duration"], 60_000);
        assert_eq!(playing[0]["position"], 10_000);
        assert_eq!(playing[0]["art"], "s");
        assert_eq!(playing[0]["audio"][0]["on"], true);
    }

    #[test]
    fn a_player_without_remote_control_is_left_alone() {
        let (address, heard) = fake::server(|_| {
            (
                200,
                r#"[{"Id":"a","SupportsRemoteControl":false}]"#.to_owned(),
            )
        });
        assert_eq!(
            change(
                &at(address),
                "control",
                &json!({"player": "a", "what": "stop"})
            ),
            Err("That player does not allow remote control".to_owned())
        );
        assert_eq!(heard.try_iter().count(), 1);
    }

    #[test]
    fn a_pause_is_asked_and_read_back() {
        let paused = AtomicBool::new(false);
        let (address, heard) = fake::server(move |line| {
            if line.starts_with("POST /Sessions/a/Playing/Pause") {
                paused.store(true, Ordering::Relaxed);
            }
            (
                200,
                json!([{"Id": "a", "SupportsRemoteControl": true, "PlayState": {"IsPaused": paused.load(Ordering::Relaxed)}}]).to_string(),
            )
        });
        assert_eq!(
            change(
                &at(address),
                "control",
                &json!({"player": "a", "what": "toggle"})
            )
            .unwrap(),
            "Paused"
        );
        assert!(
            heard
                .try_iter()
                .any(|line| line.starts_with("POST /Sessions/a/Playing/Pause"))
        );
    }
}
