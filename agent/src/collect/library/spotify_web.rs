use super::{in_background, text};
use crate::apps::{base64, open_link};
use crate::config::Config;
use crate::server::random;
use crate::services::{Account, Ask, Field, Service};
use ring::digest::{SHA256, digest};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const API: &str = "https://api.spotify.com/v1";
const ACCOUNTS: &str = "https://accounts.spotify.com";
const PORT: u16 = 47833;
const SIGN_IN: Duration = Duration::from_secs(300);
const SCOPES: &str = "user-read-playback-state user-read-currently-playing user-modify-playback-state user-library-read user-library-modify user-read-recently-played user-follow-read playlist-read-private playlist-read-collaborative playlist-modify-private playlist-modify-public";
const PLAYER_FRESH: Duration = Duration::from_secs(4);
const TAKES_EFFECT: Duration = Duration::from_millis(700);
const QUEUE_FRESH: Duration = Duration::from_secs(15);
const PLAYLISTS_FRESH: Duration = Duration::from_secs(300);
const PACE: Duration = Duration::from_millis(100);
const PAGE: usize = 30;
const MOST_PLAYLISTS: usize = 200;
const MOST_SONGS: usize = 5_000;
const MOST_SKIPS: usize = 20;

static SIGNING_IN: AtomicBool = AtomicBool::new(false);

pub static SERVICE: Service = Service {
    id: "spotify",
    name: "Spotify",
    about: "Queue, playlists and search from your own Spotify app",
    group: "Media",
    help: "Create an app on the Spotify developer page and add http://127.0.0.1:47833/spotify as a redirect address. Save its client ID here, sign in on the page that opens, then press Check. Changing playback needs Spotify Premium.",
    page: "https://developer.spotify.com/dashboard",
    many: false,
    fields: &[
        Field {
            key: "client",
            title: "Client ID",
            ask: Ask::Text(""),
            needed: true,
        },
        Field {
            key: "refresh",
            title: "Sign-in",
            ask: Ask::Secret("Filled in when you sign in"),
            needed: false,
        },
    ],
    topics: &["spotify"],
    check,
};

fn check(account: &Account) -> Result<String, String> {
    if account.secret("refresh").is_none() {
        sign_in(account.clone())?;
        return Err("Sign in on the page that just opened on this PC, then press Check".to_owned());
    }
    let session = Session::new(API, ACCOUNTS);
    let me = session.request(account, "GET", "/me", None)?;
    Ok(format!("Signed in as {}", text(&me["display_name"])))
}

