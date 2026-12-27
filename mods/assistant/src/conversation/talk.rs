use super::can;
use super::names::{self, spoken};
use super::paths::Asked;
use super::sums;
use super::{Conversation, Meant, Outcome, TURNS, Waits, starts, without_kindness};
use crate::engine::skills::{Mind, Talks};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::thread;

pub const FACT: &str = "?talk";
const SYSTEM: &str = "You are Slate, a friendly assistant people talk to beside their gaming PC. Your answer is read aloud, so give a direct answer in one or two short sentences, without lists. You know general facts, but nothing about this person: not their files, lists, orders or friends. You can only talk: you cannot do things or look things up.";
const EARLIER: usize = 3;
const NEEDS: &str = "I need a bigger language model to answer that. It is 700 MB, comes once and runs on this PC. Get it?";
const COMES: &str = "Getting it. Ask me again in a few minutes";
const LOOKS_UP: &str = "Look it up";
const LOOKED_UP: [&str; 6] = [
    "look it up",
    "look that up",
    "google it",
    "google that",
    "search for it",
    "search for that",
];
const GOES_ON: [&str; 8] = [
    "and ",
    "but ",
    "why",
    "how come",
    "what about ",
    "how about ",
    "so ",
    "then ",
];
const POINTS_BACK: [&str; 13] = [
    "it", "its", "they", "them", "their", "that", "those", "he", "she", "his", "her", "him", "one",
];
const ABOUT_PC: [&str; 18] = [
    "pc",
    "computer",
    "game",
    "gaming",
    "playing",
    "boss",
    "level",
    "processor",
    "cpu",
    "gpu",
    "graphics",
    "memory",
    "ram",
    "temperature",
    "hot",
    "stutter",
    "stuttering",
    "lag",
];
const SEEN: [&str; 2] = ["doing-now", "pc-state"];
const ORDERS: [&str; 74] = [
    "turn",
    "switch",
    "set",
    "open",
    "close",
    "start",
    "stop",
    "play",
    "pause",
    "send",
    "call",
    "text",
    "message",
    "email",
    "order",
    "buy",
    "book",
    "pay",
    "put",
    "move",
    "delete",
    "remove",
    "rename",
    "copy",
    "install",
    "uninstall",
    "update",
    "download",
    "lock",
    "unlock",
    "feed",
    "clean",
    "wash",
    "bring",
    "get",
    "fetch",
    "make",
    "read",
    "show",
    "find",
    "check",
    "connect",
    "disconnect",
    "enable",
    "disable",
    "mute",
    "unmute",
    "record",
    "save",
    "print",
    "scan",
    "dim",
    "raise",
    "lower",
    "change",
    "add",
    "cancel",
    "wake",
    "restart",
    "shut",
    "run",
    "launch",
    "press",
    "type",
    "click",
    "scroll",
    "share",
    "post",
    "upload",
    "join",
    "leave",
    "invite",
    "take",
    "reply",
];
const STILL_TALK: [&str; 4] = ["make up", "make me laugh", "make me smile", "get better"];

const GENERAL: [&str; 18] = [
    "how do i ",
    "how can i ",
    "how do you say ",
    "recommend ",
    "suggest ",
    "explain ",
    "translate ",
    "define ",
    "whats a good ",
    "what is a good ",
    "whats a normal ",
    "what is a normal ",
    "whats the best ",
    "what is the best ",
    "whats the shortcut ",
    "what is the shortcut ",
    "whats the difference ",
    "what is the difference ",
];
const ASKS: [&str; 40] = [
    "what",
    "whats",
    "who",
    "whos",
    "whose",
    "why",
    "when",
    "where",
    "wheres",
    "how",
    "hows",
    "which",
    "is",
    "are",
    "was",
    "were",
    "do",
    "does",
    "did",
    "can",
    "could",
    "should",
    "would",
    "will",
    "has",
    "have",
    "tell",
    "explain",
    "recommend",
    "suggest",
    "translate",
    "define",
    "describe",
    "compare",
    "name",
    "im",
    "i'm",
    "what's",
    "who's",
    "how's",
];
const FEELS: [&str; 4] = ["i feel ", "i am ", "i had ", "that is "];
const REASONS: [&str; 2] = ["why", "how"];
const ADVISES: [&str; 3] = ["should", "could", "mean"];
const THEIRS: [&str; 6] = ["my", "mine", "our", "ours", "list", "chores"];
const THEY_DID: [[&str; 2]; 4] = [["did", "i"], ["have", "i"], ["am", "i"], ["where", "did"]];
const TELLS_STATE: [&str; 9] = [
    "is", "are", "was", "were", "did", "does", "has", "which", "where",
];
const GENERAL_ENDS: [&str; 3] = [" what can i do", " what do i do", " what should i do"];

pub fn is_general(said: &str) -> bool {
    let plain = without_kindness(said).to_lowercase();
    let plain = plain.trim_end_matches(['?', '.', '!']);
    starts(plain, &GENERAL)
        || GENERAL_ENDS.iter().any(|end| plain.ends_with(end))
        || plain.starts_with("how much ") && plain.contains(" do i need")
}

pub fn is_question(said: &str) -> bool {
    let whole = spoken(said);
    let plain = without_kindness(said);
    let asks = |first: Option<&str>| first.is_some_and(|first| ASKS.contains(&first));
    let asks_kindly = whole.get(1).is_some_and(|second| second == "you")
        && starts(&whole[0], &["can", "could", "would", "will"]);
    asks(plain.split(' ').next())
        || starts(&plain, &FEELS)
        || !asks_kindly
            && (asks(whole.first().map(String::as_str)) || said.trim_end().ends_with('?'))
}

