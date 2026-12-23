use super::model::FONT;
use crate::config;
use crate::identity::sha256;
use crate::server::hex;
use std::fs;
use std::io;
use std::path::PathBuf;

pub struct Files {
    folder: PathBuf,
}

pub fn print(bytes: &[u8]) -> String {
    hex(&sha256(bytes))[..20].to_owned()
}

impl Files {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    fn path(&self, device: &str, id: &str) -> Option<PathBuf> {
        let plain = |name: &str| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        };
        match id {
            FONT => plain(device).then(|| self.folder.join("fonts").join(device)),
            _ => plain(id).then(|| self.folder.join("pictures").join(id)),
        }
    }

    pub fn read(&self, device: &str, id: &str) -> Option<Vec<u8>> {
        fs::read(self.path(device, id)?).ok()
    }

    pub fn has(&self, device: &str, id: &str) -> bool {
        self.path(device, id).is_some_and(|path| path.is_file())
    }

    pub fn put(&self, device: &str, id: &str, bytes: &[u8]) -> io::Result<()> {
        let path = self
            .path(device, id)
            .ok_or_else(|| io::Error::other("that is not a file name"))?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        config::write(&path, bytes)
    }
}
