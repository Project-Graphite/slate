use crate::collect::routines::{Condition, Rule, Step};
use serde_json::{Value, json};

pub const PREFIX: &str = "senses.";

pub struct Automation {
    pub id: &'static str,
    pub group: &'static str,
    pub about: &'static str,
    pub rule: Rule,
}

const PRESENCE: &str = "When you sit down or leave";
const HEALTH: &str = "Looking after you";
const HAND: &str = "Hands in the air";
const DESK: &str = "Knocks and touches";
const SOUND: &str = "What it hears";
const LIGHT: &str = "Light in the room";
const GUARD: &str = "Keeping watch";

fn when(kind: &str) -> Condition {
    Condition {
        kind: kind.to_owned(),
        ..Condition::default()
    }
}

fn sense(name: &str) -> Condition {
    Condition {
        name: name.to_owned(),
        ..when("sense")
    }
}

fn state(name: &str) -> Condition {
    Condition {
        name: name.to_owned(),
        ..when("state")
    }
}

fn minutes(kind: &str, value: f64) -> Condition {
    Condition {
        value: Some(value),
        ..when(kind)
    }
}

fn during(arg: &str) -> Condition {
    Condition {
        arg: arg.to_owned(),
        ..when("time")
    }
}

fn not(condition: Condition) -> Condition {
    Condition {
        not: true,
        ..condition
    }
}

fn all(of: Vec<Condition>) -> Condition {
    Condition { of, ..when("all") }
}

fn any(of: Vec<Condition>) -> Condition {
    Condition { of, ..when("any") }
}

fn run(label: &str, run: Value) -> Step {
    Step {
        kind: "run".to_owned(),
        label: label.to_owned(),
        run,
        ..Step::default()
    }
}

fn step(kind: &str) -> Step {
    Step {
        kind: kind.to_owned(),
        ..Step::default()
    }
}

fn said(kind: &str, text: &str, level: &str) -> Step {
    Step {
        text: text.to_owned(),
        level: level.to_owned(),
        ..step(kind)
    }
}

fn alarm(text: &str) -> Vec<Step> {
    vec![said("notify", text, ""), said("message", text, "urgent")]
}

fn pause(by: &str) -> Step {
    run(
        "pause what plays",
        json!({"act": "senses.pause", "by": by, "on": true}),
    )
}

fn stop() -> Step {
    run(
        "pause what plays",
        json!({"act": "senses.pause", "on": true}),
    )
}

fn resume(by: &str) -> Step {
    run(
        "play it again",
        json!({"act": "senses.pause", "by": by, "on": false}),
    )
}

fn lights(on: bool) -> Step {
    run(
        if on { "lights on" } else { "lights off" },
        json!({"act": "senses.lights", "on": on}),
    )
}

fn hush(on: bool) -> Step {
    run(
        if on {
            "pause what plays and mute you in a call"
        } else {
            "play again and unmute you"
        },
        json!({"act": "senses.hush", "on": on}),
    )
}

fn awake(by: &str, on: bool) -> Step {
    run(
        if on {
            "keep the displays on"
        } else {
            "let the displays turn off"
        },
        json!({"act": "senses.awake", "by": by, "on": on}),
    )
}

fn speak(text: &str) -> Step {
    run(
        &format!("say “{text}”"),
        json!({"act": "senses.speak", "text": text}),
    )
}

fn displays_on() -> Step {
    run("displays on", json!({"act": "senses.displays"}))
}

fn displays_off() -> Step {
    run(
        "displays off",
        json!({"act": "system", "what": "displays-off"}),
    )
}

fn lock() -> Step {
    run("lock the PC", json!({"act": "system", "what": "lock"}))
}

fn wake() -> Step {
    run("wake the device", json!({"act": "senses.wake"}))
}

fn rest() -> Step {
    run("rest the device", json!({"act": "senses.rest"}))
}

fn photo(why: &str) -> Step {
    run("take a picture", json!({"act": "senses.photo", "why": why}))
}

