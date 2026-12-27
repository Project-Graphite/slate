use super::front;
use super::media::{Media, Shown};
use super::openwindows::{program_path, screen_of, screens, title};
use super::routines::ask;
use crate::registry::Registry;
use crate::{apps, keys};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

const USUAL: i64 = 10;

struct Skip {
    keys: &'static str,
    times: usize,
    seconds: i64,
}

struct Player {
    name: &'static str,
    programs: &'static [&'static str],
    site: bool,
    play: &'static str,
    back: Skip,
    forward: Skip,
    subtitles: Option<&'static str>,
    next: Option<&'static str>,
}

const fn skip(keys: &'static str, times: usize, seconds: i64) -> Skip {
    Skip {
        keys,
        times,
        seconds,
    }
}

const BROWSERS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
];

const PLAYERS: [Player; 11] = [
    Player {
        name: "YouTube",
        programs: BROWSERS,
        site: true,
        play: "k",
        back: skip("j", 1, 10),
        forward: skip("l", 1, 10),
        subtitles: Some("c"),
        next: Some("shift+n"),
    },
    Player {
        name: "Netflix",
        programs: BROWSERS,
        site: true,
        play: "space",
        back: skip("left", 1, 10),
        forward: skip("right", 1, 10),
        subtitles: None,
        next: None,
    },
    Player {
        name: "Prime Video",
        programs: BROWSERS,
        site: true,
        play: "space",
        back: skip("left", 1, 10),
        forward: skip("right", 1, 10),
        subtitles: Some("c"),
        next: None,
    },
    Player {
        name: "Disney+",
        programs: BROWSERS,
        site: true,
        play: "space",
        back: skip("left", 1, 10),
        forward: skip("right", 1, 10),
        subtitles: Some("c"),
        next: Some("shift+n"),
    },
    Player {
        name: "VLC",
        programs: &["vlc.exe"],
        site: false,
        play: "space",
        back: skip("alt+left", 1, 10),
        forward: skip("alt+right", 1, 10),
        subtitles: Some("shift+v"),
        next: Some("n"),
    },
    Player {
        name: "mpv",
        programs: &["mpv.exe"],
        site: false,
        play: "space",
        back: skip("left", 2, 10),
        forward: skip("right", 2, 10),
        subtitles: Some("v"),
        next: Some("enter"),
    },
    Player {
        name: "MPC-HC",
        programs: &["mpc-hc64.exe", "mpc-hc.exe"],
        site: false,
        play: "space",
        back: skip("left", 2, 10),
        forward: skip("right", 2, 10),
        subtitles: Some("w"),
        next: Some("ctrl+pagedown"),
    },
    Player {
        name: "Kodi",
        programs: &["kodi.exe"],
        site: false,
        play: "space",
        back: skip("left", 1, 10),
        forward: skip("right", 1, 10),
        subtitles: Some("t"),
        next: Some("pageup"),
    },
    Player {
        name: "Plex",
        programs: &["plex.exe"],
        site: false,
        play: "p",
        back: skip("left", 1, 10),
        forward: skip("right", 1, 10),
        subtitles: None,
        next: Some("end"),
    },
    Player {
        name: "Plex HTPC",
        programs: &["plex htpc.exe"],
        site: false,
        play: "p",
        back: skip("left", 1, 10),
        forward: skip("right", 1, 10),
        subtitles: Some("s"),
        next: Some("end"),
    },
    Player {
        name: "Media Player",
        programs: &["microsoft.media.player.exe"],
        site: false,
        play: "ctrl+p",
        back: skip("ctrl+left", 1, 10),
        forward: skip("ctrl+right", 1, 30),
        subtitles: None,
        next: Some("ctrl+f"),
    },
];

fn site(title: &str) -> Option<&'static str> {
    let parts = [" - ", " \u{2013} ", " \u{2014} ", " | "]
        .iter()
        .fold(title.to_owned(), |text, gap| text.replace(gap, "\n"));
    parts.lines().rev().find_map(|part| {
        PLAYERS
            .iter()
            .filter(|player| player.site)
            .map(|player| player.name)
            .find(|name| {
                part == *name || part.starts_with("Prime Video: ") && *name == "Prime Video"
            })
    })
}

