use super::{Found, Open, SELDOM, Source, Stage};
use crate::apps;
use crate::collect::audio::process_path;
use crate::collect::games::registry_text;
use crate::collect::startup;
use crate::server::now_ms;
use std::collections::HashMap;
use std::fs::{self, File};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::Instant;
use windows::Wdk::Storage::FileSystem::{
    FileProcessIdsUsingFileInformation, NtQueryInformationFile,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, GetFileInformationByHandle,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::IO::IO_STATUS_BLOCK;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

const BROWSERS: &str = r"SOFTWARE\Clients\StartMenuInternet";
const RANDOM: usize = 8;

struct Held {
    by: Option<String>,
    have: u64,
    asked: Instant,
}

impl Held {
    fn counts(&self, have: u64) -> bool {
        self.asked.elapsed() < SELDOM || self.by.is_some() != (self.have == have)
    }
}

#[derive(Default)]
pub struct Browsers(HashMap<String, Held>);

impl Browsers {
    pub fn read(&mut self) -> Vec<Found> {
        downloads().map_or_else(Vec::new, |folder| self.look(&folder, browser))
    }

    fn look(&mut self, folder: &Path, browser: impl Fn(&[u32]) -> Option<String>) -> Vec<Found> {
        let mut before = std::mem::take(&mut self.0);
        names(folder)
            .iter()
            .filter(|name| name.ends_with(".crdownload") || name.ends_with(".part"))
            .filter_map(|name| {
                let path = folder.join(name);
                let part = quietly(&path)?;
                let (id, have) = (identity(&part)?, part.metadata().ok()?.len());
                let mut held = before
                    .remove(&id)
                    .filter(|held| held.counts(have))
                    .unwrap_or_else(|| Held {
                        by: browser(&holders(&part)),
                        have,
                        asked: Instant::now(),
                    });
                if held.by.is_some() {
                    held.have = have;
                }
                let by = held.by.clone();
                self.0.insert(id.clone(), held);
                Some(Found {
                    id,
                    name: finished_name(name, |name| folder.join(name).exists()),
                    from: by?,
                    source: Source::Browser,
                    stage: Stage::Downloading,
                    have,
                    full: 0,
                    at: now_ms(),
                    rate: None,
                    why: "",
                    open: Open::File(path),
                })
            })
            .collect()
    }
}

pub fn ended(found: &Found) -> Option<Found> {
    let Open::File(part) = &found.open else {
        return None;
    };
    let is_it = |path: &Path| {
        quietly(path).and_then(|file| identity(&file)).as_deref() == Some(found.id.as_str())
    };
    if is_it(part) {
        return Some(Found {
            stage: Stage::Failed,
            open: Open::Nothing,
            ..found.clone()
        });
    }
    let folder = part.parent()?;
    let name = names(folder)
        .into_iter()
        .filter(|name| {
            fs::metadata(folder.join(name)).is_ok_and(|about| about.len() >= found.have.max(1))
        })
        .find(|name| is_it(&folder.join(name)))?;
    Some(Found {
        stage: Stage::Done,
        have: fs::metadata(folder.join(&name)).ok()?.len(),
        open: Open::File(folder.join(&name)),
        name,
        ..found.clone()
    })
}

fn names(folder: &Path) -> Vec<String> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

fn finished_name(part: &str, exists: impl Fn(&str) -> bool) -> String {
    if let Some(name) = part.strip_suffix(".crdownload") {
        return if name.starts_with("Unconfirmed ") {
            String::new()
        } else {
            name.to_owned()
        };
    }
    let name = part.trim_end_matches(".part");
    let pieces = name.split('.').collect::<Vec<_>>();
    (1..pieces.len())
        .rev()
        .filter(|at| pieces[*at].len() == RANDOM)
        .map(|at| [&pieces[..at], &pieces[at + 1..]].concat().join("."))
        .find(|shorter| exists(shorter))
        .unwrap_or_else(|| name.to_owned())
}

fn downloads() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let found = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0.cast()));
        found
    }
}

fn quietly(path: &Path) -> Option<File> {
    File::options()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
        .open(path)
        .ok()
}

fn identity(file: &File) -> Option<String> {
    let mut about = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut about) }.ok()?;
    Some(format!(
        "file:{:x}-{:x}{:08x}",
        about.dwVolumeSerialNumber, about.nFileIndexHigh, about.nFileIndexLow
    ))
}

fn holders(file: &File) -> Vec<u32> {
    let mut list = [0usize; 64];
    let mut status = IO_STATUS_BLOCK::default();
    let asked = unsafe {
        NtQueryInformationFile(
            HANDLE(file.as_raw_handle()),
            &mut status,
            list.as_mut_ptr().cast(),
            size_of_val(&list) as u32,
            FileProcessIdsUsingFileInformation,
        )
    };
    if asked.is_err() {
        return Vec::new();
    }
    list[1..]
        .iter()
        .take(list[0] as u32 as usize)
        .map(|id| *id as u32)
        .collect()
}

