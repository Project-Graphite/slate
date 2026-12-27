use super::local::{self, Kept};
use super::public::Public;
use super::rest::{Api, now, query};
use super::when;
use crate::actions::Actions;
use crate::apps;
use crate::config::Config;
use crate::hub::Hub;
use crate::mods::Health;
use crate::overlay::{self, Tone};
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const STEAM: &str = "https://api.steampowered.com";
const KEYED: Duration = Duration::from_secs(60);
const WATCH: Duration = Duration::from_secs(90);
const OFFLINE: usize = 50;
const ACTIVITY: usize = 20;

pub static SERVICE: Service = Service {
    id: "steam",
    name: "Steam Web API key",
    about: "Not needed. A key of your own adds away and busy, when a friend was last seen, what they played lately and joining their game. On the page paste localhost as the domain, which is on your clipboard by then. Then copy the key and press Paste here.",
    group: "Work and people",
    help: "",
    page: "https://steamcommunity.com/dev/apikey",
    many: false,
    fields: &[Field {
        key: "key",
        title: "Web API key",
        ask: Ask::Secret(""),
        needed: true,
    }],
    topics: &["steam"],
    check: |account| {
        let kept = local::read()?;
        Client::of(account)?.summaries(&[kept.me])?;
        Ok(format!("{} friends", kept.friends.len()))
    },
};

pub fn health(actions: &Actions) -> Health {
    if let Some(account) = actions.config().account("steam") {
        return Health::of((SERVICE.check)(&account));
    }
    match local::read() {
        Ok(kept) => Health::Ready(format!(
            "{} friends, from Steam on this PC",
            kept.friends.len()
        )),
        Err(why) => Health::Setup(why),
    }
}

struct Client {
    api: Api,
    base: String,
    key: String,
}

impl Client {
    fn of(account: &Account) -> Result<Self, String> {
        Ok(Self {
            api: Api::new("Steam"),
            base: STEAM.to_owned(),
            key: account
                .secret("key")
                .filter(|key| key.bytes().all(|byte| byte.is_ascii_alphanumeric()))
                .ok_or("The Web API key does not look right")?,
        })
    }

    fn get(&self, path: &str, pairs: &[(&str, &str)]) -> Result<Value, String> {
        let url = format!("{}/{path}/?{}", self.base, query(pairs));
        let reply = self.api.send("GET", &url, &[("x-webapi-key", &self.key)])?;
        match reply.status {
            200 => Ok(reply.body),
            403 => Err("Steam did not accept the Web API key".to_owned()),
            code => Err(format!("Steam refused with code {code}")),
        }
    }

    fn summaries(&self, ids: &[String]) -> Result<Vec<Value>, String> {
        let mut players = Vec::new();
        for batch in ids.chunks(100) {
            let found = self.get(
                "ISteamUser/GetPlayerSummaries/v2",
                &[("steamids", &batch.join(","))],
            )?;
            players.extend(
                found["response"]["players"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
        }
        Ok(players)
    }
}

fn friend(player: &Value) -> Value {
    let id = player["steamid"].as_str().unwrap_or_default();
    let game = player["gameextrainfo"].as_str();
    let online = player["personastate"].as_u64().unwrap_or_default() > 0 || game.is_some();
    json!({
        "id": id,
        "name": player["personaname"],
        "state": if online { player["personastate"].as_u64().unwrap_or(1).max(1) } else { 0 },
        "game": game,
        "picture": player["avatarmedium"],
        "seen": player["lastlogoff"].as_i64().map(when::iso),
        "join": player["lobbysteamid"].is_string() || player["gameserverip"].is_string(),
    })
}

fn order(friends: &mut Vec<Value>) {
    friends.sort_by_cached_key(|friend| {
        (
            friend["state"] == 0,
            friend["game"].is_null(),
            friend["name"].as_str().unwrap_or_default().to_lowercase(),
        )
    });
    let online = friends.iter().filter(|friend| friend["state"] != 0).count();
    friends.truncate(online + OFFLINE);
}

fn news(before: &HashMap<String, (bool, Value)>, friends: &[Value]) -> Vec<Value> {
    friends
        .iter()
        .filter_map(|friend| {
            let (was_online, game) = before.get(friend["id"].as_str()?)?;
            let online = friend["state"] != 0;
            let kind = if !friend["game"].is_null() && friend["game"] != *game {
                "playing"
            } else if online != *was_online {
                if online { "online" } else { "offline" }
            } else {
                return None;
            };
            Some(json!({"id": friend["id"], "name": friend["name"], "kind": kind, "game": friend["game"], "at": when::iso(now() as i64)}))
        })
        .collect()
}

fn presence(friends: &[Value]) -> HashMap<String, (bool, Value)> {
    friends
        .iter()
        .filter_map(|friend| {
            Some((
                friend["id"].as_str()?.to_owned(),
                (friend["state"] != 0, friend["game"].clone()),
            ))
        })
        .collect()
}

#[derive(Default)]
struct Memory {
    me: String,
    seen: HashMap<String, (bool, Value)>,
    activity: VecDeque<Value>,
    players: HashMap<String, Value>,
}

pub struct Steam {
    config: Arc<Config>,
    memory: Mutex<Memory>,
    public: Mutex<Public>,
    pictures: Mutex<HashMap<String, String>>,
}

impl Steam {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            memory: Mutex::default(),
            public: Mutex::default(),
            pictures: Mutex::default(),
        }
    }

