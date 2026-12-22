use crate::services::Entry;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::{env, fs, io};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    #[default]
    Everything,
    Media,
    Look,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Usb {
    pub on: bool,
    pub adb: String,
    pub serial: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub token_hash: String,
    #[serde(default)]
    pub access: Access,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Command {
    pub path: String,
    pub args: Vec<String>,
    pub folder: String,
    pub terminal: bool,
    pub output: bool,
    pub every: u64,
    pub value: bool,
    pub confirm: bool,
    pub limit: u64,
    pub check: Vec<String>,
    pub off: Vec<String>,
    pub range: Option<[f64; 3]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wake {
    pub name: String,
    pub mac: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snippet {
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub server: Option<String>,
    pub place: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub devices: Vec<Device>,
    pub usb: Usb,
    pub weather: Option<Place>,
    pub places: Vec<Place>,
    pub commands: BTreeMap<String, Command>,
    pub quiet: bool,
    pub targets: Option<Vec<String>>,
    pub wake: Vec<Wake>,
    pub snippets: Vec<Snippet>,
    pub discord_favourites: Vec<Room>,
    pub discord_recent: Vec<Room>,
    pub services: BTreeMap<String, Vec<Entry>>,
    pub off: BTreeSet<String>,
    pub routines: crate::collect::routines::Kept,
    pub calendar: crate::collect::calendar::Prefs,
}

pub struct Config {
    folder: PathBuf,
    settings: Mutex<Settings>,
}

impl Config {
    pub fn load() -> io::Result<Self> {
        Self::at(folder()?)
    }

    pub fn at(folder: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        let settings = match fs::read(folder.join("config.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Settings::default(),
            Err(error) => return Err(error),
        };
        Ok(Self {
            folder,
            settings: Mutex::new(settings),
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn read<T>(&self, pick: impl FnOnce(&Settings) -> T) -> T {
        pick(&self.settings.lock().unwrap())
    }

    pub fn allows(&self, feature: &str) -> bool {
        self.read(|settings| !settings.off.contains(feature))
    }

    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut settings = self.settings.lock().unwrap();
        change(&mut settings);
        write(
            &self.folder.join("config.json"),
            &serde_json::to_vec_pretty(&*settings)?,
        )
    }
}

pub fn folder() -> io::Result<PathBuf> {
    Ok(match env::var_os("SLATE_HOME") {
        Some(home) => PathBuf::from(home),
        None => PathBuf::from(
            env::var_os("LOCALAPPDATA")
                .ok_or_else(|| io::Error::other("LOCALAPPDATA is not set"))?,
        )
        .join("Slate"),
    })
}

pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let draft = path.with_extension("tmp");
    fs::write(&draft, bytes)?;
    fs::rename(draft, path)
}