fn player(program: &str, title: &str) -> Option<&'static Player> {
    PLAYERS.iter().find(|player| {
        player.programs.contains(&program) && (!player.site || site(title) == Some(player.name))
    })
}

struct Front {
    app: String,
    full: bool,
    screen: usize,
    player: Option<&'static Player>,
    session: Option<Shown>,
}

#[derive(Default)]
struct Film {
    media: Media,
}

impl Film {
    fn front(&self) -> Option<Front> {
        let window = unsafe { GetForegroundWindow() };
        let path = program_path(window)?;
        let program = front::file_name(&path);
        Some(Front {
            app: apps::title(&path),
            full: front::full_screen(window),
            screen: screen_of(&screens(), window) + 1,
            player: player(&program, &title(window)),
            session: self.media.of(&program),
        })
    }

    fn shown(&self) -> Option<Front> {
        self.front().filter(Front::shows).or_else(|| {
            let session = self.media.current()?;
            Some(Front {
                app: session.app.clone(),
                full: false,
                screen: 0,
                player: None,
                session: Some(session),
            })
        })
    }

    fn act(&self, message: &Value) -> Result<Value, String> {
        let front = self.shown().ok_or("Nothing is playing on the PC")?;
        match message["act"].as_str().unwrap_or_default() {
            "film.press" => front.press(message["what"].as_str().unwrap_or_default()),
            "film.sleep" => {
                let left = front
                    .left()
                    .ok_or_else(|| format!("{} does not say how long this lasts", front.name()))?;
                ask(&json!({"act": "sleeptimer.start", "minutes": (left / 60_000 + 1).min(480)}))
            }
            other => Err(format!("unknown action {other}")),
        }
    }
}

fn press(keys: &str, times: usize) -> Result<Value, String> {
    for _ in 0..times {
        keys::press(keys)?;
    }
    Ok(Value::Null)
}

impl Front {
    fn shows(&self) -> bool {
        self.player.is_some() || self.session.is_some()
    }

    fn name(&self) -> &str {
        self.player.map_or(self.app.as_str(), |player| player.name)
    }

    fn left(&self) -> Option<i64> {
        self.session
            .as_ref()
            .map(|session| session.length - session.position)
            .filter(|left| *left > 0)
    }

    fn seeks(&self) -> bool {
        self.session.as_ref().is_some_and(|session| session.seeks)
    }

    fn state(&self) -> Value {
        let steps = |pick: fn(&Player) -> i64| {
            self.player
                .map(pick)
                .or_else(|| self.seeks().then_some(USUAL))
        };
        json!({
            "app": self.name(),
            "full": self.full,
            "screen": self.screen,
            "playing": self.session.as_ref().map(|session| session.playing),
            "title": self.session.as_ref().map_or("", |session| session.title.as_str()),
            "back": steps(|player| player.back.seconds),
            "forward": steps(|player| player.forward.seconds),
            "subtitles": self.player.is_some_and(|player| player.subtitles.is_some()),
            "next": self.player.is_some_and(|player| player.next.is_some())
                || self.session.as_ref().is_some_and(|session| session.nexts),
            "timed": self.left().is_some(),
        })
    }

    fn press(&self, what: &str) -> Result<Value, String> {
        let missing = |what: &str| format!("{} has no key for {what}", self.name());
        let media = |act: &str, value: Value| {
            let player = self.session.as_ref().map(|session| &session.id);
            ask(&json!({"act": act, "player": player, "value": value})).map(|_| Value::Null)
        };
        let skip = |pick: fn(&Player) -> &Skip, by: i64| match (self.player, &self.session) {
            (Some(player), _) => press(pick(player).keys, pick(player).times),
            (None, Some(session)) if session.seeks => {
                let to = (session.position + by * 1_000).clamp(0, session.length.max(0));
                media("media.seek", to.into())
            }
            _ => Err(missing("jumping")),
        };
        match what {
            "play" => match (&self.session, self.player) {
                (Some(_), _) => media("media.toggle", Value::Null),
                (None, Some(player)) => press(player.play, 1),
                (None, None) => Err(missing("play and pause")),
            },
            "back" => skip(|player| &player.back, -USUAL),
            "forward" => skip(|player| &player.forward, USUAL),
            "subtitles" => match self.player.and_then(|player| player.subtitles) {
                Some(keys) => press(keys, 1),
                None => Err(missing("subtitles")),
            },
            "next" => match (self.player.and_then(|player| player.next), &self.session) {
                (Some(keys), _) => press(keys, 1),
                (None, Some(session)) if session.nexts => media("media.next", Value::Null),
                _ => Err(missing("the next one")),
            },
            other => Err(format!("There is no film key called “{other}”")),
        }
    }
}

