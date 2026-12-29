use serde_json::{Map, Value, json};
use std::cmp::Reverse;
use std::collections::HashMap;

pub const SLOTS: [(&str, &str); 8] = [
    ("number", "A number"),
    ("time", "A length of time, like ten minutes"),
    ("clock", "A time of day, like half past seven"),
    ("text", "Any words"),
    ("app", "An app on the PC"),
    ("page", "A page on the device"),
    ("game", "A game"),
    (
        "routine",
        "The name of your profile, window layout, job or command",
    ),
];
const LOOSE: u32 = 3;
const LONGEST_NAME: usize = 8;
const SKIPPED: [&str; 12] = [
    "the", "a", "an", "my", "to", "for", "of", "at", "please", "just", "some", "percent",
];
const OPENINGS: [&str; 15] = [
    "hey", "ok", "okay", "slate", "can", "could", "would", "will", "you", "please", "i", "want",
    "um", "uh", "and",
];
const GREETINGS: [&str; 6] = ["hey", "ok", "okay", "um", "uh", "and"];
const CLOSINGS: [&str; 7] = ["please", "thanks", "thank", "you", "now", "for", "me"];
const COUNTED: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

pub type Slots = Map<String, Value>;

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub said: String,
    pub from: usize,
    pub to: usize,
}

#[derive(Debug)]
enum Part {
    Word(String),
    Slot(String),
}

#[derive(Clone, Debug)]
pub struct Named {
    pub id: Value,
    pub name: String,
    pub words: Vec<String>,
    sound: String,
}

pub type Lists = HashMap<&'static str, Vec<Named>>;

pub struct Heard<'a> {
    pub text: &'a str,
    pub at: usize,
    pub slots: Slots,
    pub whole: bool,
}

pub struct Call<'a> {
    pub first: bool,
    pub apart: bool,
    pub rest: &'a str,
}

pub enum Understood<'a> {
    Sure(Heard<'a>),
    Unsure(Vec<usize>),
}

impl Named {
    pub fn new(id: Value, name: &str) -> Self {
        let words = words(name)
            .into_iter()
            .map(|word| word.said)
            .collect::<Vec<_>>();
        Self {
            id,
            name: name.to_owned(),
            sound: sounds(&words.concat()),
            words,
        }
    }
}

fn spelled(said: &str) -> Option<u64> {
    if let Some(at) = COUNTED.iter().position(|word| *word == said) {
        return Some(at as u64);
    }
    let at = TENS.iter().position(|word| *word == said)?;
    Some((at as u64 + 2) * 10)
}

fn counted(found: Vec<Word>) -> Vec<Word> {
    let mut merged: Vec<Word> = Vec::new();
    let mut grows = None;
    for word in found {
        let value = spelled(&word.said);
        let more = match (grows, value) {
            (Some(tens), Some(ones)) if tens % 100 >= 20 && (1..10).contains(&ones) => {
                Some(tens + ones)
            }
            (Some(hundreds), Some(rest)) if hundreds >= 100 && hundreds % 100 == 0 => {
                Some(hundreds + rest)
            }
            (Some(count @ 1..10), None) if word.said == "hundred" => Some(count * 100),
            _ => None,
        };
        if let (Some(more), Some(last)) = (more, merged.last_mut()) {
            last.said = more.to_string();
            last.to = word.to;
            grows = Some(more).filter(|more| more % 10 == 0);
            continue;
        }
        grows = value.or((word.said == "hundred").then_some(100));
        merged.push(Word {
            said: grows.map_or(word.said, |value| value.to_string()),
            ..word
        });
        grows = grows.filter(|value| *value < 10 || value % 10 == 0 && *value >= 20);
    }
    merged
}

pub fn words(text: &str) -> Vec<Word> {
    let mut found: Vec<Word> = Vec::new();
    let mut open = false;
    let mut before = ' ';
    let mut letters = text.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        let after = letters.peek().map_or(' ', |(_, letter)| *letter);
        let between = before.is_ascii_digit() && after.is_ascii_digit();
        before = letter;
        if letter.is_alphanumeric() || matches!(letter, ':' | '.') && between {
            if !open {
                found.push(Word {
                    said: String::new(),
                    from: at,
                    to: at,
                });
            }
            open = true;
            if let Some(word) = found.last_mut() {
                word.said.extend(letter.to_lowercase());
                word.to = at + letter.len_utf8();
            }
        } else {
            open &= matches!(letter, '\'' | '’' | '.');
        }
    }
    for word in &mut found {
        word.said = word.said.replace("iz", "is");
    }
    counted(found)
}

