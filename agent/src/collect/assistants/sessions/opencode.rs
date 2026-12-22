use super::files::{self, Cache, millis};
use super::home::Home;
use super::{Session, State, WINDOW, text};
use serde_json::Value;
use std::time::Duration;
use ureq::Agent;

pub fn read(_cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let service = [
        home.or("XDG_STATE_HOME", r".local\state"),
        home.local.clone(),
    ]
    .iter()
    .find_map(|folder| files::json(&folder.join(r"opencode\service.json")));
    let Some(service) = service else {
        return Vec::new();
    };
    let (Some(url), Some(password)) = (text(&service["url"]), text(&service["password"])) else {
        return Vec::new();
    };
    if !loopback(&url) {
        return Vec::new();
    }
    ask(url.trim_end_matches('/'), &password)
        .map(|reply| sessions(&reply, now))
        .unwrap_or_default()
}

pub fn loopback(url: &str) -> bool {
    url.strip_prefix("http://")
        .map(|rest| rest.split('/').next().unwrap_or_default())
        .filter(|host| !host.contains('@'))
        .is_some_and(|host| {
            ["127.0.0.1", "localhost", "[::1]"].iter().any(|allowed| {
                host.strip_prefix(allowed)
                    .is_some_and(|port| port.is_empty() || port.starts_with(':'))
            })
        })
}

fn ask(url: &str, password: &str) -> Option<Value> {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3)))
        .max_redirects(0)
        .user_agent("Slate")
        .build()
        .new_agent()
        .get(format!("{url}/api/session"))
        .header(
            "Authorization",
            format!(
                "Basic {}",
                base64(format!("opencode:{password}").as_bytes())
            ),
        )
        .call()
        .ok()?
        .body_mut()
        .read_json()
        .ok()
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes
        .chunks(3)
        .flat_map(|chunk| {
            let group = chunk.iter().enumerate().fold(0u32, |group, (at, &byte)| {
                group | u32::from(byte) << (16 - 8 * at)
            });
            (0..4).map(move |at| {
                if at <= chunk.len() {
                    LETTERS[(group >> (18 - 6 * at) & 63) as usize] as char
                } else {
                    '='
                }
            })
        })
        .collect()
}

fn sessions(reply: &Value, now: u64) -> Vec<Session> {
    reply["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|session| {
            let time = &session["time"];
            let at = millis(&time["updated"]).filter(|at| now.saturating_sub(*at) <= WINDOW)?;
            let started = millis(&time["compacting"]).max(millis(&time["busy"]));
            let busy = started.is_some() && started > millis(&time["idle"]);
            let tokens = &session["tokens"];
            Some(Session {
                provider: "opencode",
                id: text(&session["id"])?,
                title: text(&session["title"]),
                folder: text(&session["location"]["directory"]),
                model: text(&session["model"]["id"]),
                state: if busy { State::Working } else { State::Idle },
                at,
                since: started,
                tokens: Some(
                    [
                        &tokens["input"],
                        &tokens["output"],
                        &tokens["cache"]["read"],
                        &tokens["cache"]["write"],
                    ]
                    .iter()
                    .filter_map(|count| count.as_u64())
                    .sum(),
                ),
                ..Session::default()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn a_local_server_is_asked_with_its_password() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let body = json!({"data": [{"id": "s1", "title": "T", "location": {"directory": "/w/x"},
            "time": {"updated": 5_000, "busy": 5_000, "idle": 4_000}, "tokens": {"input": 3}}]})
        .to_string();
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 2048];
            let read = stream.read(&mut request).unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            String::from_utf8_lossy(&request[..read]).into_owned()
        });
        let folder = Folder::new("opencode");
        folder.write(
            r".local\state\opencode\service.json",
            &json!({"url": format!("http://127.0.0.1:{port}"), "password": "made-up"}).to_string(),
        );
        let found = read(&mut Cache::default(), &Home::made_up(&folder.0), 6_000);
        assert_eq!((found[0].state, found[0].tokens), (State::Working, Some(3)));
        assert!(
            asked
                .join()
                .unwrap()
                .contains("Basic b3BlbmNvZGU6bWFkZS11cA==")
        );
    }

    #[test]
    fn the_password_only_goes_to_this_pc() {
        assert!(loopback("http://localhost:1"));
        for url in [
            "http://localhost.example.com",
            "http://127.0.0.1@example.com",
            "http://127.0.0.1:1@example.com",
            "https://example.com",
        ] {
            assert!(!loopback(url), "{url}");
        }
    }
}
