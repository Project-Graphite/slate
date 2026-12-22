use crate::collect::library::spotify_web::Web;
use crate::config::Config;
use crate::hub::Hub;
use crate::wait::until;
use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ureq::Agent;

const STAGEHAND: &str = "http://localhost:47820";
const SETTLES: Duration = Duration::from_secs(3);
const BROWSING: [&str; 10] = [
    "queue",
    "playlists",
    "albums",
    "artists",
    "liked",
    "recent",
    "open",
    "search",
    "devices",
    "saved",
];
const CHANGING: [&str; 8] = [
    "play", "skip", "add", "remove", "radio", "transfer", "save", "create",
];
const FIELDS: [(&str, &str); 6] = [
    ("uri", "Uri"),
    ("context", "Context"),
    ("uid", "Uid"),
    ("offset", "Offset"),
    ("text", "Text"),
    ("on", "On"),
];

pub struct Spotify {
    agent: Agent,
    base: String,
    turned: Mutex<Option<(i64, Instant)>>,
    web: Option<Arc<Web>>,
}

impl Spotify {
    pub fn new(base: &str) -> Self {
        Self {
            agent: Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(15)))
                .proxy(None)
                .build()
                .into(),
            base: base.to_owned(),
            turned: Mutex::default(),
            web: None,
        }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("spotify", Duration::from_secs(1), || Some(self.state()))
    }

    fn state(&self) -> Value {
        let mut state = match self.remote() {
            Ok(body) => serde_json::from_str(&body).map_or(Value::Null, |remote| reduce(&remote)),
            Err(_) => self.signed_in().map_or(Value::Null, |web| web.state()),
        };
        let mut turned = self.turned.lock().unwrap();
        if let Some((volume, at)) = *turned {
            if state.is_null() || state["volume"] == volume || at.elapsed() > SETTLES {
                *turned = None;
            } else {
                state["volume"] = json!(volume);
            }
        }
        state
    }

    fn remote(&self) -> Result<String, ureq::Error> {
        self.agent
            .get(format!("{}/spotify-remote", self.base))
            .config()
            .timeout_global(Some(Duration::from_secs(1)))
            .build()
            .call()
            .and_then(|mut reply| reply.body_mut().read_to_string())
    }

    fn signed_in(&self) -> Option<&Arc<Web>> {
        self.web.as_ref().filter(|web| web.signed_in())
    }

    fn without_stagehand(&self) -> Option<&Arc<Web>> {
        self.signed_in().filter(|_| self.remote().is_err())
    }

    fn post(&self, path: &str, body: String) -> Result<String, String> {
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

    fn ask(&self, request: Map<String, Value>) -> Result<Value, String> {
        let reply: Value = serde_json::from_str(
            &self.post("spotify-request", Value::Object(request).to_string())?,
        )
        .map_err(|error| format!("Stagehand answered something else: {error}"))?;
        match reply["Error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(reply),
        }
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let name = message["act"]
            .as_str()
            .unwrap_or_default()
            .trim_start_matches("spotify.");
        if let Some(web) = self.without_stagehand() {
            return web.act(name, message);
        }
        if name == "like" {
            return self.like(message["value"].as_bool()).map(Value::from);
        }
        if name == "volume" {
            let volume = message["value"].as_i64().ok_or("volume needs a value")?;
            return self.turn(volume).map(|()| Value::Null);
        }
        if !BROWSING.contains(&name) && !CHANGING.contains(&name) {
            return Err(format!("unknown spotify action {name}"));
        }
        let mut request = Map::from_iter([("Name".to_owned(), json!(name))]);
        for (from, to) in FIELDS {
            if let Some(value) = message.get(from) {
                request.insert(to.to_owned(), value.clone());
            }
        }
        let reply = self.ask(request)?;
        Ok(if CHANGING.contains(&name) {
            reply["Say"].clone()
        } else {
            reply
        })
    }

    fn turn(&self, volume: i64) -> Result<(), String> {
        if let Some(web) = self.without_stagehand() {
            return web.volume(volume);
        }
        self.ask(Map::from_iter([
            ("Name".to_owned(), json!("volume")),
            ("Value".to_owned(), json!(volume)),
        ]))?;
        *self.turned.lock().unwrap() = Some((volume, Instant::now()));
        Ok(())
    }

    pub fn nudge(&self, step: i64) -> Option<Result<String, String>> {
        let state = self.state();
        (state["full"] == true).then(|| {
            let volume = (state["volume"].as_i64().unwrap_or_default() + step).clamp(0, 100);
            self.turn(volume)
                .map(|()| format!("Spotify volume is {volume}%"))
        })
    }

    fn like(&self, wanted: Option<bool>) -> Result<String, String> {
        let state = self.state();
        if state.is_null() {
            return Err("Spotify is not playing anything Stagehand can see".to_owned());
        }
        let wanted = wanted.unwrap_or(state["liked"] != true);
        let said = if wanted {
            "Added to Liked songs"
        } else {
            "Removed from Liked songs"
        };
        if state["full"] == true {
            self.ask(Map::from_iter([
                ("Name".to_owned(), json!("like")),
                ("On".to_owned(), json!(wanted)),
            ]))?;
        } else {
            self.post(
                "spotify-command",
                if wanted { "like" } else { "unlike" }.to_owned(),
            )?;
            std::thread::sleep(Duration::from_millis(1_200));
            if !until(Duration::from_secs(3), || self.state()["liked"] == wanted) {
                return Err("Spotify did not save it".to_owned());
            }
        }
        Ok(said.to_owned())
    }
}