fn parts(phrase: &str) -> Vec<Part> {
    phrase
        .split_inclusive('}')
        .flat_map(|piece| {
            let (before, slot) = match piece.split_once('{') {
                Some((before, slot)) => (before, slot.strip_suffix('}')),
                None => (piece, None),
            };
            words(before)
                .into_iter()
                .map(|word| Part::Word(word.said))
                .chain(slot.map(|slot| Part::Slot(slot.trim().to_lowercase())))
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn slots(phrase: &str) -> Vec<String> {
    parts(phrase)
        .into_iter()
        .filter_map(|part| match part {
            Part::Slot(slot) => Some(slot),
            Part::Word(_) => None,
        })
        .collect()
}

pub fn check(phrase: &str) -> Result<(), String> {
    let parts = parts(phrase);
    if !parts
        .iter()
        .any(|part| matches!(part, Part::Word(word) if !skipped(word)))
    {
        return Err(format!("“{phrase}” needs at least one word to listen for"));
    }
    match slots(phrase)
        .iter()
        .find(|slot| !SLOTS.iter().any(|(known, _)| known == slot))
    {
        Some(slot) => Err(format!(
            "{{{slot}}} is not known here. Use one of: {}",
            SLOTS.map(|(slot, _)| format!("{{{slot}}}")).join(", ")
        )),
        None => Ok(()),
    }
}

pub fn skipped(word: &str) -> bool {
    SKIPPED.contains(&word)
}

pub fn distance(one: &str, other: &str) -> usize {
    let other = other.chars().collect::<Vec<_>>();
    let mut row = (0..=other.len()).collect::<Vec<_>>();
    for (at, letter) in one.chars().enumerate() {
        let mut corner = row[0];
        row[0] = at + 1;
        for (column, known) in other.iter().enumerate() {
            let changed = corner + usize::from(letter != *known);
            corner = row[column + 1];
            row[column + 1] = changed.min(corner + 1).min(row[column] + 1);
        }
    }
    row[other.len()]
}

pub fn sounds(word: &str) -> String {
    let word = [
        ("ph", "f"),
        ("ght", "t"),
        ("ck", "k"),
        ("sch", "sk"),
        ("wr", "r"),
    ]
    .iter()
    .fold(word.to_owned(), |word, (from, to)| word.replace(from, to));
    let mut heard = String::new();
    let mut letters = word.chars().peekable();
    while let Some(letter) = letters.next() {
        let sound = match letter {
            'a' | 'e' | 'i' | 'o' | 'u' | 'y' => 'a',
            'c' if letters
                .peek()
                .is_some_and(|next| matches!(next, 'e' | 'i' | 'y')) =>
            {
                's'
            }
            'c' | 'g' | 'q' => 'k',
            'b' => 'p',
            'd' => 't',
            'v' => 'f',
            'z' => 's',
            'h' => continue,
            other => other,
        };
        if !heard.ends_with(sound) {
            heard.push(sound);
        }
    }
    if heard.len() > 3 && heard.ends_with('a') {
        heard.pop();
    }
    heard
}

fn unvoiced(word: &str) -> String {
    word.chars()
        .map(|letter| match letter {
            'b' => 'p',
            'd' => 't',
            'g' => 'k',
            'v' => 'f',
            'z' => 's',
            other => other,
        })
        .collect()
}

fn alike(wanted: &str, said: &str) -> Option<u32> {
    if wanted == said {
        return Some(0);
    }
    if wanted.strip_suffix('s') == Some(said) || said.strip_suffix('s') == Some(wanted) {
        return Some(1);
    }
    let length = wanted.chars().count().min(said.chars().count());
    match distance(wanted, said) {
        1 if length >= 5 => Some(2),
        2 if length >= 8 => Some(3),
        _ if length >= 3 && sounds(wanted) == sounds(said) => Some(2),
        _ => None,
    }
}

fn joined_up(words: &[Word]) -> String {
    words.iter().map(|word| word.said.as_str()).collect()
}

pub fn calls<'a>(text: &'a str, keyword: &str) -> Vec<Call<'a>> {
    let heard = words(text);
    let wanted = words(keyword);
    let whole = unvoiced(&joined_up(&wanted));
    let begins =
        |at: usize| at == 0 || text[heard[at - 1].to..heard[at].from].contains(['.', '!', '?']);
    (0..heard.len())
        .flat_map(|from| (1..=wanted.len() + 1).map(move |count| (from, count)))
        .filter_map(|(from, count)| {
            let said = heard.get(from..from + count)?;
            let greeted = heard[..from]
                .iter()
                .rev()
                .take_while(|word| GREETINGS.contains(&word.said.as_str()))
                .count();
            let after = &text[said[count - 1].to..];
            let rest = after.trim_start_matches(|letter: char| !letter.is_alphanumeric());
            (unvoiced(&joined_up(said)) == whole && (from - greeted..=from).any(begins)).then(
                || Call {
                    first: from == greeted,
                    apart: rest.is_empty()
                        || after[..after.len() - rest.len()]
                            .contains([',', '.', '!', '?', ':', ';', '…']),
                    rest,
                },
            )
        })
        .collect()
}

pub fn only_calls(text: &str, keyword: &str) -> bool {
    calls(text, keyword)
        .first()
        .is_some_and(|call| call.first && (call.rest.is_empty() || only_calls(call.rest, keyword)))
}

fn unit(word: &str) -> Option<f64> {
    match word.strip_suffix('s').unwrap_or(word) {
        "second" | "sec" => Some(1.),
        "minute" | "min" => Some(60.),
        "hour" | "hr" => Some(3_600.),
        _ => None,
    }
}

fn seconds(words: &[Word]) -> Option<u64> {
    let mut total = 0.;
    let mut last = None;
    let mut count = None::<f64>;
    for word in words.iter().map(|word| word.said.as_str()) {
        if matches!(word, "a" | "an" | "of" | "and") {
            continue;
        }
        let part = match word {
            "half" => Some(0.5),
            "quarter" => Some(0.25),
            other => other.parse::<f64>().ok(),
        };
        match (part, count) {
            (Some(part), Some(whole)) if part < 1. => count = Some(whole + part),
            (Some(_), Some(_)) => return None,
            (Some(part), None) => count = Some(part),
            (None, _) => {
                let unit = unit(word)?;
                total += count.take().unwrap_or(1.) * unit;
                last = Some(unit);
            }
        }
    }
    total += match (count, last) {
        (Some(rest), Some(unit)) if rest < 1. => rest * unit,
        (Some(rest), None) if rest >= 1. => rest * 60.,
        (Some(_), _) => return None,
        (None, _) => 0.,
    };
    (total >= 1.).then_some(total.round() as u64)
}

fn spoken(seconds: u64) -> String {
    [
        (seconds / 3_600, "h"),
        (seconds / 60 % 60, "min"),
        (seconds % 60, "s"),
    ]
    .iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, unit)| format!("{count} {unit}"))
    .collect::<Vec<_>>()
    .join(" ")
}

