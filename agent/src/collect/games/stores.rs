use super::{Game, Start, folder, gigabytes, pairs};
use crate::apps;
use crate::collect::startup;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use windows::Management::Deployment::PackageManager;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
};
use windows::core::HSTRING;

pub const STEAM: &str = r"Software\Valve\Steam";
pub const STEAM_TOOLS: [&str; 10] = [
    "228980", "1007", "1070560", "1391110", "1628350", "1493710", "2180100", "2348590", "250820",
    "1826330",
];
const UNINSTALL: [&str; 2] = [
    r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
];
const GOG: &str = r"SOFTWARE\WOW6432Node\GOG.com";
const UBISOFT: &str = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";
const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
const GAME_CONFIG: &str = "MicrosoftGame.config";

pub fn all() -> Vec<Game> {
    let mut found = steam();
    found.extend(epic());
    found.extend(gog());
    found.extend(ubisoft());
    found.extend(uninstall_entries());
    found.extend(xbox());
    found
}

pub fn registry_text(hive: HKEY, key: &str, value: &str) -> Option<String> {
    startup::registry(hive, key, value, RRF_RT_REG_SZ).map(|bytes| startup::text(&bytes))
}

pub fn manifest(text: &str) -> Option<Game> {
    let value = |wanted: &str| {
        pairs(text)
            .find(|(key, _)| key.eq_ignore_ascii_case(wanted))
            .map(|(_, value)| value)
    };
    let number = |key: &str| value(key)?.parse::<u64>().ok();
    let app = value("appid").filter(|app| !STEAM_TOOLS.contains(&app.as_str()))?;
    let flags = number("StateFlags").filter(|flags| flags & 4 != 0)?;
    Some(Game {
        id: format!("steam:{app}"),
        name: value("name")?,
        played: number("LastPlayed").unwrap_or(0),
        gb: gigabytes(number("SizeOnDisk").unwrap_or(0)),
        ready: flags == 4,
        proof: value("installdir").unwrap_or_default().into(),
        ..Game::default()
    })
}

fn steam() -> Vec<Game> {
    let Some(steam) = registry_text(HKEY_CURRENT_USER, STEAM, "SteamPath") else {
        return Vec::new();
    };
    let libraries = fs::read_to_string(Path::new(&steam).join(r"steamapps\libraryfolders.vdf"))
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
    pairs(&libraries)
        .filter(|(key, _)| *key == "path")
        .flat_map(|(_, library)| {
            let apps = Path::new(&library).join("steamapps");
            fs::read_dir(&apps)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "acf"))
                .filter_map(|entry| manifest(&fs::read_to_string(entry.path()).ok()?))
                .map(|game| {
                    let proof = apps.join("common").join(&game.proof);
                    Game {
                        folders: vec![folder(&proof)],
                        proof,
                        ..game
                    }
                })
                .collect::<Vec<_>>()
        })
        .map(|game| Game {
            played: played.get(&game.id).copied().unwrap_or(0).max(game.played),
            ..game
        })
        .collect()
}

pub fn last_played(config: &str) -> Vec<(u32, u64)> {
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

pub fn epic_game(manifest: &Value) -> Option<Game> {
    let text = |key: &str| manifest[key].as_str().filter(|text| !text.is_empty());
    let app = text("AppName")?;
    let game = manifest["AppCategories"]
        .as_array()?
        .iter()
        .any(|category| category == "games");
    if !game
        || manifest["bIsIncompleteInstall"] == true
        || text("MainGameAppName").is_some_and(|main| main != app)
    {
        return None;
    }
    let location = Path::new(text("InstallLocation")?);
    let program = location.join(text("LaunchExecutable")?);
    Some(Game {
        id: format!("epic:{app}"),
        name: text("DisplayName")?.to_owned(),
        gb: gigabytes(manifest["InstallSize"].as_u64().unwrap_or(0)),
        ready: true,
        folders: vec![folder(location)],
        start: Start::Open(format!(
            "com.epicgames.launcher://apps/{}%3A{}%3A{app}?action=launch&silent=true",
            text("CatalogNamespace")?,
            text("CatalogItemId")?
        )),
        icon: program.display().to_string(),
        proof: program,
        ..Game::default()
    })
}

fn epic() -> Vec<Game> {
    let manifests = PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default())
        .join(r"Epic\EpicGamesLauncher\Data\Manifests");
    fs::read_dir(manifests)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "item"))
        .filter_map(|entry| epic_game(&serde_json::from_slice(&fs::read(entry.path()).ok()?).ok()?))
        .collect()
}

