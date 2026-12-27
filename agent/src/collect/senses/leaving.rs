use super::automations::away_steps;
use super::{MOD, SHARED, unseeing};
use crate::collect::personal::{Personal, keys};
use crate::collect::routines::{self, Step};
use crate::config::Config;
use crate::hub::Hub;
use crate::overlay::{self, Tone};
use crate::server::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Condvar;
use std::time::Duration;

pub const TOPIC: &str = "leaving";
const TIMES: [(u64, &str, u64); 4] = [
    (10, "10 s", 0),
    (30, "30 s", 4),
    (60, "1 min", 10),
    (300, "5 min", 60),
];
const COUNT: u64 = 5_000;
const LAST_WORD: u64 = 2_000;
const SETTLING: u64 = 20_000;
const OWN: u64 = 500;
const TOLD: u64 = 15_000;
const NEAR: u64 = 2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Leaving {
    pub on: bool,
    after: u64,
    without: BTreeSet<String>,
}

impl Default for Leaving {
    fn default() -> Self {
        Self {
            on: false,
            after: 30,
            without: BTreeSet::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Left {
    pub since: u64,
    pub unseen: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Signs {
    pub used: u64,
    pub left: Option<Left>,
    pub seen: bool,
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Here,
    Soon {
        ends: u64,
        trial: bool,
    },
    Away {
        since: u64,
    },
    Told {
        until: u64,
    },
}

#[derive(Debug, PartialEq)]
enum Turn {
    Leave,
    Back,
}

#[derive(Debug, Default)]
pub struct Watch {
    stage: Stage,
    near: bool,
}

struct Part {
    id: String,
    title: String,
    icon: &'static str,
    leave: Vec<Step>,
    back: Vec<Step>,
}

static NEWS: Condvar = Condvar::new();

pub fn wake() {
    let _watch = SHARED.watch.lock().unwrap();
    NEWS.notify_all();
}

pub fn watches(config: &Config) -> bool {
    config.allows(MOD.id) && config.read(|settings| settings.senses.leaving.on)
}

impl Leaving {
    pub fn quiet(&self) -> u64 {
        TIMES
            .iter()
            .find(|(seconds, ..)| *seconds == self.after)
            .map_or(0, |(.., quiet)| *quiet)
            * 1_000
    }

    pub fn change(&mut self, message: &Value, parts: &[String]) -> Result<(), String> {
        if let Some(after) = message["after"].as_u64() {
            if !TIMES.iter().any(|(seconds, ..)| *seconds == after) {
                return Err("That is not one of the times".to_owned());
            }
            self.after = after;
        }
        if let Some(part) = message["part"].as_str() {
            if !parts.iter().any(|known| known == part) {
                return Err("Leaving cannot do that".to_owned());
            }
            if message["does"] == false {
                self.without.insert(part.to_owned());
            } else {
                self.without.remove(part);
            }
        }
        if let Some(on) = message["on"].as_bool() {
            self.on = on;
        }
        Ok(())
    }
}

impl Signs {
    fn gone(&self) -> Option<u64> {
        let left = self.left.filter(|_| !self.busy)?;
        if left.unseen {
            (left.since >= self.used).then_some(self.used)
        } else {
            (left.since + LAST_WORD >= self.used).then_some(left.since.max(self.used))
        }
    }
}

impl Watch {
    fn step(&mut self, now: u64, after: Option<u64>, signs: &Signs) -> Option<Turn> {
        let gone = after.and_then(|after| Some(signs.gone()? + after * 1_000));
        match self.stage {
            Stage::Here if gone.is_some_and(|away| now + COUNT >= away) => {
                self.stage = Stage::Soon {
                    ends: now + COUNT,
                    trial: false,
                };
            }
            Stage::Soon { ends, trial: true } if now >= ends => {
                self.stage = Stage::Told { until: now + TOLD };
            }
            Stage::Soon { trial: false, .. } if gone.is_none() => self.stage = Stage::Here,
            Stage::Soon { ends, trial: false } if now >= ends => {
                self.stage = Stage::Away { since: now };
                return Some(Turn::Leave);
            }
            Stage::Told { until } if now >= until => self.stage = Stage::Here,
            Stage::Away { since }
                if after.is_none()
                    || signs.used > since + OWN
                    || signs.seen && now >= since + SETTLING =>
            {
                self.stage = Stage::Here;
                return Some(Turn::Back);
            }
            _ => {}
        }
        None
    }

    pub fn away(&self) -> bool {
        matches!(self.stage, Stage::Away { .. })
    }

    pub fn reads(&self) -> &'static [&'static str] {
        if self.near || self.away() {
            &["media", "call", "film"]
        } else {
            &[]
        }
    }

    fn shown(&self, does: &str, blocked: Option<String>) -> Value {
        match self.stage {
            Stage::Soon { ends, trial } => json!({"ends": ends, "trial": trial, "does": does}),
            Stage::Told { .. } => json!({"trial": true, "does": does, "blocked": blocked}),
            Stage::Here | Stage::Away { .. } => Value::Null,
        }
    }

    pub fn stay(&mut self) {
        if !self.away() {
            self.stage = Stage::Here;
        }
        NEWS.notify_all();
    }

    pub fn rehearse(&mut self, now: u64) -> Result<(), String> {
        if self.away() {
            return Err("You are away right now".to_owned());
        }
        self.stage = Stage::Soon {
            ends: now + COUNT,
            trial: true,
        };
        NEWS.notify_all();
        Ok(())
    }
}

fn parts(personal: &[&'static Personal]) -> Vec<Part> {
    let part = |id: &str, title: String, icon: &'static str| {
        let (leave, back) = away_steps(id, personal);
        Part {
            id: id.to_owned(),
            title,
            icon,
            leave,
            back,
        }
    };
    let mut all = vec![part("pause", "Pause music".to_owned(), "pause")];
    all.extend(
        keys(personal)
            .filter(|key| !key.say.is_empty())
            .map(|key| part(&key.act, format!("{} off", key.title), "bulb")),
    );
    all.push(part("lock", "Lock the PC".to_owned(), "lock"));
    all.push(part("screens", "Screens off".to_owned(), "screenOff"));
    all
}

pub fn ids(personal: &[&'static Personal]) -> Vec<String> {
    parts(personal).into_iter().map(|part| part.id).collect()
}

pub fn covers(id: &str, personal: &[&'static Personal]) -> bool {
    ["displays-off", "displays-on"].contains(&id) || ids(personal).iter().any(|part| part == id)
}

fn chosen(
    kept: &Leaving,
    personal: &[&'static Personal],
    allowed: fn(&[Step]) -> bool,
) -> Vec<Part> {
    parts(personal)
        .into_iter()
        .filter(|part| !kept.without.contains(&part.id) && allowed(&part.leave))
        .collect()
}

fn words(parts: &[Part]) -> String {
    if parts.is_empty() {
        return "Nothing is chosen".to_owned();
    }
    parts
        .iter()
        .map(|part| part.title.as_str())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn state(
    kept: &Leaving,
    personal: &[&'static Personal],
    allowed: fn(&[Step]) -> bool,
    blocked: Option<String>,
) -> Value {
    json!({
        "on": kept.on,
        "after": kept.after,
        "times": TIMES
            .iter()
            .map(|(seconds, title, _)| json!({"value": seconds, "title": title}))
            .collect::<Vec<_>>(),
        "parts": parts(personal)
            .iter()
            .filter(|part| allowed(&part.leave))
            .map(|part| json!({
                "id": part.id,
                "title": part.title,
                "icon": part.icon,
                "on": !kept.without.contains(&part.id),
            }))
            .collect::<Vec<_>>(),
        "blocked": blocked.filter(|_| kept.on),
    })
}

fn carry(parts: impl IntoIterator<Item = Vec<Step>>, undoing: bool) {
    for steps in parts {
        if let Err(why) = routines::perform(&steps, "", undoing) {
            crate::log::write(&format!("leaving: {why}"));
            overlay::tell(Tone::Problem, &format!("Leaving: {why}"));
        }
    }
}

fn holds(calls: &Value, film: &Value) -> bool {
    calls.as_array().is_some_and(|calls| !calls.is_empty())
        || film["full"] == true && film["playing"] != false
}

pub fn run(hub: &Hub, config: &Config) -> ! {
    let mut undo = Vec::new();
    loop {
        let kept = config.read(|settings| settings.senses.leaving.clone());
        let on = watches(config);
        let now = now_ms();
        let idle = routines::idle_ms();
        let signs = SHARED
            .room
            .lock()
            .unwrap()
            .signs(now, now.saturating_sub(idle));
        let signs = Signs {
            busy: holds(
                &hub.last("call").unwrap_or_default(),
                &hub.last("film").unwrap_or_default(),
            ),
            ..signs
        };
        let near = on && now.saturating_sub(signs.used) >= kept.quiet().max(NEAR * 1_000);
        let (turn, news) = {
            let mut watch = SHARED.watch.lock().unwrap();
            let before = (watch.near, watch.stage);
            watch.near = near;
            let turn = watch.step(now, on.then_some(kept.after), &signs);
            (turn, before != (watch.near, watch.stage))
        };
        let chosen = chosen(&kept, &config.personal(), routines::allowed);
        hub.publish(
            TOPIC,
            &SHARED
                .watch
                .lock()
                .unwrap()
                .shown(&words(&chosen), unseeing().filter(|_| on)),
        );
        if news {
            routines::wake_rules();
        }
        match turn {
            Some(Turn::Leave) => {
                undo = chosen.iter().map(|part| part.back.clone()).collect();
                carry(chosen.into_iter().map(|part| part.leave), false);
            }
            Some(Turn::Back) => carry(undo.drain(..), true),
            None => {}
        }
        let watch = SHARED.watch.lock().unwrap();
        let rest = match watch.stage {
            Stage::Here if !on => {
                if !watches(config) {
                    drop(NEWS.wait(watch));
                }
                continue;
            }
            Stage::Here if !near => (kept.quiet().max(NEAR * 1_000))
                .saturating_sub(idle)
                .clamp(500, 5_000),
            Stage::Soon { .. } => 200,
            _ => 500,
        };
        drop(NEWS.wait_timeout(watch, Duration::from_millis(rest)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::personal::tests::helper;

    const USED: u64 = 1_000_000;

    fn walked(at: u64) -> Signs {
        Signs {
            used: USED,
            left: Some(Left {
                since: at,
                unseen: false,
            }),
            ..Signs::default()
        }
    }

    fn run(
        watch: &mut Watch,
        seconds: std::ops::Range<u64>,
        after: Option<u64>,
        signs: impl Fn(u64) -> Signs,
    ) -> Vec<(u64, Turn)> {
        seconds
            .filter_map(|second| {
                let now = USED + second * 1_000;
                Some((second, watch.step(now, after, &signs(now))?))
            })
            .collect()
    }

    fn counting(watch: &Watch) -> bool {
        matches!(watch.stage, Stage::Soon { trial: false, .. })
    }

    #[test]
    fn whoever_walks_away_is_gone_after_the_time_that_was_chosen() {
        for (after, ..) in TIMES {
            let mut watch = Watch::default();
            let gone = |_: u64| walked(USED + 3_000);
            assert!(run(&mut watch, 0..after - 2, Some(after), gone).is_empty());
            assert!(!counting(&watch), "{after}");
            assert!(run(&mut watch, after - 2..after - 1, Some(after), gone).is_empty());
            assert!(counting(&watch), "{after}");
            assert_eq!(
                run(&mut watch, after - 1..2 * after + 60, Some(after), gone),
                [(after + 3, Turn::Leave)]
            );
        }
    }

    #[test]
    fn nobody_is_sent_away_who_was_not_seen_to_leave() {
        let mut watch = Watch::default();
        let still = |_: u64| Signs {
            used: USED,
            ..Signs::default()
        };
        assert!(run(&mut watch, 0..7_200, Some(10), still).is_empty());
        let on_a_call = |_: u64| Signs {
            busy: true,
            ..walked(USED + 3_000)
        };
        assert!(run(&mut watch, 0..7_200, Some(10), on_a_call).is_empty());
        assert_eq!(watch.stage, Stage::Here);
    }

    #[test]
    fn a_call_or_a_film_that_fills_the_screen_keeps_everything_on() {
        let film = |full: bool, playing: Value| json!({"full": full, "playing": playing});
        assert!(holds(&json!([{"id": "1"}]), &Value::Null));
        assert!(holds(&json!([]), &film(true, json!(true))));
        assert!(holds(&Value::Null, &film(true, Value::Null)));
        for ended in [
            film(true, json!(false)),
            film(false, json!(true)),
            Value::Null,
        ] {
            assert!(!holds(&json!([]), &ended), "{ended}");
        }
    }

    #[test]
    fn a_camera_that_saw_an_empty_room_while_somebody_typed_is_not_believed() {
        let mut watch = Watch::default();
        let typed = |_: u64| walked(USED - LAST_WORD - 1);
        assert!(run(&mut watch, 0..7_200, Some(10), typed).is_empty());
        let missed = |since: u64| {
            move |_: u64| Signs {
                left: Some(Left {
                    since,
                    unseen: true,
                }),
                ..walked(0)
            }
        };
        assert!(run(&mut watch, 0..7_200, Some(30), missed(USED - 1)).is_empty());
        assert_eq!(
            run(&mut watch, 20..100, Some(30), missed(USED + 4_000)),
            [(30, Turn::Leave)]
        );
    }

    #[test]
    fn any_sign_of_you_ends_the_countdown() {
        for sign in [
            Signs {
                used: USED + 27_000,
                ..walked(USED)
            },
            Signs {
                left: None,
                seen: true,
                ..walked(USED)
            },
            Signs {
                left: None,
                ..walked(USED)
            },
        ] {
            let mut watch = Watch::default();
            let gone = |_: u64| walked(USED);
            assert!(run(&mut watch, 0..27, Some(30), gone).is_empty());
            assert!(counting(&watch));
            assert!(run(&mut watch, 27..200, Some(30), |_| sign).is_empty());
            assert_eq!(watch.stage, Stage::Here);
        }
    }

    #[test]
    fn you_are_back_with_a_key_at_once_and_to_the_camera_when_the_lights_have_settled() {
        let away = || Watch {
            stage: Stage::Away { since: USED },
            ..Watch::default()
        };
        let typed = |_: u64| Signs {
            used: USED + 3_000,
            ..walked(USED)
        };
        assert_eq!(run(&mut away(), 3..10, Some(30), typed), [(3, Turn::Back)]);
        let seen = |_: u64| Signs {
            left: None,
            seen: true,
            ..walked(USED)
        };
        assert_eq!(run(&mut away(), 0..60, Some(30), seen), [(20, Turn::Back)]);
        let gone = |_: u64| walked(USED);
        assert!(run(&mut away(), 0..7_200, Some(30), gone).is_empty());
        assert_eq!(run(&mut away(), 0..9, None, gone), [(0, Turn::Back)]);
    }

    #[test]
    fn a_try_shows_everything_and_does_nothing() {
        let mut watch = Watch::default();
        watch.rehearse(USED).unwrap();
        let shown = watch.shown("Lock the PC", None);
        assert_eq!(
            (&shown["ends"], &shown["trial"]),
            (&json!(USED + COUNT), &json!(true))
        );
        let typing = |now: u64| Signs {
            used: now,
            ..Signs::default()
        };
        assert!(run(&mut watch, 0..6, None, typing).is_empty());
        let shown = watch.shown("Lock the PC", Some("No camera".to_owned()));
        assert_eq!(
            shown,
            json!({"trial": true, "does": "Lock the PC", "blocked": "No camera"})
        );
        assert!(run(&mut watch, 6..30, None, typing).is_empty());
        assert_eq!(watch.shown("", None), Value::Null);
        watch.rehearse(USED).unwrap();
        watch.stay();
        assert_eq!(watch.stage, Stage::Here);
        watch.stage = Stage::Away { since: USED };
        assert!(watch.rehearse(USED).is_err());
        watch.stay();
        assert_eq!(watch.stage, Stage::Away { since: USED });
    }

    #[test]
    fn leaving_is_off_and_does_what_is_chosen_and_allowed() {
        let (folder, config) = helper("leaving");
        let personal = config.personal();
        let mut kept: Leaving = serde_json::from_value(json!({})).unwrap();
        assert_eq!(kept, Leaving::default());
        assert!(!kept.on);
        let does = |kept: &Leaving| words(&chosen(kept, &personal, |_| true));
        assert_eq!(
            does(&kept),
            "Pause music · Lights off · Lock the PC · Screens off"
        );
        let without_lock = |steps: &[Step]| steps.iter().all(|step| step.run["what"] != "lock");
        assert_eq!(
            words(&chosen(&kept, &personal, without_lock)),
            "Pause music · Lights off · Screens off"
        );
        let known = ids(&personal);
        for (part, on) in [("lock", false), ("pause", false), ("lock", true)] {
            kept.change(&json!({"part": part, "does": on}), &known)
                .unwrap();
        }
        kept.change(&json!({"on": true, "after": 10}), &known)
            .unwrap();
        assert_eq!(does(&kept), "Lights off · Lock the PC · Screens off");
        assert_eq!((kept.on, kept.after, kept.quiet()), (true, 10, 0));
        assert!(kept.change(&json!({"after": 11}), &known).is_err());
        assert!(kept.change(&json!({"part": "unlock"}), &known).is_err());
        assert!(covers("lock", &personal) && covers("helper.lights", &personal));
        assert!(!covers("mute-away", &personal) && !covers("sleep", &personal));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn coming_back_undoes_only_what_can_be_undone_and_never_unlocks() {
        let (folder, config) = helper("leaving-back");
        for part in parts(&config.personal()) {
            assert!(!part.leave.is_empty(), "{}", part.id);
            assert_eq!(part.back.is_empty(), part.id == "lock", "{}", part.id);
            for step in &part.leave {
                assert!(step.run["act"].is_string(), "{}", part.id);
            }
            if part.id == "pause" || part.id == "helper.lights" {
                assert_eq!(part.leave[0].run["back"], true, "{}", part.id);
                assert_eq!(part.back[0].run["back"], true, "{}", part.id);
            }
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
