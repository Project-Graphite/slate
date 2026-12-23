use super::rest::{Api, Body, now, query};
use super::when;
use crate::apps;
use crate::config::Config;
use crate::hub::Hub;
use crate::overlay::{self, Tone};
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const STEAM: &str = "https://api.steampowered.com";
const LIST_KEPT: Duration = Duration::from_secs(900);
const WATCH: Duration = Duration::from_secs(90);
const OFFLINE: usize = 50;
const ACTIVITY: usize = 20;

pub static SERVICE: Service = Service {
    id: "steam",
    name: "Steam friends",
    about: "Who is online and what they play",
    group: "Work and people",
    help: "Get your own Web API key at steamcommunity.com/dev/apikey (write localhost as the domain). Give your Steam profile address too. Your friends list must be public, or Steam does not tell it. Friends who hide their game or status show as offline.",
    page: "https://steamcommunity.com/dev/apikey",
    many: false,
    fields: &[
        Field {
            key: "key",
            title: "Web API key",
            ask: Ask::Secret(""),
            needed: true,
        },
        Field {
            key: "profile",
            title: "Your profile address or SteamID64",
            ask: Ask::Text("https://steamcommunity.com/id/yourname"),
            needed: true,
        },
    ],
    topics: &["steam"],
    check: |account| {
        let client = Client::of(account)?;
        let me = client.own_id(account.text("profile"))?;
        Ok(format!("{} friends", client.friends(&me)?.len()))
    },
};

fn steam_id(text: &str) -> bool {
    text.len() == 17 && text.bytes().all(|byte| byte.is_ascii_digit())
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
        let reply = self
            .api
            .send("GET", &url, &[("x-webapi-key", &self.key)], Body::None)?;
        match reply.status {
            200 => Ok(reply.body),
            403 => Err("Steam did not accept the Web API key".to_owned()),
            code => Err(format!("Steam refused with code {code}")),
        }
    }

    fn own_id(&self, profile: &str) -> Result<String, String> {
        let profile = profile.trim().trim_end_matches('/');
        let last = profile.rsplit('/').next().unwrap_or_default();
        if steam_id(last) {
            return Ok(last.to_owned());
        }
        let found = self.get("ISteamUser/ResolveVanityURL/v1", &[("vanityurl", last)])?;
        found["response"]["steamid"]
            .as_str()
            .filter(|id| steam_id(id))
            .map(str::to_owned)
            .ok_or_else(|| "Steam knows no profile at that address".to_owned())
    }

    fn friends(&self, me: &str) -> Result<Vec<String>, String> {
        let found = self
            .get(
                "ISteamUser/GetFriendList/v1",
                &[("steamid", me), ("relationship", "friend")],
            )
            .map_err(|why| {
                if why.contains("401") || why.contains("sign-in") {
                    "Steam does not tell your friends. Set your friends list to public".to_owned()
                } else {
                    why
                }
            })?;
        Ok(found["friendslist"]["friends"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|friend| friend["steamid"].as_str())
            .filter(|id| steam_id(id))
            .map(str::to_owned)
            .collect())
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
    signature: String,
    me: String,
    list: Option<(Instant, Vec<String>)>,
    seen: HashMap<String, (bool, Value)>,
    activity: VecDeque<Value>,
    players: HashMap<String, Value>,
}

pub struct Steam {
    config: Arc<Config>,
    memory: Mutex<Memory>,
    pictures: Mutex<HashMap<String, String>>,
}

impl Steam {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            memory: Mutex::default(),
            pictures: Mutex::default(),
        }
    }

    fn account(&self) -> Result<Account, String> {
        self.config
            .account("steam")
            .ok_or_else(|| "Add Steam in Slate on the PC, under Mods".to_owned())
    }

    pub fn state(&self) -> Value {
        let Ok(account) = self.account() else {
            return json!({"state": "off"});
        };
        Client::of(&account)
            .and_then(|client| self.read(&client, &account))
            .unwrap_or_else(|error| json!({"state": "error", "error": error}))
    }

    fn read(&self, client: &Client, account: &Account) -> Result<Value, String> {
        let mut memory = self.memory.lock().unwrap();
        let signature = format!("{} {}", account.text("profile"), client.key);
        if memory.signature != signature {
            *memory = Memory {
                me: client.own_id(account.text("profile"))?,
                signature,
                ..Default::default()
            };
        }
        if memory
            .list
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= LIST_KEPT)
        {
            memory.list = Some((Instant::now(), client.friends(&memory.me)?));
        }
        let ids = memory
            .list
            .as_ref()
            .map_or_else(Vec::new, |list| list.1.clone());
        let players = client.summaries(&ids)?;
        let mut friends = players.iter().map(friend).collect::<Vec<_>>();
        for found in news(&memory.seen, &friends) {
            memory.activity.push_front(found);
        }
        memory.activity.truncate(ACTIVITY);
        memory.seen = presence(&friends);
        memory.players = players
            .into_iter()
            .filter_map(|player| Some((player["steamid"].as_str()?.to_owned(), player)))
            .collect();
        order(&mut friends);
        let told = account.lines("tell");
        for friend in &mut friends {
            friend["tell"] = told
                .contains(&friend["id"].as_str().unwrap_or_default())
                .into();
        }
        Ok(json!({
            "state": "ok",
            "total": ids.len(),
            "online": friends.iter().filter(|friend| friend["state"] != 0).count(),
            "friends": friends,
            "activity": memory.activity,
        }))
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
                let account = self.account()?;
                let mut told = account.lines("tell");
                told.retain(|known| *known != id);
                if on {
                    told.push(&id);
                }
                self.config.remember(&account, "tell", &told.join("\n"))?;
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
                let client = Client::of(&self.account()?)?;
                let found = client.get(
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

    pub fn watch(&self, hub: &Hub) -> ! {
        let mut before = HashMap::<String, bool>::new();
        loop {
            self.config.pause("steam", WATCH);
            let Some(account) = self.account().ok().filter(|_| self.config.allows("steam")) else {
                before.clear();
                continue;
            };
            let told = account
                .lines("tell")
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            if told.is_empty() {
                before.clear();
                continue;
            }
            match Client::of(&account).and_then(|client| client.summaries(&told)) {
                Ok(players) => {
                    for name in arrived(&mut before, &players) {
                        let text = format!("{name} is online on Steam");
                        overlay::tell(Tone::News, &text);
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