    pub fn state(&self) -> (Value, Duration) {
        let read = local::read().and_then(|kept| {
            let (players, rest) = match self.config.account("steam") {
                Some(account) => (Client::of(&account)?.summaries(&kept.friends)?, KEYED),
                None => {
                    let mut public = self.public.lock().unwrap();
                    public.next(&kept.me, &kept.friends);
                    if let Some(why) = public.trouble() {
                        return Err(why);
                    }
                    (public.players(&kept.friends), public.rest(&kept.friends))
                }
            };
            Ok((self.shown(kept, players), rest))
        });
        read.unwrap_or_else(|error| (json!({"state": "error", "error": error}), KEYED))
    }

    fn shown(&self, kept: Kept, players: Vec<Value>) -> Value {
        let mut memory = self.memory.lock().unwrap();
        if memory.me != kept.me {
            *memory = Memory {
                me: kept.me,
                ..Memory::default()
            };
        }
        let mut friends = players.iter().map(friend).collect::<Vec<_>>();
        for found in news(&memory.seen, &friends) {
            memory.activity.push_front(found);
        }
        memory.activity.truncate(ACTIVITY);
        memory.seen = presence(&friends);
        let asking = players.len() < kept.friends.len();
        memory.players = players
            .into_iter()
            .filter_map(|player| Some((player["steamid"].as_str()?.to_owned(), player)))
            .collect();
        order(&mut friends);
        self.config.read(|settings| {
            for friend in &mut friends {
                friend["tell"] = settings
                    .steam_tell
                    .contains(friend["id"].as_str().unwrap_or_default())
                    .into();
            }
        });
        json!({
            "state": "ok",
            "asking": asking,
            "total": kept.friends.len(),
            "online": friends.iter().filter(|friend| friend["state"] != 0).count(),
            "friends": friends,
            "activity": memory.activity,
        })
    }

    fn player(&self, message: &Value) -> Result<(String, Value), String> {
        let id = super::rest::words(message, "id")?;
        self.memory
            .lock()
            .unwrap()
            .players
            .get(id)
            .map(|player| (id.to_owned(), player.clone()))
            .ok_or_else(|| "That friend is not in the list".to_owned())
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let (id, player) = self.player(message)?;
        let name = player["personaname"].as_str().unwrap_or("your friend");
        match message["act"].as_str().unwrap_or_default() {
            "steam.chat" => {
                apps::execute(&format!("steam://friends/message/{id}"))?;
                Ok(format!("Asked Steam on the PC to open the chat with {name}").into())
            }
            "steam.join" => {
                let link =
                    join_link(&id, &player).ok_or_else(|| format!("{name} cannot be joined"))?;
                apps::execute(&link)?;
                Ok(format!("Asked Steam on the PC to join {name}").into())
            }
            "steam.tell" => {
                let on = message["value"].as_bool().ok_or("a choice is needed")?;
                self.config
                    .update(|settings| {
                        if on {
                            settings.steam_tell.insert(id);
                        } else {
                            settings.steam_tell.remove(&id);
                        }
                    })
                    .map_err(|error| format!("The settings were not saved: {error}"))?;
                Ok(if on {
                    format!("You will hear when {name} comes online")
                } else {
                    format!("No more news about {name}")
                }
                .into())
            }
            other => Err(format!("unknown Steam action {other}")),
        }
    }

    pub fn more(&self, message: &Value) -> Result<Value, String> {
        let (id, player) = self.player(message)?;
        match message["act"].as_str().unwrap_or_default() {
            "steammore.games" => {
                let Some(account) = self.config.account("steam") else {
                    return Ok(json!([]));
                };
                let found = Client::of(&account)?.get(
                    "IPlayerService/GetRecentlyPlayedGames/v1",
                    &[("steamid", &id), ("count", "5")],
                )?;
                Ok(found["response"]["games"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|game| json!({"name": game["name"], "minutes": game["playtime_2weeks"]}))
                    .collect::<Vec<_>>()
                    .into())
            }
            "steammore.picture" => {
                self.picture(player["avatarmedium"].as_str().unwrap_or_default())
            }
            other => Err(format!("unknown Steam request {other}")),
        }
    }

