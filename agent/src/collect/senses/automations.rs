use crate::collect::personal::{Key, Personal, keys};
use crate::collect::routines::{Condition, Rule, Step};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Display;

pub const PREFIX: &str = "senses.";

pub type Chosen = BTreeMap<String, BTreeMap<String, String>>;

pub struct Setting {
    pub id: &'static str,
    pub title: &'static str,
    pub choices: Vec<(String, &'static str)>,
    pub value: String,
}

pub struct Automation {
    pub id: &'static str,
    pub group: &'static str,
    pub about: &'static str,
    pub settings: Vec<Setting>,
    pub rule: Rule,
}

struct Settings<'a> {
    chosen: Option<&'a BTreeMap<String, String>>,
    shown: Vec<Setting>,
}

const PRESENCE: &str = "When you leave and come back";
const HEALTH: &str = "Desk habits";
const HAND: &str = "Desk gestures";
const GUARD: &str = "Alerts";

const AWAY: &[(u64, &str)] = &[
    (30, "30 s"),
    (60, "1 min"),
    (120, "2 min"),
    (180, "3 min"),
    (300, "5 min"),
    (600, "10 min"),
    (900, "15 min"),
    (1_200, "20 min"),
    (1_800, "30 min"),
    (3_600, "1 h"),
];
const LONG: &[(u64, &str)] = &[
    (900, "15 min"),
    (1_800, "30 min"),
    (3_600, "1 h"),
    (5_400, "1 h 30 min"),
    (7_200, "2 h"),
    (10_800, "3 h"),
    (14_400, "4 h"),
];
const KNOCKS: &[(&str, &str)] = &[
    ("fitting", "Auto: clip, mute or skip"),
    ("play", "Play or pause"),
    ("next", "Next song"),
    ("mute", "Mute me on Discord"),
    ("clip", "Save a clip"),
    ("screenshot", "Take a screenshot"),
    ("voice", "Listen for a voice command"),
    ("dark", "Displays off"),
    ("lock", "Lock the PC"),
    ("leave", "Lock the PC, displays off"),
    ("sleep", "Put the PC to sleep"),
];

