use super::paths::{Given, Live, apart, closing};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

const PARTS: [&str; 8] = [
    include_str!("tasks/home.json"),
    include_str!("tasks/media.json"),
    include_str!("tasks/pc.json"),
    include_str!("tasks/self.json"),
    include_str!("tasks/sound.json"),
    include_str!("tasks/studio.json"),
    include_str!("tasks/time.json"),
    include_str!("tasks/work.json"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Is {
    Name,
    Choice,
    On,
    Number,
    Percent,
    Seconds,
    Minutes,
    Time,
    Date,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Harmless,
    Undoable,
    Lasting,
    Sends,
    Session,
}

impl Risk {
    pub fn asks(self) -> bool {
        matches!(self, Self::Lasting | Self::Sends | Self::Session)
    }
}

#[derive(Debug, Deserialize)]
pub struct Want {
    pub key: String,
    pub is: Is,
    pub about: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub from: Vec<String>,
    #[serde(default)]
    pub choices: Vec<(String, String)>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    #[serde(default)]
    pub needed: bool,
    pub usual: Option<Value>,
}

type Condition = (String, String, Value);

#[derive(Debug, Deserialize)]
pub struct Route {
    #[serde(default)]
    pub when: Vec<Condition>,
    pub run: Vec<Value>,
    pub undo: Option<Back>,
}

#[derive(Debug, Deserialize)]
pub struct Already {
    pub when: Vec<Condition>,
    pub say: String,
}

#[derive(Debug, Deserialize)]
pub struct Back {
    pub task: String,
    #[serde(default)]
    pub was: Map<String, Value>,
    pub flip: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Said {
    Plain(String),
    With {
        text: String,
        #[serde(default)]
        with: Map<String, Value>,
    },
}

#[derive(Debug, Deserialize)]
pub struct Task {
    pub task: String,
    pub means: String,
    pub values: Vec<Want>,
    pub routes: Vec<Route>,
    pub risk: Risk,
    pub already: Option<Already>,
    pub undo: Option<Back>,
    #[serde(default)]
    pub done: String,
    pub answer: Option<Telling>,
    pub ask: Option<String>,
    #[serde(default)]
    yields: Vec<String>,
    pub said: Vec<Said>,
}

#[derive(Debug, Deserialize)]
pub struct Way {
    pub read: String,
    pub say: String,
    #[serde(default)]
    pub whole: bool,
}

#[derive(Debug, Deserialize)]
pub struct Telling {
    pub ways: Vec<Way>,
    pub none: Option<String>,
    pub lead: Option<String>,
    pub most: Option<usize>,
    pub last: Option<usize>,
    pub sort: Option<String>,
    pub only: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Fact {
    pub fact: String,
    pub means: String,
    pub of: Option<String>,
    #[serde(default)]
    pub from: Vec<String>,
    #[serde(default)]
    pub any: bool,
    #[serde(flatten)]
    pub tells: Telling,
    #[serde(default)]
    pub quiet: bool,
    #[serde(default)]
    pub shows: bool,
    #[serde(default)]
    yields: Vec<String>,
    pub said: Vec<Said>,
}

#[derive(Deserialize)]
struct Part {
    tasks: Vec<Task>,
    facts: Vec<Fact>,
}

pub struct Known {
    pub tasks: BTreeMap<String, Task>,
    pub facts: BTreeMap<String, Fact>,
}

pub static KNOWN: LazyLock<Known> = LazyLock::new(|| {
    let (mut tasks, mut facts) = (BTreeMap::new(), BTreeMap::new());
    for part in PARTS {
        let part = serde_json::from_str::<Part>(part).expect("the tasks are complete");
        tasks.extend(part.tasks.into_iter().map(|task| (task.task.clone(), task)));
        facts.extend(part.facts.into_iter().map(|fact| (fact.fact.clone(), fact)));
    }
    for fact in facts.values_mut().filter(|fact| fact.from.is_empty()) {
        fact.from = named_in(fact, &tasks);
    }
    Known { tasks, facts }
});

fn named_in(fact: &Fact, tasks: &BTreeMap<String, Task>) -> Vec<String> {
    let Some(kind) = &fact.of else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for one in fact
        .tells
        .ways
        .iter()
        .flat_map(|way| apart(&way.read, " ?? "))
        .flat_map(|one| apart(one, " + "))
    {
        if let Some((list, field)) = one
            .split_once("={of}]")
            .and_then(|(before, _)| before.rsplit_once('['))
        {
            let source = format!("{list}|{field}");
            if !found.contains(&source) {
                found.push(source);
            }
        }
    }
    if found.is_empty() {
        let same = tasks
            .values()
            .flat_map(|task| &task.values)
            .find(|want| want.kind == *kind);
        found.extend(same.into_iter().flat_map(|want| want.from.clone()));
    }
    found
}

impl Said {
    pub fn text(&self) -> &str {
        match self {
            Self::Plain(text) | Self::With { text, .. } => text,
        }
    }

    pub fn whole(&self) -> Option<BTreeMap<String, String>> {
        if self.text().contains('[') {
            return None;
        }
        Some(match self {
            Self::Plain(_) => BTreeMap::new(),
            Self::With { with, .. } => with
                .iter()
                .map(|(key, value)| (key.clone(), super::paths::text(value)))
                .collect(),
        })
    }
}

pub fn plain(said: &str) -> String {
    let mut made = String::new();
    let mut rest = said;
    while let Some((before, mark)) = rest.split_once('[') {
        let (inner, after) = mark.split_once(']').unwrap_or((mark, ""));
        made.push_str(before);
        made.push_str(inner.split_once(':').map_or(inner, |(_, words)| words));
        rest = after;
    }
    made + rest
}

impl Want {
    pub fn named(kind: &str, from: &[String]) -> Self {
        Self {
            key: "of".to_owned(),
            is: Is::Name,
            about: String::new(),
            kind: kind.to_owned(),
            from: from.to_vec(),
            choices: Vec::new(),
            min: None,
            max: None,
            needed: false,
            usual: None,
        }
    }

    fn shape(&self) -> String {
        let kind = match self.is {
            Is::Name if self.needed => self.kind.clone(),
            Is::Name => format!("{} or none", self.kind),
            Is::Choice => self
                .choices
                .iter()
                .map(|(_, name)| name.split(',').next().unwrap_or_default())
                .collect::<Vec<_>>()
                .join("|"),
            Is::On => "on|off".to_owned(),
            Is::Number | Is::Percent => "number".to_owned(),
            Is::Seconds | Is::Minutes => "time".to_owned(),
            Is::Time => "clock".to_owned(),
            Is::Date => "date".to_owned(),
            Is::Text => "text".to_owned(),
        };
        format!("{}: {kind}", self.key)
    }

    fn lesson(&self) -> Value {
        json!({
            "key": self.key,
            "is": match self.is {
                Is::Name => "name",
                Is::Choice | Is::On => "choice",
                Is::Number | Is::Percent => "number",
                Is::Seconds | Is::Minutes => "length",
                Is::Time => "clock",
                Is::Date | Is::Text => "text",
            },
            "shape": self.shape(),
            "about": self.about,
            "kind": self.kind,
            "needed": self.needed,
            "sought": self.from.iter().any(|source| source.ends_with("|seek")),
            "choices": match self.is {
                Is::On => vec!["on", "off"],
                _ => self
                    .choices
                    .iter()
                    .map(|(_, name)| name.split(',').next().unwrap_or_default())
                    .collect(),
            },
        })
    }
}

impl Task {
    pub fn want(&self, key: &str) -> Option<&Want> {
        self.values.iter().find(|want| want.key == key)
    }

    pub fn route(&self, live: &Live, given: &Given) -> Option<&Route> {
        self.routes
            .iter()
            .find(|route| route.when.iter().all(|one| live.holds(one, given)))
    }

    pub fn backs(&self) -> impl Iterator<Item = &Back> {
        let ways = self.routes.iter().filter_map(|route| route.undo.as_ref());
        ways.chain(&self.undo)
    }

    pub fn topics(&self) -> BTreeSet<&str> {
        let mut found = BTreeSet::new();
        for route in &self.routes {
            for (left, _, _) in &route.when {
                paths_in(left, &mut found);
            }
            route.run.iter().for_each(|run| texts(run, &mut found));
        }
        for (left, _, _) in self.already.iter().flat_map(|already| &already.when) {
            paths_in(left, &mut found);
        }
        for was in self.backs().flat_map(|undo| undo.was.values()) {
            match was {
                Value::String(path) if path.starts_with('?') => filled_in(path, &mut found),
                Value::String(path) => paths_in(path, &mut found),
                Value::Object(fields) => fields
                    .values()
                    .filter_map(Value::as_str)
                    .for_each(|path| paths_in(path, &mut found)),
                _ => {}
            }
        }
        for want in &self.values {
            want.from.iter().for_each(|from| paths_in(from, &mut found));
            if let Some(usual) = want.usual.as_ref().and_then(Value::as_str) {
                paths_in(usual, &mut found);
            }
        }
        found
    }

    pub fn lesson(&self) -> Value {
        json!({
            "id": self.task,
            "means": self.means,
            "values": self.values.iter().map(Want::lesson).collect::<Vec<_>>(),
            "yields": self.yields,
            "say": self.said.iter().map(Said::text).collect::<Vec<_>>(),
        })
    }
}

impl Fact {
    pub fn topics(&self) -> BTreeSet<&str> {
        let mut found = BTreeSet::new();
        for way in &self.tells.ways {
            paths_in(&way.read, &mut found);
        }
        self.from.iter().for_each(|from| paths_in(from, &mut found));
        self.tells
            .only
            .iter()
            .for_each(|only| paths_in(only, &mut found));
        found
    }

    pub fn lesson(&self) -> Value {
        let mut means = self.means.clone();
        if let Some(first) = means.get_mut(..1) {
            first.make_ascii_lowercase();
        }
        json!({
            "id": format!("?{}", self.fact),
            "means": format!("tell {means}"),
            "values": self
                .of
                .iter()
                .map(|kind| json!({"key": "of", "is": "name", "shape": "", "kind": kind, "needed": false, "choices": []}))
                .collect::<Vec<_>>(),
            "yields": self.yields,
            "say": self.said.iter().map(Said::text).collect::<Vec<_>>(),
        })
    }
}

pub fn topics_of(source: &str) -> BTreeSet<&str> {
    let mut found = BTreeSet::new();
    paths_in(source, &mut found);
    found
}

fn texts<'a>(value: &'a Value, found: &mut BTreeSet<&'a str>) {
    match value {
        Value::String(text) => filled_in(text, found),
        Value::Array(all) => all.iter().for_each(|one| texts(one, found)),
        Value::Object(map) => map.values().for_each(|one| texts(one, found)),
        _ => {}
    }
}

fn filled_in<'a>(text: &'a str, found: &mut BTreeSet<&'a str>) {
    for (at, _) in text.match_indices("{=") {
        let inner = &text[at..];
        paths_in(&inner[2..closing(inner)], found);
    }
}

fn paths_in<'a>(path: &'a str, found: &mut BTreeSet<&'a str>) {
    for one in apart(path, " ?? ")
        .into_iter()
        .flat_map(|one| apart(one, " + "))
    {
        filled_in(one, found);
        if let Some(special) = one.strip_prefix('@') {
            let end = special.find([':', '[', '|', '.']).unwrap_or(special.len());
            found.extend(super::special::topics(&special[..end]));
            if let Some(inner) = special.splitn(3, ':').nth(2) {
                paths_in(inner, found);
            }
        } else if !one.starts_with(['{', '=', '?']) && !one.starts_with("ask") {
            found.insert(&one[..one.find(['.', '[', '|']).unwrap_or(one.len())]);
        }
    }
}
