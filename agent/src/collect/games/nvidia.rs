use super::{Game, Start, folder, plain};
use crate::collect::people::when::epoch;
use serde_json::Value;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn file() -> Option<PathBuf> {
    Some(
        PathBuf::from(env::var_os("LOCALAPPDATA")?)
            .join(r"NVIDIA Corporation\NVIDIA App\NvBackend\ApplicationStorage.json"),
    )
}

pub fn changed() -> Option<SystemTime> {
    fs::metadata(file()?).ok()?.modified().ok()
}

pub fn games(known: &[Game]) -> Vec<Game> {
    let Some(bytes) = file().and_then(|file| fs::read(file).ok()) else {
        return Vec::new();
    };
    match serde_json::from_slice(&bytes) {
        Ok(library) => listed(&library, known, Path::exists),
        Err(error) => {
            crate::log::write(&format!("NVIDIA's list of games is unreadable: {error}"));
            Vec::new()
        }
    }
}

pub fn listed(library: &Value, known: &[Game], exists: impl Fn(&Path) -> bool) -> Vec<Game> {
    let mut found = library["Applications"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| &entry["Application"])
        .filter(|about| {
            about["IsCreativeApplication"] != true
                && about["Distributor"] != "UWP"
                && about["ShortName"] != "steam"
        })
        .filter_map(|about| {
            let program = about["ImageFiles"]
                .as_array()?
                .iter()
                .filter_map(Value::as_str)
                .map(PathBuf::from)
                .find(|program| exists(program))?;
            Some(Game {
                id: format!("other:{}", program.display()),
                name: about["DisplayName"].as_str()?.to_owned(),
                played: about["LastLaunchTimeISO"]
                    .as_str()
                    .and_then(epoch)
                    .map_or(0, |at| at.max(0) as u64),
                ready: true,
                folders: vec![folder(Path::new(about["InstallDirectory"].as_str()?))],
                start: Start::Run(program.clone(), String::new()),
                icon: program.display().to_string(),
                proof: program,
                ..Game::default()
            })
        })
        .filter(|game| {
            !known.iter().any(|other| {
                plain(&other.name) == plain(&game.name)
                    || other
                        .folders
                        .iter()
                        .any(|folder| game.folders[0].starts_with(folder))
            })
        })
        .collect::<Vec<_>>();
    found.sort_by_key(|game| game.folders[0].len());
    let mut kept: Vec<Game> = Vec::new();
    for game in found {
        if !kept
            .iter()
            .any(|other| plain(&other.name) == plain(&game.name))
        {
            kept.push(game);
        }
    }
    kept
}