fn url_safe(bytes: &[u8]) -> String {
    base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

fn escaped(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn redirect() -> String {
    format!("http://127.0.0.1:{PORT}/spotify")
}

pub fn abandon_sign_in() {
    SIGNING_IN.store(false, Ordering::Relaxed);
}

fn sign_in(account: Account) -> Result<(), String> {
    if SIGNING_IN.swap(true, Ordering::Relaxed) {
        return Ok(());
    }
    let started = (|| {
        let random = |()| random::<32>().map_err(|error| error.to_string());
        let verifier = url_safe(&random(())?);
        let state = url_safe(&random(())?);
        let listener = TcpListener::bind(("127.0.0.1", PORT))
            .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
            .map_err(|error| format!("Slate could not wait for Spotify: {error}"))?;
        open_link(&format!(
            "{ACCOUNTS}/authorize?client_id={}&response_type=code&redirect_uri={}&state={state}&code_challenge_method=S256&code_challenge={}&scope={}",
            escaped(account.text("client")),
            escaped(&redirect()),
            url_safe(digest(&SHA256, verifier.as_bytes()).as_ref()),
            escaped(SCOPES),
        ))?;
        Ok::<_, String>((listener, verifier, state))
    })();
    let (listener, verifier, state) =
        started.inspect_err(|_| SIGNING_IN.store(false, Ordering::Relaxed))?;
    in_background("spotify sign in", move || {
        if let Some(code) = code(&listener, &state) {
            let done = token(
                ACCOUNTS,
                &[
                    ("grant_type", "authorization_code"),
                    ("code", &code),
                    ("redirect_uri", &redirect()),
                    ("client_id", account.text("client")),
                    ("code_verifier", &verifier),
                ],
            )
            .and_then(|reply| account.keep_secret("refresh", &text(&reply["refresh_token"])));
            if let Err(why) = done {
                crate::log::write(&format!("Spotify sign in: {why}"));
            }
        }
        SIGNING_IN.store(false, Ordering::Relaxed);
    });
    Ok(())
}

fn answered(request: &str, state: &str) -> Option<String> {
    let query = request
        .split_whitespace()
        .nth(1)?
        .strip_prefix("/spotify?")?;
    let value = |name: &str| {
        query
            .split('&')
            .find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
    };
    (value("state")? == state).then(|| value("code").map(str::to_owned))?
}

fn code(listener: &TcpListener, state: &str) -> Option<String> {
    let until = Instant::now() + SIGN_IN;
    while Instant::now() < until && SIGNING_IN.load(Ordering::Relaxed) {
        let Ok((mut socket, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(200));
            continue;
        };
        let mut request = [0; 4096];
        let read = socket
            .set_nonblocking(false)
            .and_then(|()| socket.set_read_timeout(Some(Duration::from_secs(2))))
            .and_then(|()| socket.read(&mut request))
            .unwrap_or(0);
        let found = answered(&String::from_utf8_lossy(&request[..read]), state);
        let say = if found.is_some() {
            "You can close this page and go back to Slate."
        } else {
            "Slate did not get a sign-in here."
        };
        let _ = write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{say}",
            say.len()
        );
        if found.is_some() {
            return found;
        }
    }
    None
}

fn token(accounts: &str, fields: &[(&str, &str)]) -> Result<Value, String> {
    let body = fields
        .iter()
        .map(|(name, value)| format!("{name}={}", escaped(value)))
        .collect::<Vec<_>>()
        .join("&");
    super::agent()
        .post(format!("{accounts}/api/token"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(body)
        .and_then(|mut reply| reply.body_mut().read_json())
        .map_err(|error| match error {
            ureq::Error::StatusCode(_) => {
                "Spotify did not accept the sign-in. Sign in again in Slate on the PC".to_owned()
            }
            _ => "Spotify did not answer".to_owned(),
        })
}

struct Session {
    agent: ureq::Agent,
    api: String,
    accounts: String,
    access: Mutex<Option<(String, Instant)>>,
    wait_until: Mutex<Option<Instant>>,
}

impl Session {
    fn new(api: &str, accounts: &str) -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(10)))
                .http_status_as_error(false)
                .user_agent("Slate")
                .build()
                .into(),
            api: api.to_owned(),
            accounts: accounts.to_owned(),
            access: Mutex::default(),
            wait_until: Mutex::default(),
        }
    }

    fn access(&self, account: &Account) -> Result<String, String> {
        let mut known = self.access.lock().unwrap();
        if let Some((access, until)) = known.as_ref()
            && Instant::now() < *until
        {
            return Ok(access.clone());
        }
        let refresh = account
            .secret("refresh")
            .ok_or("Sign in to Spotify in Slate on the PC")?;
        let reply = token(
            &self.accounts,
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", &refresh),
                ("client_id", account.text("client")),
            ],
        )?;
        if let Some(next) = reply["refresh_token"].as_str() {
            account.keep_secret("refresh", next)?;
        }
        let access = text(&reply["access_token"]);
        let lasts = reply["expires_in"]
            .as_u64()
            .unwrap_or(3600)
            .saturating_sub(60);
        *known = Some((access.clone(), Instant::now() + Duration::from_secs(lasts)));
        Ok(access)
    }

    fn request(
        &self,
        account: &Account,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, String> {
        let limited = || Err("Spotify asks Slate to slow down. Try again in a moment".to_owned());
        if self
            .wait_until
            .lock()
            .unwrap()
            .is_some_and(|until| Instant::now() < until)
        {
            return limited();
        }
        let url = format!("{}{path}", self.api);
        let bearer = format!("Bearer {}", self.access(account)?);
        let agent = &self.agent;
        let body = body.map(|body| body.to_string());
        let sent = match method {
            "GET" => agent.get(&url).header("Authorization", &bearer).call(),
            "PUT" => {
                let request = agent
                    .put(&url)
                    .header("Authorization", &bearer)
                    .header("Content-Type", "application/json");
                request.send(body.unwrap_or_default())
            }
            "POST" => agent
                .post(&url)
                .header("Authorization", &bearer)
                .header("Content-Type", "application/json")
                .send(body.unwrap_or_default()),
            _ => agent
                .delete(&url)
                .header("Authorization", &bearer)
                .header("Content-Type", "application/json")
                .force_send_body()
                .send(body.unwrap_or_default()),
        };
        let mut reply = sent.map_err(|_| "Spotify did not answer".to_owned())?;
        let status = reply.status().as_u16();
        if status == 429 {
            let seconds = reply
                .headers()
                .get("Retry-After")
                .and_then(|value| value.to_str().ok()?.parse().ok())
                .unwrap_or(30);
            *self.wait_until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(seconds));
            return limited();
        }
        let answer = reply.body_mut().read_to_string().unwrap_or_default();
        let answer = serde_json::from_str::<Value>(&answer).unwrap_or_default();
        match status {
            200..=299 => Ok(answer),
            401 => {
                *self.access.lock().unwrap() = None;
                Err("Spotify refused the sign-in. Try again".to_owned())
            }
            _ if answer["error"]["reason"] == "NO_ACTIVE_DEVICE" => {
                Err("Open Spotify on a device first".to_owned())
            }
            _ => Err(match answer["error"]["message"].as_str() {
                Some(why) => format!("Spotify said no: {why}"),
                None => format!("Spotify answered {status}"),
            }),
        }
    }
}

