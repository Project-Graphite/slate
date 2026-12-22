use super::state::Pad;
use crate::config;
use std::path::Path;
use std::{fs, io};

const KEPT: &str = "pad.json";
const BEFORE: &str = "pad.backup.json";

pub fn load(folder: &Path) -> io::Result<Pad> {
    let read = |name: &str| -> io::Result<Option<Pad>> {
        match fs::read(folder.join(name)) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    };
    match read(KEPT) {
        Ok(Some(pad)) => Ok(pad),
        Ok(None) => Ok(read(BEFORE)?.unwrap_or_default()),
        Err(error) => {
            crate::log::write(&format!(
                "{KEPT} is unreadable, so the one before it is used: {error}"
            ));
            fs::rename(folder.join(KEPT), folder.join("pad.unreadable.json"))?;
            Ok(read(BEFORE)?.unwrap_or_default())
        }
    }
}

pub fn save(folder: &Path, pad: &Pad) -> io::Result<()> {
    let kept = folder.join(KEPT);
    if kept.exists() {
        config::write(&folder.join(BEFORE), &fs::read(&kept)?)?;
    }
    config::write(&kept, &serde_json::to_vec(pad)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_gives_way_to_the_one_before_it() {
        let folder = std::env::temp_dir().join(format!("slate-pad-store-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(load(&folder).unwrap(), Pad::default());
        let first = Pad {
            focus_goal: 60,
            ..Pad::default()
        };
        save(&folder, &first).unwrap();
        save(
            &folder,
            &Pad {
                focus_goal: 90,
                ..Pad::default()
            },
        )
        .unwrap();
        fs::write(folder.join(KEPT), "{").unwrap();
        assert_eq!(load(&folder).unwrap(), first);
        fs::remove_dir_all(folder).unwrap();
    }
}