pub fn gog_game(
    id: &str,
    galaxy: Option<&Path>,
    value: impl Fn(&str) -> Option<String>,
) -> Option<Game> {
    if value("dependsOn").is_some_and(|parent| !parent.is_empty()) {
        return None;
    }
    let location = PathBuf::from(value("path")?);
    let program = PathBuf::from(value("exe")?);
    Some(Game {
        id: format!("gog:{id}"),
        name: value("gameName")?,
        ready: true,
        folders: vec![folder(&location)],
        start: match galaxy {
            Some(client) => Start::Run(
                client.to_path_buf(),
                format!(
                    "/command=runGame /gameId={id} /path=\"{}\"",
                    location.display()
                ),
            ),
            None => Start::Run(program.clone(), String::new()),
        },
        icon: program.display().to_string(),
        proof: program,
        ..Game::default()
    })
}

fn gog() -> Vec<Game> {
    let galaxy = registry_text(
        HKEY_LOCAL_MACHINE,
        &format!(r"{GOG}\GalaxyClient\paths"),
        "client",
    )
    .map(|client| Path::new(&client).join("GalaxyClient.exe"))
    .filter(|client| client.is_file());
    let games = format!(r"{GOG}\Games");
    startup::keys(HKEY_LOCAL_MACHINE, &games)
        .iter()
        .filter_map(|id| {
            let key = format!(r"{games}\{id}");
            gog_game(id, galaxy.as_deref(), |value| {
                registry_text(HKEY_LOCAL_MACHINE, &key, value)
            })
        })
        .collect()
}