struct Playlist {
    id: String,
    name: String,
    cover: String,
    total: u64,
    snapshot: String,
    songs: HashSet<String>,
}

#[derive(Default)]
struct Library {
    read: Option<Instant>,
    playlists: Vec<Playlist>,
}

#[derive(Clone, Default)]
struct Player {
    read: Option<Instant>,
    state: Value,
    trouble: String,
    liked: Option<(String, bool)>,
    queue: Option<(String, Instant, Value)>,
}

fn id_of<'a>(uri: &'a str, kind: &str) -> Result<&'a str, String> {
    uri.strip_prefix("spotify:")
        .and_then(|rest| rest.strip_prefix(kind)?.strip_prefix(':'))
        .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .ok_or_else(|| "That is not something Spotify listed".to_owned())
}

fn song(uri: &str) -> Result<&str, String> {
    id_of(uri, "track")
        .or_else(|_| id_of(uri, "episode"))
        .map(|_| uri)
}

fn cover(found: &Value) -> String {
    let images = found["album"]["images"]
        .as_array()
        .or_else(|| found["images"].as_array());
    images
        .and_then(|list| {
            list.iter()
                .rev()
                .find(|image| image["width"].as_u64().is_none_or(|w| w >= 64))
        })
        .map(|image| text(&image["url"]))
        .unwrap_or_default()
}

fn by(found: &Value) -> String {
    found["artists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|artist| artist["name"].as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn entry(found: &Value) -> Option<Value> {
    let kind = found["type"].as_str()?;
    let sub = match kind {
        "playlist" => text(&found["owner"]["display_name"]),
        "artist" => "Artist".to_owned(),
        "episode" => text(&found["show"]["name"]),
        _ => by(found),
    };
    Some(json!({
        "Kind": if kind == "episode" { "track" } else { kind },
        "Uri": found["uri"].as_str()?,
        "Title": text(&found["name"]),
        "Sub": sub,
        "Cover": cover(found),
    }))
}

fn entries<'a>(list: &'a Value, inside: &'a [&'a str]) -> impl Iterator<Item = Value> + 'a {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(move |one| entry(inside.iter().find_map(|key| one.get(*key)).unwrap_or(one)))
}

pub struct Web {
    config: Arc<Config>,
    session: Session,
    player: Mutex<Player>,
    library: Mutex<Library>,
    reading: AtomicBool,
}

impl Web {
    pub fn new(config: Arc<Config>) -> Arc<Self> {
        Self::at(config, API, ACCOUNTS)
    }

    pub fn at(config: Arc<Config>, api: &str, accounts: &str) -> Arc<Self> {
        Arc::new(Self {
            config,
            session: Session::new(api, accounts),
            player: Mutex::default(),
            library: Mutex::default(),
            reading: AtomicBool::new(false),
        })
    }

    pub fn allows(&self, id: &str) -> bool {
        self.config.allows(id)
    }

    pub fn signed_in(&self) -> bool {
        self.config
            .account("spotify")
            .is_some_and(|account| account.secret("refresh").is_some())
    }

