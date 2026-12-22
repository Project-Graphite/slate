use crate::config;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::{fs, io};

const FILE: &str = "approvals.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Agent {
    pub on: bool,
    pub seconds: u64,
    pub away: bool,
    pub reply: bool,
    pub wsl: bool,
    pub files: Vec<String>,
}

impl Default for Agent {
    fn default() -> Self {
        Self {
            on: false,
            seconds: 90,
            away: false,
            reply: false,
            wsl: false,
            files: Vec::new(),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub agents: BTreeMap<String, Agent>,
    pub remembered: Vec<(String, String)>,
}

impl Settings {
    pub fn read(folder: &Path) -> io::Result<Self> {
        match fs::read(folder.join(FILE)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn write(&self, folder: &Path) -> io::Result<()> {
        config::write(&folder.join(FILE), &serde_json::to_vec_pretty(self)?)
    }
}
