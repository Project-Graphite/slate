mod can;
mod commands;
mod names;
mod paths;
mod speak;
mod special;
mod sums;
mod talk;
mod tasks;
mod tell;
mod words;

use crate::collect::people::rest::encoded;
use crate::collect::people::when;
use crate::collect::voice::phrases::{Named, close, fill, words as heard_in};
use crate::engine::skills::{Exchange, Skill, Step as Meant, Talks, Understood};
use crate::room::Room;
use names::{Index, Pick, pick};
use paths::{Asked, Given, Held, Live, inside, text};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tasks::{Back, Fact, Is, KNOWN, Risk, Task, Want};

const REMEMBERS: Duration = Duration::from_secs(120);
const ANSWERABLE: Duration = Duration::from_secs(30);
const FRESH: Duration = Duration::from_secs(300);
const SETTLES: Duration = Duration::from_millis(300);
const OFFERED: usize = 3;
const EXAMPLES: usize = 6;
const MANY: usize = 8;
const SURE: f32 = 0.6;
const LESS_SURE: f32 = 0.4;
const LIKE: f32 = 0.65;
const SAME: f32 = 0.95;
const MAYBE: f32 = 0.75;
const CERTAIN: f32 = 0.8;
const CORRECTS: [&str; 6] = ["no ", "no,", "not ", "i meant", "i said", "wrong"];
const GOES_ON: [&str; 5] = [
    "and what about ",
    "and how about ",
    "what about ",
    "how about ",
    "and ",
];
const FEW: usize = 4;
const JOINTS: [&str; 6] = [
    ", and then ",
    " and then ",
    ", then ",
    ", and ",
    " and ",
    ", ",
];
const TAKES_BACK: [&str; 26] = [
    "undo", "can", "could", "you", "please", "that", "this", "it", "the", "my", "your", "last",
    "past", "previous", "recent", "latest", "action", "actions", "command", "thing", "step",
    "change", "one", "what", "just", "did",
];
const NOT_A_TEXT: &str = "note memo reminder something";
const AS_YOU: [(&str, &str); 6] = [
    ("the person's", "your"),
    ("the person is", "you are"),
    ("the person talks", "you talk"),
    ("the person says", "you say"),
    ("the person does", "you do"),
    ("the person", "you"),
];
const UP: [&str; 9] = [
    "up", "higher", "louder", "raise", "increase", "brighter", "brighten", "boost", "warmer",
];
const DOWN: [&str; 9] = [
    "down", "lower", "quieter", "softer", "reduce", "decrease", "dimmer", "darker", "cooler",
];
const REMINDS: [&str; 3] = [" me to ", " me about ", " me that "];
const BEFORE_TIMES: [&str; 5] = ["at", "in", "on", "by", "for"];
const ASKS_KINDLY: [&str; 6] = ["can", "could", "would", "will", "you", "please"];
const MORNING: [&str; 4] = ["am", "morning", "night", "midnight"];
const GAME_AND: [&str; 16] = [
    "volume", "sound", "audio", "window", "louder", "quieter", "up", "down", "to", "back", "again",
    "please", "now", "on", "off", "for",
];
const HEARD: [&str; 7] = [
    "volume", "sound", "audio", "louder", "quieter", "mute", "unmute",
];
const THEM: [&str; 4] = ["them", "those", "these", "they"];
const AMENDS: [&str; 6] = ["make ", "actually", "sorry", "change ", "wait", "better "];
const ALWAYS: [&str; 5] = ["media", "audio", "stats", "timers", "notes"];

type Thing = (&'static str, Value);

#[derive(Clone, Debug)]
struct Undo {
    task: String,
    given: Given,
    later: BTreeMap<String, String>,
    made: Option<Value>,
    restores: bool,
}

impl Undo {
    fn asks(&self, live: &Live) -> Option<String> {
        let task = &KNOWN.tasks[&self.task];
        (!self.restores && task.risk.asks()).then(|| {
            let ask = task.ask.as_deref().unwrap_or(&task.means);
            line(ask, task, &self.given, live)
        })
    }

    fn has_grown(&self, live: &Live) -> bool {
        let Some(made) = &self.made else {
            return false;
        };
        let is_empty = |value: &Value| value.is_null() || *value == "" || *value == json!([]);
        let has_changed = |one: &Value| {
            ["name", "text"]
                .iter()
                .any(|key| !made[*key].is_null() && text(&made[*key]).trim() != text(&one[*key]))
                || made["text"].is_null() && !is_empty(&one["text"])
                || !is_empty(&one["items"])
        };
        KNOWN.tasks[&self.task]
            .values
            .iter()
            .flat_map(|want| &want.from)
            .filter_map(|source| source.split('|').next())
            .flat_map(|path| live.read(path, &Given::new()))
            .flat_map(|found| match found {
                Value::Array(all) => all,
                one => vec![one],
            })
            .filter(|one| one["id"] == made["id"])
            .any(|one| has_changed(&one))
    }
}

#[derive(Clone, Debug)]
struct Did {
    meant: Meant,
    told: String,
    undo: Option<Undo>,
    about: Vec<Thing>,
    names_nothing: bool,
}

#[derive(Clone, Debug)]
enum Waits {
    Yes(Vec<Meant>),
    Value { key: String, steps: Vec<Meant> },
    Undo { said: String, steps: Vec<Meant> },
    Talks,
}

#[derive(Clone, Debug)]
struct Turn {
    at: Instant,
    said: String,
    did: Vec<Did>,
    made: HashMap<String, Value>,
    back: Vec<(String, Undo)>,
    last: Option<Thing>,
    waits: Option<Waits>,
    talk: Vec<Exchange>,
}

#[derive(Debug)]
enum Trouble {
    Missing(String, Vec<String>),
    Unknown(String),
}

struct Kept {
    at: Instant,
    index: Arc<Index>,
}

pub struct Conversation<'a> {
    pub room: &'a Arc<Room>,
    pub device: &'a str,
}

static MADE_UP: AtomicU64 = AtomicU64::new(0);
static TURNS: Mutex<BTreeMap<String, Turn>> = Mutex::new(BTreeMap::new());
static NAMES: Mutex<Option<Kept>> = Mutex::new(None);
static LISTS: Mutex<BTreeMap<String, (Instant, Value)>> = Mutex::new(BTreeMap::new());

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

fn fresh() -> String {
    let count = MADE_UP.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{count:x}", now_ms())
}

fn capital(said: &str) -> String {
    let mut letters = said.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn usable(allows: &dyn Fn(&str) -> bool, task: &Task) -> bool {
    task.routes.iter().any(|route| {
        route.run.iter().all(|run| {
            run["act"].as_str().is_some_and(|act| {
                matches!(act, "board" | "tablet") || act.starts_with('{') || allows(act)
            })
        })
    })
}

fn switched_off(room: &Room, fact: &Fact) -> Option<String> {
    let topics = fact.topics();
    let why = room.off(topics.first()?)?;
    topics
        .iter()
        .all(|topic| room.off(topic).is_some())
        .then_some(why)
}

pub fn examples_of_all() -> Vec<String> {
    let tasks = KNOWN.tasks.values().map(Task::lesson);
    tasks
        .chain(KNOWN.facts.values().map(Fact::lesson))
        .filter_map(|lesson| serde_json::from_value::<Skill>(lesson).ok())
        .flat_map(|skill| skill.examples())
        .collect()
}

pub fn lesson(room: &Room) -> Value {
    let learned = room.learned();
    let tasks = KNOWN.tasks.values().map(|task| {
        let mut lesson = task.lesson();
        for (said, _) in learned.iter().filter(|(_, id)| **id == task.task) {
            lesson["say"]
                .as_array_mut()
                .into_iter()
                .for_each(|say| say.push(said.as_str().into()));
        }
        lesson
    });
    let facts = KNOWN.facts.values().map(Fact::lesson);
    tasks.chain(facts).collect()
}

fn listed(room: &Room, message: &Value) -> Asked {
    let steady = message.as_object().is_some_and(|map| map.len() == 1);
    let name = message.to_string();
    if steady
        && let Some((at, known)) = LISTS.lock().unwrap().get(&name)
        && at.elapsed() < FRESH
    {
        return Ok(known.clone());
    }
    let found = room.act(message)?;
    if steady {
        LISTS
            .lock()
            .unwrap()
            .insert(name, (Instant::now(), found.clone()));
    }
    Ok(found)
}

fn looking<'a>(room: &'a Room, device: &str, said: &str) -> Live<'a> {
    let mut live = Live::new(
        now_ms() as i64,
        |topic| room.last(topic),
        |message| listed(room, message),
    );
    live.said = said.to_owned();
    live.fresh = fresh();
    live.allows = Box::new(|act| room.allows(act));
    live.tablet = room.slate.boards(device).unwrap_or_default();
    live.day = words::date(said, live.today());
    live
}

