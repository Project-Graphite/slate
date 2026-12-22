use super::{Kept, world::World};
use crate::config::Config;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const LINGER: u64 = 4;
pub const TESTED: u64 = 5_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Condition {
    pub kind: String,
    pub name: String,
    pub op: String,
    pub value: Option<f64>,
    pub release: Option<f64>,
    pub arg: String,
    pub not: bool,
    pub of: Vec<Condition>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    pub kind: String,
    pub label: String,
    pub text: String,
    pub page: String,
    pub run: Value,
    pub key: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub on: bool,
    pub when: Option<Condition>,
    pub then: Vec<Step>,
    pub after: Vec<Step>,
    pub hold: u64,
    pub keep: Option<u64>,
    pub rest: u64,
    pub back: bool,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            on: true,
            when: None,
            then: Vec::new(),
            after: Vec::new(),
            hold: 0,
            keep: None,
            rest: 0,
            back: true,
        }
    }
}

#[derive(Serialize)]
pub struct Kind {
    pub id: &'static str,
    pub title: &'static str,
    pub says: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub value: Option<f64>,
    pub ops: &'static [&'static str],
    pub arg: &'static str,
    #[serde(skip)]
    pub topic: &'static str,
}

const PLAIN: Kind = Kind {
    id: "",
    title: "",
    says: "",
    name: "",
    unit: "",
    value: None,
    ops: &[],
    arg: "",
    topic: "",
};
const LEVELS: &[&str] = &[">", "<"];
const COMPARED: &[&str] = &["on", ">", ">=", "<", "<=", "="];

const fn level(
    id: &'static str,
    title: &'static str,
    says: &'static str,
    unit: &'static str,
    value: f64,
    topic: &'static str,
) -> Kind {
    Kind {
        id,
        title,
        says,
        unit,
        value: Some(value),
        ops: LEVELS,
        topic,
        ..PLAIN
    }
}

const fn named(
    id: &'static str,
    title: &'static str,
    says: &'static str,
    name: &'static str,
    topic: &'static str,
) -> Kind {
    Kind {
        id,
        title,
        says,
        name,
        topic,
        ..PLAIN
    }
}

pub const KINDS: &[Kind] = &[
    named(
        "app",
        "An app is in front",
        "{name} is in front",
        "code.exe|devenv.exe",
        "front",
    ),
    named(
        "running",
        "An app is running",
        "{name} is running",
        "obs64.exe",
        "",
    ),
    named(
        "fullscreen",
        "An app fills the screen",
        "an app fills the screen",
        "",
        "front",
    ),
    named(
        "game",
        "A game is running",
        "a game is running",
        "",
        "games",
    ),
    named("locked", "The PC is locked", "the PC is locked", "", "pc"),
    Kind {
        id: "idle",
        title: "Nobody touches the PC",
        says: "nobody has touched the PC for {value} min",
        unit: "min",
        value: Some(5.0),
        ..PLAIN
    },
    named(
        "unplugged",
        "The PC runs on battery",
        "the PC runs on battery",
        "",
        "",
    ),
    Kind {
        id: "time",
        title: "Time of day",
        says: "it is {arg}",
        arg: "22:00-07:00",
        ..PLAIN
    },
    Kind {
        id: "days",
        title: "Day of the week",
        says: "it is {arg}",
        arg: "mon,tue or weekdays",
        ..PLAIN
    },
    named(
        "newday",
        "A new day starts",
        "you first use the PC that day",
        "",
        "",
    ),
    level(
        "cpu",
        "CPU load",
        "CPU load is {op} {value} %",
        "%",
        90.0,
        "stats",
    ),
    level(
        "gpu",
        "GPU load",
        "GPU load is {op} {value} %",
        "%",
        90.0,
        "stats",
    ),
    level(
        "memory",
        "Memory in use",
        "memory is {op} {value} %",
        "%",
        90.0,
        "stats",
    ),
    level(
        "cputemp",
        "CPU temperature",
        "the CPU is {op} {value} °C",
        "°C",
        85.0,
        "sensors",
    ),
    level(
        "gputemp",
        "GPU temperature",
        "the GPU is {op} {value} °C",
        "°C",
        80.0,
        "stats",
    ),
    Kind {
        id: "battery",
        title: "Battery level",
        says: "the battery of {name} is {op} {value} %",
        name: "Empty for the PC, or part of a device name",
        unit: "%",
        value: Some(20.0),
        ops: LEVELS,
        topic: "batteries",
        ..PLAIN
    },
    named(
        "music",
        "Music or video plays",
        "something plays in {name}",
        "Any app, or part of its name",
        "media",
    ),
    named(
        "mic",
        "The microphone is in use",
        "the microphone is used by {name}",
        "Any app, or part of its name",
        "privacy",
    ),
    named(
        "camera",
        "The camera is in use",
        "the camera is used by {name}",
        "Any app, or part of its name",
        "privacy",
    ),
    named("live", "OBS is live or recording", "OBS is live", "", "obs"),
    named(
        "agent",
        "An agent waits for you",
        "an agent waits",
        "",
        "agents",
    ),
    named(
        "offline",
        "The internet is gone",
        "the internet is gone",
        "",
        "",
    ),
    named(
        "website",
        "A website is down",
        "{name} is down",
        "Any site, or part of its name",
        "websites",
    ),
    named(
        "checks",
        "GitHub checks fail",
        "checks fail on {name}",
        "Any repository, or part of its name",
        "github",
    ),
    named(
        "review",
        "A review is asked of you",
        "a review waits for you",
        "",
        "github",
    ),
    Kind {
        id: "pushed",
        title: "A pushed value",
        says: "the value {name} is {op} {arg}",
        name: "Name of the value",
        ops: COMPARED,
        arg: "Number or text",
        topic: "pushed",
        ..PLAIN
    },
    Kind {
        id: "mqtt",
        title: "An MQTT value",
        says: "the MQTT value {name} is {op} {arg}",
        name: "Name of the value",
        ops: COMPARED,
        arg: "Number or text",
        topic: "mqtt",
        ..PLAIN
    },
    named(
        "event",
        "A calendar event is on",
        "an event {name} is on",
        "Any event, or part of its title",
        "calendar",
    ),
    Kind {
        id: "soon",
        title: "A calendar event starts soon",
        says: "an event {name} starts within {value} min",
        name: "Any event, or part of its title",
        unit: "min",
        value: Some(10.0),
        topic: "calendar",
        ..PLAIN
    },
];