    fn request(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
        let account = self
            .config
            .account("spotify")
            .ok_or("Add Spotify in Slate on the PC, under Mods")?;
        self.session.request(&account, method, path, body)
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        self.request("GET", path, None)
    }

    fn me(&self) -> Result<String, String> {
        Ok(text(&self.get("/me")?["id"]))
    }

    pub fn state(self: &Arc<Self>) -> Value {
        let mut player = self.player.lock().unwrap();
        if player.read.is_none_or(|at| at.elapsed() >= PLAYER_FRESH) {
            let asked = Instant::now();
            player.read = Some(asked);
            let mut next = player.clone();
            drop(player);
            let read = self.read(&mut next);
            player = self.player.lock().unwrap();
            if player.read == Some(asked) {
                match read {
                    Ok(state) => {
                        next.state = state;
                        next.trouble.clear();
                    }
                    Err(why) => {
                        if next.trouble != why {
                            crate::log::write(&format!("spotify: {why}"));
                            next.trouble = why;
                        }
                    }
                }
                *player = next;
            }
        }
        let mut state = player.state.clone();
        drop(player);
        if state.is_null() {
            return state;
        }
        state["savedIn"] = self.saved_in(state["uri"].as_str().unwrap_or_default());
        if state["savedIn"].is_null() && !self.reading.swap(true, Ordering::Relaxed) {
            let web = self.clone();
            in_background("spotify playlists", move || {
                if let Err(why) = web.read_library() {
                    crate::log::write(&format!("spotify playlists: {why}"));
                    thread::sleep(PLAYLISTS_FRESH);
                }
                web.reading.store(false, Ordering::Relaxed);
            });
        }
        state
    }

    fn read(&self, player: &mut Player) -> Result<Value, String> {
        let now = self.get("/me/player?additional_types=track,episode")?;
        let Some(uri) = now["item"]["uri"].as_str() else {
            return Ok(Value::Null);
        };
        if player.liked.as_ref().is_none_or(|(of, _)| of != uri) {
            let found = self.get(&format!("/me/library/contains?uris={}", escaped(uri)))?;
            player.liked = Some((uri.to_owned(), found[0] == true));
        }
        if player
            .queue
            .as_ref()
            .is_none_or(|(of, at, _)| of != uri || at.elapsed() >= QUEUE_FRESH)
        {
            let queue = self.get("/me/player/queue")?;
            let queue = entries(&queue["queue"], &[]).take(PAGE).collect();
            player.queue = Some((uri.to_owned(), Instant::now(), queue));
        }
        Ok(json!({
            "full": true,
            "title": text(&now["item"]["name"]),
            "liked": player.liked.as_ref().is_some_and(|(_, liked)| *liked),
            "uri": uri,
            "volume": now["device"]["volume_percent"].as_u64().unwrap_or_default(),
            "queue": player.queue.as_ref().map(|(_, _, queue)| queue),
        }))
    }

    fn saved_in(&self, uri: &str) -> Value {
        let Ok(library) = self.library.try_lock() else {
            return Value::Null;
        };
        if library.read.is_none() {
            return Value::Null;
        }
        library
            .playlists
            .iter()
            .filter(|playlist| playlist.songs.contains(uri))
            .map(|playlist| playlist.name.clone())
            .collect()
    }