fn launcher_game(id: String, name: String, location: &str, start: Start) -> Game {
    let location = PathBuf::from(location.replace('/', r"\").trim_end_matches('\\'));
    Game {
        id,
        name,
        ready: true,
        folders: vec![folder(&location)],
        start,
        icon: super::programs::program(&location)
            .unwrap_or_default()
            .display()
            .to_string(),
        proof: location,
        ..Game::default()
    }
}

fn ubisoft() -> Vec<Game> {
    startup::keys(HKEY_LOCAL_MACHINE, UBISOFT)
        .iter()
        .filter_map(|id| {
            let location = registry_text(
                HKEY_LOCAL_MACHINE,
                &format!(r"{UBISOFT}\{id}"),
                "InstallDir",
            )?;
            let name = UNINSTALL
                .iter()
                .find_map(|root| {
                    registry_text(
                        HKEY_LOCAL_MACHINE,
                        &format!(r"{root}\Uplay Install {id}"),
                        "DisplayName",
                    )
                })
                .or_else(|| {
                    let location = location.trim_end_matches(['/', '\\']);
                    location.rsplit(['/', '\\']).next().map(str::to_owned)
                })?;
            Some(launcher_game(
                format!("ubisoft:{id}"),
                name,
                &location,
                Start::Open(format!("uplay://launch/{id}/0")),
            ))
        })
        .collect()
}

fn after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    text.split_once(marker)?
        .1
        .split([' ', '"', '<'])
        .next()
        .filter(|found| !found.is_empty())
}

fn quoted(command: &str) -> Option<&str> {
    command.strip_prefix('"')?.split('"').next()
}

pub fn uninstall_game(key: &str, value: impl Fn(&str) -> Option<String>) -> Option<Game> {
    let name = value("DisplayName")?;
    let location = value("InstallLocation").filter(|location| !location.is_empty())?;
    let command = value("UninstallString").unwrap_or_default();
    if key.starts_with("Riot Game ") {
        let product = after(&command, "--uninstall-product=")?;
        let patchline = after(&command, "--uninstall-patchline=")?;
        return Some(launcher_game(
            format!("riot:{product}.{patchline}"),
            name,
            &location,
            Start::Run(
                quoted(&command)?.into(),
                format!("--launch-product={product} --launch-patchline={patchline}"),
            ),
        ));
    }
    if command.contains("Blizzard Uninstaller.exe") {
        let uid = after(&command, "--uid=")?;
        let icon = value("DisplayIcon")?;
        let program = PathBuf::from(icon.split(',').next()?.trim_matches('"'));
        return (uid != "battle.net").then(|| Game {
            proof: program.clone(),
            icon: program.display().to_string(),
            ..launcher_game(
                format!("battlenet:{uid}"),
                name,
                &location,
                Start::Run(program, String::new()),
            )
        });
    }
    if value("Publisher").is_some_and(|publisher| publisher == "Electronic Arts") {
        let proof = Path::new(&location).join(r"__Installer\installerdata.xml");
        let offer = ea_offer(&fs::read_to_string(&proof).ok()?)?;
        return Some(Game {
            proof,
            ..launcher_game(
                format!("ea:{offer}"),
                name,
                &location,
                Start::Open(format!("origin2://game/launch?offerIds={offer}")),
            )
        });
    }
    None
}

pub fn ea_offer(installer: &str) -> Option<String> {
    after(installer, "<contentID>").map(str::to_owned)
}

fn uninstall_entries() -> Vec<Game> {
    UNINSTALL
        .iter()
        .map(|root| (HKEY_LOCAL_MACHINE, *root))
        .chain([(HKEY_CURRENT_USER, UNINSTALL[1])])
        .flat_map(|(hive, root)| {
            startup::keys(hive, root)
                .into_iter()
                .filter_map(move |key| {
                    let path = format!(r"{root}\{key}");
                    uninstall_game(&key, |value| registry_text(hive, &path, value))
                })
        })
        .collect()
}

pub fn gaming_root(bytes: &[u8]) -> Option<String> {
    Some(startup::text(bytes.strip_prefix(b"RGBX")?.get(4..)?)).filter(|folder| !folder.is_empty())
}

fn xbox_folders() -> Vec<PathBuf> {
    ('A'..='Z')
        .filter_map(|drive| {
            let root = format!(r"{drive}:\");
            let named = gaming_root(&fs::read(format!("{root}.GamingRoot")).ok()?)?;
            fs::read_dir(Path::new(&root).join(named)).ok()
        })
        .flatten()
        .flatten()
        .map(|game| game.path().join("Content"))
        .collect()
}

pub fn identity(config: &str) -> Option<&str> {
    config
        .split_once("<Identity")?
        .1
        .split_once("Name=\"")?
        .1
        .split('"')
        .next()
}

fn xbox() -> Vec<Game> {
    let Ok(apps) = apps::list() else {
        return Vec::new();
    };
    let packages = startup::keys(HKEY_CURRENT_USER, PACKAGES);
    let elsewhere = xbox_folders()
        .into_iter()
        .filter_map(|content| {
            let config = fs::read_to_string(content.join(GAME_CONFIG)).ok()?;
            Some((identity(&config)?.to_owned(), content))
        })
        .collect::<Vec<_>>();
    let manager = PackageManager::new().ok();
    let mut found: Vec<Game> = Vec::new();
    for app in apps.as_array().into_iter().flatten() {
        let (Some(id), Some(name)) = (app["id"].as_str(), app["name"].as_str()) else {
            continue;
        };
        let Some((family, _)) = id.split_once('!') else {
            continue;
        };
        let Some((package, publisher)) = family.rsplit_once('_') else {
            continue;
        };
        if found.iter().any(|game| game.id.contains(family)) {
            continue;
        }
        let Some((full, location)) = packages
            .iter()
            .filter(|full| {
                full.starts_with(&format!("{package}_")) && full.ends_with(&format!("_{publisher}"))
            })
            .find_map(|full| {
                let root = registry_text(
                    HKEY_CURRENT_USER,
                    &format!(r"{PACKAGES}\{full}"),
                    "PackageRootFolder",
                )?;
                Path::new(&root)
                    .join(GAME_CONFIG)
                    .is_file()
                    .then(|| (full, PathBuf::from(root)))
            })
        else {
            continue;
        };
        let folders = std::iter::once(location.clone())
            .chain(fs::canonicalize(&location))
            .chain(
                elsewhere
                    .iter()
                    .filter(|(named, _)| named == package)
                    .map(|(_, content)| content.clone()),
            )
            .map(|path| folder(&path))
            .collect();
        let target = format!(r"shell:AppsFolder\{id}");
        found.push(Game {
            id: format!("xbox:{id}"),
            name: name.to_owned(),
            ready: manager.as_ref().is_none_or(|manager| {
                manager
                    .FindPackageByUserSecurityIdPackageFullName(
                        &HSTRING::new(),
                        &HSTRING::from(full),
                    )
                    .and_then(|package| package.Status()?.VerifyIsOK())
                    .unwrap_or(true)
            }),
            folders,
            start: Start::Open(target.clone()),
            icon: target,
            proof: location.join(GAME_CONFIG),
            ..Game::default()
        });
    }
    found
}