pub fn kind(id: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.id == id)
}

impl Condition {
    pub fn each(&self, visit: &mut impl FnMut(&Condition)) {
        visit(self);
        self.of.iter().for_each(|child| child.each(visit));
    }

    fn says(&self) -> String {
        let words = match self.kind.as_str() {
            "all" | "any" => {
                let joined = if self.kind == "all" { " and " } else { " or " };
                let parts = self.of.iter().map(Condition::says).collect::<Vec<_>>();
                format!("({})", parts.join(joined))
            }
            id => kind(id)
                .map_or(id, |kind| kind.says)
                .replace(
                    "{name}",
                    if self.name.is_empty() {
                        "anything"
                    } else {
                        &self.name
                    },
                )
                .replace(
                    "{op}",
                    match self.op.as_str() {
                        "<" => "below",
                        "<=" => "at most",
                        ">=" => "at least",
                        "=" => "exactly",
                        "on" => "on",
                        _ => "above",
                    },
                )
                .replace(
                    "{value}",
                    &self
                        .value
                        .map_or_else(String::new, |value| value.to_string()),
                )
                .replace(
                    "{arg}",
                    &match self.value {
                        Some(value) if matches!(self.kind.as_str(), "pushed" | "mqtt") => {
                            value.to_string()
                        }
                        _ => self.arg.clone(),
                    },
                )
                .trim_end()
                .to_owned(),
        };
        if self.not {
            format!("not ({words})")
        } else {
            words
        }
    }

    fn check(&self, depth: usize) -> Result<(), String> {
        if matches!(self.kind.as_str(), "all" | "any") {
            if self.of.is_empty() || depth > 2 {
                return Err("A group needs a condition, and groups go three deep".to_owned());
            }
            return self.of.iter().try_for_each(|child| child.check(depth + 1));
        }
        let kind = kind(&self.kind).ok_or("Choose what the rule waits for")?;
        if !kind.ops.is_empty() && !kind.ops.contains(&self.op.as_str()) {
            return Err(format!("Choose how to compare for “{}”", kind.title));
        }
        if kind.value.is_some() && self.value.is_none() {
            return Err(format!("Give a number for “{}”", kind.title));
        }
        if matches!(self.kind.as_str(), "running" | "app" | "pushed" | "mqtt")
            && self.name.is_empty()
        {
            return Err(format!("Give a name for “{}”", kind.title));
        }
        if self.kind == "time" && super::world::window(&self.arg).is_none() {
            return Err("Write the time as 22:00-07:00".to_owned());
        }
        if self.kind == "days" && super::world::days(&self.arg) == 0 {
            return Err("Write days as mon,tue or weekdays".to_owned());
        }
        match (self.release, self.value) {
            (Some(release), Some(value))
                if (self.op.starts_with('>') && release > value)
                    || (self.op.starts_with('<') && release < value) =>
            {
                Err("The release number has to be on the way back".to_owned())
            }
            _ => Ok(()),
        }
    }
}