fn clock(words: &[Word]) -> Option<(u64, u64)> {
    let mut later = None;
    let mut past = None;
    let mut read = Vec::<u64>::new();
    for word in words.iter().map(|word| word.said.as_str()) {
        match word {
            "am" | "morning" => later = Some(false),
            "pm" | "afternoon" | "evening" | "tonight" => later = Some(true),
            "in" | "the" | "oclock" | "at" => {}
            "noon" | "midday" => (later, read) = (Some(true), vec![12]),
            "midnight" => (later, read) = (Some(false), vec![12]),
            "half" => read.push(30),
            "quarter" => read.push(15),
            "past" => past = Some(true),
            "to" => past = Some(false),
            other => match other.split_once([':', '.']) {
                Some((hour, minute)) => {
                    read.push(hour.parse().ok()?);
                    read.push(minute.parse().ok()?);
                }
                None => read.push(other.parse().ok()?),
            },
        }
    }
    let (hour, minute) = match (read.as_slice(), past) {
        ([minute, hour], Some(true)) => (*hour, *minute),
        ([minute @ 1..60, hour], Some(false)) => ((hour + 23) % 24, 60 - minute),
        ([hour], None) => (*hour, 0),
        ([hour, minute], None) => (*hour, *minute),
        _ => return None,
    };
    let hour = match later {
        Some(true) if hour < 12 => hour + 12,
        Some(false) if hour == 12 => 0,
        _ => hour,
    };
    (hour < 24 && minute < 60).then_some((hour, minute))
}

