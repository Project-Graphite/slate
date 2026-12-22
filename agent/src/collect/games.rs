use crate::apps::base64;
use crate::collect::shadowplay::{BUSY, PACE, ShadowPlay};
use crate::config::{Config, write};
use crate::hub::Hub;
use crate::server::now_ms;
use crate::wait::until;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ureq::Agent;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::{HSTRING, w};

const STEAM: &str = r"Software\Valve\Steam";
const STEAM_TOOLS: [&str; 10] = [
    "228980", "1007", "1070560", "1391110", "1628350", "1493710", "2180100", "2348590", "250820",
    "1826330",
];
const COVERS: [&str; 3] = ["library_600x900.jpg", "library_capsule.jpg", "header.jpg"];
const FRESH: Duration = Duration::from_secs(24 * 3600);
const RETRY: Duration = Duration::from_secs(600);
const START: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_secs(12);

#[derive(Clone, Debug, PartialEq)]
struct Game {
    id: String,
    name: String,
    played: u64,
    gb: f64,
    ready: bool,
}

pub struct Games {
    config: Arc<Config>,
    nvidia: ShadowPlay,
    web: Agent,
    tried: Mutex<Option<Instant>>,
    since: Mutex<Option<(String, u64)>>,
    seen: Mutex<Option<(Instant, Value)>>,
}