impl Settings<'_> {
    fn pick<T: Copy + Display>(
        &mut self,
        id: &'static str,
        title: &'static str,
        choices: &[(T, &'static str)],
        usual: T,
    ) -> T {
        let value = self
            .chosen
            .and_then(|chosen| chosen.get(id))
            .and_then(|wanted| {
                choices
                    .iter()
                    .find(|(value, _)| value.to_string() == *wanted)
            })
            .map_or(usual, |(value, _)| *value);
        self.shown.push(Setting {
            id,
            title,
            choices: choices
                .iter()
                .map(|(value, title)| (value.to_string(), *title))
                .collect(),
            value: value.to_string(),
        });
        value
    }

    fn away(&mut self, usual: u64) -> Condition {
        gone(self.pick("away", "After I am away for", AWAY, usual))
    }

    fn full(&mut self, wait: &'static str, still: &'static str, usual: &'static str) -> bool {
        self.pick(
            "full",
            "While an app is in full screen",
            &[("wait", wait), ("still", still)],
            usual,
        ) == "wait"
    }

    fn back(&mut self, undo: &'static str, stay: &'static str) -> bool {
        self.pick(
            "back",
            "When I am back",
            &[("undo", undo), ("stay", stay)],
            "undo",
        ) == "undo"
    }
}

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

fn gone(seconds: u64) -> Condition {
    minutes("gone", seconds as f64 / 60.0)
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

fn said(kind: &str, text: &str, level: &str) -> Step {
    Step {
        kind: kind.to_owned(),
        text: text.to_owned(),
        level: level.to_owned(),
        ..Step::default()
    }
}

fn switch(key: &Key, on: bool, back: bool) -> Step {
    run(
        &format!("{} {}", key.say, if on { "on" } else { "off" }),
        json!({"act": key.act, "on": on, "back": back}),
    )
}

fn pause(on: bool, back: bool) -> Step {
    run(
        if on {
            "pause playback"
        } else {
            "resume playback"
        },
        json!({"act": "senses.pause", "by": "leave", "on": on, "back": back}),
    )
}

fn mute(on: bool, back: bool) -> Step {
    run(
        if on {
            "mute you in a call"
        } else {
            "unmute you"
        },
        json!({"act": "senses.mute", "by": "leave", "on": on, "back": back}),
    )
}

fn hush(on: bool, what: &str) -> Step {
    run(
        if on { "make it quiet" } else { "undo that" },
        json!({"act": "senses.hush", "on": on, "what": what}),
    )
}

fn displays_off() -> Step {
    run(
        "displays off",
        json!({"act": "system", "what": "displays-off"}),
    )
}

fn displays_on() -> Vec<Step> {
    vec![
        run("displays on", json!({"act": "senses.displays"})),
        run(
            "wake the device",
            json!({"act": "senses.wake", "quiet": true}),
        ),
    ]
}

fn lock() -> Step {
    run("lock the PC", json!({"act": "system", "what": "lock"}))
}

fn rest() -> Step {
    run("rest the device", json!({"act": "senses.rest"}))
}

pub fn away_steps(what: &str, personal: &[&'static Personal]) -> (Vec<Step>, Vec<Step>) {
    match what {
        "pause" => (vec![pause(true, true)], vec![pause(false, true)]),
        "lock" => (vec![lock()], Vec::new()),
        "screens" => (vec![displays_off(), rest()], displays_on()),
        _ => keys(personal)
            .find(|key| key.act == what)
            .map(|key| {
                (
                    vec![switch(key, false, true)],
                    vec![switch(key, true, true)],
                )
            })
            .unwrap_or_default(),
    }
}

fn sleep() -> Step {
    run(
        "put the PC to sleep",
        json!({"act": "system", "what": "sleep"}),
    )
}

pub fn knocked(what: &str, personal: &[&'static Personal]) -> Vec<Step> {
    let one = |label: &str, message: Value| vec![run(label, message)];
    match what {
        "play" => one("play or pause", json!({"act": "media.toggle"})),
        "next" => one("next song", json!({"act": "media.next"})),
        "mute" => one("mute or unmute you", json!({"act": "discord.mute"})),
        "clip" => one("save a clip", json!({"act": "capture.clip"})),
        "screenshot" => one("take a screenshot", json!({"act": "capture.screenshot"})),
        "voice" => one("listen for a voice command", json!({"act": "voice.listen"})),
        "dark" => vec![displays_off()],
        "lock" => vec![lock()],
        "leave" => vec![lock(), displays_off()],
        "sleep" => vec![sleep()],
        _ => match keys(personal).find(|key| key.act == what) {
            Some(key) => one(&key.title, json!({"act": key.act})),
            None => one(
                "save a clip, mute you or skip the song",
                json!({"act": "senses.knock"}),
            ),
        },
    }
}

fn does(when: Condition, then: Vec<Step>) -> Rule {
    Rule {
        on: false,
        when: Some(when),
        then,
        ..Rule::default()
    }
}

impl Rule {
    fn after(mut self, after: Vec<Step>) -> Self {
        self.after = after;
        self
    }

    fn hold(mut self, seconds: u64) -> Self {
        self.hold = seconds;
        self
    }

    fn keep(mut self, seconds: u64) -> Self {
        self.keep = Some(seconds);
        self
    }

    fn rest(mut self, minutes: u64) -> Self {
        self.rest = minutes;
        self
    }
}

pub fn automations(chosen: &Chosen, personal: &[&'static Personal]) -> Vec<Automation> {
    let knocks = KNOCKS
        .iter()
        .copied()
        .chain(keys(personal).map(|key| (key.act.as_str(), key.title.as_str())))
        .collect::<Vec<_>>();
    let one = |group: &'static str,
               id: &'static str,
               name: &str,
               about: &'static str,
               plan: &dyn Fn(&mut Settings) -> Rule| {
        let mut settings = Settings {
            chosen: chosen.get(id),
            shown: Vec::new(),
        };
        let rule = Rule {
            id: format!("{PREFIX}{id}"),
            name: name.to_owned(),
            ..plan(&mut settings)
        };
        Automation {
            id,
            group,
            about,
            settings: settings.shown,
            rule,
        }
    };
    let mut all = vec![
        one(
            PRESENCE,
            "pause",
            "Pause playback when I leave",
            "Slate resumes playback only if it paused it.",
            &|set| {
                let gone = set.away(120);
                let back = set.back("Resume", "Leave it paused");
                does(gone, vec![pause(true, back)])
                    .after(back.then(|| pause(false, back)).into_iter().collect())
                    .keep(0)
            },
        ),
        one(
            PRESENCE,
            "mute-away",
            "Mute me on Discord when I leave",
            "When you return, Slate unmutes you only if it muted you.",
            &|set| {
                let gone = set.away(30);
                let back = set.back("Unmute me", "Leave me muted");
                does(all(vec![when("call"), gone]), vec![mute(true, back)])
                    .after(back.then(|| mute(false, back)).into_iter().collect())
                    .keep(0)
            },
        ),
        one(
            PRESENCE,
            "displays-off",
            "Turn off displays when I leave",
            "Displays turn back on when you return.",
            &|set| {
                let gone = set.away(300);
                let wait = set.full("Leave them on", "Switch them off too", "wait");
                does(
                    if wait {
                        all(vec![gone, not(when("fullscreen"))])
                    } else {
                        gone
                    },
                    vec![displays_off(), rest()],
                )
                .after(displays_on())
                .keep(0)
            },
        ),
        one(
            PRESENCE,
            "displays-on",
            "Wake displays when I sit down",
            "Wakes the displays without a key press or mouse movement.",
            &|set| {
                let long = set.pick("away", "After an absence of", AWAY, 60);
                does(
                    all(vec![minutes("back", long as f64 / 60.0), when("dark")]),
                    displays_on(),
                )
            },
        ),
        one(
            PRESENCE,
            "lock",
            "Lock the PC when I leave",
            "You sign in again when you are back.",
            &|set| does(all(vec![set.away(600), not(when("locked"))]), vec![lock()]),
        ),
        one(
            PRESENCE,
            "sleep",
            "Put the PC to sleep while I’m away",
            "Press a key or move the mouse to wake the PC. Playback, downloads or recording may keep it awake.",
            &|set| {
                let mut of = vec![set.pick("away", "After I am away for", LONG, 3_600)]
                    .into_iter()
                    .map(gone)
                    .collect::<Vec<_>>();
                if set.pick(
                    "kept",
                    "While an app keeps the PC awake",
                    &[("wait", "Stay awake"), ("still", "Sleep anyway")],
                    "wait",
                ) == "wait"
                {
                    of.push(not(when("kept")));
                }
                does(all(of), vec![sleep()])
            },
        ),
        one(
            PRESENCE,
            "day",
            "Show my day when I return",
            "See the weather and remaining events for today after several hours away.",
            &|set| {
                let long = set.pick(
                    "away",
                    "After an absence of",
                    &[
                        (7_200, "2 h"),
                        (10_800, "3 h"),
                        (14_400, "4 h"),
                        (21_600, "6 h"),
                        (28_800, "8 h"),
                    ],
                    14_400,
                );
                does(
                    minutes("back", long as f64 / 60.0),
                    vec![run("show your day", json!({"act": "senses.day"}))],
                )
            },
        ),
        one(
            HEALTH,
            "break",
            "Remind me to stand up",
            "Your device repeats the reminder each time you sit for this long.",
            &|set| {
                let sat = set.pick(
                    "sat",
                    "After sitting for",
                    &[
                        (20, "20 min"),
                        (30, "30 min"),
                        (40, "40 min"),
                        (50, "50 min"),
                        (60, "1 h"),
                        (90, "1 h 30 min"),
                        (120, "2 h"),
                    ],
                    50,
                );
                set.pick("pause", "Minimum break length", &AWAY[1..6], 180);
                let sitting = minutes("seated", sat as f64);
                let wait = set.full("Wait until it ends", "Remind me anyway", "wait");
                does(
                    if wait {
                        all(vec![sitting, not(when("fullscreen"))])
                    } else {
                        sitting
                    },
                    vec![said("message", "{detail}. Time to stand up", "")],
                )
                .rest(sat)
            },
        ),
        one(
            HEALTH,
            "late",
            "Tell me when it is late",
            "One reminder each night shows how long you’ve been sitting.",
            &|set| {
                let from = set.pick(
                    "from",
                    "From",
                    &[
                        ("22:00", "22:00"),
                        ("22:30", "22:30"),
                        ("23:00", "23:00"),
                        ("23:30", "23:30"),
                        ("00:00", "00:00"),
                        ("00:30", "00:30"),
                        ("01:00", "01:00"),
                        ("02:00", "02:00"),
                        ("03:00", "03:00"),
                    ],
                    "00:00",
                );
                let mut of = vec![
                    Condition {
                        arg: format!("{from}-06:00"),
                        ..when("time")
                    },
                    when("here"),
                ];
                if set.full("Wait until it ends", "Tell me anyway", "wait") {
                    of.push(not(when("fullscreen")));
                }
                does(
                    all(of),
                    vec![run("say how late it is", json!({"act": "senses.late"}))],
                )
                .rest(480)
            },
        ),
        one(
            HEALTH,
            "desk-time",
            "Track time at my desk",
            "See how long you sit each day. Data stays on this PC.",
            &|_| {
                does(
                    when("here"),
                    vec![run(
                        "count the time",
                        json!({"act": "senses.desk", "on": true}),
                    )],
                )
                .after(vec![run(
                    "stop counting",
                    json!({"act": "senses.desk", "on": false}),
                )])
            },
        ),
        one(
            HAND,
            "look",
            "Wake the device when I look at it",
            "The screen dims again after you look away unless you touch it.",
            &|set| {
                let stay = set.pick(
                    "stay",
                    "Stay awake after I look away",
                    &[(15, "15 s"), (30, "30 s"), (60, "1 min"), (120, "2 min")],
                    15,
                );
                does(
                    state("looking"),
                    vec![run(
                        "light the device",
                        json!({"act": "senses.wake", "on": true, "quiet": true}),
                    )],
                )
                .after(vec![run(
                    "let it dim again",
                    json!({"act": "senses.wake", "on": false, "quiet": true}),
                )])
                .keep(stay)
            },
        ),
        one(
            HAND,
            "knock-two",
            "Knock twice on the desk",
            "By default, two knocks save a game clip, mute you in a call or skip to the next song.",
            &|set| {
                does(
                    sense("double knock"),
                    knocked(set.pick("does", "Two knocks", &knocks, "fitting"), personal),
                )
            },
        ),
        one(
            HAND,
            "knock-three",
            "Knock three times on the desk",
            "By default, three knocks lock the PC and turn off the displays.",
            &|set| {
                does(
                    sense("triple knock"),
                    knocked(set.pick("does", "Three knocks", &knocks, "leave"), personal),
                )
            },
        ),
        one(
            HAND,
            "face-down",
            "Face down for quiet",
            "Turn the device face up to end quiet mode.",
            &|set| {
                let what = set.pick(
                    "what",
                    "Face down",
                    &[
                        ("both", "Pause playback and mute me on Discord"),
                        ("pause", "Pause playback only"),
                        ("mute", "Only mute me on Discord"),
                    ],
                    "both",
                );
                does(state("face down"), vec![hush(true, what)])
                    .after(vec![hush(false, what)])
                    .keep(1)
            },
        ),
        one(
            HAND,
            "pick-up",
            "Lift to open the trackpad",
            "Lift the device off its stand to open the trackpad. Put it back to close it.",
            &|_| {
                does(
                    state("held"),
                    vec![run(
                        "open the trackpad",
                        json!({"act": "senses.trackpad", "on": true, "quiet": true}),
                    )],
                )
                .after(vec![run(
                    "close the trackpad",
                    json!({"act": "senses.trackpad", "on": false, "quiet": true}),
                )])
                .keep(0)
            },
        ),
        one(
            GUARD,
            "moved",
            "Device movement alert",
            "The device sounds a loud alarm and the PC shows a notification.",
            &|set| {
                let locked = set.pick(
                    "while",
                    "Alert me",
                    &[
                        ("locked", "While the PC is locked"),
                        ("away", "Also while I am away"),
                    ],
                    "locked",
                ) == "locked";
                let photo = set.pick(
                    "photo",
                    "Save a photo on this PC",
                    &[("yes", "Yes"), ("no", "No")],
                    "yes",
                ) == "yes";
                let picture = run(
                    "take a picture",
                    json!({"act": "senses.photo", "why": "moved"}),
                );
                does(
                    all(vec![
                        sense("moved"),
                        if locked {
                            when("locked")
                        } else {
                            any(vec![when("locked"), gone(60)])
                        },
                    ]),
                    photo
                        .then_some(picture)
                        .into_iter()
                        .chain([
                            said("notify", "Somebody moved the device", ""),
                            said("message", "Somebody moved the device", "urgent"),
                        ])
                        .collect(),
                )
                .rest(1)
            },
        ),
        one(
            GUARD,
            "offline",
            "Internet connection lost",
            "Also notifies you when the connection returns.",
            &|set| {
                let hold = set.pick(
                    "hold",
                    "After being offline for",
                    &[(10, "10 s"), (20, "20 s"), (60, "1 min"), (300, "5 min")],
                    20,
                );
                does(
                    when("offline"),
                    vec![
                        said("notify", "Internet connection lost", ""),
                        said("message", "Internet connection lost", ""),
                    ],
                )
                .hold(hold)
                .after(vec![said(
                    "message",
                    "Internet connection restored",
                    "quiet",
                )])
            },
        ),
    ];
    all.extend(keys(personal).filter(|key| !key.say.is_empty()).map(|key| {
        one(
            PRESENCE,
            &key.act,
            &format!("{} off when I leave", key.title),
            "Uses a personal mod. Slate switches it back on only if it switched it off.",
            &|set| {
                let gone = set.away(600);
                let back = set.back("Switch on again", "Leave off");
                does(gone, vec![switch(key, false, back)])
                    .after(back.then(|| switch(key, true, back)).into_iter().collect())
                    .keep(0)
            },
        )
    }));
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::personal::tests::helper;
    use crate::collect::routines::{Engine, Event, World};
    use crate::collect::senses::Now;
    use crate::collect::senses::presence::Found;
    use crate::collect::senses::signs::{sensors, unknown};
    use std::collections::{BTreeSet, HashSet};
    use std::sync::LazyLock;

    static PERSONAL: LazyLock<Vec<&'static Personal>> = LazyLock::new(|| {
        let (folder, config) = helper("automations");
        std::fs::remove_dir_all(folder).unwrap();
        config.personal()
    });

    #[test]
    fn every_automation_is_complete_off_and_has_its_own_name() {
        let all = automations(&Chosen::new(), &PERSONAL);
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
        for one in automations(&Chosen::new(), &PERSONAL) {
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
        let look = automations(&Chosen::new(), &PERSONAL)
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

    fn chosen(id: &str, setting: &str, value: &str) -> Automation {
        let chosen = Chosen::from([(
            id.to_owned(),
            BTreeMap::from([(setting.to_owned(), value.to_owned())]),
        )]);
        automations(&chosen, &PERSONAL)
            .into_iter()
            .find(|one| one.id == id)
            .unwrap()
    }

    fn starts(rule: &Rule, seconds: u64, world: impl Fn(u64) -> World) -> Vec<u64> {
        let rules = [Rule {
            on: true,
            ..rule.clone()
        }];
        let mut engine = Engine::default();
        (0..seconds)
            .filter(|second| {
                engine
                    .step(&rules, &world(*second), second * 1_000)
                    .iter()
                    .any(|event| matches!(event, Event::Started(_)))
            })
            .collect()
    }

    fn holds(rule: Rule, world: &World) -> Option<String> {
        let id = rule.id.clone();
        let mut engine = Engine::default();
        engine.step(&[Rule { on: true, ..rule }], world, 0);
        engine.holding(&id)?;
        Some(engine.detail(&id).to_owned())
    }

    fn found(found: Found) -> World {
        World {
            senses: Now {
                found,
                ..Now::default()
            },
            ..World::default()
        }
    }

    #[test]
    fn every_choice_of_every_setting_makes_a_complete_automation() {
        for one in automations(&Chosen::new(), &PERSONAL) {
            for setting in &one.settings {
                let value = |known: &Automation| {
                    let shown = known.settings.iter().find(|shown| shown.id == setting.id);
                    shown.unwrap().value.clone()
                };
                assert!(
                    setting
                        .choices
                        .iter()
                        .any(|(value, _)| *value == setting.value),
                    "{} {}",
                    one.id,
                    setting.id
                );
                for (wanted, _) in &setting.choices {
                    let changed = chosen(one.id, setting.id, wanted);
                    assert_eq!(value(&changed), *wanted, "{} {}", one.id, setting.id);
                    assert_eq!(changed.rule.check(), Ok(()), "{} {wanted}", one.id);
                    assert!(
                        (one.id, setting.id) == ("break", "pause")
                            || *wanted == setting.value
                            || changed.rule != one.rule,
                        "{} {} {wanted} changes nothing",
                        one.id,
                        setting.id
                    );
                }
                assert_eq!(
                    value(&chosen(one.id, setting.id, "nonsense")),
                    setting.value
                );
            }
        }
    }

    #[test]
    fn the_time_you_choose_is_the_time_it_takes() {
        let away = |second: u64| {
            found(Found {
                here: Some(false),
                gone: second,
                ..Found::default()
            })
        };
        for (value, second) in [("30", 30), ("180", 180), ("900", 900)] {
            let rule = chosen("pause", "away", value).rule;
            assert_eq!(starts(&rule, 1_000, away), [second]);
        }
    }

    #[test]
    fn the_reminder_to_stand_up_waits_for_the_game_and_comes_once() {
        let world = |match_ends: u64| {
            move |second: u64| World {
                topics: [("front", json!({"full": second % 600 / 60 != match_ends}))].into(),
                ..found(Found {
                    here: Some(true),
                    seated: second,
                    ..Found::default()
                })
            }
        };
        let waits = chosen("break", "sat", "40").rule;
        assert_eq!(starts(&waits, 5_000, world(0)), [2_400, 4_800]);
        assert_eq!(starts(&waits, 5_400, world(5)), [2_700, 5_100]);
        let anyway = chosen("break", "full", "still").rule;
        assert_eq!(starts(&anyway, 7_000, world(5)), [3_000, 6_000]);
    }

    #[test]
    fn the_pc_sleeps_only_when_nothing_needs_it() {
        let world = |kept: bool| World {
            kept,
            ..found(Found {
                here: Some(false),
                gone: 3_600,
                ..Found::default()
            })
        };
        let sleeps = |setting: &str, kept: bool| {
            holds(chosen("sleep", setting, "still").rule, &world(kept)).is_some()
        };
        assert!(sleeps("nothing", false));
        assert!(!sleeps("nothing", true));
        assert!(sleeps("kept", true));
    }

    #[test]
    fn it_is_late_once_a_night_and_your_day_starts_once_you_are_back() {
        let night = |second: u64| World {
            minute: ((1_380 + second / 60) % 1_440) as u32,
            topics: [("front", json!({"full": false}))].into(),
            ..found(Found {
                here: Some(second % 1_200 > 60),
                ..Found::default()
            })
        };
        let late = chosen("late", "from", "00:30").rule;
        assert_eq!(starts(&late, 10 * 3_600, night), [5_400]);
        let back = |away: u64| {
            move |second: u64| {
                found(Found {
                    here: Some(true),
                    back: if second < 60 { away } else { 0 },
                    ..Found::default()
                })
            }
        };
        let day = chosen("day", "away", "7200").rule;
        assert_eq!(starts(&day, 200, back(7_200)), [0]);
        assert!(starts(&day, 200, back(7_000)).is_empty());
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
        assert_eq!(unknown(&state("sees cup|sees people")), None);
        assert!(unknown(&state("sees ")).is_some());
        assert_eq!(unknown(&when("here")), None);
    }
}