fn reduce(remote: &Value) -> Value {
    if remote.is_null() {
        return Value::Null;
    }
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    json!({
        "full": remote["Api"].as_u64() >= Some(2),
        "title": text(&remote["Title"]),
        "liked": remote["Liked"] == true,
        "uri": text(&remote["Uri"]),
        "volume": remote["Volume"].as_f64().unwrap_or_default().round() as u32,
        "savedIn": if remote["Api"].as_u64() >= Some(3) { remote["SavedIn"].clone() } else { Value::Null },
        "queue": remote["Queue"].as_array().into_iter().flatten().map(|track| json!({
            "Title": text(&track["Title"]),
            "Sub": text(&track["Artist"]),
            "Cover": text(&track["Cover"]),
            "Uri": text(&track["Uri"]),
            "Uid": text(&track["Uid"]),
        })).collect::<Vec<_>>(),
    })
}

pub fn stagehand(config: Arc<Config>) -> Spotify {
    Spotify {
        web: Some(Web::new(config)),
        ..Spotify::new(STAGEHAND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};

    fn stagehand_that(replies: &'static [(&str, u16, &str)]) -> (Spotify, Receiver<String>) {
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
        (Spotify::new(&format!("http://{address}")), requests)
    }

    #[test]
    fn a_change_is_asked_of_stagehand_and_its_sentence_passed_on() {
        let (spotify, heard) = stagehand_that(&[("play", 200, r#"{"Id":1,"Say":"Playing One"}"#)]);
        let said = spotify
            .act(&json!({"act": "spotify.play", "uri": "spotify:track:x", "id": 7}))
            .unwrap();
        assert_eq!(said, "Playing One");
        assert_eq!(
            heard.recv().unwrap(),
            r#"POST /spotify-request {"Name":"play","Uri":"spotify:track:x"}"#
        );
    }

    #[test]
    fn a_new_volume_shows_until_spotify_reports_it() {
        let (spotify, heard) = stagehand_that(&[
            ("volume", 200, "{}"),
            ("state", 200, r#"{"Api":3,"Volume":51}"#),
            ("state", 200, r#"{"Api":3,"Volume":51}"#),
            ("volume", 200, "{}"),
            ("state", 200, r#"{"Api":3,"Volume":35}"#),
            ("state", 200, r#"{"Api":3,"Volume":60}"#),
        ]);
        spotify
            .act(&json!({"act": "spotify.volume", "value": 30}))
            .unwrap();
        assert_eq!(
            heard.recv().unwrap(),
            r#"POST /spotify-request {"Name":"volume","Value":30}"#
        );
        assert_eq!(spotify.state()["volume"], 30);
        assert_eq!(
            spotify.nudge(5),
            Some(Ok("Spotify volume is 35%".to_owned()))
        );
        assert_eq!(spotify.state()["volume"], 35);
        assert_eq!(spotify.state()["volume"], 60);
    }

    #[test]
    fn a_song_is_put_into_a_playlist() {
        let (spotify, heard) = stagehand_that(&[
            ("save", 200, r#"{"Say":"Added to Rain"}"#),
            (
                "state",
                200,
                r#"{"Api":3,"SavedIn":["Rain"],"Title":"One"}"#,
            ),
            ("state", 200, r#"{"Api":2,"Title":"One"}"#),
        ]);
        let said = spotify
            .act(&json!({"act": "spotify.save", "uri": "spotify:track:x", "context": "spotify:playlist:y", "on": true}))
            .unwrap();
        assert_eq!(said, "Added to Rain");
        assert_eq!(
            heard.recv().unwrap(),
            r#"POST /spotify-request {"Context":"spotify:playlist:y","Name":"save","On":true,"Uri":"spotify:track:x"}"#
        );
        assert_eq!(spotify.state()["savedIn"], json!(["Rain"]));
        assert!(spotify.state()["savedIn"].is_null());
    }

    #[test]
    fn errors_and_an_older_stagehand_are_told_apart() {
        let (spotify, _) = stagehand_that(&[
            ("add", 200, r#"{"Error":"Spotify did not add it"}"#),
            ("queue", 404, ""),
        ]);
        assert_eq!(
            spotify.act(&json!({"act": "spotify.add"})),
            Err("Spotify did not add it".to_owned())
        );
        assert_eq!(
            spotify.act(&json!({"act": "spotify.queue"})),
            Err("Update Stagehand on the PC to do this".to_owned())
        );
        assert!(spotify.act(&json!({"act": "spotify.wipe"})).is_err());
    }

    #[test]
    fn an_older_stagehand_likes_through_its_command() {
        let (spotify, heard) = stagehand_that(&[
            ("state", 200, r#"{"Title":"One","Liked":false}"#),
            ("command", 204, ""),
            ("state", 200, r#"{"Title":"One","Liked":true}"#),
        ]);
        assert_eq!(spotify.like(None).unwrap(), "Added to Liked songs");
        assert_eq!(heard.recv().unwrap(), "GET /spotify-remote ");
        assert_eq!(heard.recv().unwrap(), "POST /spotify-command like");
    }

    #[test]
    #[ignore = "reads the Spotify state of this PC"]
    fn print_what_stagehand_says() {
        println!("{}", Spotify::new(STAGEHAND).state());
    }
}