pub fn wake(room: &Arc<Room>, device: &str) {
    speak::hush();
    let (room, device) = (room.clone(), device.to_owned());
    thread::spawn(move || {
        prepare(&room, &device);
        if let Err(why) = room.mind.wake().and_then(|()| room.teach().map(drop)) {
            eprintln!("{why}");
        }
        if !room.silent() {
            speak::prepare();
        }
    });
}

fn prepare(room: &Room, device: &str) {
    if NAMES
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|kept| kept.at.elapsed() < FRESH)
    {
        return;
    }
    let sources = names::sources();
    let topics = sources
        .keys()
        .filter(|source| !source.starts_with("ask "))
        .flat_map(|source| tasks::topics_of(source))
        .filter(|topic| *topic != "tablet")
        .collect::<BTreeSet<_>>();
    room.read_last(&topics);
    keep_names(room, device);
    thread::scope(|scope| {
        let reading = scope.spawn(|| room.read_now(&topics));
        while !reading.is_finished() {
            thread::sleep(SETTLES);
            room.read_last(&topics);
            keep_names(room, device);
        }
    });
}

fn renew(room: &Arc<Room>, device: &str) {
    let (room, device) = (room.clone(), device.to_owned());
    thread::spawn(move || {
        thread::sleep(SETTLES);
        keep_names(&room, &device);
    });
}

fn keep_names(room: &Room, device: &str) -> Arc<Index> {
    let index = Arc::new(Index::new(&looking(room, device, "")));
    *NAMES.lock().unwrap() = Some(Kept {
        at: Instant::now(),
        index: index.clone(),
    });
    index
}

fn index(room: &Room, device: &str) -> Arc<Index> {
    let kept = NAMES
        .lock()
        .unwrap()
        .as_ref()
        .map(|kept| kept.index.clone());
    kept.unwrap_or_else(|| keep_names(room, device))
}

fn question(want: &Want) -> String {
    match want.is {
        Is::Name => format!("Which {}?", want.kind),
        Is::Choice => "Which one?".to_owned(),
        Is::On => "On or off?".to_owned(),
        Is::Number => "What number?".to_owned(),
        Is::Percent => "How many percent?".to_owned(),
        Is::Seconds | Is::Minutes => "For how long?".to_owned(),
        Is::Time => "At what time?".to_owned(),
        Is::Date => "On which day?".to_owned(),
        Is::Text => "What should it say?".to_owned(),
    }
}

fn chosen(want: &Want, said: &str) -> Option<Held> {
    let words = names::spoken(said);
    let likeness = |name: &str| {
        name.split(',')
            .filter_map(|part| close(&words, &Named::new(Value::Null, part)))
            .min()
    };
    want.choices
        .iter()
        .filter_map(|(key, name)| {
            let cost = if key.eq_ignore_ascii_case(said.trim()) {
                0
            } else {
                likeness(name)?
            };
            Some((cost, key, name))
        })
        .min_by_key(|(cost, ..)| *cost)
        .map(|(_, key, name)| Held {
            value: key.as_str().into(),
            of: json!({"name": name.split(',').next()}),
            from: String::new(),
        })
}

fn quantity(want: &Want, said: &str, task: &str, whole: &str) -> Option<Held> {
    let number = as_turned(words::number(said)?, task, whole);
    let number = number
        .max(want.min.unwrap_or(f64::MIN))
        .min(want.max.unwrap_or(f64::MAX));
    Some(Held::plain(if number.fract() == 0. {
        json!(number as i64)
    } else {
        json!(number)
    }))
}

fn as_turned(number: f64, task: &str, said: &str) -> f64 {
    let changes = task.ends_with("-change") || task.ends_with("-step") || task == "player-louder";
    let words = names::spoken(said);
    let has = |all: &[&str]| words.iter().any(|word| all.contains(&word.as_str()));
    match (has(&UP), has(&DOWN)) {
        _ if !changes || has(&["too"]) => number,
        (true, false) => number.abs(),
        (false, true) => -number.abs(),
        _ => number,
    }
}

fn read(want: &Want, said: &str, task: &str, live: &Live, given: &Given) -> Result<Held, Trouble> {
    let missing = || Trouble::Missing(want.key.clone(), Vec::new());
    match want.is {
        Is::Name => match pick(want, said, live, given) {
            Pick::One(held) => Ok(*held),
            Pick::Several(all) => Err(Trouble::Missing(
                want.key.clone(),
                all.iter().map(|held| text(&held.value)).collect(),
            )),
            Pick::None if want.from.iter().any(|from| from.ends_with("|seek")) => Err(
                Trouble::Unknown(format!("I found no {} called “{said}”", want.kind)),
            ),
            Pick::None if names::all(want, live, given).is_empty() => {
                Err(Trouble::Unknown(format!("Slate has no {} yet", want.kind)))
            }
            Pick::None if want.from.iter().all(|from| from.starts_with("windows.")) => {
                Err(Trouble::Unknown(format!("{} is not open", capital(said))))
            }
            Pick::None => Err(Trouble::Unknown(format!(
                "I know no {} called “{said}”",
                want.kind
            ))),
        },
        Is::Choice => chosen(want, said).ok_or_else(|| {
            Trouble::Missing(
                want.key.clone(),
                want.choices.iter().map(|(_, name)| name.clone()).collect(),
            )
        }),
        Is::On => match said.trim().to_lowercase().as_str() {
            "on" | "yes" | "true" => Ok(Held::plain(true.into())),
            "off" | "no" | "false" => Ok(Held::plain(false.into())),
            _ => Err(missing()),
        },
        Is::Number | Is::Percent => quantity(want, said, task, &live.said).ok_or_else(missing),
        Is::Seconds => words::seconds(said)
            .or_else(|| words::seconds_in(&live.said))
            .map(|seconds| Held::plain(seconds.abs().into()))
            .ok_or_else(missing),
        Is::Minutes => words::seconds(said)
            .filter(|seconds| *seconds != 0)
            .or_else(|| words::seconds_in(&live.said))
            .or_else(|| said.trim_start().starts_with('0').then_some(0))
            .map(|seconds| {
                let minutes = ((seconds.abs() + 30) / 60).max(1);
                Held::plain((minutes * seconds.signum()).into())
            })
            .ok_or_else(missing),
        Is::Time => words::clock(said, live, task.starts_with("remind"))
            .map(|at| {
                let is_early = (60..420).contains(&at)
                    && task.starts_with("event")
                    && !said.trim_start().starts_with('0')
                    && !names::spoken(said)
                        .iter()
                        .any(|word| MORNING.contains(&word.as_str()));
                if is_early { at + 720 } else { at }
            })
            .map(|at| Held::plain(format!("{:02}:{:02}", at / 60, at % 60).into()))
            .ok_or_else(missing),
        Is::Date => words::date(said, live.today())
            .map(|day| Held::plain(when::date(day).into()))
            .ok_or_else(missing),
        Is::Text if want.needed && says_nothing(said, live) => Err(missing()),
        Is::Text => Ok(Held::plain(said.trim().into())),
    }
}

fn says_nothing(said: &str, live: &Live) -> bool {
    let same = |one: &str| names::spoken(one) == names::spoken(said);
    names::unsaid(said, NOT_A_TEXT) || same(&live.said)
}

fn to_be_reminded_of(said: &str, with: &BTreeMap<String, String>) -> Option<String> {
    let start = REMINDS
        .iter()
        .filter_map(|word| Some(said.to_lowercase().find(word)? + word.len()))
        .min()?;
    let what = said.get(start..)?.trim_end_matches(['.', '!', '?']);
    without_times(what, with.values())
}

fn without_times<'a>(
    mut what: &str,
    times: impl Iterator<Item = &'a String> + Clone,
) -> Option<String> {
    while let Some(before) = times
        .clone()
        .filter(|when| !when.is_empty())
        .find_map(|when| what.strip_suffix(when.as_str()))
    {
        what = before.trim_end();
        let last = what.rsplit(' ').next().unwrap_or_default();
        if BEFORE_TIMES.contains(&last) {
            what = what[..what.len() - last.len()].trim_end();
        }
    }
    (!what.is_empty()).then(|| what.to_owned())
}

fn with_its_time(what: &str, live: &Live) -> Option<String> {
    let (_, rest) = live.said.split_once(what)?;
    let rest = rest.trim_end_matches(['.', '!', '?']);
    let words = names::spoken(rest);
    let is_time = rest.starts_with(' ')
        && words.len() <= FEW
        && !words.iter().any(|word| word == "and")
        && (BEFORE_TIMES.contains(&words.first()?.as_str()) || words.len() == 1)
        && (words::date(rest, live.today()).is_some()
            || words::clock(words.last()?, live, false).is_some());
    is_time.then(|| format!("{what}{rest}"))
}

