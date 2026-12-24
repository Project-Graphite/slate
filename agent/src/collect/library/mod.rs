mod camera;
mod jellyfin;
mod onvif;
mod photos;
mod picture;
mod plex;
pub mod sound;
pub mod spotify_web;
mod xml;

use crate::icons;
use crate::mods::{HOME, Mod, SOUND};
use crate::registry::Registry;
use crate::services::Account;
use serde_json::Value;
pub use sound::unhush;
use std::sync::LazyLock;
use std::thread;
use std::time::Duration;

static MODS: [Mod; 5] = [
    Mod::new(
        SOUND,
        "plex",
        plex::SERVICE.name,
        plex::SERVICE.about,
        icons::PLAY,
        &["plex"],
        &["plex"],
    )
    .services(&["plex"])
    .needing(1),
    Mod::new(
        SOUND,
        "jellyfin",
        jellyfin::SERVICE.name,
        jellyfin::SERVICE.about,
        icons::PLAY,
        &["jellyfin"],
        &["jellyfin"],
    )
    .services(&["jellyfin"])
    .needing(1),
    Mod::new(
        SOUND,
        "tabletsound",
        sound::SERVICE.name,
        sound::SERVICE.about,
        icons::SPEAKER,
        &[],
        &["listen", "microphone"],
    )
    .services(&["tabletsound"])
    .checked(sound::health),
    Mod::new(
        HOME,
        "cameras",
        "Cameras",
        camera::SERVICE.about,
        icons::CAMERA,
        &["cameras"],
        &["camera"],
    )
    .services(&["camera"])
    .needing(1),
    Mod::new(
        HOME,
        "photos",
        photos::SERVICE.name,
        photos::SERVICE.about,
        icons::IMAGE,
        &[],
        &["photos"],
    )
    .services(&["photos"])
    .needing(1),
];

pub fn register(registry: &mut Registry) {
    for one in &MODS {
        registry.integration(one);
    }
    registry.switched("plex", |on| {
        if !on {
            plex::abandon_sign_in();
        }
    });
    registry.switched("spotify", |on| {
        if !on {
            spotify_web::abandon_sign_in();
        }
    });
    plex::register(registry);
    jellyfin::register(registry);
    photos::register(registry);
    camera::register(registry);
    sound::register(registry);
    registry.service(&spotify_web::SERVICE);
}

fn agent() -> ureq::Agent {
    static SHARED: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .max_redirects(0)
            .user_agent("Slate")
            .build()
            .into()
    });
    SHARED.clone()
}

fn said(server: &str, error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(401 | 403) => format!("{server} refused the sign-in"),
        ureq::Error::StatusCode(code) => format!("{server} answered {code}"),
        _ => format!("{server} did not answer"),
    }
}

fn web_address(account: &Account, key: &str) -> Result<String, String> {
    let address = account.text(key).trim_end_matches('/');
    let lower = address.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://"))
        || address.contains(['@', '?', '#', ' '])
    {
        return Err(
            "Use an address that starts with http:// or https://, without a name or password in it"
                .to_owned(),
        );
    }
    Ok(address.to_owned())
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

fn identifier<'a>(message: &'a Value, key: &str) -> Result<&'a str, String> {
    message[key]
        .as_str()
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 128
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        })
        .ok_or_else(|| "That is not something Slate listed".to_owned())
}

fn in_background(name: &str, work: impl FnOnce() + Send + 'static) {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .expect("a thread starts");
}

#[cfg(test)]
pub mod fake {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};

    pub fn server(
        reply: impl Fn(&str) -> (u16, String) + Send + 'static,
    ) -> (String, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (heard, requests) = channel();
        std::thread::spawn(move || {
            for socket in listener.incoming() {
                let mut socket = BufReader::new(socket.unwrap());
                let mut head = String::new();
                while !head.ends_with("\r\n\r\n") {
                    if socket.read_line(&mut head).unwrap() == 0 {
                        break;
                    }
                }
                let length = head
                    .to_ascii_lowercase()
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: ")?.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0; length];
                socket.read_exact(&mut body).unwrap();
                let line = head
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .replace(" HTTP/1.1", "");
                let (status, answer) = reply(&format!("{line} {}", String::from_utf8_lossy(&body)));
                let _ = heard.send(
                    format!("{line} {}", String::from_utf8_lossy(&body))
                        .trim_end()
                        .to_owned(),
                );
                let _ = write!(
                    socket.get_mut(),
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        (address, requests)
    }
}
