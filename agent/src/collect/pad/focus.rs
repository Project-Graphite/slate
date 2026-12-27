use super::Book;
use super::state::{Music, Quiet};
use crate::actions::Actions;
use crate::collect::discord;
use crate::overlay::{self, Tone};
use crate::wait::until;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const WATCH: Duration = Duration::from_secs(5);
const AGAIN: Duration = Duration::from_secs(60);
const STARTS: Duration = Duration::from_secs(8);
const MOST_WAITING: usize = 50;
const MOST_TOLD: usize = 6;

trait Around {
    fn hears(&self) -> Option<bool>;
    fn deafened(&self) -> Result<Option<bool>, String>;
    fn deafen(&self, on: bool) -> Result<(), String>;
    fn playing(&self) -> Vec<String>;
    fn play(&self, music: &Music) -> Result<(), String>;
    fn pause(&self, player: &str) -> Result<(), String>;
}

struct ThisPc<'a>(&'a Actions);

impl ThisPc<'_> {
    fn ask(&self, message: Value) -> Result<(), String> {
        self.0.run(&message, &mut Default::default()).map(drop)
    }
}

impl Around for ThisPc<'_> {
    fn hears(&self) -> Option<bool> {
        self.0.discord.deafened().map(|deafened| !deafened)
    }

    fn deafened(&self) -> Result<Option<bool>, String> {
        if discord::set_up().is_none() || !self.0.allows("discord") {
            return Ok(None);
        }
        self.0.discord.asked_deafened().map(Some)
    }

    fn deafen(&self, on: bool) -> Result<(), String> {
        self.ask(json!({"act": "discord.deafen", "value": on}))
    }

    fn playing(&self) -> Vec<String> {
        self.0.media.playing()
    }

    fn play(&self, music: &Music) -> Result<(), String> {
        let mut message = music.with.clone();
        message.insert("act".to_owned(), music.act.clone().into());
        self.ask(Value::Object(message))
    }

    fn pause(&self, player: &str) -> Result<(), String> {
        self.ask(json!({"act": "media.pause", "player": player}))
    }
}

fn begin(quiet: &mut Quiet, around: &impl Around, patience: Duration) {
    quiet.on = true;
    quiet.why.clear();
    let mut trouble = |what: &str, why: String| drop(quiet.why.insert(what.to_owned(), why));
    if quiet.discord {
        match around.deafened() {
            Ok(Some(false)) => match around.deafen(true) {
                Ok(()) => quiet.deafened = true,
                Err(why) => trouble("discord", why),
            },
            Ok(_) => {}
            Err(why) => trouble("discord", why),
        }
    }
    let Some(music) = &quiet.music else {
        return;
    };
    let before = around.playing();
    if let Err(why) = around.play(music) {
        return trouble("music", why);
    }
    let started = RefCell::new(None);
    if before.is_empty() {
        until(patience, || {
            *started.borrow_mut() = around.playing().into_iter().next();
            started.borrow().is_some()
        });
    }
    quiet.started = started.into_inner();
}

fn follow(quiet: &mut Quiet, around: &impl Around) {
    quiet.deafened &= around.hears() != Some(true);
    if let Some(player) = &quiet.started
        && !around.playing().contains(player)
    {
        quiet.started = None;
    }
}

fn put_back(quiet: &mut Quiet, around: &impl Around) {
    quiet.on = false;
    if let Some(player) = quiet.started.take()
        && around.playing().contains(&player)
        && let Err(why) = around.pause(&player)
    {
        crate::log::write(&format!("focus: {why}"));
    }
    if quiet.deafened {
        quiet.deafened = match around.deafened() {
            Ok(Some(true)) => around.deafen(false).is_err(),
            Ok(_) => false,
            Err(_) => true,
        };
    }
}

fn step(wanted: bool, was: &Quiet, around: &impl Around, patience: Duration) -> Quiet {
    let mut now = was.clone();
    match (wanted, was.on) {
        (true, false) => begin(&mut now, around, patience),
        (true, true) => follow(&mut now, around),
        (false, _) => put_back(&mut now, around),
    }
    now
}

fn summary(waited: &[String]) -> String {
    let lines = waited
        .iter()
        .take(MOST_TOLD)
        .map(|text| text.replace('\n', ", "));
    let more = waited.len().saturating_sub(MOST_TOLD);
    std::iter::once("While you focused".to_owned())
        .chain(lines)
        .chain((more > 0).then(|| format!("And {more} more")))
        .collect::<Vec<_>>()
        .join("\n")
}

impl Quiet {
    pub fn keep(&mut self, text: &str) -> bool {
        if self.on && !self.waited.iter().any(|known| known == text) {
            self.waited.push(text.to_owned());
            let extra = self.waited.len().saturating_sub(MOST_WAITING);
            self.waited.drain(..extra);
        }
        self.on
    }
}