fn one(
    group: &'static str,
    id: &'static str,
    name: &str,
    about: &'static str,
    when: Condition,
    then: Vec<Step>,
) -> Automation {
    Automation {
        id,
        group,
        about,
        rule: Rule {
            id: format!("{PREFIX}{id}"),
            name: name.to_owned(),
            on: false,
            when: Some(when),
            then,
            ..Rule::default()
        },
    }
}

impl Automation {
    fn after(mut self, after: Vec<Step>) -> Self {
        self.rule.after = after;
        self
    }

    fn hold(mut self, seconds: u64) -> Self {
        self.rule.hold = seconds;
        self
    }

    fn keep(mut self, seconds: u64) -> Self {
        self.rule.keep = Some(seconds);
        self
    }

    fn rest(mut self, minutes: u64) -> Self {
        self.rule.rest = minutes;
        self
    }
}

fn presence() -> Vec<Automation> {
    vec![
        one(
            PRESENCE,
            "sit",
            "Wake the desk when I sit down",
            "The displays and the device wake before you touch anything.",
            when("here"),
            vec![displays_on(), wake()],
        ),
        one(
            PRESENCE,
            "lights-on",
            "Lights on when I sit down",
            "Stagehand switches the case lights on, unless they already are.",
            when("here"),
            vec![lights(true)],
        ),
        one(
            PRESENCE,
            "briefing",
            "Brief me when I first sit down",
            "Once a day the device says the time, the weather, your next event and what waits for you.",
            all(vec![when("here"), when("newday")]),
            vec![run("read the briefing aloud", json!({"act": "senses.briefing"}))],
        ),
        one(
            PRESENCE,
            "missed",
            "Tell me what I missed",
            "After ten minutes away, the device shows what is new since you left.",
            minutes("gone", 10.0),
            vec![run("remember how things are", json!({"act": "senses.leave"}))],
        )
        .after(vec![run("show what is new", json!({"act": "senses.missed"}))]),
        one(
            PRESENCE,
            "pause",
            "Pause what plays when I leave",
            "It plays again when you are back, if this is what paused it.",
            minutes("gone", 1.0),
            vec![pause("leave")],
        )
        .after(vec![resume("leave")]),
        one(
            PRESENCE,
            "displays-off",
            "Displays off when I leave",
            "After three minutes away. It leaves an app that fills the screen alone.",
            all(vec![minutes("gone", 3.0), not(when("fullscreen"))]),
            vec![displays_off(), rest()],
        ),
        one(
            PRESENCE,
            "lock",
            "Lock the PC when I leave",
            "After five minutes away.",
            all(vec![minutes("gone", 5.0), not(when("locked"))]),
            vec![lock()],
        ),
        one(
            PRESENCE,
            "lights-off",
            "Lights off when I leave",
            "After ten minutes away, through Stagehand.",
            minutes("gone", 10.0),
            vec![lights(false)],
        ),
        one(
            PRESENCE,
            "awake",
            "Keep the displays on while I am here",
            "Reading or watching no longer turns the displays off. They sleep as usual once you leave.",
            when("here"),
            vec![awake("here", true)],
        )
        .after(vec![awake("here", false)]),
        one(
            PRESENCE,
            "agent-away",
            "Call me when an agent waits and I am away",
            "The device says which project needs you, aloud. At the desk it stays quiet.",
            all(vec![when("agent"), minutes("gone", 1.0)]),
            vec![step("sound"), speak("{detail}")],
        ),
        one(
            PRESENCE,
            "meeting-away",
            "Call me back for a meeting",
            "Three minutes before an event, only when you are not at the desk.",
            all(vec![minutes("soon", 3.0), minutes("gone", 1.0)]),
            vec![step("sound"), speak("{detail} starts soon")],
        ),
        one(
            PRESENCE,
            "private",
            "Hide the device when somebody looks over",
            "The device goes dark while a second face is in view.",
            state("second person"),
            vec![step("dim")],
        )
        .hold(1),
    ]
}

