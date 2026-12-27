use super::phrases::{distance, skipped, sounds};
use super::{Kept, change};
use crate::config::Config;
use crate::hub::Hub;
use crate::server::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOPIC: &str = "words";
pub const SAMPLES: usize = 3;
const SENTENCES: usize = 6;
const REMEMBERED: Duration = Duration::from_secs(600);
const LONGEST: usize = 100;
const MOST_SPELLINGS: usize = 12;
const SPLIT: usize = 2;
const SHORTEST_SOUND: usize = 4;
const JOINERS: [char; 13] = [
    '-', '.', '_', '@', '/', '\\', ':', ',', '&', '+', '#', '\'', '’',
];

static EVERYDAY: LazyLock<HashSet<String>> = LazyLock::new(|| {
    include_str!("everyday.txt")
        .split_whitespace()
        .map(plain)
        .collect()
});
static TYPED: Mutex<VecDeque<Typed>> = Mutex::new(VecDeque::new());
static TYPES: Condvar = Condvar::new();
static LEARNT: Mutex<Learnt> = Mutex::new(Learnt {
    on: false,
    lesson: 0,
    samples: Vec::new(),
});

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    write: String,
    heard: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Piece {
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    heard: Option<String>,
}

struct Typed {
    at: Instant,
    when: u64,
    said: Vec<Piece>,
}

struct Learnt {
    on: bool,
    lesson: u32,
    samples: Vec<String>,
}

struct Token<'a> {
    from: usize,
    to: usize,
    owner: usize,
    gap: &'a str,
    plain: String,
    capital: bool,
}

struct Span {
    said: String,
    sound: Option<String>,
    words: usize,
    loud: bool,
    usual: bool,
}

struct Form<'a> {
    write: &'a str,
    plain: String,
    sound: Option<String>,
    words: usize,
    taught: bool,
    known: bool,
}

#[derive(Default)]
pub struct Spelling {
    entries: Vec<Entry>,
    known: Vec<String>,
}

fn plain(text: &str) -> String {
    text.chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn unowned(word: &str) -> &str {
    ["'s", "’s"]
        .iter()
        .find_map(|end| word.strip_suffix(end))
        .unwrap_or(word)
}

fn everyday(word: &str) -> bool {
    EVERYDAY.contains(word)
}

fn audible(plain: &str) -> Option<String> {
    Some(sounds(plain)).filter(|sound| sound.len() >= SHORTEST_SOUND)
}

fn usual(said: &str) -> bool {
    tokens(said).iter().all(|word| everyday(&word.plain))
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut found = Vec::new();
    let mut last = 0;
    let mut letters = text.char_indices().peekable();
    while let Some((from, first)) = letters.next() {
        if !first.is_alphanumeric() {
            continue;
        }
        let mut to = from + first.len_utf8();
        while let Some((at, letter)) = letters.peek().copied() {
            let after = text[at + letter.len_utf8()..].chars().next();
            if !letter.is_alphanumeric()
                && !(matches!(letter, '\'' | '’') && after.is_some_and(char::is_alphanumeric))
            {
                break;
            }
            to = at + letter.len_utf8();
            letters.next();
        }
        let word = &text[from..to];
        let plain = plain(word);
        found.push(Token {
            from,
            to,
            owner: from + unowned(word).len(),
            gap: &text[last..from],
            capital: first.is_uppercase()
                && !["i", "im", "ill", "ive", "id"].contains(&plain.as_str()),
            plain,
        });
        last = to;
    }
    found
}

impl Token<'_> {
    fn glued(&self) -> bool {
        !self.gap.is_empty() && self.gap.chars().all(|letter| JOINERS.contains(&letter))
    }

    fn follows(&self) -> bool {
        self.gap
            .chars()
            .all(|letter| letter.is_whitespace() || letter == '-')
    }

    fn starts(&self) -> bool {
        self.from == 0 || self.gap.contains(['.', '!', '?', '…', '\n', '"', '“'])
    }
}

impl<'a> Form<'a> {
    fn new(write: &'a str, said: &str, taught: bool, known: bool) -> Self {
        let plain = plain(said);
        let exact = taught || usual(said) || plain.contains(|letter: char| letter.is_ascii_digit());
        Self {
            write,
            sound: (!exact).then(|| audible(&plain)).flatten(),
            plain,
            words: tokens(said).len(),
            taught,
            known,
        }
    }

