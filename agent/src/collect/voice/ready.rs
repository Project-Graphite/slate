use crate::collect::personal::{Personal, keys};
use crate::collect::routines::Step;
use serde_json::{Value, json};
use std::sync::LazyLock;

pub struct Ready {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub say: &'static [&'static str],
    pub then: Vec<Step>,
    pub ask: bool,
}

const MUSIC: &str = "Music and sound";
const CALLS: &str = "Discord";
const APPS: &str = "Apps and the web";
const WINDOWS: &str = "Windows";
pub const PC: &str = "The PC";
const TIME: &str = "Time and notes";
const DEVICE: &str = "This device";

fn run(label: &str, run: Value) -> Step {
    Step {
        kind: "run".to_owned(),
        label: label.to_owned(),
        run,
        ..Step::default()
    }
}

fn tool(label: &str, what: &str) -> Step {
    Step {
        kind: "key".to_owned(),
        label: label.to_owned(),
        key: json!({"type": "tool", "what": what}),
        ..Step::default()
    }
}

impl Ready {
    fn asking(self) -> Self {
        Self { ask: true, ..self }
    }

    fn and(mut self, step: Step) -> Self {
        self.then.push(step);
        self
    }
}

pub struct Switch {
    pub id: String,
    pub name: String,
    pub say: Vec<String>,
    pub then: Step,
}