fn health() -> Vec<Automation> {
    vec![
        one(
            HEALTH,
            "break",
            "Remind me to stand up",
            "Every 50 minutes in the chair. Three minutes away counts as a break and starts it over.",
            minutes("seated", 50.0),
            vec![said("message", "{detail}. Time to stand up", "")],
        ),
        one(
            HEALTH,
            "eyes",
            "Rest my eyes",
            "Every 20 minutes at the desk, a quiet note to look at something far away.",
            minutes("seated", 20.0),
            vec![said(
                "message",
                "Look at something far away for 20 seconds",
                "quiet",
            )],
        ),
        one(
            HEALTH,
            "close",
            "Tell me when I sit too close",
            "It learns your usual distance first, then speaks up after 20 seconds much closer.",
            state("too close"),
            vec![said("message", "You are very close to the screen", "quiet")],
        )
        .hold(20)
        .rest(10),
        one(
            HEALTH,
            "late",
            "Tell me when it is late",
            "At the desk after half past midnight, every half hour.",
            all(vec![during("00:30-05:00"), minutes("seated", 30.0)]),
            vec![said("message", "It is late. {detail}", "")],
        ),
        one(
            HEALTH,
            "desk-time",
            "Keep my desk time",
            "How long you really sat here each day, shown on this page. Kept only on this PC.",
            when("here"),
            vec![run(
                "count the time",
                json!({"act": "senses.desk", "on": true}),
            )],
        )
        .after(vec![run(
            "stop counting",
            json!({"act": "senses.desk", "on": false}),
        )]),
    ]
}

fn hands() -> Vec<Automation> {
    vec![
        one(
            HAND,
            "wave",
            "Wave to play or pause",
            "A quick wave over the device. While something rings, it snoozes that instead.",
            sense("wave"),
            vec![run("snooze, play or pause", json!({"act": "senses.wave"}))],
        ),
        one(
            HAND,
            "hover",
            "Hold a hand over the device to rest it",
            "Keep your hand over it for a second or two, then take it away.",
            sense("hover"),
            vec![rest()],
        ),
        one(
            HAND,
            "swipe-right",
            "Swipe right for the next song",
            "Move your hand across in front of the camera.",
            sense("swipe right"),
            vec![run("next song", json!({"act": "media.next"}))],
        ),
        one(
            HAND,
            "swipe-left",
            "Swipe left for the previous song",
            "Move your hand across in front of the camera.",
            sense("swipe left"),
            vec![run("previous song", json!({"act": "media.previous"}))],
        ),
        one(
            HAND,
            "cover",
            "Cover the camera to mute me",
            "Mutes you in a Discord call while your hand is on the camera. If you were already muted, you stay muted.",
            all(vec![state("covered"), when("call")]),
            vec![run(
                "mute you",
                json!({"act": "senses.mute", "on": true}),
            )],
        )
        .after(vec![run(
            "unmute you",
            json!({"act": "senses.mute", "on": false}),
        )])
        .keep(1),
    ]
}