impl Games {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            nvidia: ShadowPlay::waiting(Duration::from_secs(90)),
            web: Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(10)))
                .build()
                .into(),
            tried: Mutex::new(None),
            since: Mutex::new(None),
            seen: Mutex::new(None),
        }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        loop {
            let interval = hub.wait_watched("games");
            let due = self.stale()
                && self
                    .tried
                    .lock()
                    .unwrap()
                    .is_none_or(|at| at.elapsed() > RETRY);
            hub.publish("games", &self.state(due));
            if due {
                if let Err(error) = self.refresh() {
                    crate::log::write(&format!("games: {error}"));
                }
                hub.publish("games", &self.state(false));
            }
            hub.rest("games", interval.max(Duration::from_secs(5)));
        }
    }

    pub fn act(self: &Arc<Self>, message: &Value) -> Result<Value, String> {
        let id = || message["game"].as_str().ok_or("a game is needed");
        match message["act"].as_str().unwrap_or_default() {
            "game.launch" => {
                let game = self.find(id()?)?;
                let name = game.name.clone();
                let games = self.clone();
                within(ANSWER, move || games.launch(&game))
                    .unwrap_or_else(|| Ok(starting(&name)))
                    .map(Value::from)
            }
            "game.cover" => self.cover(&self.find(id()?)?),
            "game.refresh" => {
                let games = self.clone();
                within(ANSWER, move || games.refresh()).map_or_else(
                    || Ok("The NVIDIA app is still listing games".into()),
                    |listed| {
                        listed.map(|count| format!("The NVIDIA app lists {count} games").into())
                    },
                )
            }
            other => Err(format!("unknown game action {other}")),
        }
    }

    fn find(&self, id: &str) -> Result<Game, String> {
        self.library()
            .into_iter()
            .find(|game| game.id == id)
            .ok_or_else(|| "That game is no longer installed".to_owned())
    }

    fn library(&self) -> Vec<Game> {
        merge(steam_games(), self.cached())
    }

    fn cache(&self) -> PathBuf {
        self.config.folder().join("games.json")
    }

    fn cached(&self) -> Vec<String> {
        fs::read(self.cache())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn stale(&self) -> bool {
        fs::metadata(self.cache())
            .and_then(|file| file.modified())
            .map_or(true, |at| at.elapsed().is_ok_and(|age| age > FRESH))
    }

    fn refresh(&self) -> Result<usize, String> {
        *self.tried.lock().unwrap() = Some(Instant::now());
        let names = applications(
            &self
                .nvidia
                .call("nvapp_client_get_applications", json!({}))?,
        );
        write(&self.cache(), json!(names).to_string().as_bytes())
            .map_err(|error| format!("the game list was not saved: {error}"))?;
        Ok(names.len())
    }

    fn current(&self, age: Duration) -> Value {
        let mut seen = self.seen.lock().unwrap();
        if let Some((at, current)) = &*seen
            && at.elapsed() < age
        {
            return current.clone();
        }
        let current = match self
            .nvidia
            .call("nvapp_overlay_get_current_game_info", json!({}))
        {
            Ok(current) => current,
            Err(error) if error.starts_with(BUSY) => {
                seen.take().map(|(_, last)| last).unwrap_or_default()
            }
            Err(_) => Value::Null,
        };
        seen.insert((Instant::now(), current)).1.clone()
    }

    fn state(&self, scanning: bool) -> Value {
        let games = self.library();
        let running = running(&games, steam_running(), &self.current(PACE));
        let mut since = self.since.lock().unwrap();
        *since = running.as_ref().map(|(_, name, _)| match since.take() {
            Some((known, at)) if known == *name => (known, at),
            _ => (name.clone(), now_ms()),
        });
        json!({
            "scanning": scanning,
            "running": running.map(|(id, name, pid)| json!({
                "id": id,
                "name": name,
                "pid": pid,
                "since": since.as_ref().map(|(_, at)| at),
            })),
            "games": games
                .iter()
                .map(|game| json!({
                    "id": game.id,
                    "name": game.name,
                    "source": game.id.split(':').next(),
                    "played": game.played,
                    "gb": game.gb,
                    "ready": game.ready,
                }))
                .collect::<Value>(),
        })
    }

    fn launch(&self, game: &Game) -> Result<String, String> {
        let name = &game.name;
        let started = if let Some(app) = game.id.strip_prefix("steam:") {
            let app = app.parse::<u32>().map_err(|_| "a game is needed")?;
            if steam_running() == Some(app) {
                return Ok(format!("{name} is already running"));
            }
            let steam = registry_text(STEAM, "SteamExe").ok_or("Steam is not installed")?;
            std::process::Command::new(steam)
                .args(["-applaunch", &app.to_string()])
                .spawn()
                .map_err(|error| format!("Steam did not start: {error}"))?;
            until(START, || steam_running() == Some(app))
        } else {
            let current = self.current(PACE);
            let wanted = |current: &Value| {
                current["gameName"]
                    .as_str()
                    .is_some_and(|seen| plain(seen) == plain(name))
            };
            if wanted(&current) {
                return Ok(format!("{name} is already running"));
            }
            self.nvidia
                .call("nvapp_client_launch_application", json!({"game": name}))?;
            until(START, || {
                std::thread::sleep(Duration::from_secs(5));
                wanted(&self.current(Duration::ZERO))
            })
        };
        Ok(if started {
            format!("{name} is running")
        } else {
            starting(name)
        })
    }

    fn cover(&self, game: &Game) -> Result<Value, String> {
        let local = |app: &str| {
            let steam = registry_text(STEAM, "SteamPath")?;
            art(&Path::new(&steam).join(r"appcache\librarycache").join(app))
        };
        let found = match game.id.strip_prefix("steam:").and_then(local) {
            Some(file) => fs::read(file).map_err(|error| error.to_string())?,
            None => {
                let folder = self.config.folder().join("covers");
                let file = folder.join(format!("{}.jpg", plain(&game.name)));
                match fs::read(&file) {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        let bytes = self.store_cover(&game.name, local)?;
                        fs::create_dir_all(&folder)
                            .and_then(|()| write(&file, &bytes))
                            .map_err(|error| format!("the cover was not saved: {error}"))?;
                        bytes
                    }
                }
            }
        };
        Ok(if found.is_empty() {
            Value::Null
        } else {
            base64(&found).into()
        })
    }

    fn store_cover(
        &self,
        name: &str,
        local: impl Fn(&str) -> Option<PathBuf>,
    ) -> Result<Vec<u8>, String> {
        let unreachable = |error: ureq::Error| format!("The Steam store did not answer: {error}");
        let results = self.ask(
            "https://store.steampowered.com/api/storesearch/",
            &[("term", name), ("l", "english"), ("cc", "US")],
        )?;
        let Some(app) = matching(&results, name) else {
            return Ok(Vec::new());
        };
        if let Some(file) = local(&app.to_string()) {
            return fs::read(file).map_err(|error| error.to_string());
        }
        let items = self.ask(
            "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/",
            &[(
                "input_json",
                &json!({
                    "ids": [{"appid": app}],
                    "context": {"language": "english", "country_code": "US"},
                    "data_request": {"include_assets": true},
                })
                .to_string(),
            )],
        )?;
        let Some(address) = portrait(&items) else {
            return Ok(Vec::new());
        };
        self.web
            .get(address)
            .call()
            .map_err(unreachable)?
            .body_mut()
            .read_to_vec()
            .map_err(unreachable)
    }

    fn ask(&self, address: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        self.web
            .get(address)
            .query_pairs(query.iter().copied())
            .call()
            .map_err(unreachable)?
            .body_mut()
            .read_json()
            .map_err(unreachable)
    }
}