    fn read_library(&self) -> Result<(), String> {
        let me = self.me()?;
        let mut mine = Vec::new();
        let mut offset = 0;
        loop {
            let page = self.get(&format!("/me/playlists?limit=50&offset={offset}"))?;
            mine.extend(
                page["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|one| one["owner"]["id"] == *me || one["collaborative"] == true)
                    .cloned(),
            );
            offset += 50;
            if page["next"].is_null() || mine.len() >= MOST_PLAYLISTS {
                break;
            }
        }
        let known = self
            .library
            .lock()
            .unwrap()
            .playlists
            .iter()
            .map(|playlist| {
                (
                    playlist.id.clone(),
                    (playlist.snapshot.clone(), playlist.songs.clone()),
                )
            })
            .collect::<HashMap<_, _>>();
        let mut playlists = Vec::new();
        for one in mine {
            let id = text(&one["id"]);
            let snapshot = text(&one["snapshot_id"]);
            let songs = match known.get(&id) {
                Some((was, songs)) if *was == snapshot => songs.clone(),
                _ => self.songs(&id)?,
            };
            let count = &one["items"]["total"];
            playlists.push(Playlist {
                total: count
                    .as_u64()
                    .or_else(|| one["tracks"]["total"].as_u64())
                    .unwrap_or_default(),
                name: text(&one["name"]),
                cover: cover(&one),
                id,
                snapshot,
                songs,
            });
        }
        *self.library.lock().unwrap() = Library {
            read: Some(Instant::now()),
            playlists,
        };
        Ok(())
    }

    fn songs(&self, playlist: &str) -> Result<HashSet<String>, String> {
        let mut songs = HashSet::new();
        let mut offset = 0;
        loop {
            thread::sleep(PACE);
            let page = self.get(&format!(
                "/playlists/{playlist}/items?limit=50&offset={offset}&additional_types=track,episode"
            ))?;
            songs.extend(
                page["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|one| {
                        one["item"]["uri"]
                            .as_str()
                            .or_else(|| one["track"]["uri"].as_str())
                            .map(str::to_owned)
                    }),
            );
            offset += 50;
            if page["next"].is_null() || offset >= MOST_SONGS {
                return Ok(songs);
            }
        }
    }

    fn forget_player(&self) {
        let mut player = self.player.lock().unwrap();
        player.read = Instant::now().checked_sub(PLAYER_FRESH - TAKES_EFFECT);
        player.queue = None;
        player.liked = None;
    }

    pub fn volume(&self, volume: i64) -> Result<(), String> {
        let volume = volume.clamp(0, 100);
        self.request(
            "PUT",
            &format!("/me/player/volume?volume_percent={volume}"),
            None,
        )?;
        let mut player = self.player.lock().unwrap();
        if !player.state.is_null() {
            player.state["volume"] = volume.into();
            player.read = Some(Instant::now());
        }
        Ok(())
    }

    pub fn like(&self, wanted: Option<bool>) -> Result<String, String> {
        let now = self.get("/me/player?additional_types=track,episode")?;
        let uri = now["item"]["uri"]
            .as_str()
            .ok_or("Spotify is not playing anything")?;
        let path = format!("/me/library?uris={}", escaped(uri));
        let wanted = match wanted {
            Some(wanted) => wanted,
            None => self.get(&format!("/me/library/contains?uris={}", escaped(uri)))?[0] != true,
        };
        self.request(if wanted { "PUT" } else { "DELETE" }, &path, None)?;
        self.forget_player();
        Ok(if wanted {
            "Added to Liked songs"
        } else {
            "Removed from Liked songs"
        }
        .to_owned())
    }

    fn saved(&self, message: &Value) -> Result<Value, String> {
        let uri = song(message["uri"].as_str().unwrap_or_default())?;
        if self
            .library
            .lock()
            .unwrap()
            .read
            .is_none_or(|at| at.elapsed() >= PLAYLISTS_FRESH)
        {
            self.read_library()?;
        }
        let wanted = message["text"].as_str().unwrap_or_default().to_lowercase();
        let offset = message["offset"].as_u64().unwrap_or_default() as usize;
        let library = self.library.lock().unwrap();
        let mut found = library
            .playlists
            .iter()
            .filter(|playlist| playlist.name.to_lowercase().contains(&wanted))
            .collect::<Vec<_>>();
        found.sort_by_key(|playlist| !playlist.songs.contains(uri));
        let next = offset + PAGE;
        Ok(json!({
            "Next": if found.len() > next { next } else { 0 },
            "Items": found.into_iter().skip(offset).take(PAGE).map(|playlist| json!({
                "Kind": "playlist",
                "Uri": format!("spotify:playlist:{}", playlist.id),
                "Title": playlist.name,
                "Sub": format!("{} songs", playlist.total),
                "Cover": playlist.cover,
                "Active": playlist.songs.contains(uri),
            })).collect::<Vec<_>>(),
        }))
    }

