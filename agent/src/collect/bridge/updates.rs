use crate::overlay::{self, Tone};
use crate::registry::{Pipe, Registry};
use crate::server::hex;
use crate::services::{Account, Ask, Field, Service};
use crate::tray;
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::{env, fs, io, thread};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

const PROGRAM: &str = "Slate.exe";
const PACKAGE: &str = "Slate.apk";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const LARGEST: u64 = 200 * 1024 * 1024;
const DETACHED: u32 = 0x0000_0008;

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub address: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Release {
    version: String,
    program: Asset,
    package: Option<Asset>,
}

static FOUND: Mutex<Option<Release>> = Mutex::new(None);

pub static UPDATES: Service = Service {
    id: "updates",
    name: "Updates",
    about: "Says when a newer Slate is published",
    group: "Device and PC",
    help: "Once a day Slate asks GitHub for the newest release. Nothing is installed until you choose it under This PC.",
    page: "",
    many: false,
    fields: &[Field {
        key: "on",
        title: "Look for updates",
        ask: Ask::Switch,
        needed: false,
    }],
    topics: &[],
    check: checked,
};

fn releases(repository: &str) -> Option<String> {
    let path = repository
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/')
        .trim_end_matches(".git");
    (path.split('/').count() == 2).then(|| format!("https://api.github.com/repos/{path}/releases"))
}

fn numbers(version: &str) -> Option<Vec<u64>> {
    version
        .trim_start_matches('v')
        .split('.')
        .map(|part| part.parse().ok())
        .collect()
}

pub fn asset(release: &Value, name: &str) -> Option<Asset> {
    let asset = release["assets"]
        .as_array()?
        .iter()
        .find(|asset| asset["name"] == name)?;
    Some(Asset {
        address: asset["browser_download_url"].as_str()?.to_owned(),
        sha256: asset["digest"]
            .as_str()?
            .strip_prefix("sha256:")?
            .to_owned(),
    })
}

fn newer(release: &Value, current: &str) -> Result<Option<Release>, String> {
    let version = release["tag_name"].as_str().unwrap_or_default();
    let found = numbers(version).ok_or("The newest release has no version number")?;
    if Some(found) <= numbers(current) {
        return Ok(None);
    }
    Ok(Some(Release {
        version: version.trim_start_matches('v').to_owned(),
        program: asset(release, PROGRAM)
            .ok_or("The newest release has no program with a checksum")?,
        package: asset(release, PACKAGE),
    }))
}

pub fn release(which: &str) -> Result<Option<Value>, String> {
    let Some(address) = releases(env!("CARGO_PKG_REPOSITORY")) else {
        return Ok(None);
    };
    let answer = ureq::get(format!("{address}/{which}"))
        .config()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .header("User-Agent", "Slate")
        .header("Accept", "application/vnd.github+json")
        .call();
    match answer {
        Ok(mut answer) => answer
            .body_mut()
            .read_json()
            .map(Some)
            .map_err(|_| "GitHub sent something Slate does not understand".to_owned()),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(ureq::Error::StatusCode(code)) => Err(format!("GitHub answered {code}")),
        Err(_) => Err("GitHub could not be reached".to_owned()),
    }
}

fn look() -> Result<Option<Release>, String> {
    release("latest")?.map_or(Ok(None), |found| newer(&found, env!("CARGO_PKG_VERSION")))
}

fn package() -> Option<PathBuf> {
    env::current_exe()
        .ok()
        .map(|program| program.with_file_name(PACKAGE))
        .filter(|package| package.is_file())
}

fn code(version: &str) -> Option<u64> {
    match numbers(version)?[..] {
        [major, minor, patch] => Some(major * 1_000_000 + minor * 1_000 + patch),
        _ => None,
    }
}

pub fn newer_app(installed: u64) -> Option<&'static str> {
    package()
        .and(code(env!("CARGO_PKG_VERSION")))
        .filter(|newest| *newest > installed)
        .map(|_| env!("CARGO_PKG_VERSION"))
}

