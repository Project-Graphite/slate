use crate::actions::Actions;
use crate::collect::sensors::abilities;
use crate::icons;
use crate::mods::{CONTROL, Health, Mod, standing};
use crate::registry::Registry;
use serde_json::Value;
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;
use ureq::Agent;

static SHORTCUTS: Mod = Mod::new(
    CONTROL,
    "stagehand",
    "Stagehand",
    "Lights, screens and everything off, when Stagehand runs on this PC",
    icons::BOLT,
    &["stagehand"],
    &["stagehand", "senses.lights"],
)
.checked(health)
.from("https://github.com/Project-Graphite/stagehand/releases/latest")
.off_at_first();

fn health(_: &Actions) -> Health {
    let running = answers();
    if running && Stagehand::default().get("shortcuts").is_none() {
        return Health::Trouble(
            "Stagehand is running without its shortcuts. Update it on this PC".to_owned(),
        );
    }
    standing(
        "Stagehand",
        if running {
            Ok(())
        } else {
            Err(io::ErrorKind::NotFound.into())
        },
        abilities::under("LOCALAPPDATA", r"Programs\Stagehand\Stagehand.exe"),
    )
}

fn answers() -> bool {
    ADDRESS
        .trim_start_matches("http://")
        .to_socket_addrs()
        .into_iter()
        .flatten()
        .any(|address| TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_ok())
}

pub const ADDRESS: &str = "http://localhost:47820";

pub struct Stagehand {
    agent: Agent,
    base: String,
}

impl Default for Stagehand {
    fn default() -> Self {
        Self::new(ADDRESS)
    }
}

impl Stagehand {
    pub fn new(base: &str) -> Self {
        Self {
            agent: Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(15)))
                .proxy(None)
                .build()
                .into(),
            base: base.to_owned(),
        }
    }

    pub fn get(&self, path: &str) -> Option<Value> {
        let body = self
            .agent
            .get(format!("{}/{path}", self.base))
            .config()
            .timeout_global(Some(Duration::from_secs(1)))
            .build()
            .call()
            .and_then(|mut reply| reply.body_mut().read_to_string())
            .ok()?;
        serde_json::from_str(&body).ok()
    }

    pub fn post(&self, path: &str, body: String) -> Result<String, String> {
        self.agent
            .post(format!("{}/{path}", self.base))
            .send(body)
            .and_then(|mut reply| reply.body_mut().read_to_string())
            .map_err(|error| match error {
                ureq::Error::StatusCode(404) => "Update Stagehand on the PC to do this".to_owned(),
                ureq::Error::StatusCode(code) => format!("Stagehand answered {code}"),
                _ => "Stagehand is not running on the PC".to_owned(),
            })
    }

    pub fn ask(&self, path: &str, body: String) -> Result<Value, String> {
        let reply: Value = serde_json::from_str(&self.post(path, body)?)
            .map_err(|error| format!("Stagehand answered something else: {error}"))?;
        match reply["Error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(reply),
        }
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        let name = message["act"]
            .as_str()
            .unwrap_or_default()
            .trim_start_matches("stagehand.");
        if !["lights", "screens", "everything"].contains(&name) {
            return Err(format!("unknown Stagehand shortcut {name}"));
        }
        Ok(self.ask("shortcut", name.to_owned())?["Say"].take())
    }
}

pub fn register(registry: &mut Registry) {
    registry.integration(&SHORTCUTS);
    let stagehand = Arc::new(Stagehand::default());
    let watching = stagehand.clone();
    registry.topic("stagehand", move |hub| {
        hub.collect("stagehand", Duration::from_secs(1), move || {
            Some(watching.get("shortcuts").unwrap_or_default())
        })
    });
    registry.family("stagehand", &["stagehand"], move |message| {
        stagehand.act(message)
    });
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};

    pub fn stagehand_that(replies: &'static [(&str, u16, &str)]) -> (Stagehand, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (heard, requests) = channel();
        std::thread::spawn(move || {
            for (_, status, reply) in replies {
                let mut socket = BufReader::new(listener.accept().unwrap().0);
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    socket.read_line(&mut head).unwrap();
                }
                let length = head
                    .to_ascii_lowercase()
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: ")?.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0; length];
                socket.read_exact(&mut body).unwrap();
                let line = head.lines().next().unwrap().replace(" HTTP/1.1", " ");
                let _ = heard.send(line + &String::from_utf8(body).unwrap());
                write!(
                    socket.get_mut(),
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                )
                .unwrap();
            }
        });
        (Stagehand::new(&format!("http://{address}")), requests)
    }

    #[test]
    fn a_shortcut_runs_and_says_what_happened() {
        let (stagehand, heard) = stagehand_that(&[
            ("lights", 200, r#"{"Say":"The case lights are on"}"#),
            ("screens", 200, r#"{"Error":"The screens did not change"}"#),
            ("everything", 404, ""),
        ]);
        let press = |name: &str| stagehand.act(&json!({"act": format!("stagehand.{name}")}));
        assert_eq!(press("lights"), Ok(json!("The case lights are on")));
        assert_eq!(heard.recv().unwrap(), "POST /shortcut lights");
        assert_eq!(
            press("screens"),
            Err("The screens did not change".to_owned())
        );
        assert_eq!(
            press("everything"),
            Err("Update Stagehand on the PC to do this".to_owned())
        );
        assert!(press("doors").unwrap_err().contains("unknown"));
    }

    #[test]
    fn an_older_or_missing_stagehand_has_no_shortcuts() {
        let (stagehand, _) = stagehand_that(&[
            ("shortcuts", 200, r#"{"Lights":true}"#),
            ("shortcuts", 404, ""),
        ]);
        assert_eq!(stagehand.get("shortcuts"), Some(json!({"Lights": true})));
        assert_eq!(stagehand.get("shortcuts"), None);
    }
}