    fn save(&self, playlist: &str, uri: &str, on: bool) -> Result<String, String> {
        let id = id_of(playlist, "playlist")?;
        let uri = song(uri)?;
        let path = format!("/playlists/{id}/items");
        if on {
            self.request("POST", &path, Some(json!({"uris": [uri]})))?;
        } else {
            self.request("DELETE", &path, Some(json!({"items": [{"uri": uri}]})))?;
        }
        let mut library = self.library.lock().unwrap();
        let found = library.playlists.iter_mut().find(|known| known.id == id);
        let name = match found {
            Some(known) => {
                if on {
                    known.songs.insert(uri.to_owned());
                    known.total += 1;
                } else {
                    known.songs.remove(uri);
                    known.total = known.total.saturating_sub(1);
                }
                known.snapshot.clear();
                known.name.clone()
            }
            None => "the playlist".to_owned(),
        };
        Ok(if on {
            format!("Added to {name}")
        } else {
            format!("Removed from {name}")
        })
    }

    fn create(&self, name: &str, uri: &str) -> Result<String, String> {
        let uri = song(uri)?;
        if name.trim().is_empty() {
            return Err("Name the playlist".to_owned());
        }
        let made = self.request(
            "POST",
            "/me/playlists",
            Some(json!({"name": name.trim(), "public": false})),
        )?;
        let id = text(&made["id"]);
        self.request(
            "POST",
            &format!("/playlists/{id}/items"),
            Some(json!({"uris": [uri]})),
        )?;
        self.library.lock().unwrap().playlists.insert(
            0,
            Playlist {
                id,
                name: name.trim().to_owned(),
                cover: String::new(),
                total: 1,
                snapshot: String::new(),
                songs: HashSet::from([uri.to_owned()]),
            },
        );
        Ok(format!("Made {} with the song in it", name.trim()))
    }