fn hand_over(pipe: &mut dyn Pipe) -> io::Result<()> {
    let Some(app) = package().map(fs::read).transpose()? else {
        let why = "The app is not beside Slate on the PC";
        return pipe.send(format!("{}\n", json!({"ok": false, "say": why})).as_bytes());
    };
    pipe.send(format!("{}\n", json!({"ok": true, "size": app.len()})).as_bytes())?;
    app.chunks(64 * 1024).try_for_each(|part| pipe.send(part))
}

pub fn check() -> Result<String, String> {
    let release = look()?;
    let said = release.as_ref().map_or_else(
        || {
            format!(
                "Nothing newer than {} is published",
                env!("CARGO_PKG_VERSION")
            )
        },
        |release| format!("Slate {} is available", release.version),
    );
    *FOUND.lock().unwrap() = release;
    Ok(said)
}

fn checked(account: &Account) -> Result<String, String> {
    if account.on("on") {
        check()
    } else {
        Ok("Off".to_owned())
    }
}

pub fn state() -> Value {
    json!(
        FOUND
            .lock()
            .unwrap()
            .as_ref()
            .map(|release| &release.version)
    )
}

fn verified(bytes: &[u8], sha256: &str) -> Result<(), String> {
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    hex(digest.as_ref())
        .eq_ignore_ascii_case(sha256)
        .then_some(())
        .ok_or_else(|| {
            "The download does not match its published checksum, so nothing was installed"
                .to_owned()
        })
}

pub fn fetch(asset: &Asset) -> Result<Vec<u8>, String> {
    let bytes = ureq::get(&asset.address)
        .config()
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .header("User-Agent", "Slate")
        .call()
        .and_then(|mut answer| answer.body_mut().with_config().limit(LARGEST).read_to_vec())
        .map_err(|_| "The download failed".to_owned())?;
    verified(&bytes, &asset.sha256)?;
    Ok(bytes)
}

fn put(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let (place, fresh, old) = (
        folder.join(name),
        folder.join(format!("{name}.new")),
        folder.join(format!("{name}.old")),
    );
    fs::write(&fresh, bytes)?;
    if place.exists() {
        if old.exists() {
            fs::remove_file(&old)?;
        }
        fs::rename(&place, &old)?;
    }
    fs::rename(&fresh, &place).inspect_err(|_| {
        let _ = fs::rename(&old, &place);
    })
}

fn save(folder: &Path, name: &str, program: &[u8], package: Option<&[u8]>) -> std::io::Result<()> {
    match package {
        Some(package) => put(folder, PACKAGE, package)?,
        None if folder.join(PACKAGE).exists() => fs::remove_file(folder.join(PACKAGE))?,
        None => {}
    }
    put(folder, name, program)
}

pub fn install() -> Result<String, String> {
    let release = FOUND
        .lock()
        .unwrap()
        .clone()
        .ok_or("There is nothing newer to install")?;
    let program = env::current_exe().map_err(|error| error.to_string())?;
    let folder = program.parent().ok_or("Slate's folder was not found")?;
    let name = program
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Slate's file name cannot be read")?;
    let bytes = fetch(&release.program)?;
    let package = release.package.as_ref().map(fetch).transpose()?;
    save(folder, name, &bytes, package.as_deref())
        .map_err(|error| format!("The new version was not saved: {error}"))?;
    start_again()?;
    Ok(format!("Slate {} is starting", release.version))
}

pub fn start_again() -> Result<(), String> {
    let mut given = env::args().skip(1).collect::<Vec<_>>();
    if let Some(at) = given.iter().position(|one| one == "--after") {
        given.drain(at..(at + 2).min(given.len()));
    }
    env::current_exe()
        .and_then(|program| {
            std::process::Command::new(program)
                .args(given)
                .args(["--after", &std::process::id().to_string()])
                .creation_flags(DETACHED)
                .spawn()
        })
        .map_err(|error| format!("Slate did not start again: {error}"))?;
    thread::spawn(|| {
        thread::sleep(Duration::from_millis(500));
        tray::quit();
    });
    Ok(())
}