fn text_of(task: &Task, what: &str, with: &BTreeMap<String, String>, live: &Live) -> String {
    let times = task
        .values
        .iter()
        .filter(|want| matches!(want.is, Is::Date | Is::Time | Is::Seconds | Is::Minutes));
    let changed = if times.clone().next().is_some() {
        without_times(what, times.filter_map(|want| with.get(&want.key)))
    } else {
        with_its_time(what, live)
    };
    changed.unwrap_or_else(|| what.to_owned())
}

fn by_its_kind(want: &Want, said: &str, live: &Live, given: &Given) -> Option<Held> {
    let words = names::spoken(said);
    let (devices, _) = names::named("batteries|name", live, given);
    let is_meant = |held: &&Held| {
        let kind = text(&held.of["kind"]);
        words
            .iter()
            .any(|word| *word == kind || kind == "headset" && word == "headphones")
    };
    let devices = devices.iter().filter(is_meant).collect::<Vec<_>>();
    if devices.is_empty() || matches!(pick(want, said, live, given), Pick::One(_)) {
        return None;
    }
    let is_one = |held: &Held| {
        let name = text(&held.value);
        devices
            .iter()
            .any(|device| name.contains(&text(&device.value)))
    };
    let mut all = names::all(want, live, given)
        .into_iter()
        .filter(is_one)
        .collect::<Vec<_>>();
    (all.len() == 1).then(|| all.swap_remove(0))
}

fn set_to(step: &Meant, said: &str) -> Option<Meant> {
    let id = format!("{}-set", step.id.strip_suffix("-change")?);
    KNOWN.tasks.get(&id)?.want("level")?;
    let heard = names::spoken(said);
    let level = heard
        .windows(2)
        .find(|two| two[0] == "to" && words::number(&two[1]).is_some())?;
    let mut with = step.with.clone();
    with.remove("by");
    with.insert("level".to_owned(), level[1].clone());
    Some(Meant { id, with })
}

fn as_program(step: &Meant, live: &Live) -> Option<Meant> {
    let name = step.with.get("game").filter(|_| step.id == "launch-game")?;
    let finds = |id: &str, key: &str| {
        let want = KNOWN.tasks[id].want(key);
        want.is_some_and(|want| !matches!(pick(want, name, live, &Given::new()), Pick::None))
    };
    (!finds("launch-game", "game") && finds("open-app", "app")).then(|| Meant {
        id: "open-app".to_owned(),
        with: BTreeMap::from([("app".to_owned(), name.clone())]),
    })
}

fn naming_the_game(said: &str, live: &Live) -> Option<String> {
    let game = text(&live.first("games.running.name", &Given::new()));
    let heard = heard_in(said);
    let goes_on = |next: &str| GAME_AND.contains(&next);
    let at = (1..heard.len()).find(|at| {
        heard[*at].said == "game"
            && ["the", "my", "this"].contains(&heard[at - 1].said.as_str())
            && heard.get(at + 1).is_none_or(|next| goes_on(&next.said))
    })?;
    let is_heard = live.first("sonar.running", &Given::new()) == true
        && heard.iter().any(|word| HEARD.contains(&word.said.as_str()));
    (!game.is_empty() && !is_heard && by_heart(said).is_none()).then(|| {
        let ends = heard
            .get(at + 1)
            .is_none_or(|next| !HEARD.contains(&next.said.as_str()));
        let from = heard[if ends { at - 1 } else { at }].from;
        let (before, after) = (&said[..from], &said[heard[at].to..]);
        format!("{before}{game}{after}")
    })
}

fn held_as(want: &Want, value: Value, live: &Live, given: &Given) -> Option<Held> {
    if want.is != Is::Name {
        return (!value.is_null()).then(|| Held::plain(value));
    }
    if value.is_object() {
        let name = want
            .from
            .iter()
            .filter_map(|source| source.split('|').nth(1))
            .chain(["name", "title"])
            .map(|field| inside(&value, field))
            .find(Value::is_string)
            .unwrap_or_default();
        return Some(Held {
            value: name,
            of: value,
            from: want.from.first().cloned().unwrap_or_default(),
        });
    }
    let name = text(&value);
    if name.is_empty() {
        return None;
    }
    match pick(want, &name, live, given) {
        Pick::One(held) => Some(*held),
        _ => None,
    }
}

fn usual(want: &Want, live: &Live, given: &Given) -> Option<Held> {
    let usual = want.usual.as_ref()?;
    let Some(said) = usual.as_str() else {
        return Some(Held::plain(usual.clone()));
    };
    let all = || {
        want.from
            .iter()
            .flat_map(|source| names::named(source, live, given).0)
            .collect::<Vec<_>>()
    };
    match said {
        "=today" => Some(Held::plain(when::date(live.today()).into())),
        "@first" => all().into_iter().next(),
        "@playing" => {
            let mut all = all();
            let at = all
                .iter()
                .position(|held| held.of["playing"] == true || held.of["state"] == "playing")
                .unwrap_or_default();
            (at < all.len()).then(|| all.swap_remove(at))
        }
        _ => match said.strip_prefix('=') {
            Some(literal) => Some(Held::plain(literal.into())),
            None => held_as(want, live.first(said, given), live, given),
        },
    }
}

fn latest(want: &Want, live: &Live, given: &Given) -> Option<Held> {
    let id = live.recent.get(&want.kind)?;
    names::all(want, live, given)
        .into_iter()
        .find(|held| held.of["id"] == *id)
}

static BY_HEART: LazyLock<HashMap<String, Option<Meant>>> = LazyLock::new(|| {
    let tasks = KNOWN.tasks.values();
    let tasks = tasks.map(|task| (task.task.clone(), &task.said));
    let facts = KNOWN.facts.values();
    let facts = facts.map(|fact| (format!("?{}", fact.fact), &fact.said));
    let mut known = HashMap::new();
    for (id, said) in tasks.chain(facts) {
        for one in said {
            if let Some(with) = one.whole() {
                let id = id.clone();
                known
                    .entry(without_kindness(one.text()))
                    .and_modify(|known| *known = None)
                    .or_insert(Some(Meant { id, with }));
            }
        }
    }
    known
});

fn without_kindness(said: &str) -> String {
    let words = names::spoken(said);
    let kind = |word: &&String| ASKS_KINDLY.contains(&word.as_str());
    let before = words.iter().take_while(kind).count();
    let mut left = &words[before..];
    while let Some((_, rest)) = left.split_last().filter(|(last, _)| *last == "please") {
        left = rest;
    }
    left.join(" ")
}

fn by_heart(said: &str) -> Option<Understood> {
    let meant = BY_HEART.get(&without_kindness(said))?.clone()?;
    Some(Understood {
        near: vec![meant.id.clone()],
        steps: vec![meant],
        undo: false,
        sure: 1.,
        like: 1.,
    })
}

fn understood(
    room: &Room,
    said: &str,
    known: &BTreeMap<String, BTreeSet<&str>>,
    before: &Option<Value>,
) -> Result<Understood, String> {
    if known.is_empty()
        && before.is_none()
        && let Some(meant) = by_heart(said)
    {
        return Ok(meant);
    }
    room.understand(&json!({"text": said, "before": before, "known": known}))
        .map(about_itself)
}

fn about_itself(answer: Understood) -> Understood {
    let near = answer.near.first().filter(|id| can::is_about_itself(id));
    match near {
        Some(id) if answer.steps.is_empty() && !answer.undo => Understood {
            steps: vec![Meant {
                id: id.clone(),
                ..Meant::default()
            }],
            sure: answer.like.min(1.),
            ..answer
        },
        _ => answer,
    }
}

fn holder(
    task: &Task,
    want: &Want,
    with: &BTreeMap<String, String>,
    live: &Live,
    given: &Given,
) -> Option<Held> {
    let place = format!("{{{}}}", want.key);
    let inner = task
        .values
        .iter()
        .find(|inner| inner.from.iter().any(|source| source.contains(&place)))?;
    let said = with.get(&inner.key)?;
    let holds = |held: &Held| {
        let mut given = given.clone();
        given.insert(want.key.clone(), held.clone());
        matches!(pick(inner, said, live, &given), Pick::One(_))
    };
    let mut all = names::all(want, live, given)
        .into_iter()
        .filter(holds)
        .collect::<Vec<_>>();
    (all.len() == 1).then(|| all.swap_remove(0))
}