fn desk() -> Vec<Automation> {
    vec![
        one(
            DESK,
            "knock-two",
            "Knock twice on the desk",
            "In a game it saves a clip, in a call it mutes you, otherwise it plays the next song.",
            sense("double knock"),
            vec![run(
                "save a clip, mute you or skip the song",
                json!({"act": "senses.knock"}),
            )],
        ),
        one(
            DESK,
            "knock-three",
            "Knock three times to lock the PC",
            "The displays go off too.",
            sense("triple knock"),
            vec![lock(), displays_off()],
        ),
        one(
            DESK,
            "face-down",
            "Turn it face down for quiet",
            "Pauses what plays and mutes you in a call until you turn it back.",
            state("face down"),
            vec![hush(true)],
        )
        .after(vec![hush(false)])
        .keep(1),
        one(
            DESK,
            "pick-up",
            "Pick it up for the trackpad",
            "The device opens the trackpad in your hands and closes it on the stand.",
            state("held"),
            vec![run(
                "open the trackpad",
                json!({"act": "senses.trackpad", "on": true}),
            )],
        )
        .after(vec![run(
            "close the trackpad",
            json!({"act": "senses.trackpad", "on": false}),
        )])
        .hold(1),
        one(
            DESK,
            "grip",
            "Touch the frame to wake it",
            "The device wakes when your hand reaches its edge. A stand that touches the edge can hide your hand.",
            state("gripped"),
            vec![wake()],
        ),
        one(
            DESK,
            "magnet-a",
            "Magnet, side A: focus",
            "Pauses what plays and mutes you in a call until you take the magnet away.",
            state("magnet a"),
            vec![hush(true)],
        )
        .after(vec![hush(false)]),
        one(
            DESK,
            "magnet-b",
            "Magnet, side B: film",
            "Lights off and the displays stay on until you take the magnet away.",
            state("magnet b"),
            vec![lights(false), awake("film", true)],
        )
        .after(vec![lights(true), awake("film", false)]),
        one(
            DESK,
            "closed",
            "Close the cover to end the day",
            "Pauses what plays, locks the PC and turns the displays off.",
            state("closed"),
            vec![stop(), lock(), displays_off()],
        )
        .hold(1),
    ]
}

fn sound() -> Vec<Automation> {
    vec![
        one(
            SOUND,
            "clap",
            "Clap twice for the lights",
            "Switches the case lights through Stagehand.",
            sense("double clap"),
            vec![run("switch the lights", json!({"act": "senses.lights"}))],
        ),
        one(
            SOUND,
            "door",
            "Somebody knocks on the door",
            "Shown on the PC and the device, for when you wear headphones.",
            sense("door knock"),
            vec![
                said("notify", "Somebody knocks on the door", ""),
                said("message", "Somebody knocks on the door", ""),
            ],
        ),
        one(
            SOUND,
            "smoke",
            "A smoke alarm goes off",
            "Pauses what plays and warns you everywhere. It is no replacement for the alarm itself.",
            sense("smoke alarm"),
            [vec![pause("smoke")], alarm("A smoke alarm is ringing")].concat(),
        )
        .keep(120)
        .after(vec![resume("smoke")]),
        one(
            SOUND,
            "beeps",
            "An appliance is done",
            "Three or more even beeps, such as a washing machine or an oven.",
            sense("beeps"),
            vec![
                said("notify", "Something beeps. {detail}", ""),
                said("message", "Something beeps. {detail}", ""),
            ],
        )
        .rest(1),
        one(
            SOUND,
            "whistle-up",
            "Whistle upwards for the next song",
            "One short whistle that rises.",
            sense("whistle up"),
            vec![run("next song", json!({"act": "media.next"}))],
        ),
        one(
            SOUND,
            "whistle-down",
            "Whistle downwards for the previous song",
            "One short whistle that falls.",
            sense("whistle down"),
            vec![run("previous song", json!({"act": "media.previous"}))],
        ),
        one(
            SOUND,
            "talk",
            "Pause while I talk",
            "Plays again eight seconds after the talking stops. Use it with headphones, or the song counts as talking.",
            state("talking"),
            vec![pause("talk")],
        )
        .keep(8)
        .after(vec![resume("talk")]),
        one(
            SOUND,
            "loud",
            "Tell me when the room is loud",
            "After half a minute of noise.",
            state("loud"),
            vec![said("message", "It is loud in here", "quiet")],
        )
        .hold(30)
        .rest(15),
        one(
            SOUND,
            "voice",
            "Say “Slate” and a command",
            "Such as “Slate, pause” or “Slate, lock the computer”. Short clips go to this PC, are understood here and are not kept.",
            sense("spoken command"),
            vec![run("do what you said", json!({"act": "senses.obey", "text": "{detail}"}))],
        ),
    ]
}

