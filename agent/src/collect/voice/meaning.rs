use super::phrases::{Understood, slots};
use super::{Command, Ready, listen, tell};
use crate::hub::Hub;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SET: &str = "/commands/slate";
const SURE: f64 = 0.7;
const LIKELY: f64 = 0.1;
const MOST: usize = 3;
const PATIENCE: Duration = Duration::from_millis(400);
const START: Duration = Duration::from_secs(10);
const AGAIN: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Lesson {
    commands: BTreeMap<String, Vec<String>>,
    values: BTreeMap<String, Vec<String>>,
    nothing: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Guess {
    command: String,
    sure: f64,
    #[serde(default)]
    values: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct Meaning {
    guesses: Vec<Guess>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Meant {
    pub phrase: Option<String>,
    pub near: Vec<usize>,
}

struct Taught {
    lesson: String,
    at: Instant,
    here: bool,
}

#[derive(Default)]
struct Asked {
    last: u64,
    waiting: HashMap<u64, Sender<(u64, Value)>>,
}

static EXAMPLES: LazyLock<Lesson> =
    LazyLock::new(|| serde_json::from_str(include_str!("meaning.json")).unwrap());
static ASKED: LazyLock<Mutex<Asked>> = LazyLock::new(Mutex::default);
static TAUGHT: Mutex<BTreeMap<String, Taught>> = Mutex::new(BTreeMap::new());

fn lesson(commands: &[Command]) -> String {
    let examples = |command: &Command| {
        let mut all = command.say.clone();
        all.extend(
            EXAMPLES
                .commands
                .get(&command.id)
                .into_iter()
                .flatten()
                .filter(|phrase| !command.say.contains(phrase))
                .cloned(),
        );
        (command.id.clone(), all)
    };
    json!(Lesson {
        commands: commands.iter().map(examples).collect(),
        ..EXAMPLES.clone()
    })
    .to_string()
}

fn ask(
    hub: &Hub,
    device: &str,
    method: &str,
    body: &Value,
    patience: Duration,
) -> Option<(u64, Value)> {
    let (answer, answered) = channel();
    let id = {
        let mut asked = ASKED.lock().unwrap();
        asked.last += 1;
        let id = asked.last;
        asked.waiting.insert(id, answer);
        id
    };
    tell(
        hub,
        Some(device),
        &json!({"t": "module", "id": id, "method": method, "path": SET, "body": body}),
    );
    let came = answered.recv_timeout(patience).ok();
    ASKED.lock().unwrap().waiting.remove(&id);
    came
}

pub fn answered(message: &Value) {
    let waiting = message["id"]
        .as_u64()
        .and_then(|id| ASKED.lock().unwrap().waiting.remove(&id));
    if let Some(waiting) = waiting {
        let _ = waiting.send((
            message["status"].as_u64().unwrap_or_default(),
            message["body"].clone(),
        ));
    }
}

pub fn teach(hub: &Arc<Hub>, device: &str, commands: &[Command]) {
    let lesson = lesson(commands);
    {
        let mut taught = TAUGHT.lock().unwrap();
        if taught.get(device).is_some_and(|known| {
            known.lesson == lesson && (known.here || known.at.elapsed() < AGAIN)
        }) {
            return;
        }
        taught.insert(
            device.to_owned(),
            Taught {
                lesson: lesson.clone(),
                at: Instant::now(),
                here: false,
            },
        );
    }
    let (hub, device) = (hub.clone(), device.to_owned());
    thread::spawn(move || {
        let body = serde_json::from_str(&lesson).unwrap_or_default();
        let here = ask(&hub, &device, "PUT", &body, START).is_some_and(|(status, _)| status == 200);
        if let Some(known) = TAUGHT.lock().unwrap().get_mut(&device)
            && known.lesson == lesson
        {
            known.here = here;
        }
    });
}

fn phrase(say: &[String], values: &BTreeMap<String, String>) -> Option<String> {
    say.iter().find_map(|phrase| {
        slots(phrase)
            .into_iter()
            .try_fold(phrase.clone(), |said, slot| {
                Some(said.replace(&format!("{{{slot}}}"), values.get(&slot)?))
            })
    })
}

fn meant(ready: &Ready, meaning: &Meaning) -> Meant {
    let known = |guess: &Guess| {
        ready
            .commands
            .iter()
            .position(|command| command.id == guess.command)
    };
    let phrase = meaning
        .guesses
        .first()
        .filter(|guess| guess.sure >= SURE)
        .and_then(|guess| {
            let at = known(guess)?;
            let phrase = phrase(&ready.commands[at].say, &guess.values)?;
            matches!(
                ready.understand(std::slice::from_ref(&phrase)),
                Understood::Sure(heard) if heard.at == at
            )
            .then_some(phrase)
        });
    Meant {
        phrase,
        near: meaning
            .guesses
            .iter()
            .filter(|guess| guess.sure >= LIKELY)
            .filter_map(known)
            .take(MOST)
            .collect(),
    }
}

pub fn of(hub: &Hub, ready: &Ready, device: Option<&str>, text: &str) -> Meant {
    let Some(device) = listen::infers(hub, device) else {
        return Meant::default();
    };
    if !TAUGHT
        .lock()
        .unwrap()
        .get(&device)
        .is_some_and(|known| known.here || known.at.elapsed() >= AGAIN)
    {
        return Meant::default();
    }
    let came = ask(hub, &device, "POST", &json!({"text": text}), PATIENCE);
    if let Some(known) = TAUGHT.lock().unwrap().get_mut(&device) {
        known.here = matches!(came, Some((200 | 409, _)));
        known.at = Instant::now();
    }
    came.filter(|(status, _)| *status == 200)
        .and_then(|(_, answer)| serde_json::from_value::<Meaning>(answer).ok())
        .map(|meaning| meant(ready, &meaning))
        .unwrap_or_default()
}

pub fn near(meant: &[usize], close: Vec<usize>) -> Vec<usize> {
    let mut near = meant.to_vec();
    for at in close {
        if !near.contains(&at) && near.len() < MOST {
            near.push(at);
        }
    }
    near
}

#[cfg(test)]
mod tests {
    use super::super::phrases::{Lists, Named, check};
    use super::super::{Kept, commands};
    use super::*;
    use std::collections::BTreeSet;

    fn ready() -> Ready {
        let commands = commands(&Kept::default(), &[]);
        Ready {
            says: commands.iter().map(|command| command.say.clone()).collect(),
            lists: Lists::from([("app", vec![Named::new("chrome".into(), "Google Chrome")])]),
            commands,
        }
    }

    fn meaning(command: &str, sure: f64, values: &Value) -> Meaning {
        serde_json::from_value(json!({"nothing": 0.1, "guesses": [
            {"command": command, "sure": sure, "values": values},
            {"command": "help", "sure": 0.2},
        ]}))
        .unwrap()
    }

    #[test]
    fn every_ready_command_has_examples_that_carry_what_it_needs() {
        let ready = ready();
        let ids = ready.commands.iter().map(|command| &command.id);
        assert_eq!(
            ids.collect::<BTreeSet<_>>(),
            EXAMPLES.commands.keys().collect::<BTreeSet<_>>()
        );
        for command in &ready.commands {
            for example in &EXAMPLES.commands[&command.id] {
                let known = slots(&command.say[0]);
                check(example).unwrap();
                assert!(
                    slots(example).iter().all(|slot| known.contains(slot)),
                    "“{example}” of {}",
                    command.id
                );
            }
        }
    }

    #[test]
    fn a_guess_becomes_the_phrase_the_command_knows() {
        let ready = ready();
        let of = |command: &str, sure: f64, values: Value| {
            meant(&ready, &meaning(command, sure, &values)).phrase
        };
        assert_eq!(
            of("volume", 0.9, json!({"number": "fifty"})).as_deref(),
            Some("volume fifty")
        );
        assert_eq!(
            of(
                "remind",
                0.9,
                json!({"text": "call sam", "time": "ten minutes"})
            )
            .as_deref(),
            Some("remind me to call sam in ten minutes")
        );
        assert_eq!(
            of("open", 0.9, json!({"app": "chrome"})).as_deref(),
            Some("open chrome")
        );
        assert_eq!(of("next", 0.9, json!({})).as_deref(), Some("next"));
        assert_eq!(of("next", 0.6, json!({})), None);
        assert_eq!(of("volume", 0.9, json!({})), None);
        assert_eq!(of("volume", 0.9, json!({"number": "a bit"})), None);
        assert_eq!(of("open", 0.9, json!({"app": "wardrobe"})), None);
        assert_eq!(of("gone", 0.9, json!({})), None);
    }

    #[test]
    fn what_was_not_sure_is_offered_before_what_only_shares_words() {
        let ready = ready();
        let at = |id: &str| {
            ready
                .commands
                .iter()
                .position(|command| command.id == id)
                .unwrap()
        };
        let meant = meant(&ready, &meaning("next", 0.5, &json!({})));
        assert_eq!(meant.near, [at("next"), at("help")]);
        assert_eq!(
            near(&meant.near, vec![at("help"), at("play"), at("pause")]),
            [at("next"), at("help"), at("play")]
        );
    }

    #[test]
    fn a_device_with_the_module_is_taught_and_then_asked() {
        let hub = Arc::new(Hub::default());
        let (out, lines) = channel::<Arc<str>>();
        hub.join("module test".to_owned(), "Tablet".to_owned(), out);
        listen::near("module test".to_owned(), &json!({"infers": true}));
        let answers = thread::spawn(move || {
            [json!({"ready": true}), json!({"nothing": 0.0, "guesses": [{"command": "next", "sure": 0.98, "values": {}}]})]
                .map(|body| {
                    let line = lines.recv_timeout(Duration::from_secs(5)).unwrap();
                    let asked = serde_json::from_str::<Value>(&line).unwrap();
                    answered(&json!({"id": asked["id"], "status": 200, "body": body}));
                    asked
                })
        });
        let ready = ready();
        let ask = |text: &str| of(&hub, &ready, Some("module test"), text);
        assert_eq!(ask("this one is boring"), Meant::default());
        teach(&hub, "module test", &ready.commands);
        let start = Instant::now();
        while !TAUGHT.lock().unwrap()["module test"].here {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::yield_now();
        }
        teach(&hub, "module test", &ready.commands);
        assert_eq!(ask("this one is boring").phrase.as_deref(), Some("next"));
        let [taught, asked] = answers.join().unwrap();
        assert_eq!(
            (&taught["method"], &taught["path"]),
            (&json!("PUT"), &json!(SET))
        );
        assert!(taught["body"]["commands"]["next"].as_array().unwrap().len() > 10);
        assert_eq!(asked["body"]["text"], "this one is boring");
        assert_eq!(ask("this one is boring"), Meant::default());
    }
}
