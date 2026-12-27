use super::{Found, Open, Source, Stage};
use crate::collect::processes;
use crate::server::now_ms;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

const LAUNCHER: &str = "EpicGamesLauncher.exe";
const MEASURE: u64 = 10_000;
const EASE: u64 = 50;

struct Measured {
    first: u64,
    have: u64,
    at: u64,
    next: u64,
}

#[derive(Default)]
pub struct Epic {
    measured: HashMap<String, Measured>,
}

pub fn manifests() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default())
        .join(r"Epic\EpicGamesLauncher\Data\Manifests")
}

impl Epic {
    pub fn read(&mut self) -> Vec<Found> {
        self.look(&manifests(), now_ms(), || {
            processes::names()
                .values()
                .any(|name| name.eq_ignore_ascii_case(LAUNCHER))
        })
    }

    fn look(&mut self, manifests: &Path, now: u64, open: impl Fn() -> bool) -> Vec<Found> {
        let pending = items(&manifests.join("Pending"))
            .into_iter()
            .filter(|item| item["bIsIncompleteInstall"] == true)
            .collect::<Vec<_>>();
        self.measured
            .retain(|app, _| pending.iter().any(|item| item["AppName"] == app.as_str()));
        if pending.is_empty() || !open() {
            return Vec::new();
        }
        pending
            .iter()
            .filter_map(|item| {
                let text = |key: &str| item[key].as_str().filter(|text| !text.is_empty());
                let app = text("AppName")?;
                let place = Path::new(text("InstallLocation")?);
                let known = self.measured.get(app);
                if known.is_none_or(|known| now >= known.next) {
                    let begun = Instant::now();
                    let have = size(place);
                    let cost = begun.elapsed().as_millis() as u64;
                    let fresh = Measured {
                        first: known.map_or(have, |known| known.first),
                        have,
                        at: now,
                        next: now + MEASURE.max(cost * EASE),
                    };
                    self.measured.insert(app.to_owned(), fresh);
                }
                let known = &self.measured[app];
                let full = item["InstallSize"].as_u64().unwrap_or(0);
                (known.have > known.first).then(|| Found {
                    id: format!("epic:{app}"),
                    name: text("DisplayName").unwrap_or(app).to_owned(),
                    from: "Epic Games".to_owned(),
                    source: Source::Epic,
                    stage: Stage::Downloading,
                    have: if full > 0 {
                        known.have.min(full)
                    } else {
                        known.have
                    },
                    full,
                    at: known.at,
                    rate: None,
                    why: "",
                    open: Open::Nothing,
                })
            })
            .collect()
    }
}

pub fn ended(found: &Found, manifests: &Path) -> Option<Found> {
    let app = found.id.strip_prefix("epic:")?;
    items(manifests)
        .iter()
        .any(|item| item["AppName"] == app && item["bIsIncompleteInstall"] != true)
        .then(|| Found {
            stage: Stage::Done,
            open: Open::Game,
            ..found.clone()
        })
}

fn items(folder: &Path) -> Vec<Value> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "item"))
        .filter_map(|entry| serde_json::from_slice(&fs::read(entry.path()).ok()?).ok())
        .collect()
}

fn size(folder: &Path) -> u64 {
    let mut folders = vec![folder.to_owned()];
    let mut size = 0;
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(about) if about.is_dir() => folders.push(entry.path()),
                Ok(about) => size += about.len(),
                Err(_) => {}
            }
        }
    }
    size
}

#[cfg(test)]
mod tests {
    use super::super::tests::Folder;
    use super::*;
    use serde_json::json;

    #[test]
    fn an_install_shows_once_its_folder_grows_and_is_done_when_epic_says_so() {
        let folder = Folder::new("epic");
        let game = |unfinished: bool| {
            json!({
                "AppName": "Rose",
                "DisplayName": "Rose Garden",
                "InstallLocation": folder.0.join("game"),
                "InstallSize": 20,
                "bIsIncompleteInstall": unfinished,
            })
            .to_string()
        };
        folder.write(r"Pending\a.item", &game(true));
        folder.write(r"game\.egstore\bps\one", "12345");
        let mut epic = Epic::default();
        assert!(epic.look(&folder.0, 0, || true).is_empty());
        folder.write(r"game\data\two", "12345");
        assert!(epic.look(&folder.0, 5_000, || true).is_empty());
        let found = epic.look(&folder.0, 1_000_000, || true).remove(0);
        assert_eq!(
            (
                found.id.as_str(),
                found.name.as_str(),
                found.have,
                found.full
            ),
            ("epic:Rose", "Rose Garden", 10, 20)
        );
        assert!(epic.look(&folder.0, 2_000_000, || false).is_empty());
        assert_eq!(ended(&found, &folder.0), None);
        fs::remove_file(folder.0.join(r"Pending\a.item")).unwrap();
        folder.write("a.item", &game(false));
        assert!(epic.look(&folder.0, 3_000_000, || true).is_empty());
        let done = ended(&found, &folder.0).unwrap();
        assert_eq!((done.stage, done.open), (Stage::Done, Open::Game));
    }
}