pub fn switches(personal: &[&'static Personal]) -> impl Iterator<Item = Switch> {
    keys(personal)
        .filter(|key| !key.say.is_empty())
        .flat_map(|key| {
            [(true, "on"), (false, "off")].map(|(on, word)| {
                let (said, name) = (&key.say, format!("{} {word}", key.title));
                Switch {
                    id: format!("{}-{word}", key.act),
                    say: vec![
                        format!("{said} {word}"),
                        format!("turn {word} the {said}"),
                        format!("turn the {said} {word}"),
                    ],
                    then: run(&name, json!({"act": key.act, "on": on})),
                    name,
                }
            })
        })
}

pub static READY: LazyLock<Vec<Ready>> = LazyLock::new(ready);

fn ready() -> Vec<Ready> {
    let one = |group, id, name, say, then| Ready {
        id,
        group,
        name,
        say,
        then: vec![then],
        ask: false,
    };
    let does =
        |group, id, name: &'static str, say, act: Value| one(group, id, name, say, run(name, act));
    vec![
        does(
            MUSIC,
            "play",
            "Play",
            &["play", "play music", "resume", "resume music", "continue"],
            json!({"act": "media.play"}),
        ),
        does(
            MUSIC,
            "pause",
            "Pause",
            &["pause", "pause music", "pause it", "stop music", "stop playing"],
            json!({"act": "media.pause"}),
        ),
        does(
            MUSIC,
            "next",
            "Next song",
            &["next", "next song", "next track", "skip", "skip this", "skip this song"],
            json!({"act": "media.next"}),
        ),
        does(
            MUSIC,
            "previous",
            "Previous song",
            &["previous", "previous song", "last song", "go back one song"],
            json!({"act": "media.previous"}),
        ),
        does(
            MUSIC,
            "like",
            "Like this song",
            &["like this", "like this song", "i like this song", "save this song"],
            json!({"act": "spotify.like", "value": true}),
        ),
        one(
            MUSIC,
            "volume",
            "Set the volume",
            &["volume {number}", "set volume to {number}", "turn volume to {number}"],
            run("Volume {number}%", json!({"act": "audio.volume", "value": "{number}"})),
        ),
        does(
            MUSIC,
            "louder",
            "Louder",
            &["louder", "volume up", "turn it up", "turn up the volume"],
            json!({"act": "audio.step", "by": 10}),
        ),
        does(
            MUSIC,
            "quieter",
            "Quieter",
            &["quieter", "volume down", "turn it down", "turn down the volume"],
            json!({"act": "audio.step", "by": -10}),
        ),
        does(
            MUSIC,
            "silent",
            "Mute the PC",
            &["mute", "mute sound", "mute the pc", "mute the computer", "silence"],
            json!({"act": "audio.mute", "on": true}),
        ),
        does(
            MUSIC,
            "sound",
            "Unmute the PC",
            &["unmute", "unmute sound", "unmute the pc", "sound on"],
            json!({"act": "audio.mute", "on": false}),
        ),
        does(
            CALLS,
            "mute",
            "Mute me",
            &["mute me", "mute my mic", "mute my microphone", "mic off"],
            json!({"act": "discord.mute", "value": true}),
        ),
        does(
            CALLS,
            "unmute",
            "Unmute me",
            &["unmute me", "unmute my mic", "unmute my microphone", "mic on"],
            json!({"act": "discord.mute", "value": false}),
        ),
        does(
            CALLS,
            "deafen",
            "Deafen me",
            &["deafen", "deafen me"],
            json!({"act": "discord.deafen", "value": true}),
        ),
        does(
            CALLS,
            "undeafen",
            "Hear the call again",
            &["undeafen", "undeafen me", "let me hear"],
            json!({"act": "discord.deafen", "value": false}),
        ),
        does(
            CALLS,
            "leave",
            "Leave the call",
            &["leave the call", "leave call", "hang up"],
            json!({"act": "discord.leave"}),
        ),
        one(
            APPS,
            "open",
            "Open an app",
            &["open {app}", "launch {app}", "start {app}"],
            run("Open {app}", json!({"act": "open", "app": "{app.id}"})),
        ),
        one(
            APPS,
            "game",
            "Start a game",
            &["play {game}", "launch {game}", "start {game}", "open {game}"],
            run("Start {game}", json!({"act": "game.launch", "game": "{game.id}"})),
        ),
        one(
            APPS,
            "routine",
            "Run one of your routines",
            &["run {routine}", "switch on {routine}", "apply {routine}"],
            run("{routine}", "{routine.id}".into()),
        ),
        one(
            APPS,
            "search",
            "Search the web",
            &["search for {text}", "search {text}", "google {text}", "look up {text}"],
            run(
                "Search for {text}",
                json!({"act": "link", "url": "https://www.google.com/search?q={text}"}),
            ),
        ),
        one(
            APPS,
            "youtube",
            "Search YouTube",
            &["search youtube for {text}", "youtube {text}", "find {text} on youtube"],
            run(
                "Search YouTube for {text}",
                json!({"act": "link", "url": "https://www.youtube.com/results?search_query={text}"}),
            ),
        ),
        does(
            APPS,
            "dictate",
            "Type what you say",
            &[
                "dictate",
                "start dictating",
                "start dictation",
                "start typing",
                "take dictation",
            ],
            json!({"act": "dictation.start"}),
        ),
        one(
            APPS,
            "type",
            "Type into the app in front",
            &["type {text}"],
            run("Type “{text}”", json!({"act": "input.text", "text": "{text}"})),
        ),
        does(
            WINDOWS,
            "minimise",
            "Minimise the window",
            &["minimise", "minimise this", "minimise window", "minimise this window"],
            json!({"act": "window.minimise"}),
        ),
        does(
            WINDOWS,
            "maximise",
            "Maximise the window",
            &["maximise", "maximise this", "maximise window", "maximise this window"],
            json!({"act": "window.maximise"}),
        ),
        does(
            WINDOWS,
            "close",
            "Close the window",
            &["close this", "close window", "close this window"],
            json!({"act": "window.close"}),
        ),
        does(
            WINDOWS,
            "left",
            "Window to the left half",
            &["window left", "snap left", "move this left"],
            json!({"act": "window.snap", "side": "left"}),
        ),
        does(
            WINDOWS,
            "right",
            "Window to the right half",
            &["window right", "snap right", "move this right"],
            json!({"act": "window.snap", "side": "right"}),
        ),
        does(
            WINDOWS,
            "across",
            "Window to the next screen",
            &["next screen", "other screen", "move this to the next screen", "move this to the other screen"],
            json!({"act": "window.move"}),
        ),
        does(
            WINDOWS,
            "desktop",
            "Show the desktop",
            &["show the desktop", "minimise everything", "hide everything"],
            json!({"act": "keys", "keys": "win+d"}),
        ),
        does(
            WINDOWS,
            "desktop-next",
            "Next desktop",
            &["next desktop"],
            json!({"act": "desktop.go", "to": "next"}),
        ),
        does(
            WINDOWS,
            "desktop-previous",
            "Previous desktop",
            &["previous desktop", "last desktop"],
            json!({"act": "desktop.go", "to": "previous"}),
        ),
        does(
            PC,
            "screenshot",
            "Take a screenshot",
            &["screenshot", "take a screenshot"],
            json!({"act": "capture.screenshot"}),
        ),
        does(
            PC,
            "clip",
            "Save a clip",
            &["clip that", "clip this", "clip it", "save a clip", "save that clip"],
            json!({"act": "capture.clip"}),
        ),
        does(
            PC,
            "record",
            "Start recording",
            &["start recording", "record the screen"],
            json!({"act": "capture.record", "value": true}),
        ),
        does(
            PC,
            "record-stop",
            "Stop recording",
            &["stop recording"],
            json!({"act": "capture.record", "value": false}),
        ),
        one(
            PC,
            "brightness",
            "Set the brightness",
            &["brightness {number}", "set brightness to {number}"],
            run("Brightness {number}%", json!({"act": "monitor.brightness", "value": "{number}"})),
        ),
        does(
            PC,
            "brighter",
            "Brighter",
            &["brighter", "brightness up"],
            json!({"act": "monitor.brightness", "step": 15}),
        ),
        does(
            PC,
            "dimmer",
            "Dimmer",
            &["dimmer", "brightness down"],
            json!({"act": "monitor.brightness", "step": -15}),
        ),
        does(
            PC,
            "lock",
            "Lock the PC",
            &["lock", "lock the pc", "lock the computer", "lock my computer"],
            json!({"act": "system", "what": "lock"}),
        ),
        does(
            PC,
            "dark",
            "Displays off",
            &["displays off", "monitors off", "turn off the displays", "turn off the monitors", "turn the monitors off"],
            json!({"act": "system", "what": "displays-off"}),
        ),
        does(
            PC,
            "sleep",
            "Put the PC to sleep",
            &["go to sleep", "sleep", "put the pc to sleep", "put the computer to sleep"],
            json!({"act": "system", "what": "sleep"}),
        )
        .asking(),
        one(
            PC,
            "sleep-in",
            "Put the PC to sleep later",
            &["sleep in {time}", "go to sleep in {time}"],
            run("The PC sleeps in {time.words}", json!({"act": "power.plan", "what": "sleep", "after": "{time}"})),
        ),
        does(
            PC,
            "restart",
            "Restart the PC",
            &["restart the pc", "restart the computer", "reboot"],
            json!({"act": "system", "what": "restart"}),
        )
        .asking(),
        does(
            PC,
            "shutdown",
            "Shut down the PC",
            &["shut down", "shut down the pc", "shut down the computer", "turn off the pc", "turn off the computer"],
            json!({"act": "system", "what": "shutdown"}),
        )
        .asking(),
        does(
            PC,
            "stay",
            "Cancel sleep or shut down",
            &["cancel the shutdown", "cancel shut down", "cancel sleep", "do not shut down"],
            json!({"act": "power.cancel"}),
        ),
        one(
            TIME,
            "timer",
            "Start a timer",
            &["timer {time}", "set a timer for {time}", "start a timer for {time}", "{time} timer", "set a {time} timer", "start a {time} timer"],
            run(
                "Timer for {time.words}",
                json!({"act": "pad.timer.start", "id": "{timer}", "name": "", "millis": "{time.ms}"}),
            ),
        ),
        one(
            TIME,
            "remind",
            "Remind me",
            &["remind me to {text} in {time}", "remind me in {time} to {text}"],
            run(
                "In {time.words}: {text}",
                json!({"act": "pad.timer.start", "id": "{timer}", "name": "{text}", "millis": "{time.ms}"}),
            ),
        ),
        one(
            TIME,
            "alarm",
            "Set an alarm",
            &["alarm for {clock}", "set an alarm for {clock}", "wake me at {clock}", "wake me up at {clock}"],
            run(
                "Alarm at {clock}",
                json!({"act": "pad.alarm.save", "id": "voice {clock}", "hour": "{clock.hour}", "minute": "{clock.minute}"}),
            ),
        ),
        does(
            TIME,
            "pomodoro",
            "Start or pause the pomodoro",
            &["pomodoro", "start a pomodoro", "pause the pomodoro"],
            json!({"act": "pad.pomodoro.toggle"}),
        ),
        does(
            TIME,
            "water",
            "Count a glass of water",
            &["i drank water", "add a glass of water", "glass of water"],
            json!({"act": "pad.water.drink"}),
        ),
        one(
            TIME,
            "note",
            "Write something down",
            &["note {text}", "take a note {text}", "write down {text}"],
            run(
                "Voice notes",
                json!({"act": "pad.note.save", "id": "voice", "name": "Voice notes", "checklist": true}),
            ),
        )
        .and(run(
            "Note “{text}”",
            json!({"act": "pad.note.item.add", "id": "voice", "item": "{new}", "text": "{text}"}),
        )),
        one(
            DEVICE,
            "page",
            "Show a page",
            &["show {page}", "go to {page}", "open {page}", "{page} page", "show the {page} page"],
            Step {
                kind: "page".to_owned(),
                label: "{page}".to_owned(),
                page: "{page.id}".to_owned(),
                ..Step::default()
            },
        ),
        one(
            DEVICE,
            "screen-off",
            "Screen of this device off",
            &["screen off", "turn off the screen", "turn the screen off", "tablet off", "turn off the tablet"],
            tool("Screen off", "dark"),
        ),
        one(
            DEVICE,
            "trackpad",
            "Show the trackpad",
            &["trackpad", "show the trackpad", "open the trackpad"],
            tool("Trackpad", "trackpad"),
        ),
        does(
            DEVICE,
            "see",
            "Say what the camera sees",
            &["what do you see", "what is this", "look at this"],
            json!({"act": "senses.see"}),
        ),
        one(
            DEVICE,
            "keyboard",
            "Show the keyboard",
            &["keyboard", "show the keyboard", "open the keyboard"],
            tool("Keyboard", "typing"),
        ),
        one(
            DEVICE,
            "timers",
            "Show the timers",
            &["show timers", "show my timers", "open timers"],
            tool("Timers", "timers"),
        ),
        one(
            DEVICE,
            "help",
            "Show what you can say",
            &["help", "what can i say", "what can you do", "show the commands", "voice commands"],
            tool("Voice commands", "voice.list"),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::phrases::{Lists, Named, Understood, check, fill, slots, understand};
    use super::*;
    use std::collections::{BTreeSet, HashMap};

    fn heard(text: &str) -> Option<&'static str> {
        let lists: Lists = HashMap::from([
            (
                "app",
                ["Discord", "Spotify", "Settings", "Google Chrome"]
                    .map(|name| Named::new(name.into(), name))
                    .to_vec(),
            ),
            (
                "page",
                ["Home", "Deck", "Agents", "Screen", "System"]
                    .map(|name| Named::new(name.into(), name))
                    .to_vec(),
            ),
            ("game", vec![Named::new("g".into(), "Rocket League")]),
            ("routine", vec![Named::new(json!({"act": "x"}), "Focus")]),
        ]);
        let says = READY
            .iter()
            .map(|one| one.say.iter().map(|say| (*say).to_owned()).collect())
            .collect::<Vec<Vec<_>>>();
        match understand(&[text.to_owned()], &says, &lists) {
            Understood::Sure(heard) => Some(READY[heard.at].id),
            Understood::Unsure(_) => None,
        }
    }

    #[test]
    fn every_ready_phrase_starts_its_own_command() {
        let mut ids = BTreeSet::new();
        for one in READY.iter() {
            assert!(ids.insert(one.id), "{} is there twice", one.id);
            for say in one.say {
                check(say).unwrap();
                let said = [
                    ("{number}", "40"),
                    ("{time}", "20 minutes"),
                    ("{clock}", "7:30"),
                    ("{text}", "buy milk"),
                    ("{app}", "chrome"),
                    ("{page}", "agents"),
                    ("{game}", "rocket league"),
                    ("{routine}", "focus"),
                ]
                .iter()
                .fold((*say).to_owned(), |said, (slot, word)| {
                    said.replace(slot, word)
                });
                assert_eq!(heard(&said), Some(one.id), "“{said}”");
            }
        }
    }

    #[test]
    fn what_sounds_nearly_the_same_is_kept_apart() {
        for (text, wanted) in [
            ("mute", "silent"),
            ("mute me", "mute"),
            ("unmute", "sound"),
            ("unmute me", "unmute"),
            ("next", "next"),
            ("next screen", "across"),
            ("next desktop", "desktop-next"),
            ("screen off", "screen-off"),
            ("show screen", "page"),
            ("displays off", "dark"),
            ("sleep", "sleep"),
            ("sleep in half an hour", "sleep-in"),
            ("play", "play"),
            ("play rocket league", "game"),
            ("start recording", "record"),
            ("open deck", "page"),
            ("open discord", "open"),
        ] {
            assert_eq!(heard(text), Some(wanted), "“{text}”");
        }
    }

    #[test]
    fn every_slot_a_command_uses_is_in_each_of_its_phrases() {
        for one in READY.iter() {
            let text = json!(one.then).to_string();
            for say in one.say {
                let mut left = text.clone();
                for slot in slots(say) {
                    left = left
                        .replace(&format!("{{{slot}}}"), "")
                        .replace(&format!("{{{slot}."), "");
                }
                for free in ["{timer}", "{new}"] {
                    left = left.replace(free, "");
                }
                let unknown = super::super::phrases::SLOTS
                    .iter()
                    .find(|(slot, _)| left.contains(&format!("{{{slot}")));
                assert!(unknown.is_none(), "“{say}” of {} lacks {unknown:?}", one.id);
            }
        }
    }

    #[test]
    fn only_what_ends_the_session_asks_first() {
        let asking = READY
            .iter()
            .filter(|one| one.ask)
            .map(|one| one.id)
            .collect::<Vec<_>>();
        assert_eq!(asking, ["sleep", "restart", "shutdown"]);
        let search = READY.iter().find(|one| one.id == "search").unwrap();
        let slots = serde_json::Map::from_iter([("text".to_owned(), json!("a&b"))]);
        assert_eq!(
            fill(&search.then[0].run, &slots, true)["url"],
            "https://www.google.com/search?q=a%26b"
        );
    }
}
