use super::paths::{Given, Live};
use super::tasks::{Fact, KNOWN};
use super::{capital, looking, speak, talk, tell};
use crate::collect::voice::phrases::words;
use crate::room::Room;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::LazyLock;

const CANNOT: &str = "cannot-";
const IN_ALL: &str = "Tell me what you want in your own words, or ask me anything. I run the sound, windows, games and calls, keep your time and notes, and know how the PC is doing. Here is where I can help";
const NOT_YET: &str = "I cannot send messages, buy or book things, find or change files, or read what is inside a window.";

#[derive(Debug, Deserialize)]
pub struct Area {
    pub area: String,
    pub name: String,
    icon: String,
    can: String,
    words: Vec<String>,
    holds: Vec<String>,
    now: Vec<String>,
    ways: Vec<(String, String)>,
}

pub static AREAS: LazyLock<Vec<Area>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("tasks/areas.json")).expect("the areas are complete")
});

fn holding(id: &str, part: &str) -> Option<&'static Area> {
    AREAS
        .iter()
        .find(|area| {
            area.holds
                .iter()
                .any(|held| id == held || held.ends_with('-') && id.starts_with(held.as_str()))
        })
        .or_else(|| {
            AREAS
                .iter()
                .find(|area| area.holds.iter().any(|held| held == part))
        })
}

#[cfg(test)]
pub fn of_task(task: &super::tasks::Task) -> Option<&'static Area> {
    let run = task.routes.first()?.run.first()?;
    holding(&task.task, run["act"].as_str()?.split('.').next()?)
}

pub fn of_fact(fact: &Fact) -> Option<&'static Area> {
    let read = fact.tells.ways.first()?.read.trim_start_matches(['@', '(']);
    let part = read.strip_prefix("ask").unwrap_or(read);
    let part = part.trim_start_matches([' ', ':']);
    holding(
        &fact.fact,
        part.split(|letter: char| !letter.is_alphanumeric())
            .next()?,
    )
}

fn named(said: &str) -> Option<&'static Area> {
    words(said)
        .iter()
        .find_map(|word| AREAS.iter().find(|area| area.words.contains(&word.said)))
}

fn off(area: &Area, live: &Live) -> bool {
    !(live.allows)(&area.holds[0])
}

pub fn said(live: &Live) -> String {
    match named(&live.said) {
        Some(area) if off(area, live) => {
            format!(
                "I can {}, but that is switched off in Slate on the PC",
                area.can
            )
        }
        Some(area) => format!("I can {}", area.can),
        None => IN_ALL.to_owned(),
    }
}

pub fn is_about_itself(id: &str) -> bool {
    id.strip_prefix('?')
        .and_then(|id| KNOWN.facts.get(id))
        .is_some_and(|fact| fact.fact.starts_with(CANNOT) || of_fact(fact).is_none())
}

pub fn opens(said: &str) -> Value {
    let area = named(said).map(|area| area.area.as_str());
    json!({"act": "tablet", "do": "modSheet", "mod": "assistant", "with": {"area": area}})
}

pub fn now(facts: &[impl AsRef<str>], room: &Room, device: &str) -> Vec<String> {
    let facts = facts.iter().map(|id| &KNOWN.facts[id.as_ref()]);
    room.read_now(
        &facts
            .clone()
            .flat_map(Fact::topics)
            .collect::<BTreeSet<_>>(),
    );
    let (live, none) = (looking(room, device, ""), Given::new());
    let there = |fact: &&Fact| {
        let mut ways = fact.tells.ways.iter();
        ways.any(|way| !live.list(&way.read, &none).is_empty())
    };
    facts
        .filter(there)
        .map(|fact| tell::tell(&fact.tells, &live, &none))
        .collect()
}

fn voices(room: &Room) -> Vec<Value> {
    let used = (!room.silent()).then(|| room.voice());
    let mut rows = vec![json!({
        "title": "No voice",
        "sub": "Answers are only written",
        "note": used.is_none().then_some("In use"),
        "press": {"silent": true},
    })];
    rows.extend(speak::VOICES.map(|(name, about)| {
        json!({
            "title": name,
            "sub": about,
            "note": (used == Some(name)).then_some("In use"),
            "press": {"voice": name},
        })
    }));
    rows
}

pub fn list(room: &Room) -> Vec<Value> {
    let live = looking(room, "", "");
    let areas = AREAS.iter().map(|area| {
        json!({
            "title": area.name,
            "sub": capital(&area.can),
            "note": off(area, &live).then_some("Off"),
            "icon": area.icon,
            "open": {"area": area.area},
        })
    });
    let mut rows = vec![
        json!({"text": "Say it the way you would to a person. There are no commands to learn.", "as": "plain"}),
        talk::row(&*room.mind),
        json!({"head": "My voice"}),
    ];
    rows.extend(voices(room));
    rows.push(json!({"head": "Where I can help"}));
    rows.extend(areas);
    rows.push(json!({"text": NOT_YET, "as": "quiet"}));
    rows
}

pub fn view(area: &str, room: &Room) -> Option<Value> {
    let area = AREAS.iter().find(|one| one.area == area)?;
    let mut rows = Vec::new();
    if off(area, &looking(room, "", "")) {
        rows.push(json!({"text": "This is switched off in Slate on the PC. Switch it on there under Mods.", "as": "plain"}));
    }
    let now = now(&area.now, room, "");
    if !now.is_empty() {
        rows.push(json!({"head": "Right now"}));
        rows.extend(
            now.into_iter()
                .map(|now| json!({"text": now, "as": "plain"})),
        );
    }
    rows.push(json!({"head": "Talk to me about"}));
    let ways = area.ways.iter();
    rows.extend(ways.map(|(title, sub)| json!({"title": title, "sub": sub})));
    Some(json!({"title": area.name, "rows": rows}))
}