fn initials(name: &[String], said: &str) -> bool {
    (0..name.len()).any(|from| {
        (from + 2..=name.len()).any(|to| {
            let short = name[from..to]
                .iter()
                .filter_map(|word| word.chars().next())
                .collect::<String>();
            [&name[..from].concat(), &short, &name[to..].concat()]
                .map(String::as_str)
                .concat()
                == said
        })
    })
}

pub fn close(said: &[String], one: &Named) -> Option<u32> {
    let name = one.words.as_slice();
    let whole = said.concat();
    if whole.is_empty() {
        return None;
    }
    if whole == name.concat() {
        return Some(0);
    }
    if initials(name, &whole) {
        return Some(1);
    }
    let mut rest = name.iter();
    if said
        .iter()
        .all(|word| rest.any(|known| alike(known, word).is_some_and(|cost| cost < 2)))
    {
        return Some((name.len() - said.len()).clamp(1, LOOSE as usize) as u32);
    }
    let missed = distance(&whole, &name.concat());
    if missed * 5 <= whole.chars().count() {
        return Some(1 + missed as u32);
    }
    (one.sound.len() > 2 && distance(&sounds(&whole), &one.sound) * 5 <= one.sound.len())
        .then_some(LOOSE)
}

fn called<'a>(names: &'a [Named], said: &[Word]) -> Option<(u32, &'a Named)> {
    let said = said
        .iter()
        .map(|word| word.said.clone())
        .collect::<Vec<_>>();
    names
        .iter()
        .filter_map(|one| Some((close(&said, one)?, one)))
        .min_by_key(|(cost, one)| (*cost, one.name.len()))
}

fn filled(slot: &str, said: &[Word], text: &str, lists: &Lists) -> Option<(u32, Slots)> {
    let mut slots = Slots::new();
    let mut set = |key: &str, value: Value| {
        slots.insert(key.to_owned(), value);
    };
    let cost = match slot {
        "number" => {
            let [only] = said else { return None };
            set(slot, (only.said.parse::<f64>().ok()?.round() as i64).into());
            0
        }
        "time" => {
            let seconds = seconds(said)?;
            set(slot, seconds.into());
            set("time.ms", (seconds * 1_000).into());
            set("time.words", spoken(seconds).into());
            u32::from(said.iter().all(|word| unit(&word.said).is_none()))
        }
        "clock" => {
            let (hour, minute) = clock(said)?;
            set(slot, format!("{hour:02}:{minute:02}").into());
            set("clock.hour", hour.into());
            set("clock.minute", minute.into());
            0
        }
        "text" => {
            let (first, last) = (said.first()?, said.last()?);
            set(slot, text[first.from..last.to].into());
            1
        }
        list => {
            let (cost, one) = called(lists.get(list)?, said)?;
            set(list, one.name.clone().into());
            set(&format!("{list}.id"), one.id.clone());
            cost
        }
    };
    Some((cost, slots))
}

fn align(parts: &[Part], heard: &[Word], text: &str, lists: &Lists) -> Option<(u32, Slots)> {
    if parts.is_empty() && heard.is_empty() {
        return Some((0, Slots::new()));
    }
    let mut best = None::<(u32, Slots)>;
    let mut offer = |found: Option<(u32, Slots)>| {
        if let Some(found) = found
            && best.as_ref().is_none_or(|(cost, _)| found.0 < *cost)
        {
            best = Some(found);
        }
    };
    if let Some((first, rest)) = heard.split_first()
        && skipped(&first.said)
    {
        offer(align(parts, rest, text, lists));
    }
    match parts.split_first() {
        Some((Part::Word(wanted), more)) => {
            if skipped(wanted) {
                offer(align(more, heard, text, lists));
            }
            if let Some((first, rest)) = heard.split_first()
                && let Some(cost) = alike(wanted, &first.said)
            {
                offer(align(more, rest, text, lists).map(|(rest, slots)| (cost + rest, slots)));
            }
        }
        Some((Part::Slot(slot), more)) => {
            let most = if slot == "text" {
                heard.len()
            } else {
                heard.len().min(LONGEST_NAME)
            };
            for count in 1..=most {
                let (said, rest) = heard.split_at(count);
                let Some((cost, mut slots)) = filled(slot, said, text, lists) else {
                    continue;
                };
                offer(align(more, rest, text, lists).map(|(rest, others)| {
                    slots.extend(others);
                    (cost + rest, slots)
                }));
            }
        }
        None => {}
    }
    best
}