fn given(task: &Task, with: &BTreeMap<String, String>, live: &Live) -> Result<Given, Trouble> {
    let mut wants = task.values.iter().collect::<Vec<_>>();
    wants.sort_by_key(|want| {
        task.values
            .iter()
            .filter(|other| {
                want.from.iter().any(|source| {
                    source.contains(&format!("{{{}}}", other.key))
                        || source.contains(&format!("{{{}.", other.key))
                })
            })
            .count()
    });
    let counts = |said: &String| {
        task.values.iter().any(|other| {
            !matches!(other.is, Is::Name | Is::Choice | Is::On | Is::Text)
                && with.get(&other.key) == Some(said)
        })
    };
    let mut found = Given::new();
    for want in wants {
        let latest = latest(want, live, &found);
        let said = with.get(&want.key).filter(|said| {
            !said.trim().is_empty()
                && (want.is != Is::Name || !names::unsaid(said, &want.kind) && !counts(said))
        });
        let is_latest = |said: &&String| {
            let name = latest.as_ref().map(|held| text(&held.value));
            name.is_some_and(|name| name.eq_ignore_ascii_case(said))
        };
        let by_kind = with
            .get(&want.key)
            .filter(|_| want.is == Is::Name)
            .and_then(|said| by_its_kind(want, said, live, &found));
        if let Some(held) = by_kind {
            found.insert(want.key.clone(), held);
            continue;
        }
        let whole = said
            .filter(|_| want.is == Is::Text)
            .map(|said| text_of(task, said, with, live));
        let said = whole.as_ref().or(said);
        let held = match said.filter(|said| !is_latest(said)) {
            Some(said) => match read(want, said, &task.task, live, &found) {
                Ok(held) => Some(held),
                Err(Trouble::Unknown(why))
                    if want.needed && !live.said.to_lowercase().contains(&said.to_lowercase()) =>
                {
                    Some(latest.ok_or(Trouble::Unknown(why))?)
                }
                Err(Trouble::Unknown(why)) => {
                    let held = holder(task, want, with, live, &found);
                    if held.is_none() && (want.needed || names::is_said(said, &live.said)) {
                        return Err(Trouble::Unknown(why));
                    }
                    held
                }
                Err(trouble) => return Err(trouble),
            },
            None => latest
                .or_else(|| usual(want, live, &found))
                .or_else(|| holder(task, want, with, live, &found)),
        };
        match held {
            Some(held) => drop(found.insert(want.key.clone(), held)),
            None if want.needed && want.is == Is::Name => {
                let mut all = names::all(want, live, &found);
                if all.len() == 1 {
                    found.insert(want.key.clone(), all.swap_remove(0));
                    continue;
                }
                let names = all
                    .iter()
                    .map(|held| text(&held.value))
                    .collect::<BTreeSet<_>>();
                return Err(Trouble::Missing(
                    want.key.clone(),
                    names.into_iter().take(MANY + 1).collect(),
                ));
            }
            None if want.needed => {
                return Err(Trouble::Missing(
                    want.key.clone(),
                    want.choices.iter().map(|(_, name)| name.clone()).collect(),
                ));
            }
            None => {}
        }
    }
    Ok(found)
}

fn shown(task: &Task, given: &Given, live: &Live) -> Value {
    task.values
        .iter()
        .filter_map(|want| {
            let held = given.get(&want.key)?;
            let value = match want.is {
                Is::Choice => want
                    .choices
                    .iter()
                    .find(|(key, _)| *key == text(&held.value))
                    .and_then(|(_, name)| name.split(',').next())
                    .into(),
                Is::Seconds => words::lasting(held.value.as_i64()?).into(),
                Is::Minutes => words::lasting(held.value.as_i64()? * 60).into(),
                Is::Date => {
                    let day = when::day_of(held.value.as_str()?)?;
                    words::day_named(day, live.today()).into()
                }
                _ => held.value.clone(),
            };
            Some((want.key.clone(), value))
        })
        .collect::<Map<_, _>>()
        .into()
}

fn worded(template: &str, task: &Task, given: &Given, live: &Live) -> Option<String> {
    tell::render(template, &shown(task, given, live), live)
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut words = line.split(' ').collect::<Vec<_>>();
            words.dedup_by(|word, before| {
                word.eq_ignore_ascii_case(before)
                    && template
                        .split(' ')
                        .any(|own| own.eq_ignore_ascii_case(word))
            });
            words.join(" ")
        })
}

fn line(template: &str, task: &Task, given: &Given, live: &Live) -> String {
    worded(template, task, given, live).unwrap_or_else(|| task.means.clone())
}

fn makes(id: &str) -> bool {
    KNOWN
        .tasks
        .get(id)
        .and_then(|task| task.undo.as_ref())
        .is_some_and(|back| back.was.values().any(|was| was["id"] == "{new}"))
}

static MADE: LazyLock<BTreeMap<&str, &Want>> = LazyLock::new(|| {
    KNOWN
        .tasks
        .iter()
        .filter(|(id, _)| makes(id))
        .filter_map(|(_, task)| KNOWN.tasks.get(&task.undo.as_ref()?.task))
        .flat_map(|back| &back.values)
        .filter(|want| want.is == Is::Name)
        .map(|want| (want.kind.as_str(), want))
        .collect()
});

fn wants(task: &Task) -> impl Iterator<Item = (&str, &str)> {
    let values = task.values.iter();
    values.map(|want| (want.key.as_str(), want.kind.as_str()))
}

fn about<'a>(wants: impl Iterator<Item = (&'a str, &'a str)>, given: &Given) -> Vec<Thing> {
    wants
        .filter_map(|(key, kind)| {
            let (kind, _) = MADE.get_key_value(kind)?;
            let id = given.get(key)?.of["id"].clone();
            (!id.is_null()).then_some((*kind, id))
        })
        .collect()
}

fn called(name: &str, kind: &str) -> String {
    if names::spoken(name).iter().any(|word| word == kind) {
        format!("the {name}")
    } else {
        format!("the {name} {kind}")
    }
}

fn address(run: &Value, given: &Given, live: &Live) -> Value {
    if paths::key(run["url"].as_str().unwrap_or_default()).is_none() {
        let mut safe = given.clone();
        for held in safe.values_mut() {
            held.value = encoded(&text(&held.value)).into();
        }
        return live.message(run, &safe);
    }
    let mut message = live.message(run, given);
    if let Some(url) = message["url"].as_str().filter(|url| !url.contains("://")) {
        message["url"] = if url.contains(['.', ':', '/']) {
            format!("https://{url}")
        } else {
            format!("https://www.google.com/search?q={}", encoded(url))
        }
        .into();
    }
    message
}

fn way_back(task: &Task, back: &Back, given: &Given, live: &Live) -> Option<Undo> {
    let to = KNOWN.tasks.get(&back.task)?;
    let mut kept = given
        .iter()
        .filter(|(key, _)| to.want(key).is_some())
        .map(|(key, held)| (key.clone(), held.clone()))
        .collect::<Given>();
    let mut later = BTreeMap::new();
    for (key, was) in &back.was {
        kept.remove(key);
        let want = to.want(key)?;
        let value = match was {
            Value::String(path) => {
                if let Some(said) = path.strip_prefix('?') {
                    later.insert(key.clone(), text(&live.fill(said, given)?));
                    continue;
                }
                match path.strip_prefix('=') {
                    Some(literal) => literal.into(),
                    None => live.first(path, given),
                }
            }
            Value::Object(fields) => {
                let of = fields
                    .iter()
                    .map(|(field, path)| {
                        let path = path.as_str().unwrap_or_default();
                        let found = if paths::key(path).is_some() {
                            live.fill(path, given).unwrap_or_default()
                        } else {
                            live.first(path, given)
                        };
                        (field.clone(), found)
                    })
                    .collect::<Map<_, _>>();
                of.values().any(|one| !one.is_null()).then_some(())?;
                of.into()
            }
            other => other.clone(),
        };
        kept.insert(key.clone(), held_as(want, value, live, given)?);
    }
    if let Some(key) = &back.flip {
        let held = kept.get_mut(key)?;
        held.value = match &held.value {
            Value::Bool(on) => (!on).into(),
            Value::Number(number) => json!(-number.as_i64()?),
            _ => return None,
        };
    }
    let whole = to
        .values
        .iter()
        .all(|want| !want.needed || kept.contains_key(&want.key) || later.contains_key(&want.key));
    (whole && task.risk != Risk::Session).then(|| Undo {
        task: back.task.clone(),
        given: kept,
        later,
        made: makes(&task.task).then(|| live.message(&task.routes[0].run[0], given)),
        restores: !back.was.is_empty(),
    })
}

#[derive(Default)]
struct Outcome {
    did: Vec<String>,
    then: Vec<Value>,
    answers: Vec<String>,
    quiet: bool,
    steps: Vec<Did>,
    waits: Option<Waits>,
    asks: Option<String>,
    sure: Option<String>,
    choices: Vec<String>,
}

