use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};
use std::time::Instant;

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
}

pub struct Store {
    file: PathBuf,
    kept: Mutex<Kept>,
    changed: Condvar,
}

impl Store {
    pub fn open(folder: &std::path::Path) -> Self {
        let file = folder.join("studio.json");
        let kept = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                crate::log::write(&format!("studio.json was not understood: {error}"));
                let _ = fs::rename(&file, file.with_extension("bad.json"));
                Kept::default()
            }),
            Err(_) => Kept::default(),
        };
        Self {
            file,
            kept: Mutex::new(kept),
            changed: Condvar::new(),
        }
    }

    pub fn read<T>(&self, read: impl FnOnce(&Kept) -> T) -> T {
        read(&self.kept.lock().unwrap())
    }

    pub fn update(&self, change: impl FnOnce(&mut Kept)) -> Result<(), String> {
        let mut kept = self.kept.lock().unwrap();
        change(&mut kept);
        let fresh = self.file.with_extension("new");
        serde_json::to_vec_pretty(&*kept)
            .map_err(std::io::Error::from)
            .and_then(|bytes| fs::write(&fresh, bytes))
            .and_then(|()| fs::rename(&fresh, &self.file))
            .map_err(|error| format!("It was not saved: {error}"))?;
        self.changed.notify_all();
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