fn joined(parts: &[Part], heard: &[Word]) -> bool {
    let wanted = parts
        .iter()
        .map(|part| match part {
            Part::Word(word) => Some(word.as_str()).filter(|word| !skipped(word)),
            Part::Slot(_) => Some("{"),
        })
        .collect::<Vec<_>>();
    let said = heard
        .iter()
        .filter(|word| !skipped(&word.said))
        .map(|word| word.said.as_str())
        .collect::<String>();
    !said.is_empty() && wanted.into_iter().flatten().collect::<String>() == said
}

fn trimmed(heard: &[Word]) -> &[Word] {
    let from = heard
        .iter()
        .take_while(|word| OPENINGS.contains(&word.said.as_str()))
        .count();
    let to = heard
        .iter()
        .rposition(|word| !CLOSINGS.contains(&word.said.as_str()))
        .map_or(heard.len(), |last| last + 1);
    heard.get(from..to).unwrap_or(heard)
}

fn shared(parts: &[Part], heard: &[Word]) -> u32 {
    let wanted = parts
        .iter()
        .filter_map(|part| match part {
            Part::Word(word) => Some(word).filter(|word| !skipped(word)),
            Part::Slot(_) => None,
        })
        .collect::<Vec<_>>();
    let said = heard
        .iter()
        .filter(|word| !skipped(&word.said))
        .collect::<Vec<_>>();
    let both = wanted
        .iter()
        .filter(|word| said.iter().any(|one| alike(word, &one.said).is_some()))
        .count();
    (both * 200 / (wanted.len() + said.len()).max(1)) as u32
}

fn sounding<'a>(texts: &'a [String], commands: &[Vec<Vec<Part>>]) -> Option<(&'a str, usize)> {
    let mut close = Vec::new();
    for text in texts {
        let heard = words(text);
        let said = trimmed(&heard)
            .iter()
            .filter(|word| !skipped(&word.said))
            .map(|word| word.said.as_str())
            .collect::<String>();
        for (at, says) in commands.iter().enumerate() {
            for parts in says {
                let wanted = parts
                    .iter()
                    .filter_map(|part| match part {
                        Part::Word(word) if skipped(word) => None,
                        Part::Word(word) => Some(Some(word.as_str())),
                        Part::Slot(_) => Some(None),
                    })
                    .collect::<Option<String>>();
                let Some(wanted) = wanted.map(|wanted| sounds(&wanted)) else {
                    continue;
                };
                let missed = distance(&wanted, &sounds(&said));
                if missed * 6 <= wanted.len() {
                    close.push((missed, at, text.as_str()));
                }
            }
        }
    }
    let (missed, at, text) = *close.iter().min_by_key(|(missed, ..)| *missed)?;
    close
        .iter()
        .all(|(other, rival, _)| *other > missed || *rival == at)
        .then_some((text, at))
}

fn grows(commands: &[Vec<Vec<Part>>], heard: &[Word]) -> bool {
    commands.iter().flatten().any(|parts| {
        parts.len() > heard.len()
            && parts
                .iter()
                .zip(heard)
                .all(|(part, word)| matches!(part, Part::Word(wanted) if *wanted == word.said))
    })
}