pub fn wait_for(process: u32) {
    unsafe {
        if let Ok(running) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) {
            WaitForSingleObject(running, 20_000);
            let _ = CloseHandle(running);
        }
    }
}

pub fn register(registry: &mut Registry) {
    registry.service(&UPDATES);
    registry.stream("app", |_, pipe| {
        if let Err(error) = hand_over(pipe) {
            crate::log::write(&format!("The app was not handed over: {error}"));
        }
    });
    let config = registry.config.clone();
    registry.always("updates", move |_| {
        let mut due = Instant::now();
        let mut told = String::new();
        loop {
            thread::sleep(Duration::from_secs(60));
            let on = config
                .account(UPDATES.id)
                .is_none_or(|account| account.on("on"));
            if !on || Instant::now() < due {
                continue;
            }
            due = Instant::now() + DAY;
            match check() {
                Ok(said) => {
                    let found = FOUND.lock().unwrap().clone();
                    if let Some(release) = found.filter(|release| release.version != told) {
                        told = release.version;
                        overlay::tell_later(
                            Tone::News,
                            &format!("{said}. Open Slate to install it"),
                        );
                    }
                }
                Err(why) => {
                    due = Instant::now() + Duration::from_secs(60 * 60);
                    crate::log::write(&format!("updates: {why}"));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Value {
        json!({"tag_name": tag, "assets": [
            {"name": "Slate.exe", "browser_download_url": "https://example.invalid/Slate.exe", "digest": "sha256:ab"},
            {"name": "Slate.apk", "browser_download_url": "https://example.invalid/Slate.apk"},
        ]})
    }

    #[test]
    fn the_version_of_the_app_is_counted_as_the_app_counts_it() {
        assert_eq!(code("1.2.3"), Some(1_002_003));
        assert_eq!(code("0.1.1"), Some(1_001));
        assert_eq!(code("1.2"), None);
    }

    #[test]
    fn only_a_higher_version_with_a_checksum_is_offered() {
        let found = newer(&release("v0.10.0"), "0.9.3").unwrap().unwrap();
        assert_eq!(found.version, "0.10.0");
        assert_eq!(found.package, None);
        assert_eq!(newer(&release("v0.1.0"), "0.1.0"), Ok(None));
        assert_eq!(newer(&release("v0.0.9"), "0.1.0"), Ok(None));
        assert!(newer(&json!({"tag_name": "v2.0.0", "assets": []}), "0.1.0").is_err());
        assert!(newer(&release("nightly"), "0.1.0").is_err());
    }

    #[test]
    fn the_repository_decides_where_to_look() {
        assert_eq!(
            releases("https://github.com/owner/name.git").as_deref(),
            Some("https://api.github.com/repos/owner/name/releases")
        );
        assert_eq!(releases(""), None);
        assert_eq!(releases("https://example.com/owner/name"), None);
    }

    #[test]
    fn the_app_beside_the_program_is_replaced_with_it_or_taken_away() {
        let folder = env::temp_dir().join(format!("slate-paired-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        save(&folder, "Slate.exe", b"one", Some(b"first app")).unwrap();
        save(&folder, "Slate.exe", b"two", Some(b"second app")).unwrap();
        assert_eq!(fs::read(folder.join(PACKAGE)).unwrap(), b"second app");
        save(&folder, "Slate.exe", b"three", None).unwrap();
        assert!(!folder.join(PACKAGE).exists());
        assert_eq!(fs::read(folder.join("Slate.exe")).unwrap(), b"three");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_wrong_download_is_refused_and_a_right_one_takes_its_place() {
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verified(b"abc", hash).is_ok());
        assert!(verified(b"abd", hash).is_err());
        let folder = env::temp_dir().join(format!("slate-update-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        put(&folder, "Slate.exe", b"one").unwrap();
        put(&folder, "Slate.exe", b"two").unwrap();
        put(&folder, "Slate.exe", b"three").unwrap();
        assert_eq!(fs::read(folder.join("Slate.exe")).unwrap(), b"three");
        assert_eq!(fs::read(folder.join("Slate.exe.old")).unwrap(), b"two");
        fs::remove_dir_all(folder).unwrap();
    }
}
