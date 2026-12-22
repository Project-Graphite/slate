use crate::keys::press;
use crate::wait::until;
use serde_json::{Value, json};
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Shell::{FOLDERID_AppCaptures, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{PCWSTR, w};

const PATIENCE: Duration = Duration::from_secs(6);
const SHARE_READING_ONLY: u32 = 1;
const IN_USE: i32 = 32;
const OFF: &str = "Game Bar recording is off. Switch it on in Windows Settings, Gaming, Captures";

pub fn state() -> Value {
    let film = recording();
    json!({
        "by": "gamebar",
        "running": allowed(),
        "recording": film.is_some(),
        "since": film.map(|(_, at)| at),
        "replay": background(),
        "seconds": 0,
        "stats": false,
    })
}

pub fn act(message: &Value) -> Result<Value, String> {
    if !allowed() {
        return Err(OFF.to_owned());
    }
    let said = match message["act"].as_str().unwrap_or_default() {
        "capture.record" => {
            let on = message["value"].as_bool().unwrap_or(recording().is_none());
            if on != recording().is_some() {
                press("win+alt+r")?;
                if !until(PATIENCE, || recording().is_some() == on) {
                    return Err(if on {
                        "Game Bar did not start recording. It records an app or a game, not the desktop"
                    } else {
                        "Game Bar did not stop recording"
                    }
                    .to_owned());
                }
            }
            if on {
                "Recording with Game Bar".to_owned()
            } else {
                format!("Game Bar saved the recording{}", named(newest("mp4")))
            }
        }
        "capture.clip" => {
            if !background() {
                return Err(
                    "Background recording is off, so there is nothing to save. Switch it on in Windows Settings, Gaming, Captures"
                        .to_owned(),
                );
            }
            format!("Game Bar saved a clip{}", saved("win+alt+g", "mp4")?)
        }
        "capture.screenshot" => {
            format!(
                "Game Bar saved a screenshot{}",
                saved("win+alt+printscreen", "png")?
            )
        }
        "capture.replay" => {
            return Err(
                "Game Bar cannot be asked to do this. Set background recording in Windows Settings, Gaming, Captures"
                    .to_owned(),
            );
        }
        "capture.stats" => {
            return Err(
                "The performance overlay needs the NVIDIA app. Game Bar has its own under Win + G"
                    .to_owned(),
            );
        }
        other => return Err(format!("unknown capture action {other}")),
    };
    Ok(said.into())
}

fn saved(keys: &str, kind: &str) -> Result<String, String> {
    let before = newest(kind);
    press(keys)?;
    let mut now = None;
    until(PATIENCE, || {
        now = newest(kind);
        now != before
    })
    .then(|| named(now))
    .ok_or_else(|| "Game Bar made no new file. Open the game or app first".to_owned())
}

fn named(file: Option<(PathBuf, u64)>) -> String {
    file.and_then(|(path, _)| Some(format!(": {}", path.file_stem()?.to_str()?)))
        .unwrap_or_default()
}

fn switch(name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR"),
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(value)
}

fn allowed() -> bool {
    switch(w!("AppCaptureEnabled")) != Some(0)
}

fn background() -> bool {
    switch(w!("HistoricalCaptureEnabled")) == Some(1)
}

fn folder() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_AppCaptures, KF_FLAG_DEFAULT, None).ok()?;
        let found = path.to_string().ok().map(PathBuf::from);
        windows::Win32::System::Com::CoTaskMemFree(Some(path.0.cast()));
        found
    }
}

fn newest(kind: &str) -> Option<(PathBuf, u64)> {
    fs::read_dir(folder()?)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|found| found == kind))
        .filter_map(|entry| {
            let at = entry.metadata().ok()?.created().ok()?;
            Some((entry.path(), millis(at)))
        })
        .max_by_key(|(_, at)| *at)
}

fn being_written(film: &Path) -> bool {
    fs::File::options()
        .read(true)
        .share_mode(SHARE_READING_ONLY)
        .open(film)
        .is_err_and(|error| error.raw_os_error() == Some(IN_USE))
}

fn recording() -> Option<(PathBuf, u64)> {
    newest("mp4").filter(|(film, _)| being_written(film))
}

fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_counts_as_recording_only_while_something_writes_it() {
        let film = std::env::temp_dir().join(format!("slate-gamebar-{}.mp4", std::process::id()));
        let writer = fs::File::create(&film).unwrap();
        assert!(being_written(&film));
        drop(writer);
        assert!(!being_written(&film));
        fs::remove_file(&film).unwrap();
    }

    #[test]
    #[ignore = "reads this PC's Game Bar settings"]
    fn show_the_game_bar_state() {
        println!("{:#}", state());
        println!("{:?}", folder());
    }
}