pub fn run(book: &Book, actions: &Arc<Actions>) -> ! {
    loop {
        let (wanted, was) = {
            let pad = book.pad.lock().unwrap();
            (
                pad.pomodoro.quiet() && book.config.allows("timers"),
                pad.quiet.clone(),
            )
        };
        let rests = !wanted && !was.on && !was.deafened;
        if rests {
            thread::park();
            continue;
        }
        let now = step(wanted, &was, &ThisPc(actions), STARTS);
        if now != was {
            let told = book.change(|pad| {
                pad.quiet = Quiet {
                    discord: pad.quiet.discord,
                    music: pad.quiet.music.take(),
                    waited: std::mem::take(&mut pad.quiet.waited),
                    ..now.clone()
                };
                Ok(if now.on {
                    Vec::new()
                } else {
                    std::mem::take(&mut pad.quiet.waited)
                })
            });
            match told {
                Ok(waited) if !waited.is_empty() => overlay::tell(Tone::News, &summary(&waited)),
                Ok(_) => {}
                Err(why) => crate::log::write(&format!("focus: {why}")),
            }
            book.publish();
        }
        thread::park_timeout(if wanted { WATCH } else { AGAIN });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        deafened: RefCell<Option<Result<bool, String>>>,
        playing: RefCell<Vec<String>>,
        done: RefCell<Vec<String>>,
    }

    impl Fake {
        fn with(deafened: Option<Result<bool, String>>) -> Self {
            Self {
                deafened: RefCell::new(deafened),
                ..Self::default()
            }
        }

        fn hand(&self, deafened: bool) {
            *self.deafened.borrow_mut() = Some(Ok(deafened));
        }
    }

    impl Around for Fake {
        fn hears(&self) -> Option<bool> {
            Some(!self.deafened.borrow().clone()?.ok()?)
        }

        fn deafened(&self) -> Result<Option<bool>, String> {
            self.deafened.borrow().clone().transpose()
        }

        fn deafen(&self, on: bool) -> Result<(), String> {
            self.done.borrow_mut().push(format!("deafen {on}"));
            self.hand(on);
            Ok(())
        }

        fn playing(&self) -> Vec<String> {
            self.playing.borrow().clone()
        }

        fn play(&self, music: &Music) -> Result<(), String> {
            self.done.borrow_mut().push(format!("play {}", music.title));
            self.playing.borrow_mut().push("Spotify".to_owned());
            Ok(())
        }

        fn pause(&self, player: &str) -> Result<(), String> {
            self.done.borrow_mut().push(format!("pause {player}"));
            self.playing.borrow_mut().retain(|one| one != player);
            Ok(())
        }
    }

    fn chosen() -> Quiet {
        Quiet {
            music: Some(Music {
                title: "Deep work".to_owned(),
                act: "spotify.play".to_owned(),
                with: Default::default(),
            }),
            ..Quiet::default()
        }
    }

    fn go(wanted: bool, was: &Quiet, around: &Fake) -> Quiet {
        step(wanted, was, around, Duration::ZERO)
    }

    #[test]
    fn what_a_focus_changed_goes_back_at_its_end() {
        let pc = Fake::with(Some(Ok(false)));
        let on = go(true, &chosen(), &pc);
        assert!(on.on && on.deafened);
        assert_eq!(on.started.as_deref(), Some("Spotify"));
        assert_eq!(go(true, &on, &pc), on);
        let off = go(false, &on, &pc);
        assert_eq!(off, chosen());
        assert_eq!(
            *pc.done.borrow(),
            [
                "deafen true",
                "play Deep work",
                "pause Spotify",
                "deafen false"
            ]
        );
    }

    #[test]
    fn what_was_so_before_or_was_changed_by_hand_stays() {
        let pc = Fake::with(Some(Ok(true)));
        pc.playing.borrow_mut().push("Chrome".to_owned());
        let on = go(true, &chosen(), &pc);
        assert!(!on.deafened && on.started.is_none());
        go(false, &on, &pc);
        assert_eq!(*pc.done.borrow(), ["play Deep work"]);

        let pc = Fake::with(Some(Ok(false)));
        let on = go(true, &chosen(), &pc);
        pc.hand(false);
        pc.playing.borrow_mut().clear();
        let left = go(true, &on, &pc);
        assert!(!left.deafened && left.started.is_none());
        pc.hand(true);
        pc.playing.borrow_mut().push("Spotify".to_owned());
        go(false, &left, &pc);
        assert_eq!(*pc.done.borrow(), ["deafen true", "play Deep work"]);
    }

    #[test]
    fn a_discord_that_is_away_is_put_back_when_it_returns() {
        let pc = Fake::with(Some(Ok(false)));
        let on = go(true, &Quiet::default(), &pc);
        *pc.deafened.borrow_mut() = Some(Err("Discord is not running".to_owned()));
        let waiting = go(false, &on, &pc);
        assert!(!waiting.on && waiting.deafened);
        pc.hand(true);
        assert!(!go(false, &waiting, &pc).deafened);
        assert_eq!(*pc.done.borrow(), ["deafen true", "deafen false"]);
    }

    #[test]
    fn a_discord_that_refuses_says_why_and_one_that_is_not_used_says_nothing() {
        let pc = Fake::with(Some(Err("Discord is not running".to_owned())));
        let on = go(true, &Quiet::default(), &pc);
        assert_eq!(on.why["discord"], "Discord is not running");
        assert!(!on.deafened);
        let on = go(true, &Quiet::default(), &Fake::with(None));
        assert!(on.on && on.why.is_empty());
        let off = Quiet {
            discord: false,
            ..Quiet::default()
        };
        let pc = Fake::with(Some(Ok(false)));
        go(true, &off, &pc);
        assert!(pc.done.borrow().is_empty());
    }

    #[test]
    fn messages_wait_only_during_a_focus_and_are_told_once() {
        let mut quiet = Quiet::default();
        assert!(!quiet.keep("Too early"));
        quiet.on = true;
        assert!(quiet.keep("Setup.exe is ready") && quiet.keep("Setup.exe is ready"));
        assert_eq!(quiet.waited, ["Setup.exe is ready"]);
        assert_eq!(
            summary(&["Mail\nAnna".to_owned(), "Done".to_owned()]),
            "While you focused\nMail, Anna\nDone"
        );
        let many = (0..9).map(|at| at.to_string()).collect::<Vec<_>>();
        assert!(summary(&many).ends_with("\n5\nAnd 3 more"));
    }
}
