use crate::hub::Hub;
use crate::wait::until;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::Agent;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::core::{HSTRING, PCWSTR, w};

const KEY: PCWSTR = w!(r"Software\NVIDIA Corporation\Global\ShadowPlay\NVSPCAPS");
const ACCEPT: &str = "application/json, text/event-stream";
const PATIENCE: Duration = Duration::from_secs(6);
static SESSION: Mutex<Option<(String, String)>> = Mutex::new(None);

pub struct ShadowPlay {
    agent: Agent,
    since: Mutex<Option<u64>>,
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
        }
    }

    fn post(
        &self,
        url: &str,
        session: Option<&str>,
        body: &Value,
    ) -> Result<(String, Value), String> {
        let mut request = self.agent.post(url).header("Accept", ACCEPT);
        if let Some(session) = session {
            request = request.header("Mcp-Session-Id", session);
        }
        let mut reply = request.send_json(body).map_err(unanswered)?;
        let id = reply
            .headers()
            .get("mcp-session-id")
            .and_then(|id| id.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let text = reply.body_mut().read_to_string().map_err(unanswered)?;
        let json = text
            .lines()
            .find_map(|line| line.strip_prefix("data: "))
            .unwrap_or(&text);
        Ok((id, serde_json::from_str(json).unwrap_or_default()))
    }

    fn connect(&self) -> Result<(String, String), String> {
        let mut session = SESSION.lock().unwrap();
        if let Some(session) = &*session {
            return Ok(session.clone());
        }
        let file = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
            .join(r"NVIDIA Corporation\NVIDIA app\McpServer\server.json");
        let url = fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|server| server["http"].as_str().map(str::to_owned))
            .filter(|url| url.starts_with("http://127.0.0.1:"))
            .ok_or("The NVIDIA app is not running")?;
        let (id, _) = self.post(
            &url,
            None,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "Slate", "version": env!("CARGO_PKG_VERSION")},
            }}),
        )?;
        self.post(
            &url,
            Some(&id),
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        )?;
        Ok(session.insert((url, id)).clone())
    }

    pub fn call(&self, tool: &str, arguments: Value) -> Result<Value, String> {
        let (url, id) = self.connect()?;
        let (_, reply) = self
            .post(
                &url,
                Some(&id),
                &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": tool, "arguments": arguments}}),
            )
            .inspect_err(|_| self.forget())?;
        let result = &reply["result"];
        if result.is_object() && result["isError"] != true {
            return Ok(result["structuredContent"].clone());
        }
        self.forget();
        Err(result
            .pointer("/content/0/text")
            .or_else(|| reply.pointer("/error/message"))
            .and_then(Value::as_str)
            .unwrap_or("The NVIDIA app refused")
            .to_owned())
    }

    fn forget(&self) {
        if let Some((url, id)) = SESSION.lock().unwrap().take() {
            let _ = self.agent.delete(url).header("Mcp-Session-Id", id).call();
        }
    }

    fn status(&self) -> Result<Value, String> {
        self.call("nvapp_overlay_get_status", json!({}))
    }

    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("capture", Duration::from_secs(1), || {
            Some(self.state().unwrap_or_else(|_| json!({"running": false})))
        })
    }

    fn state(&self) -> Result<Value, String> {
        let status = self.status()?;
        let recording = status["recordingActive"] == true;
        let mut since = self.since.lock().unwrap();
        *since = match *since {
            _ if !recording => None,
            Some(since) => Some(since),
            None => newest("mp4").map(|(_, at)| at),
        };
        Ok(json!({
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
        until(PATIENCE, || {
            self.status().is_ok_and(|status| status[field] == wanted)
        })
        .then_some(())
        .ok_or_else(|| "The NVIDIA app did not do it. Its overlay may be off".to_owned())
    }

    fn capture(&self, action: &str, enable: Option<bool>) -> Result<(), String> {
        let mut arguments = json!({"action": action});
        if let Some(enable) = enable {
            arguments["enable"] = enable.into();
        }
        self.call("nvapp_overlay_capture", arguments).map(|_| ())
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let status = self.status()?;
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

fn unanswered(error: ureq::Error) -> String {
    format!("The NVIDIA app did not answer: {error}")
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
    #[ignore = "reads this PC's NVIDIA app"]
    fn show_the_capture_state() {
        println!("{:#}", ShadowPlay::new().state().unwrap());
        println!("{:?}", folder());
    }
}
