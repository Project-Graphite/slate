use crate::collect::routines::{Condition, Rule, Step};
use serde_json::{Value, json};

pub const PREFIX: &str = "senses.";

pub struct Automation {
    pub id: &'static str,
    pub group: &'static str,
    pub about: &'static str,
    pub rule: Rule,
}

const PRESENCE: &str = "When you leave and come back";
const HEALTH: &str = "Looking after you";
const HAND: &str = "What you do at the desk";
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

fn not(condition: Condition) -> Condition {
    Condition {
        not: true,
        ..condition
    }
}

fn all(of: Vec<Condition>) -> Condition {
    Condition { of, ..when("all") }
}

fn run(label: &str, run: Value) -> Step {
    Step {
        kind: "run".to_owned(),
        label: label.to_owned(),
        run,
        ..Step::default()
    }
}

fn said(kind: &str, text: &str, level: &str) -> Step {
    Step {
        kind: kind.to_owned(),
        text: text.to_owned(),
        level: level.to_owned(),
        ..Step::default()
    }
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

fn displays_off() -> Step {
    run(
        "displays off",
        json!({"act": "system", "what": "displays-off"}),
    )
}

fn lock() -> Step {
    run("lock the PC", json!({"act": "system", "what": "lock"}))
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

pub fn automations() -> Vec<Automation> {
    vec![
        one(
            PRESENCE,
            "pause",
            "Pause what plays when I leave",
            "After two minutes away. It plays again when you are back, if this is what paused it.",
            minutes("gone", 2.0),
            vec![run(
                "pause what plays",
                json!({"act": "senses.pause", "by": "leave", "on": true}),
            )],
        )
        .after(vec![run(
            "play it again",
            json!({"act": "senses.pause", "by": "leave", "on": false}),
        )])
        .keep(0),
        one(
            PRESENCE,
            "displays-off",
            "Displays off when I leave",
            "After five minutes away, and on again when you are back. It leaves an app that fills the screen alone.",
            all(vec![minutes("gone", 5.0), not(when("fullscreen"))]),
            vec![
                displays_off(),
                run("rest the device", json!({"act": "senses.rest"})),
            ],
        )
        .after(vec![
            run("displays on", json!({"act": "senses.displays"})),
            run("wake the device", json!({"act": "senses.wake"})),
        ])
        .keep(0),
        one(
            PRESENCE,
            "lock",
            "Lock the PC when I leave",
            "After ten minutes away.",
            all(vec![minutes("gone", 10.0), not(when("locked"))]),
            vec![lock()],
        ),
        one(
            PRESENCE,
            "lights-off",
            "Lights off when I leave",
            "After ten minutes away, through Stagehand. They go on again when you are back, if this is what switched them off.",
            minutes("gone", 10.0),
            vec![lights(false)],
        )
        .after(vec![lights(true)])
        .keep(0),
        one(
            PRESENCE,
            "missed",
            "Show me what I missed",
            "After ten minutes away, the device shows what is new since you left.",
            minutes("gone", 10.0),
            vec![run(
                "remember how things are",
                json!({"act": "senses.leave"}),
            )],
        )
        .after(vec![run(
            "show what is new",
            json!({"act": "senses.missed"}),
        )]),
        one(
            PRESENCE,
            "agent-away",
            "Ring when an agent waits and I am away",
            "A sound from the device, which shows the project that needs you. At the desk it stays quiet.",
            all(vec![when("agent"), minutes("gone", 1.0)]),
            vec![said("message", "{detail}", ""), said("sound", "", "")],
        ),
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
        one(
            HAND,
            "look",
            "Wake the device when I look at it",
            "It lights up from its dimmed page or its clock, and stays lit until 15 seconds after you look away. Then it goes back, unless you touched it.",
            state("looking"),
            vec![run(
                "light the device",
                json!({"act": "senses.wake", "on": true}),
            )],
        )
        .after(vec![run(
            "let it dim again",
            json!({"act": "senses.wake", "on": false}),
        )])
        .keep(15),
        one(
            HAND,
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
            HAND,
            "knock-three",
            "Knock three times to lock the PC",
            "The displays go off too.",
            sense("triple knock"),
            vec![lock(), displays_off()],
        ),
        one(
            HAND,
            "face-down",
            "Turn it face down for quiet",
            "Pauses what plays and mutes you in a call until you turn it back.",
            state("face down"),
            vec![hush(true)],
        )
        .after(vec![hush(false)])
        .keep(1),
        one(
            HAND,
            "pick-up",
            "Pick it up for the trackpad",
            "The device opens the trackpad when you lift it off its stand and closes it when you put it back.",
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
        .keep(0),
        one(
            GUARD,
            "moved",
            "Somebody moves the device",
            "While the PC is locked: a picture on this PC and a loud warning.",
            all(vec![sense("moved"), when("locked")]),
            vec![
                run(
                    "take a picture",
                    json!({"act": "senses.photo", "why": "moved"}),
                ),
                said("notify", "Somebody moved the device", ""),
                said("message", "Somebody moved the device", "urgent"),
            ],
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::routines::{Engine, World};
    use crate::collect::senses::Now;
    use crate::collect::senses::signs::{sensors, unknown};
    use std::collections::{BTreeSet, HashSet};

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
    fn every_glance_lights_the_device_however_often_you_look() {
        let look = automations()
            .into_iter()
            .find(|one| one.id == "look")
            .unwrap();
        let rules = [Rule {
            on: true,
            ..look.rule
        }];
        for between in [1, 8, 13, 16, 30] {
            let mut engine = Engine::default();
            for second in 0..600 {
                let looking = second % (3 + between) < 3;
                let world = World {
                    senses: Now {
                        states: looking
                            .then(|| "looking".to_owned())
                            .into_iter()
                            .collect::<BTreeSet<_>>(),
                        ..Now::default()
                    },
                    ..World::default()
                };
                engine.step(&rules, &world, second * 1_000);
                let lit = engine.holding(&rules[0].id).is_some();
                assert!(lit || !looking, "{between} s between looks, at {second} s");
            }
        }
    }

    #[test]
    fn a_name_nothing_senses_is_said_with_the_ones_that_work() {
        let typo = unknown(&sense("double knock|knok")).unwrap();
        assert!(
            typo.starts_with("“knok”") && typo.contains("triple knock"),
            "{typo}"
        );
        assert!(unknown(&sense("held")).is_some_and(|why| !why.contains("held,")));
        assert_eq!(unknown(&state("held|face down")), None);
        assert_eq!(unknown(&when("here")), None);
    }
}
