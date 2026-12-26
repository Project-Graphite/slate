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
    let usable = |name: &str, aside: &str| -> io::Result<Option<Pad>> {
        read(name).or_else(|error| {
            crate::log::write(&format!("{name} is unreadable and is set aside: {error}"));
            fs::rename(folder.join(name), folder.join(aside))?;
            Ok(None)
        })
    };
    Ok(match usable(KEPT, "pad.unreadable.json")? {
        Some(pad) => pad,
        None => Pad {
            book: String::new(),
            ..usable(BEFORE, "pad.backup.unreadable.json")?.unwrap_or_default()
        },
    })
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
    fn a_file_with_fields_of_removed_features_still_loads() {
        let folder = std::env::temp_dir().join(format!("slate-pad-old-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join(KEPT),
            r#"{"strata":true,"goneNotes":["a"],"goneHabits":["b"],"focus":{"20809":25},"focus_goal":60,"focusGoal":60,"counts":{"c":{"n":3}},"notes":[{"id":"n","strata":{"id":"x"}}],"habits":[{"id":"h","strata":{"id":"y"}}]}"#,
        )
        .unwrap();
        let pad = load(&folder).unwrap();
        assert_eq!((pad.notes.len(), pad.habits.len()), (1, 1));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_broken_file_gives_way_to_the_one_before_it() {
        let folder = std::env::temp_dir().join(format!("slate-pad-store-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(load(&folder).unwrap(), Pad::default());
        let first = Pad {
            rang: 60,
            ..Pad::default()
        };
        save(&folder, &first).unwrap();
        save(
            &folder,
            &Pad {
                rang: 90,
                ..Pad::default()
            },
        )
        .unwrap();
        fs::write(folder.join(KEPT), "{").unwrap();
        assert_eq!(load(&folder).unwrap(), first);
        fs::write(folder.join(KEPT), "").unwrap();
        fs::write(folder.join(BEFORE), "").unwrap();
        assert_eq!(load(&folder).unwrap(), Pad::default());
        fs::remove_dir_all(folder).unwrap();
    }
}