    fn browse(&self, name: &str, message: &Value) -> Result<Value, String> {
        let offset = message["offset"].as_u64().unwrap_or_default();
        let uri = message["uri"].as_str().unwrap_or_default();
        let paged = |path: String, inside: &'static [&'static str]| {
            let joint = if path.contains('?') { '&' } else { '?' };
            let page = self.get(&format!("{path}{joint}limit={PAGE}&offset={offset}"))?;
            Ok::<_, String>((
                entries(&page["items"], inside).collect::<Vec<_>>(),
                if page["next"].is_null() {
                    0
                } else {
                    offset + PAGE as u64
                },
            ))
        };
        let mut play = None;
        let (items, next) = match name {
            "queue" => {
                let queue = self.get("/me/player/queue")?;
                let mut items = entries(&queue["queue"], &[]).collect::<Vec<_>>();
                if let Some(mut now) = entry(&queue["currently_playing"]) {
                    now["Active"] = true.into();
                    items.insert(0, now);
                }
                (items, 0)
            }
            "playlists" => paged("/me/playlists".to_owned(), &[])?,
            "albums" => paged("/me/albums".to_owned(), &["album"])?,
            "liked" => {
                play = Some(format!("spotify:user:{}:collection", self.me()?));
                paged("/me/tracks".to_owned(), &["track", "item"])?
            }
            "recent" => {
                let page = self.get(&format!("/me/player/recently-played?limit={PAGE}"))?;
                (entries(&page["items"], &["track"]).collect(), 0)
            }
            "artists" => {
                let page = self.get("/me/following?type=artist&limit=50")?;
                (entries(&page["artists"]["items"], &[]).collect(), 0)
            }
            "devices" => {
                let page = self.get("/me/player/devices")?;
                let devices = page["devices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|device| {
                        json!({
                            "Kind": "device",
                            "Uri": text(&device["id"]),
                            "Title": text(&device["name"]),
                            "Sub": text(&device["type"]),
                            "Active": device["is_active"] == true,
                        })
                    });
                (devices.collect(), 0)
            }
            "open" => {
                play = Some(uri.to_owned());
                if let Ok(id) = id_of(uri, "playlist") {
                    paged(format!("/playlists/{id}/items"), &["item", "track"])?
                } else if let Ok(id) = id_of(uri, "album") {
                    paged(format!("/albums/{id}/tracks"), &[])?
                } else {
                    paged(format!("/artists/{}/albums", id_of(uri, "artist")?), &[])?
                }
            }
            _ => {
                let wanted = message["text"].as_str().unwrap_or_default();
                let found = self.get(&format!(
                    "/search?q={}&type=track,artist,album,playlist&limit=8",
                    escaped(wanted)
                ))?;
                let items = ["tracks", "artists", "albums", "playlists"]
                    .iter()
                    .flat_map(|kind| entries(&found[*kind]["items"], &[]).collect::<Vec<_>>())
                    .collect();
                (items, 0)
            }
        };
        Ok(json!({"Items": items, "Next": next, "Play": play}))
    }

    fn play(&self, uri: &str, context: Option<&str>) -> Result<String, String> {
        let body = match (song(uri), context) {
            (Ok(uri), Some(context)) => json!({"context_uri": context, "offset": {"uri": uri}}),
            (Ok(uri), None) => json!({"uris": [uri]}),
            (Err(_), _) if uri.starts_with("spotify:") => json!({"context_uri": uri}),
            (Err(why), _) => return Err(why),
        };
        self.request("PUT", "/me/player/play", Some(body))?;
        Ok("Playing".to_owned())
    }

    pub fn act(&self, name: &str, message: &Value) -> Result<Value, String> {
        let uri = message["uri"].as_str().unwrap_or_default();
        let done = match name {
            "queue" | "playlists" | "albums" | "artists" | "liked" | "recent" | "open"
            | "search" | "devices" => return self.browse(name, message),
            "saved" => return self.saved(message),
            "like" => return self.like(message["value"].as_bool()).map(Value::from),
            "volume" => {
                return self
                    .volume(message["value"].as_i64().ok_or("volume needs a value")?)
                    .map(|()| Value::Null);
            }
            "save" => self.save(
                message["context"].as_str().unwrap_or_default(),
                uri,
                message["on"] == true,
            )?,
            "create" => self.create(message["text"].as_str().unwrap_or_default(), uri)?,
            "play" => self.play(uri, message["context"].as_str())?,
            "add" => {
                self.request(
                    "POST",
                    &format!("/me/player/queue?uri={}", escaped(song(uri)?)),
                    None,
                )?;
                "Added to the queue".to_owned()
            }
            "skip" => {
                let queue = self.get("/me/player/queue")?;
                let ahead = queue["queue"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(MOST_SKIPS)
                    .position(|one| one["uri"] == uri)
                    .ok_or("That is no longer in the queue")?;
                for _ in 0..=ahead {
                    self.request("POST", "/me/player/next", None)?;
                }
                "Skipped to it".to_owned()
            }
            "transfer" => {
                self.request(
                    "PUT",
                    "/me/player",
                    Some(json!({"device_ids": [uri], "play": true})),
                )?;
                "Moved the music".to_owned()
            }
            "remove" | "radio" => {
                let without = if self.allows("stagehand") {
                    " without Stagehand"
                } else {
                    ""
                };
                return Err(format!("Spotify does not let other apps do this{without}"));
            }
            _ => return Err(format!("unknown spotify action {name}")),
        };
        self.forget_player();
        Ok(done.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_sign_in_slate_started_is_taken() {
        assert_eq!(
            answered("GET /spotify?code=abc&state=s1 HTTP/1.1", "s1").unwrap(),
            "abc"
        );
        assert!(answered("GET /spotify?code=abc&state=other HTTP/1.1", "s1").is_none());
        assert!(answered("GET /favicon.ico HTTP/1.1", "s1").is_none());
    }

    #[test]
    fn no_network_is_not_taken_for_a_refused_sign_in() {
        assert_eq!(
            token("http://127.0.0.1:1", &[]),
            Err("Spotify did not answer".to_owned())
        );
    }

    #[test]
    fn found_things_are_listed_the_way_stagehand_lists_them() {
        let track = json!({"type": "track", "uri": "spotify:track:a", "name": "One",
            "artists": [{"name": "A"}, {"name": "B"}],
            "album": {"images": [{"url": "big", "width": 640}, {"url": "small", "width": 64}]}});
        let listed = entries(&json!([{"track": track}]), &["track"]).collect::<Vec<_>>();
        assert_eq!(
            listed[0],
            json!({"Kind": "track", "Uri": "spotify:track:a", "Title": "One", "Sub": "A, B", "Cover": "small"})
        );
    }

    #[test]
    fn only_songs_and_playlists_spotify_listed_are_changed() {
        assert!(id_of("spotify:playlist:abc123", "playlist").is_ok());
        assert!(id_of("spotify:playlist:../me", "playlist").is_err());
        assert!(song("spotify:track:abc").is_ok());
        assert!(song("spotify:album:abc").is_err());
    }
}