    fn cost(&self, span: &Span) -> Option<usize> {
        if self.known && !span.loud {
            return None;
        }
        if span.said == self.plain {
            return (self.taught || span.words == self.words || !span.usual).then_some(0);
        }
        if span.words > self.words + SPLIT {
            return None;
        }
        let (sound, own) = (span.sound.as_ref()?, self.sound.as_ref()?);
        let longest = sound.len().max(own.len());
        let missed = distance(sound, own);
        let letters = span.said.chars().count().max(self.plain.chars().count());
        let apart = distance(&span.said, &self.plain);
        (missed * 6 <= longest && apart * 5 <= letters * 3)
            .then(|| 1 + missed * 1_000 / longest + apart * 1_000 / letters)
    }
}

impl Span {
    fn new(words: &[Token], said: String, guesses: bool) -> Self {
        let loud = words[0].capital && words[words.len() - 1].capital;
        let usual = words.iter().all(|word| everyday(&word.plain));
        Self {
            sound: (guesses && loud && !usual && !skipped(&words[0].plain))
                .then(|| audible(&said))
                .flatten(),
            said,
            words: words.len(),
            loud,
            usual,
        }
    }
}

fn cased(write: &str, starts: bool) -> String {
    let mut letters = write.chars();
    match letters.next() {
        Some(first)
            if starts
                && write.chars().all(|letter| {
                    letter.is_lowercase() || letter.is_whitespace() || matches!(letter, '-' | '\'')
                }) =>
        {
            first.to_uppercase().chain(letters).collect()
        }
        _ => write.to_owned(),
    }
}

impl Spelling {
    pub fn new(hub: &Hub, config: &Config) -> Self {
        Self {
            entries: config.read(|settings| settings.voice.words.clone()),
            known: around(hub),
        }
    }

    fn forms(&self) -> Vec<Form<'_>> {
        let own = self
            .entries
            .iter()
            .map(|one| Form::new(&one.write, &one.write, false, false));
        let taught = self.entries.iter().flat_map(|one| {
            one.heard
                .iter()
                .map(|heard| Form::new(&one.write, heard, true, false))
        });
        let known = self
            .known
            .iter()
            .map(|name| Form::new(name, name, false, true));
        own.chain(taught).chain(known).collect()
    }

    fn pieces(&self, text: &str, guesses: bool) -> Vec<Piece> {
        let forms = self.forms();
        let words = tokens(text);
        let widest = forms.iter().map(|form| form.words).max().unwrap_or(0) + SPLIT;
        let mut found = Vec::new();
        for from in 0..words.len() {
            if from > 0 && words[from].glued() {
                continue;
            }
            for count in 1..=widest.min(words.len() - from) {
                let span = &words[from..from + count];
                if count > 1 && !span[count - 1].follows() {
                    break;
                }
                if words.get(from + count).is_some_and(Token::glued) {
                    continue;
                }
                let ends = [span[count - 1].to, span[count - 1].owner];
                for to in &ends[usize::from(ends[0] == ends[1])..] {
                    let said = Span::new(span, plain(&text[span[0].from..*to]), guesses);
                    found.extend(forms.iter().filter_map(|form| {
                        let cost = form.cost(&said)?;
                        Some((cost, words.len() - count, from, *to, form.write))
                    }));
                }
            }
        }
        found.sort_by_key(|(cost, short, from, ..)| (*cost, *short, *from));
        let mut taken = vec![false; words.len()];
        let mut chosen = Vec::new();
        for (_, short, from, to, write) in found {
            let span = from..from + words.len() - short;
            if !taken[span.clone()].contains(&true) {
                taken[span].fill(true);
                chosen.push((from, to, write));
            }
        }
        chosen.sort_unstable();
        let mut pieces = Vec::new();
        let mut last = 0;
        for (from, to, write) in chosen {
            let word = &words[from];
            let heard = &text[word.from..to];
            let write = cased(write, word.starts());
            if heard == write {
                continue;
            }
            if word.from > last {
                pieces.push(Piece {
                    text: text[last..word.from].to_owned(),
                    heard: None,
                });
            }
            pieces.push(Piece {
                text: write,
                heard: Some(heard.to_owned()),
            });
            last = to;
        }
        if last < text.len() {
            pieces.push(Piece {
                text: text[last..].to_owned(),
                heard: None,
            });
        }
        pieces
    }

    pub fn spelled(&self, text: &str) -> Vec<Piece> {
        self.pieces(text, true)
    }

    pub fn taught(&self, text: &str) -> String {
        joined(&self.pieces(text, false))
    }
}

pub fn joined(pieces: &[Piece]) -> String {
    pieces.iter().map(|piece| piece.text.as_str()).collect()
}

