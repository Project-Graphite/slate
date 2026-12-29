use crate::collect::personal::Personal;
use crate::services::Entry;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, RwLock};
use std::time::Duration;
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
    pub ignored: Vec<String>,
    pub open: bool,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay: Option<graphite_notifications::Settings>,
    pub targets: Option<Vec<String>>,
    pub wake: Vec<Wake>,
    pub snippets: Vec<Snippet>,
    pub discord_favourites: Vec<Room>,
    pub discord_recent: Vec<Room>,
    pub discord_noise_held: bool,
    pub services: BTreeMap<String, Vec<Entry>>,
    pub off: BTreeSet<String>,
    pub introduced: BTreeSet<String>,
    pub offered: Option<BTreeSet<String>>,
    pub routines: crate::collect::routines::Kept,
    pub calendar: crate::collect::calendar::Prefs,
    pub senses: crate::collect::senses::Kept,
    pub voice: crate::collect::voice::Kept,
    pub steam_tell: BTreeSet<String>,
    pub extra_screen: Option<(i32, i32)>,
    pub extra_keys: Option<String>,
    pub extra_device: Option<String>,
    pub mouse_roams: bool,
}

impl Settings {
    fn allows(&self, id: &str) -> bool {
        match id {
            "usb" => self.usb.on,
            _ => !self.off.contains(id),
        }
    }

    pub fn introduce(&mut self, off_at_first: &[&str]) {
        for id in off_at_first {
            if self.introduced.insert((*id).to_owned()) {
                self.switch(id, false);
            }
        }
    }

    pub fn answered(&mut self, id: &str) {
        self.offered.get_or_insert_default().insert(id.to_owned());
    }

    pub fn switch(&mut self, id: &str, on: bool) {
        if id == "usb" {
            self.usb.on = on;
        } else if on {
            self.off.remove(id);
        } else {
            self.off.insert(id.to_owned());
        }
    }
}

pub struct Config {
    folder: PathBuf,
    settings: Mutex<Settings>,
    changed: Condvar,
    personal: RwLock<Vec<&'static Personal>>,
    pub fresh: bool,
}

impl Config {
    pub fn load() -> io::Result<Self> {
        Self::at(folder()?)
    }

    pub fn at(folder: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        let (settings, fresh) = match fs::read(folder.join("config.json")) {
            Ok(bytes) => (serde_json::from_slice(&bytes)?, false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Settings::default(), true),
            Err(error) => return Err(error),
        };
        Ok(Self {
            folder,
            settings: Mutex::new(settings),
            changed: Condvar::new(),
            personal: RwLock::default(),
            fresh,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn install(&self, personal: Vec<&'static Personal>) {
        *self.personal.write().unwrap() = personal;
    }

    pub fn personal(&self) -> Vec<&'static Personal> {
        self.personal.read().unwrap().clone()
    }

    pub fn read<T>(&self, pick: impl FnOnce(&Settings) -> T) -> T {
        pick(&self.settings.lock().unwrap())
    }

    pub fn allows(&self, id: &str) -> bool {
        self.read(|settings| settings.allows(id))
    }

    pub fn wait_allowed(&self, id: &str) {
        let settings = self.settings.lock().unwrap();
        drop(
            self.changed
                .wait_while(settings, |settings| !settings.allows(id))
                .unwrap(),
        );
    }

    pub fn pause(&self, id: &str, time: Duration) {
        let settings = self.settings.lock().unwrap();
        if settings.allows(id) {
            drop(
                self.changed
                    .wait_timeout_while(settings, time, |settings| settings.allows(id))
                    .unwrap(),
            );
        } else {
            drop(settings);
            self.wait_allowed(id);
        }
    }

    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut settings = self.settings.lock().unwrap();
        change(&mut settings);
        self.changed.notify_all();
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
    let mut file = fs::File::create(&draft)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(draft, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::mpsc::channel;
    use std::thread;

    #[test]
    fn settings_of_someone_who_used_removed_features_still_load() {
        let folder = env::temp_dir().join(format!("slate-removed-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("config.json"),
            r#"{"off":["docker","lattice"],"introduced":["approvals","lattice","beacon","strata"],"services":{"plex":[{"id":"a","values":{"address":"x"}}],"llama-swap":[{"id":"b","values":{}}]},"webhooks":{"token":"x"},"calendar":{"hidden":["strata"]},"screentime":{"on":true},"offered":["homeassistant"],"pad":{"habits":[]},"routines":{"rules":[{"id":"r","name":"An agent needs me","when":{"kind":"agent"},"then":[{"kind":"run","run":{"act":"pushed.set","key":"onair"}}]}]}}"#,
        )
        .unwrap();
        let config = Config::at(folder.clone()).unwrap();
        assert!(!config.fresh);
        assert_eq!(config.accounts("plex").len(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_waiting_loop_stops_at_once_when_switched_off_and_goes_on_when_switched_on() {
        let folder = env::temp_dir().join(format!("slate-pause-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let (passed, loops) = channel();
        let waiting = config.clone();
        thread::spawn(move || {
            loop {
                waiting.pause("websites", Duration::from_secs(3_600));
                if passed.send(waiting.allows("websites")).is_err() {
                    return;
                }
            }
        });
        let soon = Duration::from_secs(5);
        assert!(loops.recv_timeout(Duration::from_millis(100)).is_err());
        config
            .update(|settings| settings.switch("websites", false))
            .unwrap();
        assert_eq!(loops.recv_timeout(soon), Ok(false));
        assert!(loops.recv_timeout(Duration::from_millis(100)).is_err());
        config
            .update(|settings| settings.switch("websites", true))
            .unwrap();
        assert_eq!(loops.recv_timeout(soon), Ok(true));
        fs::remove_dir_all(folder).unwrap();
    }
}