fn browser(holders: &[u32]) -> Option<String> {
    let known = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .flat_map(|hive| {
            startup::keys(hive, BROWSERS)
                .into_iter()
                .filter_map(move |name| {
                    registry_text(hive, &format!(r"{BROWSERS}\{name}\shell\open\command"), "")
                })
        })
        .map(|command| command.trim_matches('"').to_lowercase())
        .collect::<Vec<_>>();
    holders
        .iter()
        .filter_map(|id| process_path(*id))
        .find(|path| known.contains(&path.to_lowercase()))
        .map(|path| apps::title(&path))
}

#[cfg(test)]
mod tests {
    use super::super::tests::Folder;
    use super::*;
    use std::cell::Cell;

    fn chrome(_: &[u32]) -> Option<String> {
        Some("Google Chrome".to_owned())
    }

    fn look(folder: &Path, browser: impl Fn(&[u32]) -> Option<String>) -> Vec<Found> {
        Browsers::default().look(folder, browser)
    }

    #[test]
    fn the_finished_name_is_read_from_the_unfinished_one() {
        let there = |name: &str| name == "a.b.zip" || name == "notes";
        for (part, name) in [
            ("film.mkv.crdownload", "film.mkv"),
            ("Unconfirmed 123456.crdownload", ""),
            ("a.b.Xy12Zw34.zip.part", "a.b.zip"),
            ("notes.Xy12Zw34.part", "notes"),
            ("archive.document.zip.part", "archive.document.zip"),
        ] {
            assert_eq!(finished_name(part, there), name);
        }
    }

    #[test]
    fn whoever_writes_a_file_is_known_and_a_leftover_is_left_out() {
        let folder = Folder::new("browser-held");
        folder.write("old.zip.crdownload", "left over");
        folder.write("ready.zip", "whole");
        let path = folder.0.join("new.zip.crdownload");
        let _writer = File::create(&path).unwrap();
        assert!(holders(&quietly(&path).unwrap()).contains(&std::process::id()));
        assert!(look(&folder.0, browser).is_empty());
        let found = look(&folder.0, chrome);
        assert_eq!(found.len(), 2);
        assert!(
            found
                .iter()
                .all(|one| one.full == 0 && one.from == "Google Chrome")
        );
    }

    #[test]
    fn who_holds_a_file_is_asked_only_when_it_may_have_changed() {
        let folder = Folder::new("browser-asked");
        let asked = Cell::new(0);
        let mut browsers = Browsers::default();
        let look = |browsers: &mut Browsers, text: &str, held: bool, later: bool| {
            folder.write("film.mkv.crdownload", text);
            if later {
                browsers
                    .0
                    .values_mut()
                    .for_each(|held| held.asked -= SELDOM);
            }
            let found = browsers.look(&folder.0, |_| {
                asked.set(asked.get() + 1);
                held.then(|| "Google Chrome".to_owned())
            });
            (found.len(), asked.get())
        };
        assert_eq!(look(&mut browsers, "a", false, false), (0, 1));
        assert_eq!(look(&mut browsers, "a", false, true), (0, 1));
        assert_eq!(look(&mut browsers, "ab", true, true), (1, 2));
        assert_eq!(look(&mut browsers, "abc", true, true), (1, 2));
        assert_eq!(look(&mut browsers, "abc", false, false), (0, 3));
    }

    #[test]
    fn a_file_is_followed_to_its_new_name() {
        let folder = Folder::new("browser-done");
        folder.write("Unconfirmed 77.crdownload", "half");
        folder.write("other.zip", "something else that is longer");
        let found = look(&folder.0, chrome).remove(0);
        assert_eq!((found.name.as_str(), found.have), ("", 4));
        let stopped = ended(&found).unwrap();
        assert_eq!(
            (stopped.stage, stopped.open),
            (Stage::Failed, Open::Nothing)
        );
        folder.write("Unconfirmed 77.crdownload", "whole now");
        fs::rename(
            folder.0.join("Unconfirmed 77.crdownload"),
            folder.0.join("setup.exe"),
        )
        .unwrap();
        let done = ended(&found).unwrap();
        assert_eq!(
            (done.stage, done.name.as_str(), done.have),
            (Stage::Done, "setup.exe", 9)
        );
        assert_eq!(done.open, Open::File(folder.0.join("setup.exe")));
        fs::remove_file(folder.0.join("setup.exe")).unwrap();
        assert_eq!(ended(&found), None);
    }
}
