use super::{agent, identifier, in_background, said, text, web_address, xml};
use crate::apps::{base64, open_link};
use crate::config::Config;
use crate::registry::Registry;
use crate::server::now_ms;
use crate::services::{Account, Ask, Field, Service};
use crate::wait::until;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const CLOUD: &str = "https://plex.tv/api/v2";
const SIGN_IN: Duration = Duration::from_secs(300);
const LISTS: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(6);
const SEARCH_AGAIN: Duration = Duration::from_secs(60);
const LARGEST_PICTURE: u64 = 3 * 1024 * 1024;

static SIGNING_IN: AtomicBool = AtomicBool::new(false);
type Search = (String, Instant, Result<String, String>);

static FOUND: Mutex<Option<Search>> = Mutex::new(None);

pub static SERVICE: Service = Service {
    id: "plex",
    name: "Plex",
    about: "Play, browse and control your Plex players from the device",
    group: "Media",
    help: "Save, then sign in on the page that opens and press Check. Leave the address empty to use the server of your account. A token can be typed instead of signing in.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "address",
            title: "Server address",
            ask: Ask::Text("http://server:32400"),
            needed: false,
        },
        Field {
            key: "token",
            title: "Token",
            ask: Ask::Secret("Filled in when you sign in"),
            needed: false,
        },
    ],
    topics: &["plex"],
    check,
};

fn check(account: &Account) -> Result<String, String> {
    if account.secret("token").is_none() {
        sign_in(account.clone())?;
        return Err("Sign in on the page that just opened on this PC, then press Check".to_owned());
    }
    let about = Server::of(account)?.get("/")?;
    Ok(format!(
        "Connected to {}",
        text(&about["MediaContainer"]["friendlyName"])
    ))
}

fn client(account: &Account) -> String {
    format!("slate-{}", account.id)
}

pub fn abandon_sign_in() {
    SIGNING_IN.store(false, Ordering::Relaxed);
}

fn sign_in(account: Account) -> Result<(), String> {
    if SIGNING_IN.swap(true, Ordering::Relaxed) {
        return Ok(());
    }
    let started = (|| {
        let pin: Value = agent()
            .post(format!("{CLOUD}/pins?strong=true"))
            .header("Accept", "application/json")
            .header("X-Plex-Product", "Slate")
            .header("X-Plex-Client-Identifier", client(&account))
            .send_empty()
            .and_then(|mut reply| reply.body_mut().read_json())
            .map_err(|error| said("plex.tv", error))?;
        open_link(&format!(
            "https://app.plex.tv/auth#?clientID={}&code={}&context%5Bdevice%5D%5Bproduct%5D=Slate",
            client(&account),
            text(&pin["code"])
        ))?;
        Ok::<_, String>(text(&pin["id"]))
    })();
    let id = started.inspect_err(|_| SIGNING_IN.store(false, Ordering::Relaxed))?;
    in_background("plex sign in", move || {
        let until = Instant::now() + SIGN_IN;
        while Instant::now() < until && SIGNING_IN.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_secs(2));
            let pin = agent()
                .get(format!("{CLOUD}/pins/{id}"))
                .header("Accept", "application/json")
                .header("X-Plex-Client-Identifier", client(&account))
                .call()
                .and_then(|mut reply| reply.body_mut().read_json::<Value>());
            if let Ok(pin) = pin
                && let Some(token) = pin["authToken"].as_str()
            {
                if let Err(error) = account.keep_secret("token", token) {
                    crate::log::write(&format!("The Plex token was not saved: {error}"));
                }
                break;
            }
        }
        SIGNING_IN.store(false, Ordering::Relaxed);
    });
    Ok(())
}

struct Server {
    address: String,
    token: String,
    client: String,
}

impl Server {
    fn of(account: &Account) -> Result<Self, String> {
        let token = account
            .secret("token")
            .ok_or("Sign in to Plex in Slate on the PC, under Mods")?;
        let client = client(account);
        let address = if account.text("address").is_empty() {
            discover(&token, &client)?
        } else {
            web_address(account, "address")?
        };
        Ok(Self {
            address,
            token,
            client,
        })
    }