pub fn is_theirs(said: &str, known: &BTreeMap<String, BTreeSet<&str>>) -> bool {
    let words = spoken(said);
    let has = |all: &[&str]| words.iter().any(|word| all.contains(&word.as_str()));
    let Some(first) = words.first().map(String::as_str) else {
        return false;
    };
    let counts = words.get(1).is_some_and(|word| word == "many");
    if REASONS.contains(&first) && !counts || has(&ADVISES) {
        return false;
    }
    has(&THEIRS)
        || words
            .windows(2)
            .any(|two| THEY_DID.iter().any(|did| did[..] == *two))
        || TELLS_STATE.contains(&first)
            && known
                .values()
                .flatten()
                .any(|kind| !names::SHARES.contains(kind))
}

pub fn is_order(said: &str) -> bool {
    let plain = without_kindness(said);
    let first = plain.split(' ').next().unwrap_or_default();
    ORDERS.contains(&first) && !starts(&plain, &STILL_TALK)
}

fn plain(answer: &str) -> String {
    let words = answer
        .replace(['*', '#', '`', '_'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let said = words
        .chars()
        .filter(|letter| *letter < '\u{1F000}')
        .collect::<String>();
    let said = said.trim();
    let ends = said.rfind(['.', '!', '?', '。']);
    ends.map_or(said, |end| &said[..=end])
        .trim_end_matches('.')
        .to_owned()
}

pub fn row(mind: &dyn Mind) -> Value {
    let (note, button) = match mind.talks() {
        Talks::Ready => (
            None,
            json!({"title": "Delete the language model", "press": {"talk": false}, "confirm": "Delete the 700 MB language model? I can then only answer about the PC."}),
        ),
        Talks::Coming(part) => (Some(format!("{part} % is here")), Value::Null),
        Talks::Missing => (
            None,
            json!({"title": "Get it, 700 MB", "press": {"talk": true}, "strong": true}),
        ),
        Talks::Failed(why) => (
            Some(why),
            json!({"title": "Try again", "press": {"talk": true}}),
        ),
    };
    json!({
        "title": "Ask me anything",
        "sub": "What a word means, why something happens, a sum, or what to play tonight. I answer from memory, without the internet, and can be wrong",
        "note": note,
        "icon": "message",
        "buttons": if button.is_null() { json!([]) } else { json!([button]) },
    })
}

impl Conversation<'_> {
    fn system(&self, said: &str) -> String {
        if !spoken(said)
            .iter()
            .any(|word| ABOUT_PC.contains(&word.as_str()))
        {
            return SYSTEM.to_owned();
        }
        let seen = can::now(&SEEN, self.room, self.device);
        if seen.is_empty() {
            return SYSTEM.to_owned();
        }
        format!(
            "{SYSTEM}\nYou can see this about the PC: {}.",
            seen.join(". ")
        )
    }

    pub fn goes_on_talking(&self, said: &str) -> bool {
        self.turn().is_some_and(|turn| {
            turn.did.is_empty()
                && turn.waits.is_none()
                && !turn.talk.is_empty()
                && !is_order(said)
                && (starts(said, &GOES_ON)
                    || spoken(said)
                        .iter()
                        .any(|word| POINTS_BACK.contains(&word.as_str())))
        })
    }

    pub fn looks_up(&self, said: &str) -> Option<Asked> {
        let plain = without_kindness(said);
        let turn = self.turn()?;
        let (asked, _) = turn
            .talk
            .last()
            .filter(|_| LOOKED_UP.contains(&plain.as_str()))?;
        let step = Meant {
            id: "web-search".to_owned(),
            with: [("text".to_owned(), asked.clone())].into(),
        };
        Some(self.run(said, &[step], false, &[]))
    }

    pub fn talks(&self, said: &str) -> Asked {
        let mind = &self.room.mind;
        let mut earlier = self.turn().map(|turn| turn.talk).unwrap_or_default();
        let sum = sums::worked_out(said);
        if sum.is_none() {
            let waits = match mind.talks() {
                Talks::Ready => None,
                Talks::Coming(part) => {
                    let answer =
                        format!("The language model for that is still coming, {part} % is here");
                    return Ok(json!({"text": said, "answer": answer, "then": []}));
                }
                Talks::Missing => Some(NEEDS.to_owned()),
                Talks::Failed(why) => Some(format!("{why}. Try again?")),
            };
            if let Some(sure) = waits {
                let out = Outcome {
                    sure: Some(sure),
                    waits: Some(Waits::Talks),
                    ..Outcome::default()
                };
                return Ok(self.said(said, &[], out, &[]));
            }
        }
        let worked_out = sum.is_some();
        let answer = match sum {
            Some(sum) => sum,
            None => plain(&mind.talk(&self.system(said), &earlier, said)?),
        };
        let out = Outcome {
            answers: vec![answer.clone()],
            ..Outcome::default()
        };
        let mut made = self.said(said, &[], out, &[]);
        if !worked_out {
            made["memory"] = true.into();
            made["choices"] = json!([LOOKS_UP]);
        }
        earlier.push((said.to_owned(), answer));
        earlier.drain(..earlier.len().saturating_sub(EARLIER));
        if let Some(turn) = TURNS.lock().unwrap().get_mut(self.device) {
            turn.talk = earlier;
        }
        Ok(made)
    }

    pub fn gets_model(&self, said: &str) -> Asked {
        let room = self.room.clone();
        thread::spawn(move || room.mind.fetch_talk());
        Ok(json!({"text": said, "did": COMES, "then": []}))
    }
}