impl Conversation<'_> {
    fn turn(&self) -> Option<Turn> {
        TURNS
            .lock()
            .unwrap()
            .get(self.device)
            .filter(|turn| turn.at.elapsed() < REMEMBERS)
            .cloned()
    }

    fn made(&self, did: &[Did]) -> HashMap<String, Value> {
        let mut made = self.turn().map(|turn| turn.made).unwrap_or_default();
        let things = did.iter().flat_map(|did| did.about.iter());
        made.extend(things.map(|(kind, id)| ((*kind).to_owned(), id.clone())));
        made
    }

    fn perform(
        &self,
        task: &Task,
        given: &Given,
        live: &Live,
    ) -> Result<(Value, Vec<Value>), String> {
        let route = task.route(live, given).ok_or_else(|| not_now(task))?;
        let (mut said, mut then) = (Value::Null, Vec::new());
        for run in &route.run {
            let message = if run["act"] == "link" {
                address(run, given, live)
            } else {
                live.message(run, given)
            };
            match message["act"].as_str() {
                Some("board") => {
                    if live.tablet["guarded"] == true {
                        return Err(
                            "Settings and editing are behind your PIN. Change that on the device"
                                .to_owned(),
                        );
                    }
                    self.room.slate.change(self.device, &message)?;
                }
                Some("tablet") => then.push(json!({"kind": "tablet", "run": message})),
                Some(_) => {
                    said = self.room.act(&message)?;
                }
                None => {
                    return Err(not_now(task));
                }
            }
        }
        Ok((said, then))
    }

    fn step(
        &self,
        meant: &Meant,
        said: &str,
        sure: bool,
        out: &mut Outcome,
    ) -> Result<bool, String> {
        let mut live = looking(self.room, self.device, said);
        live.recent = self.made(&out.steps);
        if let Some(fact) = meant.id.strip_prefix('?') {
            let fact = KNOWN.facts.get(fact).ok_or("That cannot be answered")?;
            if let Some(off) = switched_off(self.room, fact) {
                out.answers.push(off);
                return Ok(true);
            }
            let mut given = Given::new();
            if let Some(kind) = &fact.of
                && let Some(name) = meant.with.get("of")
                && !names::unsaid(name, kind)
            {
                let want = Want::named(kind, &fact.from);
                match pick(&want, name, &live, &Given::new()) {
                    Pick::One(held) => drop(given.insert("of".to_owned(), *held)),
                    Pick::Several(mut all) => {
                        drop(given.insert("of".to_owned(), all.swap_remove(0)))
                    }
                    Pick::None if fact.any => {
                        given.insert("of".to_owned(), Held::plain(name.as_str().into()));
                    }
                    Pick::None => {
                        out.answers
                            .push(format!("I know no {kind} called “{name}”"));
                        return Ok(true);
                    }
                }
            }
            let told = tell::tell(&fact.tells, &live, &given);
            out.answers.push(told.clone());
            if fact.shows {
                out.then
                    .push(json!({"kind": "tablet", "run": can::opens(said)}));
            }
            out.quiet |= fact.quiet;
            let of = fact.of.as_deref().map(|kind| ("of", kind));
            out.steps.push(Did {
                meant: meant.clone(),
                told,
                undo: None,
                about: about(of.iter().copied(), &given),
                names_nothing: of
                    .is_none_or(|(key, kind)| !given.contains_key(key) || MADE.contains_key(kind)),
            });
            return Ok(true);
        }
        let task = KNOWN.tasks.get(&meant.id).ok_or("That cannot be done")?;
        if !usable(&live.allows, task) {
            let acts = task.routes.iter().flat_map(|route| &route.run);
            return Err(acts
                .filter_map(|run| self.room.refuses(run["act"].as_str()?))
                .next()
                .unwrap_or_else(|| not_now(task)));
        }
        let mut with = meant.with.clone();
        if meant.id.starts_with("remind")
            && !with.contains_key("what")
            && let Some(what) = to_be_reminded_of(said, &with)
        {
            with.insert("what".to_owned(), what);
        }
        if meant.id == "remind-at"
            && with
                .get("days")
                .is_some_and(|said| words::days(said).is_empty())
        {
            with.remove("days");
        }
        let given = match given(task, &with, &live) {
            Ok(given) => given,
            Err(Trouble::Unknown(why)) => return Err(why),
            Err(Trouble::Missing(key, choices)) => {
                out.asks = task.want(&key).map(question);
                out.choices = choices
                    .iter()
                    .map(|name| name.split(',').next().unwrap_or_default().to_owned())
                    .collect();
                out.waits = Some(Waits::Value {
                    key,
                    steps: vec![meant.clone()],
                });
                return Ok(false);
            }
        };
        if let Some(already) = &task.already
            && already.when.iter().all(|one| live.holds(one, &given))
        {
            out.did.push(line(&already.say, task, &given, &live));
            return Ok(true);
        }
        let route = task.route(&live, &given);
        if task.risk.asks() && !sure {
            let ask = task.ask.as_deref().unwrap_or(&task.means);
            out.sure = Some(line(ask, task, &given, &live));
            out.waits = Some(Waits::Yes(vec![meant.clone()]));
            return Ok(false);
        }
        let undo = route
            .and_then(|route| route.undo.as_ref())
            .or(task.undo.as_ref())
            .and_then(|back| way_back(task, back, &given, &live));
        let (result, then) = self.perform(task, &given, &live)?;
        renew(self.room, self.device);
        out.then.extend(then);
        let told = if let Some(answer) = &task.answer {
            live.result = result;
            let told = tell::tell(answer, &live, &given);
            out.answers.push(told.clone());
            told
        } else {
            let done = line(&task.done, task, &given, &live);
            let told = match result.as_str() {
                Some(told) if task.risk == Risk::Sends => told.to_owned(),
                _ => done,
            };
            out.did.push(told.clone());
            told
        };
        out.steps.push(Did {
            meant: meant.clone(),
            told,
            about: about(wants(task), &given)
                .into_iter()
                .chain(
                    undo.iter()
                        .flat_map(|undo| about(wants(&KNOWN.tasks[&undo.task]), &undo.given)),
                )
                .collect(),
            undo,
            names_nothing: false,
        });
        Ok(true)
    }

    fn run(&self, said: &str, steps: &[Meant], sure: bool, near: &[String]) -> Asked {
        let topics = steps
            .iter()
            .flat_map(|step| match step.id.strip_prefix('?') {
                Some(fact) => KNOWN.facts.get(fact).map(Fact::topics),
                None => KNOWN.tasks.get(&step.id).map(Task::topics),
            })
            .flatten()
            .collect::<BTreeSet<_>>();
        self.room.read_now(&topics);
        let mut out = Outcome::default();
        let mut failed = None;
        for (at, step) in steps.iter().enumerate() {
            match self.step(step, said, sure && at == 0, &mut out) {
                Ok(true) => {}
                Ok(false) => {
                    if let Some(Waits::Yes(left) | Waits::Value { steps: left, .. }) =
                        &mut out.waits
                    {
                        left.extend_from_slice(&steps[at + 1..]);
                    }
                    break;
                }
                Err(why) if out.did.is_empty() && out.answers.is_empty() => {
                    failed = Some(why);
                    break;
                }
                Err(why) => {
                    out.did.push(why);
                    break;
                }
            }
        }
        if let Some(why) = failed {
            return Err(why);
        }
        Ok(self.said(said, steps, out, near))
    }

    fn said(&self, said: &str, steps: &[Meant], out: Outcome, near: &[String]) -> Value {
        let mut made = json!({"text": said, "then": out.then});
        if !out.did.is_empty() {
            made["did"] = out.did.join(". ").into();
        }
        if !out.answers.is_empty() {
            made["answer"] = out.answers.join(". ").into();
        }
        if out.steps.iter().any(|did| did.undo.is_some()) {
            made["undo"] = true.into();
        }
        let others = near
            .iter()
            .filter(|id| !steps.iter().any(|step| step.id == **id))
            .filter_map(|id| Some(json!({"id": id, "name": meaning(id)?})))
            .take(OFFERED)
            .collect::<Vec<_>>();
        if !others.is_empty() && out.asks.is_none() && out.sure.is_none() {
            made["others"] = others.into();
        }
        let asks = out.asks.map(|asks| match out.choices.as_slice() {
            [] => asks,
            choices if choices.len() > names::MOST => asks,
            choices => format!("{asks} {}", capital(&words::either(choices))),
        });
        let aloud = [
            (!out.quiet).then(|| out.answers.join(". ")),
            asks.clone(),
            out.sure.clone(),
        ];
        if let Some(asks) = asks {
            made["ask"] = asks.into();
            if out.choices.len() <= MANY {
                made["choices"] = out.choices.into();
            }
        }
        if let Some(sure) = out.sure {
            made["sure"] = sure.into();
        }
        let aloud = aloud
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(". ");
        if !aloud.is_empty()
            && !self.room.silent()
            && !self.room.last("timers")["ringing"]
                .as_array()
                .is_some_and(|ringing| !ringing.is_empty())
        {
            made["speaks"] = speak::say(&tell::spoken(&aloud)).into();
        }
        let kept = self.made(&out.steps);
        let mut back = out
            .steps
            .iter()
            .filter_map(|did| Some((did.told.clone(), did.undo.clone()?)))
            .collect::<Vec<_>>();
        let things = out.steps.iter().flat_map(|did| did.about.iter());
        let mut last = things.last().cloned();
        let mut talk = Vec::new();
        if let Some(turn) = self.turn() {
            talk = turn.talk;
            if out.steps.iter().all(|did| did.meant.id.starts_with('?')) {
                back = turn.back;
            }
            if last.is_none() && out.steps.iter().all(|did| did.names_nothing) {
                last = turn.last;
            }
        }
        TURNS.lock().unwrap().insert(
            self.device.to_owned(),
            Turn {
                at: Instant::now(),
                said: said.to_owned(),
                made: kept,
                back,
                last,
                did: out.steps,
                waits: out.waits,
                talk,
            },
        );
        made
    }

    fn can_take_back(&self) -> bool {
        self.turn().is_some_and(|turn| !turn.back.is_empty())
    }

    pub fn undo(&self, said: &str) -> Asked {
        self.take_back(said, &[], false)
    }

    fn take_back(&self, said: &str, steps: &[Meant], sure: bool) -> Asked {
        let turn = self
            .turn()
            .filter(|turn| !turn.back.is_empty())
            .ok_or("There is nothing to take back")?;
        if !sure {
            let live = looking(self.room, self.device, "");
            let backs = turn.back.iter().rev();
            let asks = backs
                .filter_map(|(_, back)| back.asks(&live))
                .collect::<Vec<_>>();
            if !asks.is_empty() {
                let out = Outcome {
                    sure: Some(asks.join(" ")),
                    waits: Some(Waits::Undo {
                        said: said.to_owned(),
                        steps: steps.to_vec(),
                    }),
                    ..Outcome::default()
                };
                let said = if said.is_empty() { "Undo" } else { said };
                return Ok(self.said(said, &[], out, &[]));
            }
        }
        let mut did = Vec::new();
        for (done, back) in turn.back.iter().rev() {
            let task = KNOWN
                .tasks
                .get(&back.task)
                .ok_or("That cannot be taken back")?;
            self.room.read_now(&task.topics());
            let live = looking(self.room, self.device, "");
            if back.has_grown(&live) {
                return Err("It was changed since, so it stays".to_owned());
            }
            let mut values = back.given.clone();
            for (key, name) in &back.later {
                let want = task.want(key).ok_or("That cannot be taken back")?;
                match pick(want, name, &live, &values) {
                    Pick::One(held) => drop(values.insert(key.clone(), *held)),
                    _ => return Err(format!("“{name}” is not there any more")),
                }
            }
            self.perform(task, &values, &live)?;
            did.push(
                worded(&task.done, task, &values, &live)
                    .unwrap_or_else(|| format!("Taken back: {done}")),
            );
        }
        TURNS.lock().unwrap().remove(self.device);
        Ok(json!({"text": said, "did": did.join(". "), "then": []}))
    }

    pub fn does(&self, said: &str, message: &Value) -> Asked {
        let with = message["with"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, value)| (key.clone(), text(value)))
            .collect();
        let step = Meant {
            id: text(&message["task"]),
            with,
        };
        self.run(said, &[step], message["sure"] == true, &[])
    }

    pub fn replied(&self, said: &str, agrees: Option<bool>) -> Option<Asked> {
        let turn = self.turn().filter(|turn| turn.at.elapsed() < ANSWERABLE)?;
        let waits = turn.waits?;
        if agrees == Some(false) {
            TURNS.lock().unwrap().remove(self.device);
            return Some(Ok(json!({"text": said, "did": "Cancelled", "then": []})));
        }
        match waits {
            Waits::Yes(steps) => agrees.map(|_| self.run(&turn.said, &steps, true, &[])),
            Waits::Value { key, mut steps } => {
                let task = KNOWN.tasks.get(&steps.first()?.id)?;
                let live = looking(self.room, self.device, said);
                read(task.want(&key)?, said, &task.task, &live, &Given::new()).ok()?;
                steps[0].with.insert(key, said.to_owned());
                Some(self.run(&turn.said, &steps, false, &[]))
            }
            Waits::Undo { said, steps } => agrees.map(|_| {
                let told = self.take_back(&said, &[], true)?;
                if steps.is_empty() {
                    return Ok(told);
                }
                self.run(&said, &steps, false, &[])
            }),
            Waits::Talks => agrees.map(|_| self.gets_model(said)),
        }
    }

    fn still_waits(&self, answer: &Understood) -> bool {
        let waits = self.turn().and_then(|turn| turn.waits);
        let Some(Waits::Value { key, steps }) = waits else {
            return false;
        };
        let kind = KNOWN
            .tasks
            .get(&steps[0].id)
            .and_then(|task| task.want(&key))
            .map_or("", |want| &want.kind);
        answer.steps.first().is_some_and(|step| {
            step.id == steps[0].id
                && step.with.get(&key).is_none_or(|said| {
                    names::unsaid(said, kind) || steps[0].with.get(&key) == Some(said)
                })
        })
    }

    fn before(&self) -> Option<Value> {
        let turn = self.turn()?;
        let (steps, asked) = match &turn.waits {
            Some(Waits::Value { key, steps }) => (steps.clone(), Some(key)),
            Some(Waits::Yes(steps)) => (steps.clone(), None),
            Some(Waits::Undo { .. } | Waits::Talks) | None => {
                (turn.did.iter().map(|did| did.meant.clone()).collect(), None)
            }
        };
        (!steps.is_empty()).then(|| {
            let steps = steps
                .iter()
                .map(|step| json!({"id": step.id, "with": step.with}))
                .collect::<Vec<_>>();
            json!({"said": turn.said, "steps": steps, "asked": asked})
        })
    }

    fn read_named(&self, said: &str, name: &str, kind: &str) -> Option<Understood> {
        let it = names::stands_for_it(said)?;
        let text = [&said[..it.from], &called(name, kind), &said[it.to..]].concat();
        let names = index(self.room, self.device);
        let mut known = names.known(&text);
        known.retain(|_, kinds| {
            kinds.remove(kind);
            !kinds.is_empty()
        });
        known.entry(name.to_lowercase()).or_default().insert(kind);
        let answer = self
            .room
            .understand(&json!({"text": text, "known": known}))
            .ok()?;
        let means_it = |step: &Meant| {
            let mut values = step.with.values();
            values.any(|value| value.eq_ignore_ascii_case(name) || names::unsaid(value, kind))
        };
        (answer.sure >= CERTAIN && answer.steps.iter().any(means_it)).then_some(answer)
    }

    pub fn hears_of_what_was_made(&self, said: &str) -> Option<Asked> {
        names::stands_for_it(said).filter(|_| !starts(said, &CORRECTS))?;
        let (kind, id) = self.turn()?.last?;
        let live = looking(self.room, self.device, "");
        let made = names::all(MADE[kind], &live, &Given::new())
            .into_iter()
            .find(|held| held.of["id"] == id)?;
        let answer = self.read_named(said, &text(&made.value), kind)?;
        Some(self.run(said, &answer.steps, false, &answer.near))
    }

    fn makes_and_goes_on(&self, said: &str) -> Option<Asked> {
        let it = names::stands_for_it(said)?;
        let (first, rest) = JOINTS
            .iter()
            .filter_map(|joint| said.split_once(joint))
            .min_by_key(|(first, _)| first.len())
            .filter(|(first, _)| first.len() < it.from)?;
        let known = index(self.room, self.device);
        let known = known.known(first);
        let question = json!({"text": first, "known": known});
        let mut answer = self.room.understand(&question).ok()?;
        let [step] = answer.steps.as_slice() else {
            return None;
        };
        if answer.sure < CERTAIN || !makes(&step.id) {
            return None;
        }
        let back = KNOWN.tasks[&step.id].undo.as_ref()?;
        let mut kinds = KNOWN.tasks[&back.task].values.iter();
        let kind = kinds.find_map(|want| Some(*MADE.get_key_value(want.kind.as_str())?.0))?;
        let name = step.with.get("name").map_or(kind, String::as_str);
        let next = self.read_named(rest, name, kind)?;
        answer.steps.extend(next.steps);
        Some(self.run(said, &answer.steps, false, &[]))
    }

    fn asks_on(&self, said: &str) -> Option<Asked> {
        let turn = self.turn()?;
        let [Did { meant, .. }] = turn.did.as_slice() else {
            return None;
        };
        let asked = meant
            .id
            .starts_with('?')
            .then(|| asked_on(&turn.said, said))??;
        let known = index(self.room, self.device);
        let question = json!({"text": asked, "known": known.known(&asked)});
        let answer = self.room.understand(&question).ok()?;
        let asks = |step: &Meant| step.id.starts_with('?');
        if answer.sure < CERTAIN || answer.steps.is_empty() || !answer.steps.iter().all(asks) {
            return None;
        }
        Some(
            self.run(&asked, &answer.steps, false, &answer.near)
                .map(|mut told| {
                    told["text"] = said.into();
                    told
                }),
        )
    }

    pub fn hears(&self, said: &str) -> Option<Asked> {
        if let Some(id) = self.room.learned().remove(&said.to_lowercase())
            && KNOWN.tasks.get(&id).is_some_and(|task| {
                usable(&|act| self.room.allows(act), task)
                    && !task.values.iter().any(|want| want.needed)
            })
        {
            let step = Meant {
                id,
                ..Meant::default()
            };
            return Some(self.run(said, &[step], false, &[]));
        }
        if sums::worked_out(said).is_some() {
            return Some(self.talks(said));
        }
        let done = self
            .looks_up(said)
            .or_else(|| self.makes_and_goes_on(said))
            .or_else(|| self.asks_on(said));
        if done.is_some() {
            return done;
        }
        let names = index(self.room, self.device);
        let named = naming_the_game(said, &looking(self.room, self.device, said));
        let named = named.as_deref().unwrap_or(said);
        let known = names.known(named);
        let before = self.before();
        let ask = |before: &Option<Value>| understood(self.room, named, &known, before);
        let mut answer = ask(&before);
        if answer.as_ref().is_ok_and(|answer| self.still_waits(answer)) {
            answer = ask(&None);
        } else if before.is_some()
            && answer
                .as_ref()
                .is_ok_and(|answer| !answer.undo && !knows(answer))
            && let Ok(alone) = ask(&None)
            && alone.sure >= CERTAIN
            && knows(&alone)
        {
            answer = Ok(alone);
        }
        let mut answer = match answer {
            Ok(answer) => answer,
            Err(why) => return Some(Err(why)),
        };
        if answer.undo {
            return Some(self.undo(said));
        }
        if !knows(&answer)
            || is_free(said, &answer)
            || self.goes_on_talking(said) && answer.like < SAME
        {
            return Some(self.answers_freely(said, &answer, &known));
        }
        if let [step] = answer.steps.as_mut_slice()
            && let Some(set) = set_to(step, said)
        {
            *step = set;
        }
        let live = looking(self.room, self.device, said);
        for step in &mut answer.steps {
            if let Some(program) = as_program(step, &live) {
                *step = program;
            }
        }
        answer
            .steps
            .dedup_by(|one, before| one.id == before.id && one.with == before.with);
        if let Some(asked) = self.means_nothing_named(said, &answer) {
            return Some(asked);
        }
        if let Some(turn) = self.turn()
            && turn.did.iter().any(|did| did.undo.is_some())
            && (starts(said, &CORRECTS)
                || starts(said, &AMENDS)
                    && answer.steps.iter().all(|step| {
                        makes(&step.id) && turn.did.iter().any(|did| did.meant.id == step.id)
                    }))
        {
            for step in &mut answer.steps {
                if let Some(did) = turn.did.iter().find(|did| did.meant.id == step.id) {
                    for (key, value) in &did.meant.with {
                        step.with
                            .entry(key.clone())
                            .or_insert_with(|| value.clone());
                    }
                }
            }
            match self.take_back(said, &answer.steps, false) {
                Ok(asks) if asks["sure"].is_string() => return Some(Ok(asks)),
                Err(why) => return Some(Err(why)),
                Ok(_) => {}
            }
        }
        Some(self.run(said, &answer.steps, false, &answer.near))
    }

    fn means_nothing_named(&self, said: &str, answer: &Understood) -> Option<Asked> {
        let heard = crate::collect::voice::phrases::words(said);
        let them = heard
            .iter()
            .find(|word| THEM.contains(&word.said.as_str()))?;
        let turn = self.turn();
        let did = turn.iter().flat_map(|turn| &turn.did).collect::<Vec<_>>();
        if answer.steps.iter().all(|step| step.id.starts_with('?'))
            || did.iter().any(|did| !did.meant.id.starts_with('?'))
        {
            return None;
        }
        if let [one] = did.as_slice()
            && can::is_about_itself(&one.meant.id)
        {
            return Some(self.run(said, std::slice::from_ref(&one.meant), false, &[]));
        }
        let why = format!("I do not know what “{}” is. Say its name", them.said);
        Some(Ok(json!({"text": said, "answer": why, "unknown": true})))
    }

    fn answers_freely(
        &self,
        said: &str,
        answer: &Understood,
        known: &BTreeMap<String, BTreeSet<&str>>,
    ) -> Asked {
        let guessed = answer.steps.iter().map(|step| &step.id).collect::<Vec<_>>();
        let near = answer.near.iter().filter(|id| !guessed.contains(id));
        let near = near.map(|id| (id, None));
        let mut maybe = answer
            .steps
            .iter()
            .map(|step| (&step.id, Some(&step.with)))
            .chain(near)
            .filter(|(id, _)| answer.like >= MAYBE && !can::is_about_itself(id))
            .filter_map(|(id, with)| {
                let say = with.and_then(|with| said_with(id, with));
                let say = say.or_else(|| example_of(id))?;
                Some(json!({"id": id, "name": meaning(id)?, "say": say}))
            })
            .take(OFFERED)
            .collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        maybe.retain(|one: &Value| seen.insert(text(&one["id"])));
        let theirs = talk::is_theirs(said, known);
        if is_free(said, answer)
            || self.goes_on_talking(said)
            || maybe.is_empty() && !theirs && talk::is_question(said)
        {
            return self.talks(said);
        }
        let mut made = json!({"text": said, "unknown": true});
        if maybe.is_empty() {
            made["answer"] = if talk::is_order(said) {
                "I cannot do that"
            } else if theirs {
                "I cannot see that"
            } else {
                "I did not get that"
            }
            .into();
            made["choices"] = json!(["What can you do?"]);
        } else {
            made["answer"] = "I am not sure what you mean".into();
            made["maybe"] = maybe.into();
        }
        Ok(made)
    }

    pub fn meant(&self, message: &Value) -> Asked {
        let id = text(&message["meant"]);
        let said = message["text"].as_str().unwrap_or_default();
        meaning(&id).ok_or("That is not one of Slate's tasks")?;
        let wants = KNOWN
            .tasks
            .get(&id)
            .is_some_and(|task| !task.values.is_empty())
            || KNOWN
                .facts
                .get(id.trim_start_matches('?'))
                .is_some_and(|fact| fact.of.is_some());
        let mut read = Vec::new();
        if wants {
            let names = index(self.room, self.device);
            let known = names.known(said);
            read = self
                .room
                .understand(&json!({"text": said, "known": known, "only": [id]}))?
                .steps;
        }
        let step = read.into_iter().next().unwrap_or(Meant {
            id: id.clone(),
            ..Meant::default()
        });
        self.room
            .learn(|learned| drop(learned.insert(said.to_lowercase(), id)))?;
        let steps = [step];
        if self
            .turn()
            .is_some_and(|turn| turn.did.iter().any(|did| did.undo.is_some()))
        {
            let back = self.take_back(said, &steps, false)?;
            if back["sure"].is_string() {
                return Ok(back);
            }
        }
        self.run(said, &steps, false, &[])
    }

    pub fn examples(&self) -> Vec<String> {
        examples(&looking(self.room, self.device, ""))
    }
}

