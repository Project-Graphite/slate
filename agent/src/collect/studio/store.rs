use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

const MOVED: u32 = u32::MAX;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub id: String,
    pub name: String,
    pub volume: u32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Chosen {
    pub role: i32,
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub devices: Vec<Level>,
    pub defaults: Vec<Chosen>,
    pub apps: Vec<Level>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Duck {
    pub on: bool,
    pub percent: u32,
    pub apps: Vec<String>,
}

impl Default for Duck {
    fn default() -> Self {
        Self {
            on: false,
            percent: 30,
            apps: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lowered {
    pub instance: String,
    #[serde(default)]
    pub name: String,
    pub before: u32,
    pub after: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub profiles: Vec<Profile>,
    pub duck: Duck,
    pub lowered: Vec<Lowered>,
    pub silenced: BTreeSet<String>,
    #[serde(skip)]
    pub hushed: Option<Instant>,
}

impl Kept {
    pub fn hushes(&self) -> bool {
        self.hushed.is_some_and(|until| Instant::now() < until)
    }

    pub fn usual(&self, instance: &str, volume: u32) -> u32 {
        self.lowered
            .iter()
            .find(|one| one.instance == instance && one.after.abs_diff(volume) <= 1)
            .map_or(volume, |one| one.before)
    }

    fn lowers(&self, app: &str) -> bool {
        self.lowered
            .iter()
            .any(|one| one.name == app && one.after != MOVED)
    }

    pub fn moved(&mut self, app: &str) {
        for one in self.lowered.iter_mut().filter(|one| one.name == app) {
            one.after = MOVED;
        }
    }
}

pub struct Store<T = Kept> {
    file: PathBuf,
    kept: Mutex<T>,
    changed: Condvar,
}

impl<T: Default + Serialize + DeserializeOwned> Store<T> {
    pub fn at(file: PathBuf) -> Self {
        let kept = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                crate::log::write(&format!("{} was not understood: {error}", file.display()));
                let _ = fs::rename(&file, file.with_extension("bad.json"));
                T::default()
            }),
            Err(_) => T::default(),
        };
        Self {
            file,
            kept: Mutex::new(kept),
            changed: Condvar::new(),
        }
    }

    pub fn read<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&self.kept.lock().unwrap())
    }

    pub fn update(&self, change: impl FnOnce(&mut T)) -> Result<(), String> {
        self.settle(|kept| {
            change(kept);
            true
        })
    }

    pub fn settle(&self, change: impl FnOnce(&mut T) -> bool) -> Result<(), String> {
        let mut kept = self.kept.lock().unwrap();
        if !change(&mut kept) {
            return Ok(());
        }
        let fresh = self.file.with_extension("new");
        serde_json::to_vec_pretty(&*kept)
            .map_err(std::io::Error::from)
            .and_then(|bytes| fs::write(&fresh, bytes))
            .and_then(|()| fs::rename(&fresh, &self.file))
            .map_err(|error| format!("It was not saved: {error}"))?;
        self.changed.notify_all();
        Ok(())
    }
}

impl Store {
    pub fn open(folder: &Path) -> Self {
        Self::at(folder.join("studio.json"))
    }

    pub fn moved(&self, app: &str) -> Result<(), String> {
        if self.read(|kept| kept.lowers(app)) {
            self.update(|kept| kept.moved(app))?;
        }
        Ok(())
    }

    pub fn hush(&self, until: Option<Instant>) {
        self.kept.lock().unwrap().hushed = until;
        self.changed.notify_all();
    }

    pub fn wait_for_work(&self) {
        let kept = self.kept.lock().unwrap();
        drop(
            self.changed
                .wait_while(kept, |kept| {
                    !kept.duck.on && kept.lowered.is_empty() && !kept.hushes()
                })
                .unwrap(),
        );
    }
}