pub fn register(registry: &mut Registry) {
    let film = Arc::<Film>::default();
    let reading = film.clone();
    registry.topic("film", move |hub| {
        hub.collect("film", Duration::from_secs(1), move || {
            Some(reading.shown().map_or(Value::Null, |front| front.state()))
        })
    });
    registry.family("film", &["film"], move |message| film.act(message));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(program: &str, title: &str) -> Option<&'static str> {
        player(program, title).map(|player| player.name)
    }

    #[test]
    fn the_player_in_front_is_known_by_its_program_or_by_the_site_in_its_title() {
        for (program, title, wanted) in [
            (
                "chrome.exe",
                "(3) A cat - YouTube - Google Chrome",
                Some("YouTube"),
            ),
            (
                "firefox.exe",
                "A cat - YouTube \u{2014} Mozilla Firefox",
                Some("YouTube"),
            ),
            (
                "msedge.exe",
                "Netflix - Personal - Microsoft\u{200b} Edge",
                Some("Netflix"),
            ),
            (
                "msedge.exe",
                "Prime Video: The Island - Microsoft Edge",
                Some("Prime Video"),
            ),
            ("brave.exe", "The Island | Disney+ - Brave", Some("Disney+")),
            (
                "chrome.exe",
                "Why Netflix - Netflix - YouTube - Google Chrome",
                Some("YouTube"),
            ),
            ("chrome.exe", "YouTube Music - Google Chrome", None),
            ("chrome.exe", "How to edit for YouTube - Notes", None),
            ("chrome.exe", "YouTube: a history - Google Chrome", None),
            ("vlc.exe", "Netflix.mkv - VLC media player", Some("VLC")),
            ("doom.exe", "A cat - YouTube", None),
        ] {
            assert_eq!(name(program, title), wanted, "{title}");
        }
    }

    #[test]
    fn every_key_of_a_player_can_be_pressed() {
        for player in &PLAYERS {
            let all = [player.play, player.back.keys, player.forward.keys]
                .into_iter()
                .chain(player.subtitles)
                .chain(player.next);
            for keys in all {
                assert!(
                    keys::strokes(keys, true, true).is_ok(),
                    "{} {keys}",
                    player.name
                );
            }
        }
    }

    fn front(player: Option<&'static Player>, session: Option<Shown>) -> Front {
        Front {
            app: "Some player".to_owned(),
            full: true,
            screen: 1,
            player,
            session,
        }
    }

    fn session() -> Shown {
        Shown {
            id: "Some".to_owned(),
            app: "Some".to_owned(),
            title: "The Island".to_owned(),
            playing: true,
            position: 60_000,
            length: 600_000,
            seeks: true,
            nexts: false,
        }
    }

    #[test]
    fn only_what_works_in_the_player_in_front_is_offered() {
        let netflix = front(player("chrome.exe", "Netflix - Google Chrome"), None).state();
        assert_eq!(
            (
                &netflix["app"],
                &netflix["back"],
                &netflix["subtitles"],
                &netflix["next"]
            ),
            (&json!("Netflix"), &json!(10), &json!(false), &json!(false))
        );
        assert_eq!(netflix["playing"], Value::Null);
        let unknown = front(None, Some(session())).state();
        assert_eq!(
            (&unknown["app"], &unknown["back"], &unknown["timed"]),
            (&json!("Some player"), &json!(10), &json!(true))
        );
        let still = Shown {
            seeks: false,
            length: 0,
            ..session()
        };
        let live = front(None, Some(still));
        assert_eq!(live.state()["back"], Value::Null);
        assert_eq!(live.state()["timed"], false);
        assert!(live.press("back").is_err());
        assert!(live.press("subtitles").is_err());
        assert!(!front(None, None).shows());
    }

    #[test]
    #[ignore = "reads the window in front on this PC"]
    fn show_the_film_in_front() {
        println!(
            "{:#}",
            Film::default()
                .shown()
                .map_or(Value::Null, |front| front.state())
        );
    }
}