pub fn drop_question(device: &str) {
    if let Some(turn) = TURNS.lock().unwrap().get_mut(device) {
        turn.waits = None;
    }
}

fn starts(said: &str, with: &[&str]) -> bool {
    let said = said.to_lowercase();
    with.iter().any(|start| said.starts_with(start))
}

fn asked_on(before: &str, said: &str) -> Option<String> {
    let lower = said.to_lowercase();
    let start = GOES_ON.iter().find(|start| lower.starts_with(**start))?;
    let rest = said.get(start.len()..)?.trim_end_matches(['?', '.', '!']);
    let before = before.trim_end_matches(['?', '.', '!']);
    let first = rest.split(' ').next()?;
    let mut words = before.split(' ').collect::<Vec<_>>();
    let same = words
        .iter()
        .rposition(|word| word.eq_ignore_ascii_case(first));
    words.truncate(same.unwrap_or(words.len() - 1));
    (rest.split(' ').count() <= FEW && !words.is_empty()).then(|| {
        words.push(rest);
        words.join(" ")
    })
}

fn in_short(means: &str) -> String {
    let short = match (means.split_once(" ("), means.split_once(')')) {
        (Some((before, _)), Some((_, after))) => format!("{before}{after}"),
        _ => means.to_owned(),
    };
    AS_YOU
        .iter()
        .fold(short, |short, (person, you)| short.replace(person, you))
}