fn light() -> Vec<Automation> {
    vec![
        one(
            LIGHT,
            "good-night",
            "Lights out ends the day",
            "When the room goes dark between 21:00 and 05:00, everything pauses and goes dark.",
            all(vec![sense("lights off"), during("21:00-05:00")]),
            vec![stop(), displays_off(), rest()],
        ),
        one(
            LIGHT,
            "good-morning",
            "Lights on starts the day",
            "Between 05:00 and 11:00 the displays and the device wake with the room.",
            all(vec![sense("lights on"), during("05:00-11:00")]),
            vec![displays_on(), wake()],
        ),
        one(
            LIGHT,
            "daylight",
            "Monitors follow the daylight",
            "Changes the brightness at most once a minute, and only when the light really changed.",
            Condition {
                op: ">".to_owned(),
                ..minutes("light", -1.0)
            },
            vec![run(
                "match the brightness to the room",
                json!({"act": "senses.brightness"}),
            )],
        )
        .rest(1),
    ]
}

fn guard() -> Vec<Automation> {
    let away = || any(vec![minutes("gone", 2.0), when("locked")]);
    vec![
        one(
            GUARD,
            "moved",
            "Somebody moves the device",
            "While you are away or the PC is locked: a picture on this PC and a loud warning.",
            all(vec![sense("moved"), away()]),
            [vec![photo("moved")], alarm("Somebody moved the device")].concat(),
        )
        .rest(1),
        one(
            GUARD,
            "light-away",
            "The light goes on while I am away",
            "A picture on this PC and a message.",
            all(vec![sense("lights on"), away()]),
            [
                vec![photo("light")],
                alarm("The light went on while you were away"),
            ]
            .concat(),
        )
        .rest(1),
        one(
            GUARD,
            "offline",
            "The internet is gone",
            "After 20 seconds without it, and again when it is back.",
            when("offline"),
            vec![
                said("notify", "The internet is gone", ""),
                said("message", "The internet is gone", ""),
            ],
        )
        .hold(20)
        .after(vec![said("message", "The internet is back", "quiet")]),
    ]
}

pub fn automations() -> Vec<Automation> {
    [
        presence(),
        health(),
        hands(),
        desk(),
        sound(),
        light(),
        guard(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::senses::signs::{sensors, unknown};
    use std::collections::HashSet;

    #[test]
    fn every_automation_is_complete_off_and_has_its_own_name() {
        let all = automations();
        let ids = all.iter().map(|one| one.id).collect::<HashSet<_>>();
        let titles = all
            .iter()
            .map(|one| one.rule.name.as_str())
            .collect::<HashSet<_>>();
        assert_eq!((ids.len(), titles.len()), (all.len(), all.len()));
        for one in &all {
            assert_eq!(one.rule.check(), Ok(()), "{}", one.id);
            assert!(!one.rule.on, "{}", one.id);
        }
    }

    #[test]
    fn every_sign_an_automation_waits_for_exists_and_names_its_sensor() {
        for one in automations() {
            let mut waits = Vec::new();
            one.rule
                .when
                .as_ref()
                .unwrap()
                .each(&mut |leaf| waits.push(leaf));
            for leaf in &waits {
                assert_eq!(unknown(leaf), None, "{}", one.id);
            }
            let sensed = waits.iter().any(|leaf| !sensors(leaf).is_empty());
            assert!(sensed || one.id == "offline", "{}", one.id);
        }
    }

    #[test]
    fn a_name_nothing_senses_is_said_with_the_ones_that_work() {
        let typo = unknown(&sense("double clap|clapp")).unwrap();
        assert!(
            typo.starts_with("“clapp”") && typo.contains("door knock"),
            "{typo}"
        );
        assert!(unknown(&sense("held")).is_some_and(|why| !why.contains("held,")));
        assert_eq!(unknown(&state("held|flat")), None);
        assert_eq!(unknown(&when("here")), None);
    }
}
