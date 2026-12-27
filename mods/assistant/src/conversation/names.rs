use super::paths::{Given, Held, Live, apart, inside, text};
use super::tasks::{KNOWN, Want, plain};
use super::words::number;
use crate::collect::voice::phrases::{Named, Word, close, words};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

const LONGEST: usize = 6;
const BEGINNING: usize = 5;
pub const MOST: usize = 4;
pub const SHARES: [&str; 3] = ["widget", "Slate feature", "page"];
const ALSO: [(&str, &str); 5] = [
    ("drive", "disk"),
    ("note", "checklist"),
    ("note", "list"),
    ("alarm", "reminder"),
    ("timer", "reminder"),
];
const ASKING: [&str; 8] = ["is", "was", "will", "does", "did", "would", "has", "if"];
const AFTER: [&str; 8] = ["off", "on", "up", "down", "to", "back", "again", "away"];
const MEANS_ONE: [&str; 4] = ["the", "that", "this", "my"];
const EMPTY: [&str; 20] = [
    "it", "the", "a", "an", "my", "our", "your", "this", "that", "called", "named", "app", "one",
    "window", "program", "page", "list", "device", "please", "now",
];

#[derive(Debug, PartialEq)]
pub enum Pick {
    One(Box<Held>),
    Several(Vec<Held>),
    None,
}

#[derive(Default)]
pub struct Index {
    names: Vec<(Named, &'static str)>,
}

static COMMON: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
    let mut counted = HashMap::<String, usize>::new();
    let said = KNOWN
        .tasks
        .values()
        .flat_map(|task| &task.said)
        .chain(KNOWN.facts.values().flat_map(|fact| &fact.said));
    for one in said {
        let outside = one
            .text()
            .split('[')
            .map(|part| part.split_once(']').map_or(part, |(_, after)| after))
            .collect::<Vec<_>>()
            .join(" ");
        let is_name = |word: &Word| {
            word.from > 0 && outside[word.from..].starts_with(|first: char| first.is_uppercase())
        };
        for word in words(&outside).into_iter().filter(|word| !is_name(word)) {
            *counted.entry(word.said).or_default() += 1;
        }
    }
    counted
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(word, _)| word)
        .collect()
});

pub fn stands_for_it(said: &str) -> Option<Word> {
    let heard = words(said);
    if heard.first()?.said == "undo" {
        return None;
    }
    let asked = |at: usize| at > 0 && ASKING.contains(&heard[at - 1].said.as_str());
    let at = (0..heard.len()).find(|at| match heard[*at].said.as_str() {
        "it" => !asked(*at),
        "that" => {
            let ends =
                |next: &Word| AFTER.contains(&next.said.as_str()) || number(&next.said).is_some();
            *at > 0 && !asked(*at) && heard.get(at + 1).is_none_or(ends)
        }
        _ => false,
    })?;
    heard.into_iter().nth(at)
}

pub fn spoken(text: &str) -> Vec<String> {
    words(text).into_iter().map(|word| word.said).collect()
}

fn elements(value: Value) -> Vec<Value> {
    match value {
        Value::Array(all) => all,
        Value::Object(map) if map.values().all(Value::is_object) => map
            .into_iter()
            .map(|(id, mut one)| {
                one["id"] = id.into();
                one
            })
            .collect(),
        other => vec![other],
    }
}