fn not_now(task: &Task) -> String {
    format!("I cannot do this right now: {}", in_short(&task.means))
}

fn meaning(id: &str) -> Option<String> {
    match id.strip_prefix('?') {
        Some(_) => example_of(id).map(|asked| format!("{}?", asked.trim_end_matches('?'))),
        None => KNOWN.tasks.get(id).map(|task| in_short(&task.means)),
    }
}

fn said_for(id: &str) -> Option<&'static Vec<tasks::Said>> {
    Some(match id.strip_prefix('?') {
        Some(fact) => &KNOWN.facts.get(fact)?.said,
        None => &KNOWN.tasks.get(id)?.said,
    })
}

fn example_of(id: &str) -> Option<String> {
    let first = said_for(id)?.first()?;
    Some(capital(&tasks::plain(first.text())))
}

fn said_with(id: &str, with: &BTreeMap<String, String>) -> Option<String> {
    let filled = |text: &str| {
        let mut parts = text.split('[');
        let mut made = parts.next()?.to_owned();
        for part in parts {
            let (key, _) = part.split_once(':')?;
            made += with.get(key).filter(|value| !value.starts_with('-'))?;
            made += part.split_once(']')?.1;
        }
        Some(made)
    };
    let mut named = said_for(id)?.iter().filter(|one| one.whole().is_none());
    named
        .find_map(|one| filled(one.text()))
        .map(|say| capital(&say))
}

