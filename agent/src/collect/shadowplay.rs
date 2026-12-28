use crate::collect::gamebar;
use crate::hub::Hub;
use crate::wait::until;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ureq::Agent;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::core::{HSTRING, PCWSTR, w};

const KEY: PCWSTR = w!(r"Software\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS");
const PATIENCE: Duration = Duration::from_secs(6);
pub const PACE: Duration = Duration::from_secs(20);
pub const BUSY: &str = "The NVIDIA app limits requests. Try again in a minute";

pub struct ShadowPlay {
    agent: Agent,
    since: Mutex<Option<u64>>,
    seen: Mutex<Option<(Instant, Value)>>,
    film: Mutex<Film>,
}

#[derive(Default)]
struct Film {
    path: PathBuf,
    size: u64,
    still: u32,
}

impl Film {
    fn turned(&mut self, path: PathBuf, size: u64) -> bool {
        if path != self.path {
            *self = Self {
                path,
                size,
                still: 0,
            };
            return true;
        }
        self.still = if size == self.size { self.still + 1 } else { 0 };
        self.size = size;
        self.still == 3
    }
}

impl ShadowPlay {
    pub fn new() -> Self {
        Self::waiting(Duration::from_secs(4))
    }

    pub fn waiting(patience: Duration) -> Self {
        Self {
            agent: Agent::config_builder()
                .timeout_global(Some(patience))
                .build()
                .into(),
            since: Mutex::new(None),
            seen: Mutex::new(None),
            film: Mutex::default(),
        }
    }

    pub fn call(&self, tool: &str, arguments: Value) -> Result<Value, String> {
        let file = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
            .join(r"NVIDIA Corporation\NVIDIA app\McpServer\server.json");
        let url = fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|server| server["http"].as_str().map(str::to_owned))
            .filter(|url| url.starts_with("http://127.0.0.1:"))
            .ok_or("The NVIDIA app is not running")?;
        let text = self
            .agent
            .post(&url)
            .header("Accept", "application/json, text/event-stream")
            .send_json(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": arguments}}))
            .and_then(|mut reply| reply.body_mut().read_to_string())
            .map_err(|error| format!("The NVIDIA app did not answer: {error}"))?;
        let reply = serde_json::from_str::<Value>(
            text.lines()
                .find_map(|line| line.strip_prefix("data: "))
                .unwrap_or(&text),
        )
        .unwrap_or_default();
        let result = &reply["result"];
        if result.is_object() && result["isError"] != true {
            return Ok(result["structuredContent"].clone());
        }
        Err(result
            .pointer("/content/0/text")
            .or_else(|| reply.pointer("/error/message"))
            .and_then(Value::as_str)
            .unwrap_or("The NVIDIA app refused")
            .replace("Rate limited: too many tool calls", BUSY))
    }

    pub fn status(&self, age: Duration) -> Result<Value, String> {
        let mut seen = self.seen.lock().unwrap();
        if let Some((at, status)) = &*seen
            && at.elapsed() < age
        {
            return Ok(status.clone());
        }
        let status = self.call("nvapp_overlay_get_status", json!({}))?;
        Ok(seen.insert((Instant::now(), status)).1.clone())
    }

    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("capture", Duration::from_secs(1), || match self.state() {
            Ok(state) => Some(state),
            Err(error) if error.starts_with(BUSY) => None,
            Err(_) => Some(json!({"by": "nvidia", "running": false})),
        })
    }

    fn state(&self) -> Result<Value, String> {
        if !installed() {
            return Ok(gamebar::state());
        }
        let latest = newest("mp4");
        let turned = latest.as_ref().is_some_and(|(path, _)| {
            let size = fs::metadata(path).map_or(0, |film| film.len());
            self.film.lock().unwrap().turned(path.clone(), size)
        });
        let status = self.status(if turned { Duration::from_secs(1) } else { PACE })?;
        let recording = status["recordingActive"] == true;
        let mut since = self.since.lock().unwrap();
        *since = match *since {
            _ if !recording => None,
            Some(since) => Some(since),
            None => latest.map(|(_, at)| at),
        };
        Ok(json!({
            "by": "nvidia",
            "running": true,
            "recording": recording,
            "since": *since,
            "replay": status["instantReplayEnabled"],
            "seconds": replay_seconds(),
            "stats": status["statsOverlayEnabled"],
            "desktop": status["desktopCapture"],
        }))
    }

    fn becomes(&self, field: &str, wanted: bool) -> Result<(), String> {
        for _ in 0..4 {
            std::thread::sleep(Duration::from_millis(900));
            if self.status(Duration::ZERO)?[field] == wanted {
                return Ok(());
            }
        }
        Err("Check that the NVIDIA overlay is enabled and try again".to_owned())
    }

    fn capture(&self, action: &str, enable: Option<bool>) -> Result<(), String> {
        let mut arguments = json!({"action": action});
        if let Some(enable) = enable {
            arguments["enable"] = enable.into();
        }
        self.call("nvapp_overlay_capture", arguments).map(|_| ())
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        if !installed() {
            return gamebar::act(message);
        }
        let status = self.status(PACE)?;
        let next = |field: &str| message["value"].as_bool().unwrap_or(status[field] != true);
        let said = match message["act"].as_str().unwrap_or_default() {
            "capture.record" => {
                let on = next("recordingActive");
                self.capture("toggle_recording", Some(on))?;
                self.becomes("recordingActive", on)?;
                if on {
                    "Recording".to_owned()
                } else {
                    format!("Recording saved{}", named(newest("mp4")))
                }
            }
            "capture.replay" => {
                let on = next("instantReplayEnabled");
                self.capture("toggle_instant_replay", Some(on))?;
                self.becomes("instantReplayEnabled", on)?;
                format!("Instant replay is {}", if on { "on" } else { "off" })
            }
            "capture.clip" => {
                if status["instantReplayEnabled"] != true {
                    return Err("Instant replay is off, so there is nothing to save".to_owned());
                }
                format!("Clip saved{}", self.saved("save_instant_replay", "mp4")?)
            }
            "capture.screenshot" => {
                format!(
                    "Screenshot saved{}",
                    self.saved("capture_screenshot", "png")?
                )
            }
            "capture.stats" => {
                let on = next("statsOverlayEnabled");
                self.call("nvapp_overlay_configure_stats", json!({"enable": on}))?;
                self.becomes("statsOverlayEnabled", on)?;
                format!("Performance overlay is {}", if on { "on" } else { "off" })
            }
            other => return Err(format!("unknown capture action {other}")),
        };
        Ok(said.into())
    }

    fn saved(&self, action: &str, kind: &str) -> Result<String, String> {
        let before = newest(kind);
        self.capture(action, None)?;
        let mut now = None;
        until(PATIENCE, || {
            now = newest(kind);
            now != before
        })
        .then(|| named(now))
        .ok_or_else(|| "The NVIDIA app accepted it, but no new file appeared".to_owned())
    }
}