pub fn understand<'a>(
    texts: &'a [String],
    commands: &[Vec<String>],
    lists: &Lists,
) -> Understood<'a> {
    let commands = commands
        .iter()
        .map(|says| says.iter().map(|phrase| parts(phrase)).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let mut found = Vec::new();
    let mut near = Vec::new();
    for (later, text) in texts.iter().enumerate() {
        let heard = words(text);
        let short = trimmed(&heard);
        for (at, says) in commands.iter().enumerate() {
            for parts in says {
                let literal = parts
                    .iter()
                    .filter(|part| matches!(part, Part::Word(_)))
                    .count();
                let whole = [heard.as_slice(), short]
                    .into_iter()
                    .filter_map(|heard| {
                        align(parts, heard, text, lists)
                            .or_else(|| joined(parts, heard).then(|| (1, Slots::new())))
                    })
                    .min_by_key(|(cost, _)| *cost);
                if let Some((cost, slots)) = whole
                    && cost <= LOOSE
                {
                    let cost = cost + later.min(2) as u32;
                    found.push(((cost, Reverse(literal)), at, text, slots));
                }
                near.push((shared(parts, short), Reverse(at)));
            }
        }
    }
    found.sort_by_key(|(cost, at, ..)| (*cost, *at));
    if let Some((cost, at, text, slots)) = found.first() {
        let mut rivals = found
            .iter()
            .take_while(|(other, ..)| other == cost)
            .map(|(_, at, ..)| *at)
            .collect::<Vec<_>>();
        rivals.dedup();
        return if cost.0 == 0 || rivals.len() == 1 {
            Understood::Sure(Heard {
                text,
                at: *at,
                slots: slots.clone(),
                whole: cost.0 == 0 && !grows(&commands, trimmed(&words(text))),
            })
        } else {
            Understood::Unsure(rivals)
        };
    }
    if let Some((text, at)) = sounding(texts, &commands) {
        return Understood::Sure(Heard {
            text,
            at,
            slots: Slots::new(),
            whole: false,
        });
    }
    near.sort_unstable_by(|one, other| other.cmp(one));
    let mut likely = Vec::new();
    for (score, Reverse(at)) in near {
        if score >= 50 && !likely.contains(&at) && likely.len() < 3 {
            likely.push(at);
        }
    }
    Understood::Unsure(likely)
}