    fn request(&self, method: &str, path: &str, target: Option<&str>) -> Result<String, String> {
        let url = format!("{}{path}", self.address);
        let agent = agent();
        let mut reply = if method == "GET" {
            let mut request = agent
                .get(&url)
                .header("Accept", "application/json")
                .header("X-Plex-Token", &self.token)
                .header("X-Plex-Client-Identifier", &self.client)
                .header("X-Plex-Product", "Slate");
            if let Some(target) = target {
                request = request.header("X-Plex-Target-Client-Identifier", target);
            }
            request.call()
        } else {
            agent
                .post(&url)
                .header("Accept", "application/json")
                .header("X-Plex-Token", &self.token)
                .header("X-Plex-Client-Identifier", &self.client)
                .send_empty()
        }
        .map_err(|error| {
            if !matches!(error, ureq::Error::StatusCode(_)) {
                *FOUND.lock().unwrap() = None;
            }
            said("The Plex server", error)
        })?;
        reply
            .body_mut()
            .read_to_string()
            .map_err(|error| said("The Plex server", error))
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        serde_json::from_str(&self.request("GET", path, None)?)
            .map_err(|_| "The Plex server sent something Slate cannot read".to_owned())
    }

    fn list(&self, path: &str, field: &str) -> Result<Vec<Value>, String> {
        Ok(self.get(path)?["MediaContainer"][field]
            .as_array()
            .cloned()
            .unwrap_or_default())
    }

    fn items(&self, path: &str) -> Result<Vec<Value>, String> {
        Ok(self.list(path, "Metadata")?.iter().map(item).collect())
    }

    fn sessions(&self) -> Result<Vec<Value>, String> {
        self.list("/status/sessions", "Metadata")
    }
}

fn discover(token: &str, client: &str) -> Result<String, String> {
    if let Some((for_token, at, found)) = FOUND.lock().unwrap().as_ref()
        && for_token == token
        && (found.is_ok() || at.elapsed() < SEARCH_AGAIN)
    {
        return found.clone();
    }
    let found = agent()
        .get(format!("{CLOUD}/resources?includeHttps=1"))
        .header("Accept", "application/json")
        .header("X-Plex-Token", token)
        .header("X-Plex-Client-Identifier", client)
        .call()
        .and_then(|mut reply| reply.body_mut().read_json::<Value>())
        .map_err(|error| said("plex.tv", error))
        .and_then(|resources| {
            nearest(&resources).ok_or_else(|| {
                "Your Plex account has no server. Type the server address instead".to_owned()
            })
        });
    *FOUND.lock().unwrap() = Some((token.to_owned(), Instant::now(), found.clone()));
    found
}

fn nearest(resources: &Value) -> Option<String> {
    let server = resources.as_array()?.iter().find(|resource| {
        resource["owned"] == true
            && resource["provides"]
                .as_str()
                .is_some_and(|provides| provides.contains("server"))
    })?;
    let connections = server["connections"].as_array()?;
    connections
        .iter()
        .find(|connection| connection["local"] == true)
        .or_else(|| connections.first())
        .and_then(|connection| connection["uri"].as_str())
        .map(str::to_owned)
}

fn item(found: &Value) -> Value {
    let kind = text(&found["type"]);
    let key = text(&found["ratingKey"]);
    let id = if kind == "playlist" {
        format!("playlist:{key}")
    } else {
        format!("item:{key}")
    };
    let (title, sub) = named(found);
    let duration = found["duration"].as_f64().unwrap_or_default();
    json!({
        "id": id,
        "title": title,
        "sub": sub,
        "art": art(found),
        "open": matches!(kind.as_str(), "show" | "season" | "artist" | "album"),
        "play": true,
        "progress": found["viewOffset"].as_f64().filter(|_| duration > 0.).map(|at| at / duration),
    })
}

