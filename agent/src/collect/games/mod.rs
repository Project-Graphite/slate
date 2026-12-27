mod nvidia;
mod programs;
mod stores;

use crate::apps::{self, base64};
use crate::collect::audio::{prepare, process_path};
use crate::collect::processes;
use crate::config::{Config, write};
use crate::hub::Hub;
use crate::server::now_ms;
use crate::services::{Ask, Entry, Field, Service};
use crate::wait::until;
pub use programs::unix;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
pub use stores::{STEAM, STEAM_TOOLS, registry_text};
use ureq::Agent;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows::core::{HSTRING, w};

const COVERS: [&str; 3] = ["library_600x900.jpg", "library_capsule.jpg", "header.jpg"];
const FRESH: Duration = Duration::from_secs(600);
const LOOK: Duration = Duration::from_millis(500);
const SETTLES: Duration = Duration::from_secs(8);
const START: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_secs(12);
const NOTHING_FOR: Duration = Duration::from_secs(7 * 24 * 3_600);

pub static SERVICE: Service = Service {
    id: "games",
    name: "Games",
    about: "Names to hide or change",
    group: "Device and PC",
    help: "Slate lists installed games from Steam, Xbox, Epic, GOG, Ubisoft Connect, EA, Battle.net and Riot. Every other game comes from the library of the NVIDIA app, so a game that is missing here has to be found or added there.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "hidden",
            title: "Games to hide",
            ask: Ask::Lines("One name on each line"),
            needed: false,
        },
        Field {
            key: "renamed",
            title: "Games to rename",
            ask: Ask::Lines("Old name = New name"),
            needed: false,
        },
    ],
    topics: &["games"],
    check: |_| Ok("Saved".to_owned()),
};