fn is_name(text: &str) -> bool {
    text.contains(char::is_lowercase)
        && text.split_whitespace().all(|word| {
            word.starts_with(char::is_uppercase)
                && word.chars().all(|letter| {
                    letter.is_alphabetic() || matches!(letter, '-' | '.' | '\'' | '’')
                })
        })
}

fn around(hub: &Hub) -> Vec<String> {
    let call = hub.last("discord").unwrap_or_default();
    let media = hub.last("media").unwrap_or_default();
    let people = call["call"]["people"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|person| person["name"].as_str());
    let artists = media["artist"]
        .as_str()
        .into_iter()
        .flat_map(|artist| artist.split([',', '&', ';']));
    people
        .chain(artists)
        .map(str::trim)
        .filter(|name| is_name(name))
        .map(str::to_owned)
        .collect()
}

pub fn typed(hub: &Hub, said: Vec<Piece>) {
    let mut typed = TYPED.lock().unwrap();
    typed.truncate(SENTENCES - 1);
    typed.push_front(Typed {
        at: Instant::now(),
        when: now_ms(),
        said,
    });
    drop(typed);
    TYPES.notify_all();
    hub.poke(TOPIC);
}

pub fn forget(hub: &Hub, config: &Config) {
    let mut typed = TYPED.lock().unwrap();
    loop {
        typed = match typed.back().map(|one| one.at.elapsed()) {
            None => TYPES.wait(typed).unwrap(),
            Some(age) if age < REMEMBERED => TYPES.wait_timeout(typed, REMEMBERED - age).unwrap().0,
            Some(_) => {
                typed.pop_back();
                drop(typed);
                hub.publish(TOPIC, &state(config));
                TYPED.lock().unwrap()
            }
        };
    }
}

pub fn learns(hub: &Hub, on: bool) {
    let mut learnt = LEARNT.lock().unwrap();
    if on {
        learnt.samples.clear();
        learnt.lesson += 1;
    }
    learnt.on = on;
    drop(learnt);
    hub.poke(TOPIC);
}

pub fn sample(hub: &Hub, said: &str) -> usize {
    let mut learnt = LEARNT.lock().unwrap();
    let said = said.trim_matches(|letter: char| !letter.is_alphanumeric());
    if !said.is_empty() {
        learnt.samples.push(said.to_owned());
    }
    let count = learnt.samples.len();
    drop(learnt);
    hub.poke(TOPIC);
    count
}

pub fn state(config: &Config) -> Value {
    let learnt = LEARNT.lock().unwrap();
    let samples = learnt
        .samples
        .iter()
        .map(|said| json!({"text": said, "everyday": usual(said)}));
    json!({
        "words": config.read(|settings| settings.voice.words.clone()),
        "typed": TYPED
            .lock()
            .unwrap()
            .iter()
            .filter(|one| one.at.elapsed() < REMEMBERED)
            .map(|one| json!({"at": one.when, "said": one.said}))
            .collect::<Vec<_>>(),
        "learns": learnt.on,
        "lesson": learnt.lesson,
        "samples": samples.collect::<Vec<_>>(),
    })
}

fn place(kept: &mut Kept, one: Entry, was: &str) {
    let (write, was) = (plain(&one.write), plain(was));
    let spelled = one.heard.iter().map(|heard| plain(heard));
    let spelled = spelled.collect::<HashSet<_>>();
    let mut one = one;
    for known in &mut kept.words {
        if plain(&known.write) == write && write != was {
            one.heard.append(&mut known.heard);
        }
        known.heard.retain(|heard| {
            let heard = plain(heard);
            heard != write && !spelled.contains(&heard)
        });
    }
    kept.words.retain(|known| {
        let known = plain(&known.write);
        known != write && known != was && !spelled.contains(&known)
    });
    let mut seen = HashSet::from([write]);
    one.heard.retain(|heard| seen.insert(plain(heard)));
    one.heard.truncate(MOST_SPELLINGS);
    kept.words.insert(0, one);
}

pub fn save(hub: &Hub, config: &Config, message: &Value) -> Result<Value, String> {
    let write = message["write"].as_str().unwrap_or_default().trim();
    if plain(write).is_empty() {
        return Err("Write the word the way it should be typed".to_owned());
    }
    if write.chars().count() > LONGEST || write.contains('\n') {
        return Err(format!("Use at most {LONGEST} letters on one line"));
    }
    let heard = message["heard"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|heard| heard.trim_matches(|letter: char| !letter.is_alphanumeric()))
        .map(|heard| {
            if unowned(write) == write {
                unowned(heard)
            } else {
                heard
            }
        })
        .filter(|heard| !heard.is_empty() && heard.chars().count() <= LONGEST)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if message["sure"] != true && heard.iter().any(|heard| usual(heard)) {
        return Ok(json!({"everyday": true}));
    }
    let one = Entry {
        write: write.to_owned(),
        heard,
    };
    let was = message["was"].as_str().unwrap_or_default();
    change(config, |kept| place(kept, one, was))?;
    hub.poke(TOPIC);
    Ok(Value::Null)
}