fn named(found: &Value) -> (String, String) {
    let title = text(&found["title"]);
    match found["type"].as_str() {
        Some("episode") => (
            text(&found["grandparentTitle"]),
            format!(
                "S{} E{} · {title}",
                text(&found["parentIndex"]),
                text(&found["index"])
            ),
        ),
        Some("track") => (title, text(&found["grandparentTitle"])),
        Some("season") => (text(&found["parentTitle"]), title),
        Some("album") => (title, text(&found["parentTitle"])),
        _ => (title, text(&found["year"])),
    }
}

fn art(found: &Value) -> String {
    let episode = found["type"] == "episode";
    ["grandparentThumb", "thumb", "parentThumb", "composite"]
        .iter()
        .skip(usize::from(!episode))
        .map(|key| text(&found[*key]))
        .find(|path| !path.is_empty())
        .unwrap_or_default()
}

fn kind_of(type_: &str) -> &'static str {
    match type_ {
        "track" | "album" | "artist" | "audio" => "music",
        "photo" => "photo",
        _ => "video",
    }
}

fn streams(session: &Value, kind: u64) -> Vec<Value> {
    session["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|stream| stream["streamType"].as_u64() == Some(kind))
        .map(|stream| {
            json!({
                "id": text(&stream["id"]),
                "title": text(&stream["displayTitle"]),
                "on": stream["selected"] == true,
            })
        })
        .collect()
}

struct Timeline {
    volume: Option<u64>,
    queue: Option<u64>,
    entry: String,
}

#[derive(Default)]
struct Plex {
    command: AtomicU64,
    lists: Mutex<Option<(Instant, String, Value, Value)>>,
}

impl Plex {
    fn command_id(&self) -> u64 {
        self.command.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn send(&self, server: &Server, player: &str, what: &str) -> Result<(), String> {
        let and = if what.contains('?') { '&' } else { '?' };
        server
            .request(
                "GET",
                &format!(
                    "/player/playback/{what}{and}commandID={}",
                    self.command_id()
                ),
                Some(player),
            )
            .map(drop)
            .map_err(|_| "The player did not take that".to_owned())
    }

    fn timeline(&self, server: &Server, player: &str, kind: &str) -> Option<Timeline> {
        let path = format!(
            "/player/timeline/poll?wait=0&commandID={}",
            self.command_id()
        );
        let reply = server.request("GET", &path, Some(player)).ok()?;
        let line = xml::elements(&reply, "Timeline")
            .into_iter()
            .find(|line| line.attributes.get("type").is_some_and(|of| of == kind))?;
        let number = |key: &str| line.attributes.get(key)?.parse().ok();
        Some(Timeline {
            volume: number("volume"),
            queue: number("playQueueID"),
            entry: line
                .attributes
                .get("playQueueItemID")
                .cloned()
                .unwrap_or_default(),
        })
    }

    fn playing(&self, server: &Server, session: &Value, controllable: &[String]) -> Value {
        let player = text(&session["Player"]["machineIdentifier"]);
        let control = controllable.contains(&player);
        let kind = kind_of(session["type"].as_str().unwrap_or_default());
        let (title, sub) = named(session);
        let state = match session["Player"]["state"].as_str() {
            Some("paused") => "paused",
            _ => "playing",
        };
        let timeline = control
            .then(|| self.timeline(server, &player, kind))
            .flatten();
        let queue = timeline
            .as_ref()
            .and_then(|at| {
                let tracks = server
                    .list(&format!("/playQueues/{}?window=30", at.queue?), "Metadata")
                    .ok()?;
                Some(
                    tracks
                        .iter()
                        .map(|track| {
                            let (title, sub) = named(track);
                            let id = text(&track["playQueueItemID"]);
                            json!({"on": id == at.entry, "id": id, "title": title, "sub": sub, "art": art(track)})
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .unwrap_or_default();
        json!({
            "player": player,
            "name": text(&session["Player"]["title"]),
            "user": text(&session["User"]["title"]),
            "state": state,
            "title": title,
            "sub": sub,
            "item": text(&session["ratingKey"]),
            "art": art(session),
            "position": session["viewOffset"].as_u64().unwrap_or_default(),
            "duration": session["duration"].as_u64().unwrap_or_default(),
            "at": (state == "playing").then(now_ms),
            "control": control,
            "volume": timeline.as_ref().and_then(|at| at.volume),
            "audio": streams(session, 2),
            "subtitles": streams(session, 3),
            "queue": queue,
        })
    }

    fn lists(&self, server: &Server) -> Result<(Value, Value), String> {
        let mut known = self.lists.lock().unwrap();
        if let Some((at, address, continuing, latest)) = known.as_ref()
            && at.elapsed() < LISTS
            && *address == server.address
        {
            return Ok((continuing.clone(), latest.clone()));
        }
        let page = "X-Plex-Container-Start=0&X-Plex-Container-Size=20";
        let continuing = Value::from(server.items(&format!("/library/onDeck?{page}"))?);
        let latest = Value::from(server.items(&format!("/library/recentlyAdded?{page}"))?);
        *known = Some((
            Instant::now(),
            server.address.clone(),
            continuing.clone(),
            latest.clone(),
        ));
        Ok((continuing, latest))
    }

    fn state(&self, server: &Server) -> Result<Value, String> {
        let clients = server.list("/clients", "Server")?;
        let players = clients
            .iter()
            .map(|client| {
                json!({
                    "id": text(&client["machineIdentifier"]),
                    "name": text(&client["name"]),
                    "product": text(&client["product"]),
                    "control": text(&client["protocolCapabilities"]).contains("playback"),
                })
            })
            .collect::<Vec<_>>();
        let controllable = players
            .iter()
            .filter(|player| player["control"] == true)
            .map(|player| text(&player["id"]))
            .collect::<Vec<_>>();
        let playing = server
            .sessions()?
            .iter()
            .map(|session| self.playing(server, session, &controllable))
            .collect::<Vec<_>>();
        let (continuing, latest) = self.lists(server)?;
        Ok(json!({
            "ready": true,
            "players": players,
            "playing": playing,
            "continuing": continuing,
            "latest": latest,
        }))
    }

    fn browse(&self, server: &Server, at: &str) -> Result<Value, String> {
        let number = |id: &str| {
            id.parse::<u64>()
                .map_err(|_| "That is not something Slate listed".to_owned())
        };
        let (kind, id) = at.split_once(':').unwrap_or((at, ""));
        let items = match kind {
            "" => {
                let mut roots =
                    vec![json!({"id": "playlists", "title": "Playlists", "open": true})];
                roots.extend(server.list("/library/sections", "Directory")?.iter().map(
                    |library| {
                        json!({"id": format!("library:{}", text(&library["key"])), "title": text(&library["title"]), "open": true})
                    },
                ));
                roots
            }
            "playlists" => server.items("/playlists")?,
            "library" => server.items(&format!(
                "/library/sections/{}/all?X-Plex-Container-Start=0&X-Plex-Container-Size=300",
                number(id)?
            ))?,
            "item" => server.items(&format!("/library/metadata/{}/children", number(id)?))?,
            _ => return Err("That is not something Slate listed".to_owned()),
        };
        Ok(json!({"items": items}))
    }

    fn start(&self, server: &Server, player: &str, item: &str) -> Result<String, String> {
        let unknown = || "That is not something Slate listed".to_owned();
        let (kind, id) = item.split_once(':').ok_or_else(unknown)?;
        let id: u64 = id.parse().map_err(|_| unknown())?;
        let machine = text(&server.get("/identity")?["MediaContainer"]["machineIdentifier"]);
        let (about, field, source) = if kind == "playlist" {
            (
                format!("/playlists/{id}"),
                "playlistType",
                format!("playlistID={id}"),
            )
        } else {
            (
                format!("/library/metadata/{id}"),
                "type",
                format!(
                    "uri=server%3A%2F%2F{machine}%2Fcom.plexapp.plugins.library%2Flibrary%2Fmetadata%2F{id}"
                ),
            )
        };
        let of = kind_of(&text(
            &server.get(&about)?["MediaContainer"]["Metadata"][0][field],
        ));
        let queued: Value = serde_json::from_str(&server.request(
            "POST",
            &format!(
                "/playQueues?type={}&{source}&shuffle=0&continuous=0&repeat=0",
                if of == "music" { "audio" } else { of }
            ),
            None,
        )?)
        .map_err(|_| "The Plex server sent something Slate cannot read".to_owned())?;
        let container = &queued["MediaContainer"];
        let queue = text(&container["playQueueID"]);
        let chosen = text(&container["playQueueSelectedMetadataItemID"]);
        let first = container["Metadata"]
            .as_array()
            .and_then(|list| {
                list.iter()
                    .find(|track| text(&track["ratingKey"]) == chosen)
                    .or_else(|| list.first())
            })
            .ok_or("There is nothing to play in that")?;
        let (scheme, place) = server
            .address
            .split_once("://")
            .ok_or("The server address is not valid")?;
        let (host, port) = place
            .rsplit_once(':')
            .unwrap_or((place, if scheme == "https" { "443" } else { "80" }));
        self.send(
            server,
            player,
            &format!(
                "playMedia?type={of}&providerIdentifier=com.plexapp.plugins.library&machineIdentifier={machine}&protocol={scheme}&address={host}&port={port}&key=%2Flibrary%2Fmetadata%2F{}&containerKey=%2FplayQueues%2F{queue}%3Fown%3D1&offset={}",
                text(&first["ratingKey"]),
                first["viewOffset"].as_u64().unwrap_or_default(),
            ),
        )?;
        self.confirm(server, player, |session| {
            session["ratingKey"] == first["ratingKey"]
        })
        .then(|| format!("Playing {}", named(first).0))
        .ok_or_else(|| "The player did not start it".to_owned())
    }

    fn confirm(&self, server: &Server, player: &str, ready: impl Fn(&Value) -> bool) -> bool {
        until(PATIENCE, || {
            server.sessions().is_ok_and(|sessions| {
                sessions.iter().any(|session| {
                    session["Player"]["machineIdentifier"] == player && ready(session)
                })
            })
        })
    }

    fn change(&self, server: &Server, action: &str, message: &Value) -> Result<String, String> {
        let player = identifier(message, "player").or_else(|_| identifier(message, "id"))?;
        let number = |key: &str| {
            message[key]
                .as_u64()
                .or_else(|| message[key].as_str()?.parse().ok())
                .ok_or_else(|| "A number is needed".to_owned())
        };
        if action == "start" {
            let item = message["item"].as_str().ok_or("Choose something to play")?;
            return self.start(server, player, item);
        }
        let session = server
            .sessions()?
            .into_iter()
            .find(|session| session["Player"]["machineIdentifier"] == player)
            .ok_or("Nothing is playing there")?;
        let kind = kind_of(session["type"].as_str().unwrap_or_default());
        let send = |what: String| self.send(server, player, &format!("{what}type={kind}"));
        let done = |done: bool, said: &str| {
            done.then(|| said.to_owned())
                .ok_or_else(|| "The player did not change".to_owned())
        };
        match action {
            "control" => match message["what"].as_str().unwrap_or_default() {
                what @ ("play" | "pause" | "toggle") => {
                    let pause = what == "pause"
                        || what == "toggle" && session["Player"]["state"] != "paused";
                    send(format!("{}?", if pause { "pause" } else { "play" }))?;
                    let wanted = if pause { "paused" } else { "playing" };
                    done(
                        self.confirm(server, player, |now| now["Player"]["state"] == wanted),
                        if pause { "Paused" } else { "Playing" },
                    )
                }
                what @ ("next" | "previous") => {
                    let next = what == "next";
                    send(format!(
                        "{}?",
                        if next { "skipNext" } else { "skipPrevious" }
                    ))?;
                    let before = session["viewOffset"].as_u64().unwrap_or_default();
                    done(
                        self.confirm(server, player, |now| {
                            now["ratingKey"] != session["ratingKey"]
                                || !next && now["viewOffset"].as_u64().unwrap_or_default() < before
                        }),
                        if next { "Skipped" } else { "Went back" },
                    )
                }
                "stop" => {
                    send("stop?".to_owned())?;
                    done(
                        until(PATIENCE, || {
                            server.sessions().is_ok_and(|sessions| {
                                sessions
                                    .iter()
                                    .all(|now| now["Player"]["machineIdentifier"] != player)
                            })
                        }),
                        "Stopped",
                    )
                }
                _ => Err("unknown control".to_owned()),
            },
            "seek" => {
                let wanted = number("value")?;
                send(format!("seekTo?offset={wanted}&"))?;
                done(
                    self.confirm(server, player, |now| {
                        now["viewOffset"]
                            .as_u64()
                            .is_some_and(|at| at.abs_diff(wanted) < 15_000)
                    }),
                    "Moved",
                )
            }
            "volume" => {
                send(format!(
                    "setParameters?volume={}&",
                    number("value")?.min(100)
                ))?;
                Ok(String::new())
            }
            "audio" | "subtitle" => {
                let stream = number("stream")?;
                let of = if action == "audio" { 2 } else { 3 };
                send(format!("setStreams?{action}StreamID={stream}&"))?;
                done(
                    self.confirm(server, player, |now| {
                        let selected = streams(now, of)
                            .iter()
                            .find(|one| one["on"] == true)
                            .map_or(0, |one| text(&one["id"]).parse().unwrap_or_default());
                        selected == stream
                    }),
                    "Changed",
                )
            }
            "jump" => {
                let entry = number("entry")?;
                let queue = self
                    .timeline(server, player, kind)
                    .and_then(|at| at.queue)
                    .ok_or("This player does not share its queue")?;
                let key = server
                    .list(&format!("/playQueues/{queue}?window=200"), "Metadata")?
                    .iter()
                    .find(|track| track["playQueueItemID"].as_u64() == Some(entry))
                    .map(|track| text(&track["ratingKey"]))
                    .ok_or("That is no longer in the queue")?;
                send(format!(
                    "skipTo?key=%2Flibrary%2Fmetadata%2F{key}&playQueueItemID={entry}&"
                ))?;
                done(
                    self.confirm(server, player, |now| text(&now["ratingKey"]) == key),
                    "Playing it",
                )
            }
            _ => Err(format!("unknown plex action {action}")),
        }
    }
}

fn picture(server: &Server, art: &str) -> Result<Value, String> {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'/';
    if !(art.starts_with("/library/") || art.starts_with("/playlists/")) || !art.bytes().all(plain)
    {
        return Err("That is not a picture Slate listed".to_owned());
    }
    let bytes = agent()
        .get(format!(
            "{}/photo/:/transcode?width=300&height=450&minSize=1&url={}",
            server.address,
            art.replace('/', "%2F")
        ))
        .header("X-Plex-Token", &server.token)
        .call()
        .and_then(|mut reply| {
            reply
                .body_mut()
                .with_config()
                .limit(LARGEST_PICTURE)
                .read_to_vec()
        })
        .map_err(|error| said("The Plex server", error))?;
    Ok(base64(&bytes).into())
}

fn server(config: &Config) -> Result<Server, String> {
    Server::of(
        &config
            .account("plex")
            .ok_or("Add Plex in Slate on the PC, under Mods")?,
    )
}

pub fn register(registry: &mut Registry) {
    let plex = Arc::new(Plex::default());
    registry.service(&SERVICE);
    let (watched, config) = (plex.clone(), registry.config.clone());
    registry.topic("plex", move |hub| {
        hub.collect("plex", Duration::from_secs(1), move || {
            Some(
                server(&config)
                    .and_then(|server| watched.state(&server))
                    .unwrap_or_else(|why| json!({"ready": false, "why": why})),
            )
        })
    });
    let (hub, config) = (registry.hub.clone(), registry.config.clone());
    registry.family("plex", &[], move |message| {
        let server = server(&config)?;
        match message["act"].as_str().unwrap_or_default() {
            "plex.browse" => plex.browse(&server, message["at"].as_str().unwrap_or_default()),
            "plex.art" => picture(&server, message["art"].as_str().unwrap_or_default()),
            act => {
                let done = plex.change(&server, act.trim_start_matches("plex."), message);
                hub.poke("plex");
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

    fn at(address: String) -> Server {
        Server {
            address,
            token: "t".to_owned(),
            client: "c".to_owned(),
        }
    }

    #[test]
    fn a_session_is_reduced_to_what_the_tablet_shows() {
        let session = json!({
            "type": "episode", "title": "Pilot", "grandparentTitle": "Show", "parentIndex": 1, "index": 2,
            "ratingKey": "9", "grandparentThumb": "/library/metadata/1/thumb/2", "duration": 1000, "viewOffset": 250,
            "Player": {"machineIdentifier": "p1", "title": "TV", "state": "paused"},
            "Media": [{"Part": [{"Stream": [
                {"id": 5, "streamType": 2, "displayTitle": "English", "selected": true},
                {"id": 6, "streamType": 3, "displayTitle": "French"},
            ]}]}],
        });
        let shown = Plex::default().playing(&at("http://127.0.0.1:1".to_owned()), &session, &[]);
        assert_eq!(shown["title"], "Show");
        assert_eq!(shown["sub"], "S1 E2 · Pilot");
        assert_eq!(shown["art"], "/library/metadata/1/thumb/2");
        assert_eq!(shown["audio"][0]["on"], true);
        assert_eq!(shown["subtitles"][0]["title"], "French");
        assert_eq!(shown["control"], false);
    }

    #[test]
    fn a_pause_is_only_reported_once_the_server_says_paused() {
        let paused = AtomicBool::new(false);
        let (address, heard) = fake::server(move |line| {
            if line.contains("/player/playback/pause") {
                paused.store(true, Ordering::Relaxed);
            }
            let state = if paused.load(Ordering::Relaxed) {
                "paused"
            } else {
                "playing"
            };
            (
                200,
                json!({"MediaContainer": {"Metadata": [{"type": "track", "Player": {"machineIdentifier": "p1", "state": state}}]}}).to_string(),
            )
        });
        let said = Plex::default().change(
            &at(address),
            "control",
            &json!({"player": "p1", "what": "pause"}),
        );
        assert_eq!(said.unwrap(), "Paused");
        assert!(
            heard
                .try_iter()
                .any(|line| line.starts_with("GET /player/playback/pause?type=music&commandID="))
        );
    }

    #[test]
    fn nothing_is_sent_to_an_idle_player_and_odd_pictures_are_refused() {
        let (address, heard) = fake::server(|_| (200, r#"{"MediaContainer":{}}"#.to_owned()));
        let server = at(address);
        assert_eq!(
            Plex::default().change(&server, "seek", &json!({"player": "p1", "value": 1})),
            Err("Nothing is playing there".to_owned())
        );
        assert!(picture(&server, "/library/../identity?x").is_err());
        assert_eq!(heard.try_iter().count(), 1);
    }

    #[test]
    fn a_search_that_failed_waits_and_a_server_that_went_away_is_searched_again() {
        let failed = Err("plex.tv did not answer".to_owned());
        *FOUND.lock().unwrap() = Some(("t".to_owned(), Instant::now(), failed.clone()));
        assert_eq!(discover("t", "c"), failed);
        let gone = "http://127.0.0.1:1".to_owned();
        *FOUND.lock().unwrap() = Some(("t".to_owned(), Instant::now(), Ok(gone.clone())));
        assert!(at(gone).request("GET", "/", None).is_err());
        assert!(FOUND.lock().unwrap().is_none());
    }

    #[test]
    fn the_local_address_of_an_owned_server_is_preferred() {
        let resources = json!([
            {"provides": "player", "owned": true, "connections": []},
            {"provides": "server", "owned": true, "connections": [
                {"local": false, "uri": "https://far"}, {"local": true, "uri": "https://near"}]},
        ]);
        assert_eq!(nearest(&resources).unwrap(), "https://near");
    }
}
