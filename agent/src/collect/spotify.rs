use crate::collect::library::spotify_web::Web;
use crate::collect::personal::Personal;
use crate::hub::Hub;
use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SIGN_IN_FIRST: &str = "Sign in to Spotify in Slate on the PC, under Mods";
const SETTLES: Duration = Duration::from_secs(3);
const AWAY: Duration = Duration::from_secs(10);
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

#[derive(Default)]
pub struct Spotify {
    turned: Mutex<Option<(i64, Instant)>>,
    missed: Mutex<Option<Instant>>,
    web: Option<Arc<Web>>,
}

impl Spotify {
    pub fn with(web: Arc<Web>) -> Self {
        Self {
            web: Some(web),
            ..Self::default()
        }
    }

    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("spotify", Duration::from_secs(1), || {
            let state = self.state();
            Some(if state.is_null() {
                self.missing()
            } else {
                state
            })
        })
    }

    fn allows(&self, id: &str) -> bool {
        self.web.as_ref().is_none_or(|web| web.allows(id))
    }

    pub fn helper(&self) -> Option<&'static Personal> {
        self.web
            .as_ref()?
            .personal()
            .into_iter()
            .find(|one| one.controls_spotify())
            .filter(|one| self.allows(&one.id))
    }

    fn remote(&self) -> Option<Value> {
        let helper = self.helper()?;
        if self
            .missed
            .lock()
            .unwrap()
            .is_some_and(|at| at.elapsed() < AWAY)
            && self.signed_in().is_some()
        {
            return None;
        }
        let found = helper.playing();
        if found.is_none() {
            *self.missed.lock().unwrap() = Some(Instant::now());
        }
        found
    }

    fn state(&self) -> Value {
        if !self.allows("spotify") {
            return Value::Null;
        }
        let mut state = match self.remote() {
            Some(remote) => reduce(&remote),
            None => self.signed_in().map_or(Value::Null, |web| web.state()),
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

    fn missing(&self) -> Value {
        if !self.allows("spotify") {
            return Value::Null;
        }
        let set_up = json!({"title": "Set up on the PC", "act": "mods.show", "id": "spotify"});
        if let Some(web) = self.signed_in() {
            return match web.trouble() {
                why if why.is_empty() => Value::Null,
                why => json!({"why": why, "fix": set_up}),
            };
        }
        if let Some(helper) = self.helper() {
            let closed = self
                .missed
                .lock()
                .unwrap()
                .is_some_and(|at| at.elapsed() < AWAY);
            let state = if closed {
                "is not running on the PC"
            } else {
                "does not reach Spotify"
            };
            return json!({"why": format!("{} {state}", helper.name())});
        }
        let off = self.web.as_ref().and_then(|web| {
            web.personal()
                .into_iter()
                .find(|one| one.controls_spotify())
        });
        off.map_or_else(
            || json!({"why": "Slate is not signed in to Spotify", "fix": set_up}),
            |one| {
                json!({
                    "why": format!("{} is off", one.name()),
                    "fix": {"title": "Switch on", "act": "mods.on", "id": one.id},
                })
            },
        )
    }

    fn signed_in(&self) -> Option<&Arc<Web>> {
        self.web
            .as_ref()
            .filter(|web| self.allows("spotify") && web.signed_in())
    }

    fn without_help(&self) -> Option<&Arc<Web>> {
        self.signed_in().filter(|_| self.remote().is_none())
    }

    fn ask(&self, request: Map<String, Value>) -> Result<Value, String> {
        self.helper()
            .ok_or(SIGN_IN_FIRST)?
            .play(&Value::Object(request))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let name = message["act"]
            .as_str()
            .unwrap_or_default()
            .trim_start_matches("spotify.");
        if let Some(web) = self.without_help() {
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
        if let Some(web) = self.without_help() {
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
            return Err(self.helper().map_or(SIGN_IN_FIRST.to_owned(), |one| {
                format!("Spotify is not playing anything {} can see", one.name())
            }));
        }
        let wanted = wanted.unwrap_or(state["liked"] != true);
        self.ask(Map::from_iter([
            ("Name".to_owned(), json!("like")),
            ("On".to_owned(), json!(wanted)),
        ]))?;
        Ok(if wanted {
            "Added to Liked songs"
        } else {
            "Removed from Liked songs"
        }
        .to_owned())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::personal::tests::{helper, helper_that};
    use crate::config::Config;
    use std::sync::mpsc::Receiver;

    fn spotify_that(replies: &'static [(&str, u16, &str)]) -> (Spotify, Receiver<String>) {
        let (helper, heard) = helper_that(replies);
        let folder = std::env::temp_dir().join(format!("slate-spotify-{:p}", helper));
        let config = Arc::new(Config::at(folder).unwrap());
        config.install(vec![helper]);
        (Spotify::with(Web::new(config)), heard)
    }

    #[test]
    fn a_change_is_asked_of_the_mod_and_its_sentence_passed_on() {
        let (spotify, heard) = spotify_that(&[("play", 200, r#"{"Id":1,"Say":"Playing One"}"#)]);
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
        let (spotify, heard) = spotify_that(&[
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
        let (spotify, heard) = spotify_that(&[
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
    fn errors_and_an_older_app_are_told_apart() {
        let (spotify, _) = spotify_that(&[
            ("add", 200, r#"{"Error":"Spotify did not add it"}"#),
            ("queue", 404, ""),
        ]);
        assert_eq!(
            spotify.act(&json!({"act": "spotify.add"})),
            Err("Spotify did not add it".to_owned())
        );
        assert_eq!(
            spotify.act(&json!({"act": "spotify.queue"})),
            Err("Update Helper on the PC to do this".to_owned())
        );
        assert!(spotify.act(&json!({"act": "spotify.wipe"})).is_err());
    }

    #[test]
    fn a_song_is_liked_through_the_mod() {
        let (spotify, heard) = spotify_that(&[
            ("state", 200, r#"{"Api":3,"Title":"One","Liked":false}"#),
            ("like", 200, "{}"),
        ]);
        assert_eq!(spotify.like(None).unwrap(), "Added to Liked songs");
        assert_eq!(heard.recv().unwrap(), "GET /spotify-remote ");
        assert_eq!(
            heard.recv().unwrap(),
            r#"POST /spotify-request {"Name":"like","On":true}"#
        );
    }

    #[test]
    fn it_says_why_spotify_is_out_of_reach() {
        let (spotify, _) = spotify_that(&[("state", 200, "null")]);
        assert!(spotify.state().is_null());
        assert_eq!(
            spotify.missing(),
            json!({"why": "Helper does not reach Spotify"})
        );
        assert!(spotify.state().is_null());
        assert_eq!(
            spotify.missing(),
            json!({"why": "Helper is not running on the PC"})
        );
        let (folder, config) = helper("spotify-why");
        let switch =
            |id: &str, on: bool| config.update(|settings| settings.switch(id, on)).unwrap();
        let spotify = Spotify::with(Web::new(config.clone()));
        switch("helper", false);
        assert_eq!(spotify.missing()["why"], "Helper is off");
        assert_eq!(
            spotify.missing()["fix"],
            json!({"title": "Switch on", "act": "mods.on", "id": "helper"})
        );
        config.install(Vec::new());
        assert_eq!(
            spotify.missing()["why"],
            "Slate is not signed in to Spotify"
        );
        assert_eq!(spotify.missing()["fix"]["act"], "mods.show");
        switch("spotify", false);
        assert!(spotify.missing().is_null());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn with_the_mod_off_spotify_asks_for_its_own_sign_in() {
        let (folder, config) = helper("spotify-ask");
        config
            .update(|settings| settings.switch("helper", false))
            .unwrap();
        let spotify = Spotify::with(Web::new(config.clone()));
        for act in [
            "spotify.play",
            "spotify.like",
            "spotify.volume",
            "spotify.queue",
        ] {
            assert_eq!(
                spotify.act(&json!({"act": act, "value": 1})),
                Err("Sign in to Spotify in Slate on the PC, under Mods".to_owned()),
                "{act}"
            );
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