pub fn fill(template: &Value, slots: &Slots, address: bool) -> Value {
    match template {
        Value::String(text) => {
            if let Some(value) = text
                .strip_prefix('{')
                .and_then(|text| text.strip_suffix('}'))
                .and_then(|slot| slots.get(slot))
            {
                return value.clone();
            }
            let mut said = text.clone();
            for (slot, value) in slots {
                let value = match value {
                    Value::String(text) if address => crate::collect::people::rest::encoded(text),
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                said = said.replace(&format!("{{{slot}}}"), &value);
            }
            if text.contains("{number}")
                && let Ok(number) = said.parse::<i64>()
            {
                return number.into();
            }
            said.into()
        }
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| (key.clone(), fill(value, slots, address)))
            .collect::<Map<_, _>>()
            .into(),
        Value::Array(all) => json!(
            all.iter()
                .map(|value| fill(value, slots, address))
                .collect::<Vec<_>>()
        ),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Vec<String> {
        words(text).into_iter().map(|word| word.said).collect()
    }

    fn lists() -> Lists {
        let named = |names: &[&str]| {
            names
                .iter()
                .map(|name| Named::new(json!(name.to_lowercase()), name))
                .collect()
        };
        HashMap::from([
            (
                "app",
                named(&[
                    "Google Chrome",
                    "Visual Studio Code",
                    "Spotify",
                    "Discord",
                    "Steam",
                    "Mail",
                ]),
            ),
            ("page", named(&["Home", "Agents", "Discord"])),
            ("game", named(&["Rocket League", "Counter-Strike 2"])),
        ])
    }

    fn commands() -> Vec<Vec<String>> {
        [
            &["play", "play music"][..],
            &["next", "next song"],
            &["mute"],
            &["unmute", "sound on"],
            &["mute me"],
            &["volume {number}", "set volume to {number}"],
            &["open {app}", "start {app}"],
            &["show {page}", "open {page}"],
            &["play {game}"],
            &[
                "timer {time}",
                "set a timer for {time}",
                "{time} timer",
                "start a {time} timer",
            ],
            &[
                "remind me to {text} in {time}",
                "remind me in {time} to {text}",
            ],
            &["wake me at {clock}", "alarm for {clock}"],
            &["search for {text}", "search {text}"],
            &["search youtube for {text}"],
            &["take a screenshot"],
            &["lights on"],
            &["lights off"],
            &["minimise this window"],
        ]
        .iter()
        .map(|says| says.iter().map(|say| (*say).to_owned()).collect())
        .collect()
    }

    fn heard(texts: &[&str]) -> Result<(String, Slots), Vec<String>> {
        let commands = commands();
        let texts = texts
            .iter()
            .map(|text| (*text).to_owned())
            .collect::<Vec<_>>();
        match understand(&texts, &commands, &lists()) {
            Understood::Sure(heard) => Ok((commands[heard.at][0].clone(), heard.slots)),
            Understood::Unsure(near) => {
                Err(near.into_iter().map(|at| commands[at][0].clone()).collect())
            }
        }
    }

    fn sure(text: &str) -> (String, Slots) {
        heard(&[text]).unwrap_or_else(|near| panic!("“{text}” is unsure: {near:?}"))
    }

    #[test]
    fn numbers_are_read_however_they_are_said() {
        for (text, wanted) in [
            ("Volume thirty-five", "volume 35"),
            ("one hundred", "100"),
            ("a hundred", "a 100"),
            ("two hundred fifty", "250"),
            ("7:30 a.m.", "7:30 am"),
            ("what's 50%?", "whats 50"),
            ("ten minutes", "10 minutes"),
            ("five six", "5 6"),
        ] {
            assert_eq!(said(text).join(" "), wanted, "{text}");
        }
    }

    #[test]
    fn a_length_of_time_is_understood() {
        for (text, wanted) in [
            ("10 minutes", 600),
            ("half an hour", 1_800),
            ("an hour and a half", 5_400),
            ("one and a half hours", 5_400),
            ("quarter of an hour", 900),
            ("1 hour 20 minutes", 4_800),
            ("ninety seconds", 90),
            ("5", 300),
        ] {
            assert_eq!(seconds(&words(text)), Some(wanted), "{text}");
        }
        assert_eq!(spoken(4_805), "1 h 20 min 5 s");
        assert_eq!(spoken(600), "10 min");
        for text in ["", "tea", "ten eggs", "half"] {
            assert_eq!(seconds(&words(text)), None, "{text}");
        }
    }

    #[test]
    fn a_time_of_day_is_understood() {
        for (text, wanted) in [
            ("7", (7, 0)),
            ("7:30", (7, 30)),
            ("7.30 pm", (19, 30)),
            ("seven thirty in the evening", (19, 30)),
            ("half past seven", (7, 30)),
            ("quarter to eight", (7, 45)),
            ("ten past 6 pm", (18, 10)),
            ("12 am", (0, 0)),
            ("noon", (12, 0)),
            ("midnight", (0, 0)),
            ("19:05", (19, 5)),
        ] {
            assert_eq!(clock(&words(text)), Some(wanted), "{text}");
        }
        for text in ["25", "7:75", "tea", ""] {
            assert_eq!(clock(&words(text)), None, "{text}");
        }
    }

    #[test]
    fn what_is_said_finds_its_command() {
        for (text, wanted) in [
            ("Play", "play"),
            ("play some music please", "play"),
            ("Hey Slate, next song", "next"),
            ("mute", "mute"),
            ("un mute", "unmute"),
            ("Mute me.", "mute me"),
            ("can you take the screenshot", "take a screenshot"),
            ("take a screen shot", "take a screenshot"),
            ("lights off", "lights off"),
            ("minimize this window", "minimise this window"),
        ] {
            let (found, _) = sure(text);
            assert_eq!(found, wanted, "{text}");
        }
    }

    #[test]
    fn what_changes_is_taken_out_of_the_words() {
        let slot = |text: &str, slot: &str| sure(text).1[slot].clone();
        assert_eq!(slot("set the volume to thirty five percent", "number"), 35);
        assert_eq!(slot("Volume 30%", "number"), 30);
        assert_eq!(slot("set a timer for 10 minutes", "time"), 600);
        assert_eq!(slot("start a ten-minute timer", "time.ms"), 600_000);
        assert_eq!(slot("wake me at 7:30", "clock"), "07:30");
        assert_eq!(
            slot("search for Rust's borrow checker", "text"),
            "Rust's borrow checker"
        );
        let (_, both) = sure("remind me to call Mom in the evening in half an hour");
        assert_eq!(both["text"], "call Mom in the evening");
        assert_eq!(both["time"], 1_800);
        assert_eq!(
            sure("remind me in 5 minutes to stretch").1["text"],
            "stretch"
        );
    }

    #[test]
    fn apps_pages_and_games_are_found_by_part_of_their_name() {
        for (text, slot, wanted) in [
            ("open chrome", "app", "Google Chrome"),
            ("open VS code", "app", "Visual Studio Code"),
            ("open visual studio code", "app", "Visual Studio Code"),
            ("open spotifi", "app", "Spotify"),
            ("open discord", "app", "Discord"),
            ("show discord", "page", "Discord"),
            ("open agents", "page", "Agents"),
            ("play rocket league", "game", "Rocket League"),
            ("play counter strike", "game", "Counter-Strike 2"),
        ] {
            assert_eq!(sure(text).1[slot], wanted, "{text}");
        }
        assert!(heard(&["open the pod bay doors"]).is_err());
    }

    #[test]
    fn the_longer_phrase_wins_and_a_later_guess_only_helps() {
        assert_eq!(
            sure("search youtube for cats").0,
            "search youtube for {text}"
        );
        assert_eq!(sure("search for youtube").0, "search for {text}");
        assert_eq!(heard(&["neck song", "next song"]).unwrap().0, "next");
        assert_eq!(heard(&["mute me", "mute"]).unwrap().0, "mute me");
    }

    #[test]
    fn other_talk_starts_nothing() {
        for text in [
            "",
            "so then she said that we should open it tomorrow",
            "the lights are lovely",
            "I will play with the kids later",
            "volume",
            "mute the whole thing until later",
        ] {
            assert!(heard(&[text]).is_err(), "{text}");
        }
        assert_eq!(
            heard(&["the lights"]).unwrap_err(),
            ["lights on", "lights off"]
        );
    }

    #[test]
    fn a_command_that_was_heard_nearly_right_still_starts() {
        for (text, wanted) in [
            ("take us green shot", "take a screenshot"),
            ("minimice this wind oh", "minimise this window"),
            ("light soft", "lights off"),
        ] {
            assert_eq!(sure(text).0, wanted, "{text}");
        }
    }

    #[test]
    fn the_keyword_is_found_with_what_follows_it() {
        let first = |text| {
            calls(text, "slate")
                .first()
                .map(|call| (call.first && call.apart, call.rest.to_owned()))
        };
        for (text, wanted) in [
            ("Slate, open Slack.", Some((true, "open Slack."))),
            ("Hey Slade. Pause.", Some((true, "Pause."))),
            ("Slate.", Some((true, ""))),
            ("Slate volume 40.", Some((false, "volume 40."))),
            ("It is late. Okay, slate, pause.", Some((false, "pause."))),
            ("Slave, turn it up.", None),
            ("Now slate, turn it up.", None),
            ("Clean slate, open Chrome.", None),
            ("Slide.", None),
            ("Slayed him, nice.", None),
            ("Late, pause the music.", None),
            ("So late, take a screenshot.", None),
            ("Open the window.", None),
        ] {
            let wanted = wanted.map(|(first, rest)| (first, rest.to_owned()));
            assert_eq!(first(text), wanted, "{text}");
        }
        assert!(only_calls("Hey Slate, hey slate. Hey Slate!", "slate"));
        assert!(!only_calls("Slate him, slate him, slate him.", "slate"));
        assert!(!only_calls("Slide, slide, slide.", "slate"));
    }

    #[test]
    fn a_phrase_needs_a_word_and_a_known_slot() {
        assert!(check("volume {number}").is_ok());
        assert!(check("{text}").is_err());
        assert!(check("the {app}").is_err());
        assert!(check("open {thing}").is_err());
        assert!(check("  ").is_err());
    }

    #[test]
    fn the_words_go_into_what_is_run() {
        let slots = sure("volume 30").1;
        let filled = fill(
            &json!({"value": "{number}", "by": "-{number}", "say": "Volume {number}%", "on": true}),
            &slots,
            false,
        );
        assert_eq!(
            filled,
            json!({"value": 30, "by": -30, "say": "Volume 30%", "on": true})
        );
        let search = sure("search for tom & jerry").1;
        assert_eq!(
            fill(&json!("https://a.b/?q={text}"), &search, true),
            "https://a.b/?q=tom%20%26%20jerry"
        );
    }
}