    fn picture(&self, address: &str) -> Result<Value, String> {
        if !(address.starts_with("https://avatars.") && address.ends_with(".jpg")) {
            return Err("That friend has no picture".to_owned());
        }
        if let Some(known) = self.pictures.lock().unwrap().get(address) {
            return Ok(known.clone().into());
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .user_agent("Slate")
            .build()
            .into();
        let picture = agent
            .get(address)
            .call()
            .and_then(|mut reply| {
                reply
                    .body_mut()
                    .with_config()
                    .limit(256 * 1024)
                    .read_to_vec()
            })
            .map(|bytes| apps::base64(&bytes))
            .map_err(|error| format!("The picture did not load: {error}"))?;
        let mut pictures = self.pictures.lock().unwrap();
        if pictures.len() >= 300 {
            pictures.clear();
        }
        pictures.insert(address.to_owned(), picture.clone());
        Ok(picture.into())
    }

    fn players(&self, ids: &[String]) -> Result<Vec<Value>, String> {
        if let Some(account) = self.config.account("steam") {
            return Client::of(&account)?.summaries(ids);
        }
        for id in ids {
            self.public.lock().unwrap().refresh(id);
        }
        Ok(self.public.lock().unwrap().players(ids))
    }

    pub fn watch(&self, hub: &Hub) -> ! {
        let mut before = HashMap::<String, bool>::new();
        loop {
            self.config.pause("steam", WATCH);
            let told = self
                .config
                .read(|settings| settings.steam_tell.iter().cloned().collect::<Vec<_>>());
            if told.is_empty() || !self.config.allows("steam") {
                before.clear();
                continue;
            }
            match self.players(&told) {
                Ok(players) => {
                    for name in arrived(&mut before, &players) {
                        let text = format!("{name} is online on Steam");
                        overlay::tell_later(Tone::News, &text);
                        hub.broadcast(format!("{}\n", json!({"t": "banner", "text": text})).into());
                    }
                }
                Err(error) => crate::log::write(&format!("steam: {error}")),
            }
        }
    }
}

fn arrived(before: &mut HashMap<String, bool>, players: &[Value]) -> Vec<String> {
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    for player in players.iter().map(friend) {
        let id = player["id"].as_str().unwrap_or_default().to_owned();
        let online = player["state"] != 0;
        if before.insert(id.clone(), online) == Some(false) && online {
            names.push(player["name"].as_str().unwrap_or("A friend").to_owned());
        }
        seen.insert(id);
    }
    before.retain(|id, _| seen.contains(id));
    names
}

fn join_link(id: &str, player: &Value) -> Option<String> {
    let digits = |key: &str| {
        player[key]
            .as_str()
            .filter(|text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
    };
    if let (Some(game), Some(lobby)) = (digits("gameid"), digits("lobbysteamid")) {
        return Some(format!("steam://joinlobby/{game}/{lobby}/{id}"));
    }
    player["gameserverip"]
        .as_str()
        .filter(|server| {
            !server.starts_with("0.0.0.0")
                && server
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || b".:".contains(&byte))
        })
        .map(|server| format!("steam://connect/{server}"))
}

pub fn bring_told(config: &Config) -> Result<(), String> {
    let Some(account) = config.account("steam") else {
        return Ok(());
    };
    if account.values().is_empty() {
        return Ok(());
    }
    config
        .update(|settings| {
            for entry in settings.services.entry("steam".to_owned()).or_default() {
                entry.values.clear();
            }
            settings
                .steam_tell
                .extend(account.lines("tell").into_iter().map(str::to_owned));
        })
        .map_err(|error| format!("The settings were not saved: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(state: u64, game: Option<&str>) -> Value {
        json!({"steamid": "76561190000000001", "personaname": "Ann", "personastate": state, "gameextrainfo": game})
    }

    #[test]
    fn only_a_change_from_offline_is_announced() {
        let mut before = HashMap::new();
        assert!(arrived(&mut before, &[player(1, None)]).is_empty());
        assert!(arrived(&mut before, &[player(0, None)]).is_empty());
        assert_eq!(arrived(&mut before, &[player(1, None)]), ["Ann"]);
        assert!(arrived(&mut before, &[player(3, None)]).is_empty());
    }

    #[test]
    fn whom_to_tell_about_outlives_the_profile_address_of_before() {
        let folder = std::env::temp_dir().join(format!("slate-told-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("config.json"),
            r#"{"services":{"steam":[{"id":"a","values":{"profile":"x","tell":"1\n2"}}]}}"#,
        )
        .unwrap();
        let config = Config::at(folder.clone()).unwrap();
        bring_told(&config).unwrap();
        bring_told(&config).unwrap();
        assert!(config.account("steam").unwrap().values().is_empty());
        assert_eq!(
            config.read(|settings| settings.steam_tell.iter().cloned().collect::<Vec<_>>()),
            ["1", "2"]
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn activity_names_what_changed() {
        let shown = |state, game| friend(&player(state, game));
        let before = presence(&[shown(0, None)]);
        assert_eq!(news(&before, &[shown(1, None)])[0]["kind"], "online");
        assert_eq!(
            news(&before, &[shown(1, Some("Chess"))])[0]["kind"],
            "playing"
        );
        assert!(news(&before, &[shown(0, None)]).is_empty());
    }

    #[test]
    fn joining_needs_a_lobby_or_a_server_made_of_numbers() {
        assert_eq!(
            join_link("1", &json!({"gameid": "10", "lobbysteamid": "99"})).unwrap(),
            "steam://joinlobby/10/99/1"
        );
        assert!(join_link("1", &json!({"gameserverip": "0.0.0.0:0"})).is_none());
        assert!(join_link("1", &json!({"gameserverip": "1.2.3.4:5\" & calc"})).is_none());
    }
}