pub fn remove(hub: &Hub, config: &Config, write: &str) -> Result<Value, String> {
    change(config, |kept| kept.words.retain(|one| one.write != write))?;
    hub.poke(TOPIC);
    Ok(Value::Null)
}

pub fn clear(hub: &Hub) {
    TYPED.lock().unwrap().clear();
    hub.poke(TOPIC);
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn entries(words: &[(&str, &[&str])]) -> Vec<Entry> {
        words
            .iter()
            .map(|(write, heard)| Entry {
                write: (*write).to_owned(),
                heard: heard.iter().map(|heard| (*heard).to_owned()).collect(),
            })
            .collect()
    }

    pub fn spelling(words: &[(&str, &[&str])]) -> Spelling {
        Spelling {
            entries: entries(words),
            known: Vec::new(),
        }
    }

    fn typed(words: &[(&str, &[&str])], said: &str) -> String {
        joined(&spelling(words).spelled(said))
    }

    #[test]
    fn a_name_typed_once_is_written_where_something_like_it_was_heard() {
        let names: &[(&str, &[&str])] = &[("Siobhan", &[]), ("Kubernetes", &[])];
        assert_eq!(
            typed(names, "Tell Sayaban that Cooper Netties is down."),
            "Tell Siobhan that Kubernetes is down."
        );
        for said in [
            "The seven of us said that a cabin is free.",
            "Tell Simon that Kubernetes is down.",
            "sayaban",
        ] {
            assert_eq!(typed(names, said), said);
        }
    }

    #[test]
    fn what_was_taught_is_replaced_word_by_word_with_its_punctuation() {
        let words: &[(&str, &[&str])] = &[
            ("Amr", &["Ammer", "Am her", "omar"]),
            ("Project Graphite", &["project graph fight"]),
            ("kubectl", &["cube control"]),
            ("syntheia.io", &["synthia dot i o"]),
        ];
        for (said, wanted) in [
            (
                "(AMMER), \u{201c}ammer\u{201d} and Omar?",
                "(Amr), \u{201c}Amr\u{201d} and Amr?",
            ),
            (
                "Is it Ammer's or Am her\u{2019}s?",
                "Is it Amr's or Amr\u{2019}s?",
            ),
            (
                "Open Project graph-fight, please.",
                "Open Project Graphite, please.",
            ),
            (
                "Cube control works. Run cube control.",
                "Kubectl works. Run kubectl.",
            ),
            ("Write to synthia dot i o!", "Write to syntheia.io!"),
        ] {
            assert_eq!(typed(words, said), wanted);
        }
        for said in [
            "The hammer hammered Ammerland.",
            "ammer@example.com and ammer.txt and C:\\ammer",
            "I am. Her car is here.",
            "It is ammer-like.",
            "The cube, control it.",
        ] {
            assert_eq!(typed(words, said), said);
        }
    }

    #[test]
    fn everyday_words_change_only_when_they_were_taught() {
        assert_eq!(typed(&[("Nguyen", &[])], "When is it?"), "When is it?");
        assert_eq!(typed(&[("Nguyen", &["when"])], "Ask When."), "Ask Nguyen.");
        assert_eq!(typed(&[("GitHub", &[])], "Get hub caps."), "Get hub caps.");
        assert_eq!(typed(&[("GitHub", &[])], "Open git hub."), "Open GitHub.");
    }

    #[test]
    fn a_word_of_its_own_is_never_taken_for_another() {
        let one: &[(&str, &[&str])] = &[("Katarina", &[])];
        assert_eq!(typed(one, "Ask Catherina."), "Ask Katarina.");
        let both: &[(&str, &[&str])] = &[("Katarina", &[]), ("Catherina", &[])];
        assert_eq!(typed(both, "Ask Catherina."), "Ask Catherina.");
    }

    #[test]
    fn names_slate_knows_are_used_only_where_a_name_stands() {
        let hub = Hub::default();
        hub.publish(
            "discord",
            &json!({"call": {"people": [
                {"name": "Wren"},
                {"name": "Srinivasan"},
                {"name": "alex"},
                {"name": "\u{2728}Sam\u{2728}"},
                {"name": "NOOR"},
                {"name": "Kim | away"},
                {"name": ""},
            ]}}),
        );
        hub.publish(
            "media",
            &json!({"artist": "Bj\u{f6}rk, Rosal\u{ed}a & M83"}),
        );
        let spelling = Spelling {
            entries: Vec::new(),
            known: around(&hub),
        };
        assert_eq!(
            spelling.known,
            ["Wren", "Srinivasan", "Bj\u{f6}rk", "Rosal\u{ed}a"]
        );
        let typed = |said: &str| joined(&spelling.spelled(said));
        assert_eq!(
            typed("Tell Sreenivasan a wren sings."),
            "Tell Srinivasan a wren sings."
        );
        assert_eq!(spelling.taught("Tell Sreenivasan."), "Tell Sreenivasan.");
    }

    #[test]
    fn a_spelling_belongs_to_the_word_it_was_given_last() {
        let mut kept = Kept::default();
        let mut save = |write: &str, heard: &[&str], was: &str| {
            let one = entries(&[(write, heard)]).remove(0);
            place(&mut kept, one, was);
            kept.words.clone()
        };
        save("Amr", &["Ammer", "ammer", "Omar", "amr"], "");
        assert_eq!(
            save("Umar", &["omar"], ""),
            entries(&[("Umar", &["omar"]), ("Amr", &["Ammer"])])
        );
        assert_eq!(
            save("amr", &["Amir"], ""),
            entries(&[("amr", &["Amir", "Ammer"]), ("Umar", &["omar"])])
        );
        assert_eq!(
            save("Amr", &["Amir"], "amr"),
            entries(&[("Amr", &["Amir"]), ("Umar", &["omar"])])
        );
        assert_eq!(
            save("Omar", &[], "Amr"),
            entries(&[("Omar", &[]), ("Umar", &[])])
        );
    }

    #[test]
    #[ignore = "counts how the names in SLATE_NAMES, a list of what was said and heard, are written"]
    fn show_how_names_are_written() {
        let from = std::path::PathBuf::from(std::env::var("SLATE_NAMES").unwrap());
        let read = |name: &str| std::fs::read_to_string(from.join(name)).unwrap();
        let all = serde_json::from_str::<Vec<Value>>(&read("heard.json")).unwrap();
        let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_owned();
        let voice = |one: &Value| text(one, "f").contains('Z');
        let mut names = all.iter().map(|one| text(one, "term")).collect::<Vec<_>>();
        names.dedup();
        let taught = |name: &str, by: Option<bool>| {
            all.iter()
                .filter(|one| text(one, "said").is_empty() && text(one, "term") == name)
                .filter(|one| by.is_none_or(|by| voice(one) == by))
                .map(|one| text(one, "heard"))
                .map(|heard| heard.trim_matches(['.', '!', '?', ',', ' ']).to_owned())
                .filter(|heard| !usual(heard))
                .collect::<Vec<_>>()
        };
        let spelling = |by: Option<Option<bool>>| Spelling {
            entries: names
                .iter()
                .map(|name| Entry {
                    write: name.clone(),
                    heard: by.map_or_else(Vec::new, |by| taught(name, by)),
                })
                .collect(),
            known: Vec::new(),
        };
        let written = |by: Option<Option<bool>>, voiced: bool| {
            let spelling = spelling(by);
            all.iter()
                .filter(|one| !text(one, "said").is_empty() && voice(one) == voiced)
                .filter(|one| {
                    joined(&spelling.spelled(&text(one, "heard"))).contains(&text(one, "term"))
                })
                .count()
        };
        let sentences = all.iter().filter(|one| !text(one, "said").is_empty());
        let raw = sentences
            .clone()
            .filter(|one| text(one, "heard").contains(&text(one, "term")));
        println!("{} of {} as heard", raw.count(), sentences.count());
        println!(
            "{} with each name typed once",
            written(None, false) + written(None, true)
        );
        println!(
            "{} with each name said three times too",
            written(Some(Some(false)), false) + written(Some(Some(true)), true)
        );
        for (how, spelling) in [("typed", spelling(None)), ("taught", spelling(Some(None)))] {
            let (mut words, mut wrong) = (0, std::collections::BTreeMap::new());
            for file in std::fs::read_dir(from.join("text")).unwrap() {
                let book = std::fs::read_to_string(file.unwrap().path()).unwrap();
                for part in book.split("\n\n") {
                    words += part.split_whitespace().count();
                    for piece in spelling.spelled(part) {
                        if let Some(heard) = piece.heard {
                            *wrong.entry((heard, piece.text)).or_insert(0) += 1;
                        }
                    }
                }
            }
            let count = wrong.values().sum::<i32>();
            println!("{how}: {count} wrong in {words} words of books: {wrong:?}");
        }
    }
}