pub fn installed() -> bool {
    std::env::var_os("ProgramFiles").is_some_and(|programs| {
        Path::new(&programs)
            .join(r"NVIDIA Corporation\NVIDIA app")
            .is_dir()
    })
}

fn named(file: Option<(PathBuf, u64)>) -> String {
    file.and_then(|(path, _)| Some(format!(": {}", path.file_stem()?.to_str()?)))
        .unwrap_or_default()
}

fn replay_seconds() -> Option<u32> {
    let mut seconds = 0u32;
    let mut size = size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            w!("DVRBufferLen"),
            RRF_RT_REG_BINARY,
            None,
            Some((&raw mut seconds).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(seconds)
}

fn folder() -> Option<PathBuf> {
    let mut bytes = [0u8; 1024];
    let mut size = bytes.len() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            w!("DefaultPathW"),
            RRF_RT_REG_BINARY,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    let letters = bytes[..size as usize]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|letter| *letter != 0)
        .collect::<Vec<_>>();
    Some(HSTRING::from_wide(&letters).to_os_string().into())
}

fn newest(kind: &str) -> Option<(PathBuf, u64)> {
    newest_in(&folder()?, kind)
}

fn newest_in(folder: &Path, kind: &str) -> Option<(PathBuf, u64)> {
    let entries = |folder: &Path| fs::read_dir(folder).into_iter().flatten().flatten();
    entries(folder)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .flat_map(|game| entries(&game.path()).collect::<Vec<_>>())
        .chain(entries(folder))
        .filter(|entry| entry.path().extension().is_some_and(|found| found == kind))
        .filter_map(|entry| Some((entry.path(), millis(entry.metadata().ok()?.created().ok()?))))
        .max_by_key(|(_, at)| *at)
}

fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_recording_is_found_inside_the_game_folders() {
        let root = std::env::temp_dir().join(format!("slate-capture-{}", std::process::id()));
        fs::create_dir_all(root.join("Desktop")).unwrap();
        fs::write(root.join("old.mp4"), "").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        fs::write(root.join(r"Desktop\new.mp4"), "").unwrap();
        fs::write(root.join(r"Desktop\later.png"), "").unwrap();
        let found = newest_in(&root, "mp4").unwrap().0;
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.file_name().unwrap(), "new.mp4");
    }

    #[test]
    fn a_new_or_finished_recording_asks_the_nvidia_app_at_once() {
        let mut film = Film::default();
        assert!(film.turned("a.mp4".into(), 1));
        assert!(!film.turned("a.mp4".into(), 2));
        let still = (0..5)
            .map(|_| film.turned("a.mp4".into(), 2))
            .collect::<Vec<_>>();
        assert_eq!(still, [false, false, true, false, false]);
        assert!(film.turned("b.mp4".into(), 0));
    }

    #[test]
    #[ignore = "reads this PC's NVIDIA app"]
    fn show_the_capture_state() {
        println!("{:#}", ShadowPlay::new().state().unwrap());
        println!("{:?}", folder());
    }
}