fn examples(live: &Live) -> Vec<String> {
    let shown = live.tablet["page"]["widgets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|widget| widget["topic"].as_str())
        .collect::<BTreeSet<_>>();
    let always = ALWAYS.into_iter().filter(|topic| !shown.contains(topic));
    let there = |topic: &&str| {
        let value = live.topic(topic);
        !value.is_null() && value["running"] != false && value["connected"] != false
    };
    let kept = NAMES
        .lock()
        .unwrap()
        .as_ref()
        .map(|kept| kept.index.clone());
    let index = kept.unwrap_or_default();
    let turn = live.now / 20_000;
    let mut found = Vec::new();
    let facts = KNOWN.facts.values().map(|fact| {
        let kind = fact.of.as_deref();
        (
            fact.topics(),
            &fact.said,
            Box::new(move |_: &str| kind.map(str::to_owned)) as Box<dyn Fn(&str) -> Option<String>>,
        )
    });
    let tasks = KNOWN
        .tasks
        .values()
        .filter(|task| {
            matches!(task.risk, Risk::Harmless | Risk::Undoable) && usable(&live.allows, task)
        })
        .map(|task| {
            let kinds = move |key: &str| {
                task.want(key)
                    .filter(|want| want.is == Is::Name)
                    .map(|want| want.kind.clone())
            };
            (
                task.topics(),
                &task.said,
                Box::new(kinds) as Box<dyn Fn(&str) -> Option<String>>,
            )
        });
    for topic in shown.iter().copied().chain(always) {
        if !there(&topic) || found.len() >= EXAMPLES && !shown.contains(topic) {
            continue;
        }
        let of = |all: &BTreeSet<&str>| all.contains(topic);
        let fits = facts
            .clone()
            .filter(|(topics, ..)| of(topics))
            .collect::<Vec<_>>();
        let does = tasks
            .clone()
            .filter(|(topics, ..)| of(topics))
            .collect::<Vec<_>>();
        for all in [fits, does] {
            if all.is_empty() {
                continue;
            }
            let (_, said, kind) = &all[turn as usize % all.len()];
            found.extend(
                said.iter()
                    .find_map(|said| names::example(said.text(), &index, kind))
                    .map(|said| capital(&said)),
            );
        }
    }
    let count = found.len().max(1);
    found.rotate_left(turn as usize % count);
    found.truncate(EXAMPLES);
    found
}

pub fn heard(room: &Arc<Room>, message: &Value) -> Asked {
    let talk = Conversation {
        room,
        device: message["device"].as_str().unwrap_or_default(),
    };
    let (reads, device) = (room.clone(), talk.device.to_owned());
    thread::spawn(move || prepare(&reads, &device));
    let said = message["text"].as_str().unwrap_or_default();
    let sure = message["sure"] == true;
    let command = &message["command"];
    talk.replied(said, message["agreed"].as_bool())
        .or_else(|| (!sure).then(|| talk.hears_of_what_was_made(said)).flatten())
        .or_else(|| {
            if undoes(said) || regrets(said) && talk.can_take_back() {
                Some(talk.undo(said))
            } else if message["idle"] == true {
                None
            } else if command.is_null() {
                talk.hears(said)
            } else if command["own"] == true {
                None
            } else {
                let wanted = commands::task(command["id"].as_str()?)?;
                let slots = command["slots"].as_object().cloned().unwrap_or_default();
                Some(talk.does(said, &fill(&wanted, &slots, false)))
            }
        })
        .unwrap_or(Ok(Value::Null))
}

pub fn offered(room: &Room) -> Value {
    let rows = examples(&looking(room, "", ""))
        .into_iter()
        .map(|said| json!({"title": format!("“{said}”"), "open": {}}))
        .collect::<Vec<_>>();
    json!({"title": "You can say", "rows": rows})
}

pub fn opened(room: &Room, with: &Value) -> Value {
    if let Some(view) = with["area"].as_str().and_then(|area| can::view(area, room)) {
        return view;
    }
    let mut rows = can::list(room);
    let learned = room.learned();
    let taught = learned.iter().filter_map(|(said, id)| {
        Some(json!({
            "title": format!("“{said}”"),
            "sub": meaning(id)?,
            "buttons": [{"title": "Forget", "press": {"forget": said}}],
        }))
    });
    if !learned.is_empty() {
        rows.push(json!({"head": "What you taught me"}));
        rows.extend(taught);
    }
    let silent = room.silent();
    let answers = if silent {
        "Read answers aloud"
    } else {
        "Only write answers"
    };
    json!({
        "title": "Assistant",
        "rows": rows,
        "again": matches!(room.mind.talks(), Talks::Coming(_)).then_some(2_000),
        "buttons": [{"title": answers, "press": {"silent": !silent}}],
    })
}

fn undoes(said: &str) -> bool {
    let heard = crate::collect::voice::phrases::words(said);
    let words = heard.iter().map(|word| word.said.as_str());
    let words = words.collect::<Vec<_>>();
    words.contains(&"undo") && words.iter().all(|word| TAKES_BACK.contains(word))
        || matches!(words.join(" ").as_str(), "take that back" | "put it back")
}

fn regrets(said: &str) -> bool {
    matches!(
        names::spoken(said).join(" ").as_str(),
        "too much" | "that is too much" | "that's too much" | "thats too much" | "too far"
    )
}

fn is_free(said: &str, answer: &Understood) -> bool {
    match answer.steps.as_slice() {
        [step] if step.id == talk::FACT => true,
        steps => {
            answer.like < SAME
                && talk::is_general(said)
                && !steps.iter().any(|step| can::is_about_itself(&step.id))
        }
    }
}

fn knows(answer: &Understood) -> bool {
    let sure = if answer.like >= SAME { LESS_SURE } else { SURE };
    !answer.steps.is_empty() && answer.sure >= sure && answer.like >= LIKE
}

pub fn foresees(room: &Arc<Room>, message: &Value) -> Asked {
    let talk = Conversation {
        room,
        device: message["device"].as_str().unwrap_or_default(),
    };
    let said = message["text"].as_str().unwrap_or_default();
    let names = index(room, talk.device);
    let named = naming_the_game(said, &looking(room, talk.device, said));
    let named = named.as_deref().unwrap_or(said);
    let known = names.known(named);
    let answer = understood(room, named, &known, &talk.before())?;
    if !answer.undo
        && (is_free(said, &answer)
            || !knows(&answer) && talk::is_question(said) && !talk::is_theirs(said, &known))
        && room.mind.talks() == Talks::Ready
    {
        let room = room.clone();
        thread::spawn(move || room.mind.wake_talk());
        return Ok(json!({"sure": false}));
    }
    let whole = |step: &Meant| match KNOWN.tasks.get(&step.id) {
        Some(task) => task
            .values
            .iter()
            .all(|want| !want.needed || step.with.contains_key(&want.key)),
        None => true,
    };
    Ok(json!({
        "sure": answer.undo || answer.sure >= CERTAIN && knows(&answer) && answer.steps.iter().all(whole),
    }))
}

pub fn asked(room: &Arc<Room>, message: &Value) -> Asked {
    let talk = Conversation {
        room,
        device: message["device"].as_str().unwrap_or_default(),
    };
    let said = message["text"].as_str().unwrap_or_default();
    match message["do"].as_str().unwrap_or_default() {
        "undo" => talk.undo(said),
        "meant" => talk.meant(message),
        "examples" => Ok(talk.examples().into()),
        "hush" => {
            speak::hush();
            Ok(Value::Null)
        }
        "drop" => {
            drop_question(talk.device);
            Ok(Value::Null)
        }
        other => Err(format!("The assistant cannot {other}")),
    }
}

#[cfg(test)]
mod tests;