fn started(text: &str) -> String {
    let line = text.trim_start().lines().next().unwrap_or_default();
    line.split_whitespace()
        .take(BEGINNING)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn named(source: &str, live: &Live, given: &Given) -> (Vec<Held>, bool) {
    let mut parts = source.split('|');
    let path = parts.next().unwrap_or_default();
    let field = parts.next().unwrap_or_default();
    let found = match path.strip_prefix("ask ") {
        Some(asked) => {
            let (asked, path) = asked.split_once(" > ").unwrap_or((asked, ""));
            let mut words = apart(asked, " ").into_iter();
            let mut message = json!({"act": words.next()});
            for pair in words {
                let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                message[key] = live.fill(value, given).unwrap_or_default();
            }
            let answer = live.ask(&message).unwrap_or_default();
            if path.is_empty() {
                vec![answer]
            } else {
                live.walk_in(answer, path, given)
            }
        }
        None => live.read(path, given),
    };
    let held = found
        .into_iter()
        .flat_map(elements)
        .filter_map(|of| {
            let mut name = text(&inside(&of, field));
            if name.trim().is_empty() && field == "name" {
                name = started(of["text"].as_str().unwrap_or_default());
            }
            (!name.trim().is_empty()).then(|| Held {
                value: name.into(),
                of,
                from: source.to_owned(),
            })
        })
        .collect();
    (held, parts.next() == Some("seek"))
}

fn trimmed(said: &str, kind: &str) -> Vec<Vec<String>> {
    let whole = spoken(said);
    let kind = spoken(kind);
    let short = whole
        .iter()
        .filter(|word| !EMPTY.contains(&word.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    let bare = short
        .iter()
        .filter(|word| {
            !kind
                .iter()
                .any(|one| one == *word || one.strip_suffix('s') == Some(word))
        })
        .cloned()
        .collect::<Vec<_>>();
    let mut tried: Vec<Vec<String>> = Vec::new();
    for one in [whole, short, bare] {
        if !one.is_empty() && !tried.contains(&one) {
            tried.push(one);
        }
    }
    tried
}

fn beside(heard: &[Word], from: usize, to: usize, kind: &str) -> bool {
    let before = from.checked_sub(1).and_then(|at| heard.get(at));
    if kind == "drive"
        && before.is_some_and(|word| ["is", "on", "of"].contains(&word.said.as_str()))
    {
        return true;
    }
    let mut next = before.into_iter().chain(heard.get(to));
    next.any(|word| word.said == kind || ALSO.contains(&(kind, &word.said)))
}

fn means_one(heard: &[Word], at: usize) -> bool {
    at > 0 && MEANS_ONE.contains(&heard[at - 1].said.as_str())
}

pub fn unsaid(said: &str, kind: &str) -> bool {
    let also = ALSO.iter().filter(|(one, _)| *one == kind);
    let also = also.map(|(_, word)| *word).collect::<Vec<_>>();
    let kind = spoken(kind);
    spoken(said).iter().all(|word| {
        EMPTY.contains(&word.as_str())
            || also.contains(&word.as_str())
            || kind
                .iter()
                .any(|one| one == word || word.strip_suffix('s') == Some(one))
    })
}

pub fn is_said(name: &str, said: &str) -> bool {
    format!(" {} ", spoken(said).join(" ")).contains(&format!(" {} ", spoken(name).join(" ")))
}

pub fn all(want: &Want, live: &Live, given: &Given) -> Vec<Held> {
    let mut found = Vec::<Held>::new();
    for source in want
        .from
        .iter()
        .filter(|source| !source.ends_with("|seek") && !source.contains("{said}"))
    {
        for held in named(source, live, given).0 {
            if !found.iter().any(|one| one.of == held.of) {
                found.push(held);
            }
        }
    }
    found
}

pub fn pick(want: &Want, said: &str, live: &Live, given: &Given) -> Pick {
    let mut given = given.clone();
    given.insert("said".to_owned(), Held::plain(said.into()));
    let tried = trimmed(said, &want.kind);
    let mut best: Vec<(u32, Held)> = Vec::new();
    for source in &want.from {
        let (held, sought) = named(source, live, &given);
        if sought && let Some(first) = held.first() {
            best.push((u32::MAX, first.clone()));
        }
        best.extend(held.into_iter().filter_map(|held| {
            let name = Named::new(Value::Null, held.value.as_str()?);
            tried
                .iter()
                .zip(0..)
                .filter_map(|(said, later)| Some(close(said, &name)? * 2 + later))
                .min()
                .map(|cost| (cost, held))
        }));
    }
    let Some(least) = best.iter().map(|(cost, _)| *cost).min() else {
        return Pick::None;
    };
    let mut close = best
        .into_iter()
        .filter(|(cost, _)| *cost == least)
        .map(|(_, held)| held)
        .collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    close.retain(|held| seen.insert(text(&held.value).to_lowercase()));
    close.truncate(MOST);
    match close.len() {
        1 => Pick::One(Box::new(close.swap_remove(0))),
        _ => Pick::Several(close),
    }
}

fn steady(source: &str) -> bool {
    !(source.starts_with("ask ") && source.contains('{')) && !source.ends_with("|seek")
}

pub fn sources() -> BTreeMap<&'static str, BTreeSet<&'static str>> {
    let mut found = BTreeMap::<_, BTreeSet<_>>::new();
    let wants = KNOWN
        .tasks
        .values()
        .flat_map(|task| &task.values)
        .map(|want| (&want.from, want.kind.as_str()));
    let facts = KNOWN
        .facts
        .values()
        .filter_map(|fact| Some((&fact.from, fact.of.as_deref()?)));
    for (from, kind) in wants.chain(facts) {
        for source in from.iter().filter(|source| steady(source)) {
            found.entry(source.as_str()).or_default().insert(kind);
        }
    }
    found
}

impl Index {
    pub fn new(live: &Live) -> Self {
        let mut names = BTreeSet::new();
        for (source, kinds) in sources() {
            for held in named(source, live, &Given::new()).0 {
                names.extend(kinds.iter().map(|kind| (text(&held.value), *kind)));
            }
        }
        Self {
            names: names
                .into_iter()
                .map(|(name, kind)| (Named::new(Value::Null, &name), kind))
                .collect(),
        }
    }

    pub fn of_kind<'a>(&'a self, kind: &str) -> impl Iterator<Item = &'a str> {
        self.names
            .iter()
            .filter(move |(_, known)| *known == kind)
            .map(|(one, _)| one.name.as_str())
    }

    pub fn known(&self, said: &str) -> BTreeMap<String, BTreeSet<&str>> {
        let heard = words(said);
        let mut found = Vec::new();
        for from in 0..heard.len() {
            for to in from + 1..=heard.len().min(from + LONGEST) {
                let part = heard[from..to]
                    .iter()
                    .map(|word| word.said.clone())
                    .collect::<Vec<_>>();
                let ends = [&part[0], &part[part.len() - 1]];
                if ends.iter().any(|word| EMPTY.contains(&word.as_str())) {
                    continue;
                }
                let plain = part.iter().all(|word| COMMON.contains(word));
                let length = part.iter().map(String::len).sum::<usize>();
                let mut kinds = BTreeMap::<u32, BTreeSet<&str>>::new();
                for (one, kind) in &self.names {
                    if one.words.len() + 1 < part.len()
                        || length < 3 && (one.words != part || !beside(&heard, from, to, kind))
                    {
                        continue;
                    }
                    let alike = one.words == part
                        || !plain
                            && part.iter().any(|word| {
                                one.words
                                    .iter()
                                    .any(|known| known.get(..1) == word.get(..1))
                            });
                    if alike && let Some(cost) = close(&part, one).filter(|cost| *cost <= 2) {
                        kinds.entry(cost).or_default().insert(kind);
                    }
                }
                let any = part.len() == 1
                    && !means_one(&heard, from)
                    && self.names.iter().any(|(_, kind)| *kind == part[0]);
                if let Some((cost, mut kinds)) = kinds.pop_first() {
                    kinds.retain(|kind| !any || SHARES.contains(kind));
                    if !kinds.is_empty() {
                        found.push((from, to, cost, kinds));
                    }
                }
            }
        }
        found
            .sort_by_key(|(from, to, cost, _)| (*cost as usize * 2 + LONGEST - (to - from), *from));
        let mut taken = vec![false; heard.len()];
        let mut known = BTreeMap::<String, BTreeSet<&str>>::new();
        for (from, to, _, kinds) in found {
            if taken[from..to].contains(&true) {
                continue;
            }
            taken[from..to].fill(true);
            known.insert(
                said[heard[from].from..heard[to - 1].to].to_lowercase(),
                kinds,
            );
        }
        for kind in self
            .names
            .iter()
            .map(|(_, kind)| *kind)
            .collect::<BTreeSet<_>>()
        {
            let called = spoken(kind);
            if called.len() > 2 || known.values().any(|kinds| kinds.contains(kind)) {
                continue;
            }
            let one = heard.iter().enumerate().find(|(at, word)| {
                let said = word.said.as_str();
                called.last().is_some_and(|last| {
                    last == said && means_one(&heard, *at) || said.strip_suffix('s') == Some(last)
                })
            });
            if let Some((_, word)) = one {
                known
                    .entry(said[word.from..word.to].to_lowercase())
                    .or_default()
                    .insert(kind);
            }
        }
        known
    }
}

pub fn example(said: &str, index: &Index, kind: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut made = String::new();
    let mut rest = said;
    while let Some((before, mark)) = rest.split_once('[') {
        let (inner, after) = mark.split_once(']').unwrap_or((mark, ""));
        made.push_str(before);
        let (key, words) = inner.split_once(':').unwrap_or(("", inner));
        match kind(key) {
            Some(kind) => made.push_str(index.of_kind(&kind).next()?),
            None => made.push_str(words),
        }
        rest = after;
    }
    Some(plain(&(made + rest)))
}