impl Rule {
    pub fn says(&self) -> String {
        let steps = |steps: &[Step]| {
            steps
                .iter()
                .map(|step| match step.kind.as_str() {
                    "page" => "turn to a page".to_owned(),
                    "message" => format!("show “{}”", step.text),
                    "notify" => format!("tell the PC “{}”", step.text),
                    "dim" => "dim the tablet".to_owned(),
                    _ => step.label.clone(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut said = match &self.when {
            Some(condition) => format!("When {}", condition.says()),
            None => "When switched on".to_owned(),
        };
        if self.hold > 0 {
            said.push_str(&format!(" for {} s", self.hold));
        }
        said.push_str(&format!(": {}", steps(&self.then)));
        if !self.after.is_empty() {
            said.push_str(&format!(". At the end: {}", steps(&self.after)));
        }
        said
    }

    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Give the rule a name".to_owned());
        }
        if self.then.is_empty() {
            return Err("Say what the rule does".to_owned());
        }
        for step in self.then.iter().chain(&self.after) {
            let complete = match step.kind.as_str() {
                "page" => !step.page.is_empty(),
                "message" | "notify" => !step.text.trim().is_empty(),
                "dim" => true,
                "key" => step.key.is_object(),
                "run" => step.run["act"]
                    .as_str()
                    .is_some_and(|act| !act.starts_with("rules.") && act != "routine.range"),
                _ => false,
            };
            if !complete {
                return Err("One of the actions is not complete".to_owned());
            }
        }
        self.when
            .as_ref()
            .map_or(Ok(()), |condition| condition.check(0))
    }

    fn linger(&self) -> u64 {
        self.keep.unwrap_or_else(|| {
            let mut steady = true;
            if let Some(condition) = &self.when {
                condition.each(&mut |one| {
                    steady &= matches!(
                        one.kind.as_str(),
                        "all" | "any" | "app" | "fullscreen" | "locked" | "time" | "days"
                    );
                });
            }
            if steady { 0 } else { LINGER }
        })
    }
}

#[derive(Default)]
struct Track {
    rule: Rule,
    yes: Option<u64>,
    no: Option<u64>,
    since: Option<u64>,
    fired: Option<u64>,
    forced: Option<u64>,
    latched: HashSet<String>,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Started(Rule),
    Ended(Rule),
}

#[derive(Default)]
pub struct Engine {
    tracks: HashMap<String, Track>,
    pub paused: Option<u64>,
}

fn holds(condition: &Condition, path: &str, world: &World, latched: &mut HashSet<String>) -> bool {
    let result = match condition.kind.as_str() {
        "all" | "any" => {
            let parts = condition
                .of
                .iter()
                .enumerate()
                .map(|(at, child)| holds(child, &format!("{path}/{at}"), world, latched))
                .collect::<Vec<_>>();
            if condition.kind == "all" {
                parts.iter().all(|part| *part)
            } else {
                parts.iter().any(|part| *part)
            }
        }
        _ => {
            let now = world.check(condition, latched.contains(path));
            if condition.release.is_some() && now {
                latched.insert(path.to_owned());
            } else {
                latched.remove(path);
            }
            now
        }
    };
    result != condition.not
}

impl Engine {
    pub fn step(&mut self, rules: &[Rule], world: &World, now: u64) -> Vec<Event> {
        let mut events = Vec::new();
        if self.paused.is_some_and(|until| until <= now) {
            self.paused = None;
        }
        let paused = self.paused.is_some();
        self.tracks.retain(|id, track| {
            let kept = rules.iter().any(|rule| {
                rule.id == *id && rule.on && *rule == track.rule && !(paused && rule.when.is_some())
            });
            if !kept && track.since.is_some() {
                events.push(Event::Ended(track.rule.clone()));
            }
            kept
        });
        for rule in rules.iter().filter(|rule| rule.on) {
            if paused && rule.when.is_some() {
                continue;
            }
            let track = self.tracks.entry(rule.id.clone()).or_insert_with(|| Track {
                rule: rule.clone(),
                ..Track::default()
            });
            let forced = track.forced.is_some_and(|until| until > now);
            let Some(condition) = &rule.when else {
                if track.forced.is_some() && !forced && track.since.take().is_some() {
                    track.forced = None;
                    events.push(Event::Ended(rule.clone()));
                }
                continue;
            };
            let yes = holds(condition, "", world, &mut track.latched) || forced;
            if yes {
                track.no = None;
                track.yes.get_or_insert(now);
            } else {
                track.yes = None;
                track.no.get_or_insert(now);
            }
            let held = track
                .yes
                .is_some_and(|since| forced || now - since >= rule.hold * 1_000);
            let rested = track
                .fired
                .is_none_or(|fired| now - fired >= rule.rest * 60_000);
            if held && rested && track.since.is_none() {
                track.since = Some(now);
                track.fired = Some(now);
                events.push(Event::Started(rule.clone()));
            } else if track
                .no
                .is_some_and(|since| now - since >= rule.linger() * 1_000)
                && track.since.take().is_some()
            {
                events.push(Event::Ended(rule.clone()));
            }
        }
        events
    }

    pub fn start(&mut self, rule: &Rule, now: u64, until: Option<u64>) -> Option<Event> {
        let track = self.tracks.entry(rule.id.clone()).or_insert_with(|| Track {
            rule: rule.clone(),
            ..Track::default()
        });
        track.forced = Some(until.unwrap_or(u64::MAX));
        track.since.is_none().then(|| {
            track.since = Some(now);
            Event::Started(rule.clone())
        })
    }

    pub fn stop(&mut self, id: &str) -> Option<Event> {
        let track = self.tracks.get_mut(id)?;
        track.forced = None;
        track.since.take()?;
        Some(Event::Ended(track.rule.clone()))
    }

    pub fn holding(&self, id: &str) -> Option<u64> {
        self.tracks.get(id)?.since
    }

    pub fn busy(&self) -> bool {
        self.paused.is_some() || self.tracks.values().any(|track| track.forced.is_some())
    }
}

pub fn state(config: &Config, engine: &Engine) -> Value {
    let rules = config.read(|settings| settings.routines.rules.clone());
    json!({
        "paused": engine.paused,
        "holding": rules
            .iter()
            .filter_map(|rule| engine.holding(&rule.id).map(|since| json!({"id": rule.id, "since": since})))
            .collect::<Vec<_>>(),
        "rules": rules
            .iter()
            .map(|rule| {
                let mut shown = json!(rule);
                shown["says"] = rule.says().into();
                shown
            })
            .collect::<Vec<_>>(),
    })
}

pub fn save(kept: &mut Kept, mut rule: Rule) -> Result<String, String> {
    rule.check()?;
    let said = format!("{} is saved", rule.name);
    match kept.rules.iter_mut().find(|known| known.id == rule.id) {
        Some(known) => *known = rule,
        None => {
            rule.id = super::fresh();
            kept.rules.push(rule);
        }
    }
    Ok(said)
}

pub fn adopt(kept: &mut Kept, pages: &Value, back: bool) -> Result<usize, String> {
    let mut found = pages
        .as_array()
        .ok_or("rules.adopt needs rules")?
        .iter()
        .map(|old| {
            let text = |key: &str| old[key].as_str().ok_or("That old rule is not complete");
            let program = text("program")?;
            Ok((program, text("title")?, text("page")?))
        })
        .collect::<Result<Vec<_>, &str>>()?;
    found.sort_by_key(|(program, ..)| *program == "*");
    let mut added = 0;
    for (program, title, page) in found {
        let when = if program == "*" {
            Condition {
                kind: "fullscreen".to_owned(),
                ..Condition::default()
            }
        } else {
            Condition {
                kind: "app".to_owned(),
                name: program.to_owned(),
                ..Condition::default()
            }
        };
        if kept.rules.iter().any(|rule| {
            rule.when.as_ref() == Some(&when) && rule.then.iter().any(|step| step.page == page)
        }) {
            continue;
        }
        kept.rules.push(Rule {
            id: super::fresh(),
            name: title.to_owned(),
            when: Some(when),
            then: vec![Step {
                kind: "page".to_owned(),
                page: page.to_owned(),
                ..Step::default()
            }],
            back,
            ..Rule::default()
        });
        added += 1;
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn when(kind: &str, op: &str, value: f64) -> Condition {
        Condition {
            kind: kind.to_owned(),
            op: op.to_owned(),
            value: Some(value),
            ..Condition::default()
        }
    }

    fn rule(condition: Condition) -> Rule {
        Rule {
            id: "r".to_owned(),
            name: "Busy".to_owned(),
            when: Some(condition),
            then: vec![Step {
                kind: "dim".to_owned(),
                ..Step::default()
            }],
            ..Rule::default()
        }
    }

    fn cpu(load: f64) -> World {
        World {
            topics: HashMap::from([("stats", json!({"cpu": load}))]),
            ..World::default()
        }
    }

    #[test]
    fn a_rule_waits_releases_low_and_lingers() {
        let mut condition = when("cpu", ">", 90.0);
        condition.release = Some(70.0);
        let rules = [Rule {
            hold: 10,
            ..rule(condition)
        }];
        let mut engine = Engine::default();
        assert!(engine.step(&rules, &cpu(95.0), 0).is_empty());
        assert!(engine.step(&rules, &cpu(95.0), 9_000).is_empty());
        assert_eq!(engine.step(&rules, &cpu(95.0), 10_000).len(), 1);
        assert!(engine.step(&rules, &cpu(80.0), 30_000).is_empty());
        assert!(engine.step(&rules, &cpu(60.0), 31_000).is_empty());
        assert!(engine.step(&rules, &cpu(60.0), 34_000).is_empty());
        assert_eq!(
            engine.step(&rules, &cpu(60.0), 35_000),
            [Event::Ended(rules[0].clone())]
        );
    }

    #[test]
    fn groups_not_rest_and_pause_decide_when_it_runs() {
        let mut unlocked = when("locked", "", 0.0);
        unlocked.not = true;
        let rules = [Rule {
            rest: 1,
            keep: Some(0),
            ..rule(Condition {
                kind: "all".to_owned(),
                of: vec![when("cpu", "<", 10.0), unlocked],
                ..Condition::default()
            })
        }];
        let mut engine = Engine::default();
        assert_eq!(engine.step(&rules, &cpu(5.0), 0).len(), 1);
        assert_eq!(engine.step(&rules, &cpu(50.0), 1_000).len(), 1);
        assert!(engine.step(&rules, &cpu(5.0), 2_000).is_empty());
        assert_eq!(engine.step(&rules, &cpu(5.0), 61_000).len(), 1);
        engine.paused = Some(3_600_000);
        assert_eq!(engine.step(&rules, &cpu(5.0), 62_000).len(), 1);
        assert!(engine.step(&rules, &cpu(5.0), 63_000).is_empty());
        assert_eq!(engine.step(&rules, &cpu(5.0), 3_600_001).len(), 1);
    }

    #[test]
    fn a_profile_runs_by_hand_and_an_edit_ends_the_old_rule() {
        let profile = Rule {
            when: None,
            ..rule(Condition::default())
        };
        let mut engine = Engine::default();
        let rules = [profile.clone()];
        assert!(engine.step(&rules, &World::default(), 0).is_empty());
        assert!(engine.start(&profile, 1, None).is_some());
        assert!(engine.step(&rules, &World::default(), 2).is_empty());
        assert!(engine.stop("r").is_some());
        assert!(engine.stop("r").is_none());
        engine.start(&profile, 3, None);
        let edited = Rule {
            name: "Quiet".to_owned(),
            ..profile.clone()
        };
        assert_eq!(
            engine.step(&[edited], &World::default(), 4),
            [Event::Ended(profile)]
        );
    }

    #[test]
    fn a_rule_says_what_it_does_and_refuses_half_of_one() {
        let good = rule(when("cpu", ">", 90.0));
        assert_eq!(good.says(), "When CPU load is above 90 %: dim the tablet");
        assert!(good.check().is_ok());
        assert!(rule(when("cpu", "", 90.0)).check().is_err());
        assert!(rule(when("nonsense", "", 1.0)).check().is_err());
        let mut backwards = when("cpu", ">", 50.0);
        backwards.release = Some(60.0);
        assert!(rule(backwards).check().is_err());
        assert!(
            Rule {
                then: vec![],
                ..good.clone()
            }
            .check()
            .is_err()
        );
        let looping = Step {
            kind: "run".to_owned(),
            run: json!({"act": "rules.pause"}),
            ..Step::default()
        };
        assert!(
            Rule {
                then: vec![looping],
                ..good
            }
            .check()
            .is_err()
        );
    }

    #[test]
    fn the_old_page_rules_move_over_once() {
        let mut kept = Kept::default();
        let old = json!([
            {"program": "*", "title": "Games", "page": "g"},
            {"program": "code.exe", "title": "Editor", "page": "d"},
        ]);
        assert_eq!(adopt(&mut kept, &old, true), Ok(2));
        assert_eq!(adopt(&mut kept, &old, true), Ok(0));
        assert_eq!(kept.rules[0].name, "Editor");
        assert_eq!(kept.rules[1].when.as_ref().unwrap().kind, "fullscreen");
        assert!(
            kept.rules
                .iter()
                .all(|rule| rule.check().is_ok() && rule.back)
        );
    }
}