#[derive(Clone, Debug, Default, PartialEq)]
enum Start {
    #[default]
    Steam,
    Open(String),
    Run(PathBuf, String),
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Game {
    id: String,
    name: String,
    played: u64,
    gb: f64,
    ready: bool,
    proof: PathBuf,
    folders: Vec<String>,
    start: Start,
    icon: String,
}

struct Library {
    at: Instant,
    nvidia: Option<SystemTime>,
    games: Vec<Game>,
}

pub struct Games {
    config: Arc<Config>,
    web: Agent,
    library: Mutex<Option<Library>>,
    played: Mutex<Option<BTreeMap<String, u64>>>,
    since: Mutex<Option<(String, u64)>>,
    paths: Mutex<HashMap<(u32, i64), Option<String>>>,
}

impl Games {
    pub fn new(config: Arc<Config>) -> Self {
        Self {
            config,
            web: Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(10)))
                .build()
                .into(),
            library: Mutex::default(),
            played: Mutex::default(),
            since: Mutex::default(),
            paths: Mutex::default(),
        }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        let mut before = moment();
        let mut moved = Instant::now();
        loop {
            let interval = hub.wait_watched("games");
            if self.stale() {
                hub.publish("games", &self.state(true));
                self.scan();
            }
            hub.publish("games", &self.state(false));
            let pause = if moved.elapsed() < SETTLES {
                2 * LOOK
            } else {
                interval.max(Duration::from_secs(5))
            };
            hub.rest_while("games", pause, LOOK, || moment() == before);
            let now = moment();
            if now != before {
                before = now;
                moved = Instant::now();
            }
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
            "game.list" => Ok(self
                .found()
                .iter()
                .map(|game| json!({"id": game.id, "name": game.name}))
                .collect()),
            "game.cover" => {
                let id = id()?;
                match id.strip_prefix("steam:").and_then(steam_art) {
                    Some(file) => fs::read(file)
                        .map(|bytes| base64(&bytes).into())
                        .map_err(|error| error.to_string()),
                    None => self.cover(&self.find(id)?),
                }
            }
            "game.guide" => self.guide(&self.find(id()?)?).map(Value::from),
            "game.hide" => self.hide(&self.find(id()?)?.name).map(Value::from),
            "game.refresh" => {
                let games = self.clone();
                Ok(within(ANSWER, move || games.scan())
                    .map_or_else(
                        || "Still looking for games".to_owned(),
                        |_| format!("Found {} games", self.listed().len()),
                    )
                    .into())
            }
            other => Err(format!("unknown game action {other}")),
        }
    }

    fn settings(&self, key: &str) -> Vec<String> {
        self.config
            .account("games")
            .map(|account| account.lines(key).into_iter().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    pub fn owner(&self) -> impl Fn(&apps::App) -> bool + use<> {
        if self.library.lock().unwrap().is_none() {
            self.scan();
        }
        let games = self.listed();
        let hidden = self.settings("hidden");
        move |app| {
            let name = plain(&app.name);
            let found = app.target.starts_with("steam://rungameid/")
                || games.iter().any(|game| {
                    game.id.strip_prefix("xbox:") == Some(&app.id) || plain(&game.name) == name
                });
            found && hidden.iter().all(|hidden| plain(hidden) != name)
        }
    }

    fn stale(&self) -> bool {
        self.library.lock().unwrap().as_ref().is_none_or(|library| {
            library.at.elapsed() > FRESH || library.nvidia != nvidia::changed()
        })
    }

    fn scan(&self) {
        prepare();
        let nvidia = nvidia::changed();
        let games = library();
        *self.library.lock().unwrap() = Some(Library {
            at: Instant::now(),
            nvidia,
            games,
        });
    }

    fn listed(&self) -> Vec<Game> {
        let games = self
            .library
            .lock()
            .unwrap()
            .as_ref()
            .map(|library| library.games.clone())
            .unwrap_or_default();
        let mut games = chosen(games, &self.settings("hidden"), &self.settings("renamed"));
        let mut played = self.played.lock().unwrap();
        let played = played.get_or_insert_with(|| self.remembered());
        for game in &mut games {
            game.played = game.played.max(played.get(&game.id).copied().unwrap_or(0));
        }
        games
    }

    fn remembered(&self) -> BTreeMap<String, u64> {
        fs::read(self.config.folder().join("played.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn remember(&self, id: &str) {
        let now = now_ms() / 1_000;
        let mut played = self.played.lock().unwrap();
        let played = played.get_or_insert_with(|| self.remembered());
        if played.get(id).is_some_and(|at| now < at + 60) {
            return;
        }
        played.insert(id.to_owned(), now);
        if let Err(error) = write(
            &self.config.folder().join("played.json"),
            json!(played).to_string().as_bytes(),
        ) {
            crate::log::write(&format!("games: {error}"));
        }
    }

    fn found(&self) -> Vec<Game> {
        if self.stale() {
            self.scan();
        }
        self.listed()
    }

    fn find(&self, id: &str) -> Result<Game, String> {
        let known = |games: Vec<Game>| games.into_iter().find(|game| game.id == id);
        known(self.found())
            .or_else(|| {
                self.scan();
                known(self.listed())
            })
            .ok_or_else(|| "That game is no longer installed".to_owned())
    }

    fn hide(&self, name: &str) -> Result<String, String> {
        self.config
            .update(|settings| {
                let entries = settings.services.entry("games".to_owned()).or_default();
                if entries.is_empty() {
                    entries.push(Entry {
                        id: "games".to_owned(),
                        values: BTreeMap::new(),
                    });
                }
                let hidden = entries[0].values.entry("hidden".to_owned()).or_default();
                *hidden = format!("{hidden}\n{name}").trim().to_owned();
            })
            .map_err(|error| format!("The settings were not saved: {error}"))?;
        Ok(format!(
            "{name} is hidden. Bring it back in Slate on the PC, under Mods"
        ))
    }

    fn state(&self, scanning: bool) -> Value {
        let mut games = self.listed();
        let programs = self.programs();
        let running = running(&games, steam_running(), &programs);
        let (mut files, mut sounds) = (BTreeSet::new(), BTreeSet::new());
        if let Some((id, ..)) = &running {
            for path in belonging(&games, id, &programs) {
                files.extend(path.rsplit('\\').next());
                sounds.insert(apps::title(path));
            }
            self.remember(id);
            if let Some(game) = games.iter_mut().find(|game| game.id == *id) {
                game.played = now_ms() / 1_000;
            }
        }
        games.sort_by_cached_key(|game| (u64::MAX - game.played, game.name.to_lowercase()));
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
                "programs": files,
                "sounds": sounds,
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

    fn programs(&self) -> Vec<(u32, String)> {
        let mut paths = self.paths.lock().unwrap();
        let mut before = std::mem::take(&mut *paths);
        *paths = processes::snapshot()
            .into_iter()
            .map(|process| {
                let key = (process.id, process.born);
                let path = before.remove(&key).unwrap_or_else(|| {
                    if programs::helper(&process.name) {
                        None
                    } else {
                        Some(process_path(process.id)?.to_lowercase())
                    }
                });
                (key, path)
            })
            .collect();
        paths
            .iter()
            .filter_map(|((id, _), path)| Some((*id, path.clone()?)))
            .collect()
    }

    fn launch(&self, game: &Game) -> Result<String, String> {
        let name = &game.name;
        let app = game
            .id
            .strip_prefix("steam:")
            .and_then(|app| app.parse::<u32>().ok());
        let seen = || {
            running(
                std::slice::from_ref(game),
                steam_running(),
                &self.programs(),
            )
            .is_some()
        };
        if seen() {
            return Ok(format!("{name} is already running"));
        }
        match &game.start {
            Start::Steam => {
                let app = app.ok_or("a game is needed")?;
                let steam = registry_text(HKEY_CURRENT_USER, STEAM, "SteamExe")
                    .ok_or("Steam is not installed")?;
                std::process::Command::new(steam)
                    .args(["-applaunch", &app.to_string()])
                    .spawn()
                    .map_err(|error| format!("Steam did not start: {error}"))?;
            }
            Start::Open(address) => apps::execute(address)?,
            Start::Run(program, arguments) => apps::start(
                &program.display().to_string(),
                arguments,
                &program.parent().unwrap_or(program).display().to_string(),
            )?,
        }
        self.remember(&game.id);
        Ok(if until(START, seen) {
            format!("{name} is running")
        } else {
            starting(name)
        })
    }

    fn cover(&self, game: &Game) -> Result<Value, String> {
        let folder = self.config.folder().join("covers");
        let file = folder.join(format!("{}.jpg", plain(&game.name)));
        let mut found = match fs::read(&file) {
            Ok(bytes) if !bytes.is_empty() || lately(&file) => bytes,
            _ => {
                let number = game.id.strip_prefix("steam:");
                let bytes =
                    self.store_cover(number.and_then(|app| app.parse().ok()), &game.name)?;
                fs::create_dir_all(&folder)
                    .and_then(|()| write(&file, &bytes))
                    .map_err(|error| format!("the cover was not saved: {error}"))?;
                bytes
            }
        };
        if found.is_empty() {
            prepare();
            found = apps::picture(&game.icon).ok().flatten().unwrap_or_default();
        }
        Ok(if found.is_empty() {
            Value::Null
        } else {
            base64(&found).into()
        })
    }

    fn store_cover(&self, number: Option<u64>, name: &str) -> Result<Vec<u8>, String> {
        let app = match number {
            Some(app) => app,
            None => {
                let Some(app) = self.store_number(name)? else {
                    return Ok(Vec::new());
                };
                if let Some(file) = steam_art(&app.to_string()) {
                    return fs::read(file).map_err(|error| error.to_string());
                }
                app
            }
        };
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

    fn store_number(&self, name: &str) -> Result<Option<u64>, String> {
        let results = self.ask(
            "https://store.steampowered.com/api/storesearch/",
            &[("term", name), ("l", "english"), ("cc", "US")],
        )?;
        Ok(matching(&results, name))
    }

    fn guide(&self, game: &Game) -> Result<String, String> {
        let app = match game.id.strip_prefix("steam:") {
            Some(app) => app.to_owned(),
            None => self
                .store_number(&game.name)?
                .ok_or_else(|| format!("Steam has no guides for {}", game.name))?
                .to_string(),
        };
        Ok(format!(
            "https://steamcommunity.com/app/{app}/guides/?browsefilter=toprated"
        ))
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

fn lately(file: &Path) -> bool {
    fs::metadata(file)
        .and_then(|about| about.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < NOTHING_FOR))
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

fn folder(path: &Path) -> String {
    let path = path.display().to_string().replace('/', r"\").to_lowercase();
    format!(
        "{}\\",
        path.trim_start_matches(r"\\?\").trim_end_matches('\\')
    )
}

fn gigabytes(bytes: u64) -> f64 {
    (bytes as f64 / 107_374_182.4).round() / 10.
}

fn merge(found: impl IntoIterator<Item = Game>) -> Vec<Game> {
    let mut kept: Vec<Game> = Vec::new();
    for game in found {
        let double = kept.iter_mut().find(|known| {
            plain(&known.name) == plain(&game.name)
                || game.folders.iter().any(|folder| {
                    known
                        .folders
                        .iter()
                        .any(|other| folder.starts_with(other) || other.starts_with(folder))
                })
        });
        match double {
            Some(known) => {
                known.played = known.played.max(game.played);
                known.folders.extend(game.folders);
            }
            None => kept.push(game),
        }
    }
    kept
}

fn installed(games: Vec<Game>) -> Vec<Game> {
    games
        .into_iter()
        .filter(|game| game.proof.exists())
        .collect()
}

fn library() -> Vec<Game> {
    let mut games = merge(installed(stores::all()));
    games.extend(nvidia::games(&games));
    let played = {
        let owner = owners(&games);
        programs::ran()
            .into_iter()
            .filter_map(|ran| {
                let program = ran.program.display().to_string().to_lowercase();
                Some((owner(&program)?, ran.played))
            })
            .collect::<Vec<_>>()
    };
    for (owner, played) in played {
        games[owner].played = games[owner].played.max(played);
    }
    games
}

fn owners(games: &[Game]) -> impl Fn(&str) -> Option<usize> {
    let proofs = games
        .iter()
        .map(|game| folder(&game.proof))
        .collect::<Vec<_>>();
    move |program| {
        let own = folder(Path::new(program));
        proofs.iter().position(|proof| *proof == own).or_else(|| {
            games.iter().position(|game| {
                game.folders
                    .iter()
                    .any(|folder| program.starts_with(folder))
            })
        })
    }
}

fn chosen(games: Vec<Game>, hidden: &[String], renamed: &[String]) -> Vec<Game> {
    let names = renamed
        .iter()
        .filter_map(|line| line.split_once('='))
        .map(|(old, new)| (plain(old), new.trim()))
        .collect::<HashMap<_, _>>();
    let hidden = hidden.iter().map(|name| plain(name)).collect::<Vec<_>>();
    games
        .into_iter()
        .filter_map(|game| {
            let name = names
                .get(&plain(&game.name))
                .map_or_else(|| game.name.clone(), |name| (*name).to_owned());
            (!hidden.contains(&plain(&name)) && !hidden.contains(&plain(&game.name)))
                .then_some(Game { name, ..game })
        })
        .collect()
}

fn running(
    games: &[Game],
    steam: Option<u32>,
    programs: &[(u32, String)],
) -> Option<(String, String, Option<u32>)> {
    if let Some(game) = steam.and_then(|app| {
        let id = format!("steam:{app}");
        games.iter().find(|game| game.id == id)
    }) {
        return Some((game.id.clone(), game.name.clone(), None));
    }
    let owner = owners(games);
    programs.iter().find_map(|(pid, path)| {
        let game = &games[owner(path)?];
        (game.start != Start::Steam).then(|| (game.id.clone(), game.name.clone(), Some(*pid)))
    })
}

fn belonging<'a>(
    games: &[Game],
    id: &str,
    programs: &'a [(u32, String)],
) -> impl Iterator<Item = &'a str> {
    let owner = owners(games);
    programs
        .iter()
        .map(|(_, path)| path.as_str())
        .filter(move |path| owner(path).is_some_and(|at| games[at].id == id))
}

pub fn pairs(text: &str) -> impl Iterator<Item = (&str, String)> {
    text.lines().filter_map(|line| {
        let mut quoted = line.trim().split('"');
        let (key, value) = (quoted.nth(1)?, quoted.nth(1)?);
        Some((key, value.replace(r"\\", r"\")))
    })
}

fn steam_art(app: &str) -> Option<PathBuf> {
    let app = app.parse::<u32>().ok()?.to_string();
    let steam = registry_text(HKEY_CURRENT_USER, STEAM, "SteamPath")?;
    art(&Path::new(&steam).join(r"appcache\librarycache").join(app))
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

pub fn steam_found() -> bool {
    registry_text(HKEY_CURRENT_USER, STEAM, "SteamPath").is_some()
}

fn moment() -> (Option<u32>, usize) {
    (steam_running(), unsafe { GetForegroundWindow() }.0 as usize)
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

#[cfg(test)]
mod tests {
    use super::stores::{
        ea_offer, epic_game, gaming_root, gog_game, identity, last_played, manifest, uninstall_game,
    };
    use super::*;

    const MANIFEST: &str = "\"AppState\"\n{\n\t\"appid\"\t\t\"620\"\n\t\"name\"\t\t\"Portal 2\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"LastPlayed\"\t\t\"1700000000\"\n\t\"SizeOnDisk\"\t\t\"12884901888\"\n}\n";

    fn game(id: &str, name: &str, folder: &str, played: u64) -> Game {
        Game {
            id: id.to_owned(),
            name: name.to_owned(),
            played,
            folders: vec![super::folder(Path::new(folder))],
            start: if id.starts_with("steam:") {
                Start::Steam
            } else {
                Start::Open(String::new())
            },
            ..Game::default()
        }
    }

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
    fn only_a_fully_downloaded_steam_game_is_installed() {
        let with = |flags: &str| manifest(&MANIFEST.replace("\t\"4\"", &format!("\t\"{flags}\"")));
        assert_eq!(with("1026"), None);
        assert!(!with("6").unwrap().ready);
    }

    #[test]
    fn a_game_whose_files_are_gone_is_not_listed() {
        let here = Game {
            proof: std::env::current_exe().unwrap(),
            ..Game::default()
        };
        let gone = Game {
            proof: r"Z:\no\such\game.exe".into(),
            ..Game::default()
        };
        assert_eq!(installed(vec![gone, here.clone()]), [here]);
    }

    #[test]
    fn last_played_times_belong_to_the_app_above_them() {
        let config = "\"apps\"\n{\n\t\"620\"\n\t{\n\t\t\"cloud\"\n\t\t{\n\t\t}\n\t\t\"LastPlayed\"\t\t\"17\"\n\t}\n}\n";
        assert_eq!(last_played(config), [(620, 17)]);
    }

    #[test]
    fn an_epic_manifest_is_a_finished_game_and_not_an_add_on() {
        let manifest = json!({
            "AppName": "Ant", "MainGameAppName": "Ant", "DisplayName": "Ant Game",
            "CatalogNamespace": "ns", "CatalogItemId": "item", "AppCategories": ["games"],
            "InstallLocation": r"D:\Epic\Ant", "LaunchExecutable": "Ant.exe",
        });
        let game = epic_game(&manifest).unwrap();
        assert_eq!(game.id, "epic:Ant");
        assert_eq!(
            game.start,
            Start::Open(
                "com.epicgames.launcher://apps/ns%3Aitem%3AAnt?action=launch&silent=true"
                    .to_owned()
            )
        );
        for (key, value) in [
            ("MainGameAppName", json!("Other")),
            ("bIsIncompleteInstall", json!(true)),
            ("AppCategories", json!(["engines"])),
        ] {
            let mut changed = manifest.clone();
            changed[key] = value;
            assert_eq!(epic_game(&changed), None, "{key}");
        }
    }

    #[test]
    fn a_gog_game_starts_through_galaxy_when_it_is_there() {
        let value = |name: &str| match name {
            "gameName" => Some("Bee".to_owned()),
            "path" => Some(r"D:\GOG\Bee".to_owned()),
            "exe" => Some(r"D:\GOG\Bee\bee.exe".to_owned()),
            _ => None,
        };
        let alone = gog_game("5", None, value).unwrap();
        assert_eq!(
            alone.start,
            Start::Run(r"D:\GOG\Bee\bee.exe".into(), String::new())
        );
        let galaxy = gog_game("5", Some(Path::new(r"C:\Galaxy\GalaxyClient.exe")), value);
        assert!(matches!(galaxy.unwrap().start, Start::Run(_, told) if told.contains("/gameId=5")));
        let add_on = |name: &str| value(name).or_else(|| Some("1".to_owned()));
        assert_eq!(gog_game("6", None, add_on), None);
    }

    #[test]
    fn riot_and_battle_net_games_are_read_from_their_uninstall_entries() {
        let entry = |command: &'static str| {
            move |name: &str| {
                Some(match name {
                    "DisplayName" => "Cat".to_owned(),
                    "InstallLocation" => "D:/Games/Cat".to_owned(),
                    "DisplayIcon" => r"D:\Games\Cat\Cat Launcher.exe,0".to_owned(),
                    "UninstallString" => command.to_owned(),
                    _ => return None,
                })
            }
        };
        let riot = uninstall_game(
            "Riot Game cat.live",
            entry(r#""D:\Riot\RiotClientServices.exe" --uninstall-product=cat --uninstall-patchline=live"#),
        )
        .unwrap();
        assert_eq!(riot.id, "riot:cat.live");
        assert_eq!(
            riot.start,
            Start::Run(
                r"D:\Riot\RiotClientServices.exe".into(),
                "--launch-product=cat --launch-patchline=live".to_owned()
            )
        );
        let blizzard = uninstall_game(
            "Cat",
            entry(r#""C:\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=cat"#),
        )
        .unwrap();
        assert_eq!(blizzard.id, "battlenet:cat");
        assert_eq!(blizzard.proof, Path::new(r"D:\Games\Cat\Cat Launcher.exe"));
        assert_eq!(uninstall_game("Cat", entry("uninstall.exe")), None);
    }

    #[test]
    fn xbox_and_ea_files_give_the_names_and_folders() {
        assert_eq!(
            identity("<Game><Identity\n Publisher=\"CN=1\"\n Name=\"Maker.Dog\"/></Game>"),
            Some("Maker.Dog")
        );
        assert_eq!(
            ea_offer("<contentIDs><contentID>71</contentID><contentID>72</contentID></contentIDs>"),
            Some("71".to_owned())
        );
        let root = |text: &str| {
            let mut bytes = b"RGBX\x01\0\0\0".to_vec();
            bytes.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
            gaming_root(&bytes)
        };
        assert_eq!(root(r"Games\Pass"), Some(r"Games\Pass".to_owned()));
        assert_eq!(gaming_root(b"else"), None);
        assert_eq!(programs::unix(116_444_736_100_000_000), 10);
    }

    #[test]
    fn the_game_is_picked_and_not_its_installers_or_crash_handlers() {
        let picked = |name: &str, files: &[(&str, u64)]| {
            let files = files
                .iter()
                .map(|(path, size)| (PathBuf::from(path), *size))
                .collect::<Vec<_>>();
            programs::pick(name, &files)
        };
        assert_eq!(
            picked(
                "Fox",
                &[
                    ("unins000.exe", 9),
                    ("UnityCrashHandler64.exe", 9),
                    (r"_Redist\vc_redist.x64.exe", 99),
                    (r"Engine\Binaries\Win64\Tool.exe", 99),
                    ("Fox.exe", 1),
                ]
            ),
            Some("Fox.exe".into())
        );
        assert_eq!(
            picked(
                "Owl",
                &[
                    (r"extra\viewer.exe", 50),
                    (r"Owl\Binaries\Win64\Owl-Win64-Shipping.exe", 9),
                ]
            ),
            Some(r"Owl\Binaries\Win64\Owl-Win64-Shipping.exe".into())
        );
        assert_eq!(picked("Elk", &[("setup.exe", 5)]), None);
    }

    #[test]
    fn a_game_two_sources_know_is_listed_once_from_its_store() {
        let games = merge([
            game("steam:1", "Fox: Gold", r"D:\Steam\Fox", 5),
            game("other:owl", "Owl", r"D:\Games\Owl", 0),
            game("other:fox", "FOX GOLD", r"D:\Games\Fox", 9),
            game("other:elk", "Elk", r"d:\games\owl\bin", 7),
            game("xbox:ow", "Ow", r"D:\Games\Ow", 0),
        ]);
        let listed = games
            .iter()
            .map(|game| (game.id.as_str(), game.played))
            .collect::<Vec<_>>();
        assert_eq!(listed, [("steam:1", 9), ("other:owl", 7), ("xbox:ow", 0)]);
    }

    #[test]
    fn games_outside_a_store_come_from_nvidias_library() {
        let entry = |name: &str, store: &str, folder: &str, programs: &[&str]| {
            json!({"Application": {
                "DisplayName": name, "ShortName": plain(name), "Distributor": store,
                "InstallDirectory": folder,
                "ImageFiles": programs.iter().map(|program| format!("{folder}{program}")).collect::<Vec<_>>(),
                "LastLaunchTimeISO": "1601-01-01T00:00:00Z", "IsCreativeApplication": false,
            }})
        };
        let library = json!({"Applications": [
            entry("Fox", "Steam", r"D:\Steam\Fox\", &["fox.exe"]),
            entry("Owl", "Steam", r"D:\Games\Owl\Extra\", &["owl.exe"]),
            entry("Owl", "Steam", r"D:\Games\Owl\", &["gone.exe", r"bin\owl.exe"]),
            entry("Elk", "", r"D:\Games\Pair\", &["elk.exe"]),
            entry("Elk Online", "", r"D:\Games\Pair\", &["online.exe"]),
            entry("Ant", "", r"D:\Games\Ant\", &["gone.exe"]),
            entry("Bee", "UWP", r"C:\Apps\Bee\", &["bee.exe"]),
            entry("Steam", "Steam", r"C:\Steam\", &["steam.exe"]),
        ]});
        let known = [game("steam:1", "Fox: Gold", r"D:\Steam\Fox", 0)];
        let mut found = nvidia::listed(&library, &known, |path| !path.ends_with("gone.exe"));
        assert_eq!(
            found
                .iter()
                .map(|game| game.id.as_str())
                .collect::<Vec<_>>(),
            [
                r"other:D:\Games\Owl\bin\owl.exe",
                r"other:D:\Games\Pair\elk.exe",
                r"other:D:\Games\Pair\online.exe",
            ]
        );
        assert_eq!(found[0].played, 0);
        found.swap(1, 2);
        assert_eq!(
            running(&found, None, &[(3, r"d:\games\pair\elk.exe".to_owned())])
                .unwrap()
                .1,
            "Elk"
        );
    }

    #[test]
    fn games_are_hidden_and_renamed_by_name() {
        let games = vec![
            game("other:a", "APlagueTale", "a", 0),
            game("other:b", "Tool", "b", 0),
        ];
        let shown = chosen(
            games,
            &["tool".to_owned()],
            &["APlagueTale = A Plague Tale".to_owned()],
        );
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].name, "A Plague Tale");
    }

    #[test]
    fn the_running_game_is_found_from_steam_or_its_program() {
        let games = [
            game("steam:620", "Portal 2", r"D:\Steam\Portal 2", 0),
            game("other:osu", "osu!", r"D:\Games\osu!", 0),
        ];
        let programs = |path: &str| [(7, path.to_owned())];
        let idle = programs(r"c:\windows\explorer.exe");
        assert_eq!(running(&games, None, &idle), None);
        assert_eq!(
            running(&games, Some(620), &idle),
            Some(("steam:620".to_owned(), "Portal 2".to_owned(), None))
        );
        assert_eq!(
            running(&games, None, &programs(r"d:\games\osu!\osu!.exe")),
            Some(("other:osu".to_owned(), "osu!".to_owned(), Some(7)))
        );
        assert_eq!(
            running(&games, None, &programs(r"d:\steam\portal 2\hl2.exe")),
            None
        );
    }

    #[test]
    fn the_programs_of_the_running_game_tell_whose_sound_it_is() {
        let games = [
            game("steam:620", "Portal 2", r"D:\Steam\Portal 2", 0),
            game("other:osu", "osu!", r"D:\Games\osu!", 0),
        ];
        let programs = [
            (3, r"c:\windows\explorer.exe".to_owned()),
            (4, r"d:\steam\portal 2\hl2.exe".to_owned()),
            (5, r"d:\games\osu!\osu!.exe".to_owned()),
        ];
        assert_eq!(
            belonging(&games, "steam:620", &programs).collect::<Vec<_>>(),
            [r"d:\steam\portal 2\hl2.exe"]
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
    fn the_guides_of_a_steam_game_need_no_question_to_the_store() {
        let folder = std::env::temp_dir().join(format!("slate-guide-{}", std::process::id()));
        let games = Games::new(Arc::new(Config::at(folder.clone()).unwrap()));
        assert_eq!(
            games.guide(&game("steam:620", "Portal 2", "a", 0)).unwrap(),
            "https://steamcommunity.com/app/620/guides/?browsefilter=toprated"
        );
        let _ = fs::remove_dir_all(folder);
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
    #[ignore = "reads this PC's apps and game libraries"]
    fn show_the_app_groups() {
        let games = Games::new(Arc::new(Config::load().unwrap()));
        let owner = games.owner();
        let began = Instant::now();
        let apps = apps::grouped(owner).unwrap();
        println!("sorted in {} ms", began.elapsed().as_millis());
        let mut groups = BTreeMap::<&str, Vec<&str>>::new();
        for app in apps.as_array().unwrap() {
            groups
                .entry(app["group"].as_str().unwrap())
                .or_default()
                .push(app["name"].as_str().unwrap());
        }
        for (group, names) in groups {
            println!("{group}: {} | {}", names.len(), names.join(", "));
        }
    }

    #[test]
    #[ignore = "reads this PC's game libraries and covers"]
    fn count_the_games_without_a_picture() {
        prepare();
        let config = Config::load().unwrap();
        let steam = registry_text(HKEY_CURRENT_USER, STEAM, "SteamPath").unwrap_or_default();
        let mut counts = BTreeMap::<(String, &str), usize>::new();
        for game in library() {
            let (source, number) = game.id.split_once(':').unwrap();
            let kept = fs::read(
                config
                    .folder()
                    .join("covers")
                    .join(format!("{}.jpg", plain(&game.name))),
            );
            let cover = if source == "steam"
                && art(&Path::new(&steam)
                    .join(r"appcache\librarycache")
                    .join(number))
                .is_some()
            {
                "cover from Steam's folder"
            } else {
                match (kept, apps::picture(&game.icon)) {
                    (Ok(bytes), _) if !bytes.is_empty() => "cover kept from the Steam store",
                    (Ok(_), Ok(Some(_))) => "not on the Steam store, icon of its program",
                    (Ok(_), Ok(None)) => "not on the Steam store, its program has no icon",
                    (Ok(_), Err(_)) => "not on the Steam store, its program was not read",
                    (Err(_), Ok(Some(_))) => "never asked for, icon of its program",
                    (Err(_), _) => "never asked for, no icon",
                }
            };
            *counts.entry((source.to_owned(), cover)).or_default() += 1;
        }
        for ((source, cover), count) in counts {
            println!("{source}: {count} with {cover}");
        }
    }

    #[test]
    #[ignore = "reads this PC's game libraries"]
    fn show_the_games() {
        prepare();
        let games = library();
        let mut counts = BTreeMap::<&str, (usize, usize, usize)>::new();
        for game in &games {
            let count = counts
                .entry(game.id.split(':').next().unwrap())
                .or_default();
            count.0 += 1;
            count.1 += usize::from(game.played > 0);
            count.2 += usize::from(!game.ready);
        }
        println!("source: (games, with a last played time, not ready) {counts:#?}");
        for game in &games {
            println!(
                "{} | {} | {} | {}",
                game.id.split(':').next().unwrap(),
                game.name,
                game.played,
                game.ready
            );
        }
    }
}