fn within<T: Send + 'static>(
    patience: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (done, result) = channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    result.recv_timeout(patience).ok()
}

fn starting(name: &str) -> String {
    format!("{name} is starting. Check the PC if it does not appear")
}

fn unreachable(error: ureq::Error) -> String {
    format!("The Steam store did not answer: {error}")
}

fn portrait(items: &Value) -> Option<String> {
    let assets = &items["response"]["store_items"][0]["assets"];
    Some(format!(
        "https://shared.steamstatic.com/store_item_assets/{}",
        assets["asset_url_format"]
            .as_str()?
            .replace("${FILENAME}", assets["library_capsule"].as_str()?)
    ))
}

fn plain(name: &str) -> String {
    name.chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn matching(results: &Value, name: &str) -> Option<u64> {
    let wanted = plain(name);
    results["items"].as_array()?.iter().find(|item| {
        item["name"]
            .as_str()
            .is_some_and(|found| plain(found) == wanted)
    })?["id"]
        .as_u64()
}

fn applications(reply: &Value) -> Vec<String> {
    let mut seen = HashSet::new();
    reply["applications"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|app| app["isCreativeApp"] != true)
        .filter_map(|app| app["game"].as_str())
        .filter(|name| seen.insert(plain(name)))
        .map(str::to_owned)
        .collect()
}

fn merge(mut games: Vec<Game>, nvidia: Vec<String>) -> Vec<Game> {
    let known = games
        .iter()
        .map(|game| plain(&game.name))
        .collect::<HashSet<_>>();
    games.extend(
        nvidia
            .into_iter()
            .filter(|name| !known.contains(&plain(name)))
            .map(|name| Game {
                id: format!("nvidia:{name}"),
                name,
                played: 0,
                gb: 0.,
                ready: true,
            }),
    );
    games.sort_by_cached_key(|game| (u64::MAX - game.played, game.name.to_lowercase()));
    games
}

fn running(
    games: &[Game],
    steam: Option<u32>,
    nvidia: &Value,
) -> Option<(Option<String>, String, Option<u64>)> {
    let seen = nvidia["gameName"]
        .as_str()
        .filter(|_| nvidia["running"] == true);
    let pid = nvidia["processId"].as_u64();
    if let Some(app) = steam {
        let id = format!("steam:{app}");
        let name = games
            .iter()
            .find(|game| game.id == id)
            .map(|game| game.name.as_str())
            .or(seen)?;
        return Some((Some(id.clone()), name.to_owned(), pid));
    }
    let name = seen?;
    let known = games.iter().find(|game| plain(&game.name) == plain(name));
    Some((known.map(|game| game.id.clone()), name.to_owned(), pid))
}

fn pairs(text: &str) -> impl Iterator<Item = (&str, String)> {
    text.lines().filter_map(|line| {
        let mut quoted = line.trim().split('"');
        let (key, value) = (quoted.nth(1)?, quoted.nth(1)?);
        Some((key, value.replace(r"\\", r"\")))
    })
}

fn manifest(text: &str) -> Option<Game> {
    let value = |wanted: &str| {
        pairs(text)
            .find(|(key, _)| key.eq_ignore_ascii_case(wanted))
            .map(|(_, value)| value)
    };
    let number = |key: &str| value(key)?.parse::<u64>().ok();
    let app = value("appid").filter(|app| !STEAM_TOOLS.contains(&app.as_str()))?;
    Some(Game {
        id: format!("steam:{app}"),
        name: value("name")?,
        played: number("LastPlayed").unwrap_or(0),
        gb: (number("SizeOnDisk").unwrap_or(0) as f64 / 107_374_182.4).round() / 10.,
        ready: number("StateFlags") == Some(4),
    })
}

fn steam_games() -> Vec<Game> {
    let Some(steam) = registry_text(STEAM, "SteamPath") else {
        return Vec::new();
    };
    let folders = fs::read_to_string(Path::new(&steam).join(r"steamapps\libraryfolders.vdf"))
        .unwrap_or_default();
    let played = fs::read_dir(Path::new(&steam).join("userdata"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|user| fs::read_to_string(user.path().join(r"config\localconfig.vdf")).ok())
        .flat_map(|config| last_played(&config))
        .fold(HashMap::new(), |mut played, (app, at)| {
            let latest = played.entry(format!("steam:{app}")).or_insert(0);
            *latest = at.max(*latest);
            played
        });
    pairs(&folders)
        .filter(|(key, _)| *key == "path")
        .flat_map(|(_, folder)| {
            fs::read_dir(Path::new(&folder).join("steamapps"))
                .into_iter()
                .flatten()
                .flatten()
        })
        .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "acf"))
        .filter_map(|entry| manifest(&fs::read_to_string(entry.path()).ok()?))
        .map(|game| Game {
            played: played.get(&game.id).copied().unwrap_or(0).max(game.played),
            ..game
        })
        .collect()
}

fn last_played(config: &str) -> Vec<(u32, u64)> {
    let mut app = None;
    let mut found = Vec::new();
    for line in config.lines() {
        match line.split('"').collect::<Vec<_>>()[..] {
            [_, block, _] => app = block.parse::<u32>().ok().or(app),
            [_, "LastPlayed", _, at, _] => {
                found.extend(app.zip(at.parse().ok()));
            }
            _ => {}
        }
    }
    found
}

fn art(folder: &Path) -> Option<PathBuf> {
    let inside = fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    COVERS.iter().find_map(|name| {
        std::iter::once(folder)
            .chain(inside.iter().map(PathBuf::as_path))
            .map(|place| place.join(name))
            .find(|file| file.is_file())
    })
}

fn steam_running() -> Option<u32> {
    let mut app = 0u32;
    let mut size = size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(STEAM),
            w!("RunningAppID"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut app).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(app)
    .filter(|app| *app != 0)
}

fn registry_text(key: &str, value: &str) -> Option<String> {
    let mut letters = [0u16; 512];
    let mut size = size_of_val(&letters) as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(letters.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    Some(String::from_utf16_lossy(
        &letters[..(size as usize / 2).saturating_sub(1)],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "\"AppState\"\n{\n\t\"appid\"\t\t\"620\"\n\t\"name\"\t\t\"Portal 2\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"LastPlayed\"\t\t\"1700000000\"\n\t\"SizeOnDisk\"\t\t\"12884901888\"\n}\n";

    #[test]
    fn slow_work_is_left_to_finish_on_its_own() {
        assert_eq!(within(Duration::from_secs(5), || 7), Some(7));
        let slow = || std::thread::sleep(Duration::from_millis(200));
        assert_eq!(within(Duration::from_millis(10), slow), None);
    }

    #[test]
    fn a_manifest_is_a_game_unless_it_is_a_steam_tool() {
        let game = manifest(MANIFEST).unwrap();
        assert_eq!(game.id, "steam:620");
        assert_eq!(game.name, "Portal 2");
        assert_eq!(
            (game.played, game.gb, game.ready),
            (1_700_000_000, 12., true)
        );
        assert_eq!(manifest(&MANIFEST.replace("620", "228980")), None);
        assert_eq!(
            pairs("\t\t\"path\"\t\t\"G:\\\\Games\\\\Steam\"").next(),
            Some(("path", r"G:\Games\Steam".to_owned()))
        );
    }

    #[test]
    fn last_played_times_belong_to_the_app_above_them() {
        let config = "\"apps\"\n{\n\t\"620\"\n\t{\n\t\t\"cloud\"\n\t\t{\n\t\t}\n\t\t\"LastPlayed\"\t\t\"17\"\n\t}\n}\n";
        assert_eq!(last_played(config), [(620, 17)]);
    }

    #[test]
    fn nvidia_games_are_listed_once_and_give_way_to_steam() {
        let names = applications(&json!({"applications": [
            {"game": "PORTAL 2"},
            {"game": "Ghost: Directors Cut"},
            {"game": "Ghost: Directors Cut"},
            {"game": "Painter", "isCreativeApp": true},
        ]}));
        assert_eq!(names, ["PORTAL 2", "Ghost: Directors Cut"]);
        let games = merge(vec![manifest(MANIFEST).unwrap()], names);
        let ids = games
            .iter()
            .map(|game| game.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(ids, ["steam:620", "nvidia:Ghost: Directors Cut"]);
    }

    #[test]
    fn the_running_game_is_found_from_steam_or_the_nvidia_app() {
        let games = merge(vec![manifest(MANIFEST).unwrap()], vec!["osu!".to_owned()]);
        let idle = json!({"running": false});
        assert_eq!(running(&games, None, &idle), None);
        assert_eq!(
            running(&games, Some(620), &idle),
            Some((Some("steam:620".to_owned()), "Portal 2".to_owned(), None))
        );
        let seen = json!({"running": true, "gameName": "osu!", "processId": 7});
        assert_eq!(
            running(&games, None, &seen),
            Some((Some("nvidia:osu!".to_owned()), "osu!".to_owned(), Some(7)))
        );
    }

    #[test]
    fn only_a_store_game_with_the_same_name_gives_a_cover() {
        let results = json!({"items": [
            {"name": "DARK SOULS\u{2122} III", "id": 1},
            {"name": "DARK SOULS\u{2122}: REMASTERED", "id": 2},
        ]});
        assert_eq!(matching(&results, "DARK SOULS: REMASTERED"), Some(2));
        assert_eq!(matching(&results, "DARK SOULS"), None);
    }

    #[test]
    fn a_cover_address_is_built_from_the_store_assets() {
        let items = json!({"response": {"store_items": [{"assets": {
            "asset_url_format": "steam/apps/5/${FILENAME}?t=1",
            "library_capsule": "abc/library_capsule.jpg",
        }}]}});
        assert_eq!(
            portrait(&items).unwrap(),
            "https://shared.steamstatic.com/store_item_assets/steam/apps/5/abc/library_capsule.jpg?t=1"
        );
        assert_eq!(portrait(&json!({})), None);
    }

    #[test]
    #[ignore = "reads this PC's Steam files and NVIDIA app"]
    fn show_the_games() {
        let games = Games::new(Arc::new(Config::load().unwrap()));
        println!("{:#}", games.state(false));
        println!(
            "{:?}",
            games
                .nvidia
                .call("nvapp_client_get_applications", json!({}))
                .map(|reply| applications(&reply))
        );
        for game in games.library() {
            println!(
                "{}: {:?}",
                game.name,
                games.cover(&game).map(|art| art != Value::Null)
            );
        }
    }
}
