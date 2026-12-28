use crate::collect::stats;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NO_UI, SHFILEOPSTRUCTW, SHFileOperationW,
};
use windows::core::PCWSTR;

pub struct Thrown {
    data: PathBuf,
    note: PathBuf,
    from: PathBuf,
}

impl Thrown {
    pub fn back(&self) -> Result<PathBuf, String> {
        let to = free(&self.from);
        fs::create_dir_all(to.parent().ok_or("The folder is gone")?)
            .and_then(|()| fs::rename(&self.data, &to))
            .map_err(|error| format!("Windows could not restore the file: {error}"))?;
        let _ = fs::remove_file(&self.note);
        Ok(to)
    }
}

pub fn free(wanted: &Path) -> PathBuf {
    std::iter::once(wanted.to_owned())
        .chain((2..).map(|number| {
            wanted.with_file_name(format!(
                "{} ({number}).{}",
                wanted.file_stem().unwrap_or_default().to_string_lossy(),
                wanted.extension().unwrap_or_default().to_string_lossy()
            ))
        }))
        .find(|path| !path.exists())
        .expect("some number is free")
}

pub fn throw(path: &Path, patience: Duration) -> Result<Option<Thrown>, String> {
    let shown = path.to_string_lossy();
    if !stats::fixed_drives().any(|drive| {
        shown
            .get(..2)
            .is_some_and(|start| start.eq_ignore_ascii_case(&drive))
    }) {
        return Err(
            "That drive has no recycle bin. Delete the file in its folder instead".to_owned(),
        );
    }
    let started = SystemTime::now() - Duration::from_secs(2);
    let from = path
        .as_os_str()
        .encode_wide()
        .chain([0, 0])
        .collect::<Vec<_>>();
    let first = Instant::now();
    loop {
        let mut wanted = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: PCWSTR(from.as_ptr()),
            fFlags: (FOF_ALLOWUNDO | FOF_NO_UI).0 as u16,
            ..Default::default()
        };
        if unsafe { SHFileOperationW(&mut wanted) } == 0 && !path.exists() {
            break;
        }
        if first.elapsed() > patience {
            return Err("Windows did not delete it. Another program may be using it".to_owned());
        }
        sleep(Duration::from_millis(100));
    }
    Ok(thrown(path, started))
}

fn thrown(path: &Path, since: SystemTime) -> Option<Thrown> {
    let bin = path.ancestors().last()?.join("$Recycle.Bin");
    let place = real(path)?;
    fs::read_dir(bin)
        .ok()?
        .flatten()
        .filter_map(|own| fs::read_dir(own.path()).ok())
        .flat_map(|notes| notes.flatten())
        .filter(|note| {
            note.metadata()
                .is_ok_and(|about| about.modified().is_ok_and(|at| at >= since))
        })
        .find_map(|note| {
            let name = note.file_name().into_string().ok()?;
            let rest = name.strip_prefix("$I")?;
            let told = came_from(&fs::read(note.path()).ok()?)?;
            (real(Path::new(&told))? == place).then(|| Thrown {
                data: note.path().with_file_name(format!("$R{rest}")),
                note: note.path(),
                from: path.to_owned(),
            })
        })
}

fn real(path: &Path) -> Option<PathBuf> {
    Some(
        fs::canonicalize(path.parent()?)
            .ok()?
            .join(path.file_name()?),
    )
}

fn came_from(note: &[u8]) -> Option<String> {
    if note.get(..8)? != 2u64.to_le_bytes() {
        return None;
    }
    let letters = note
        .get(28..)?
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|letter| *letter != 0)
        .collect::<Vec<_>>();
    String::from_utf16(&letters).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_beside_a_deleted_file_says_where_it_was() {
        let mut note = 2u64.to_le_bytes().to_vec();
        note.extend([7; 16]);
        note.extend(11u32.to_le_bytes());
        note.extend("C:\\a\\بوم.mp3\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(came_from(&note).as_deref(), Some("C:\\a\\بوم.mp3"));
        assert_eq!(came_from(&note[..20]), None);
        note[0] = 1;
        assert_eq!(came_from(&note), None);
    }

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        let folder = std::env::temp_dir().join(format!("slate-free-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(free(&folder.join("a.wav")), folder.join("a.wav"));
        fs::write(folder.join("a.wav"), "x").unwrap();
        fs::write(folder.join("a (2).wav"), "x").unwrap();
        assert_eq!(free(&folder.join("a.wav")), folder.join("a (3).wav"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_deleted_file_goes_to_the_recycle_bin_and_comes_back() {
        let folder = std::env::temp_dir().join(format!("slate-bin-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.wav");
        fs::write(&file, "sound").unwrap();
        let thrown = throw(&file, Duration::ZERO).unwrap().unwrap();
        assert!(!file.exists() && thrown.data.exists());
        assert_eq!(thrown.back().unwrap(), file);
        assert_eq!(fs::read_to_string(&file).unwrap(), "sound");
        assert!(!thrown.data.exists() && !thrown.note.exists());
        fs::remove_dir_all(folder).unwrap();
        assert!(throw(Path::new(r"\\nowhere\share\a.wav"), Duration::ZERO).is_err());
    }
}
