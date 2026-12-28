use crate::conversation::{self, speak};
use crate::engine::skills::{Mind, Request, Skill, Skills, Understood, Views};
use serde_json::{Value, json};
use slate_mod::Slate;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RECENT: Duration = Duration::from_millis(1_500);
const REMEMBERED: usize = 24;
const LEARNED: &str = "learned.json";
const SILENT: &str = "silent";
const VOICE: &str = "voice";

#[derive(Default)]
struct Taught {
    lesson: String,
    views: Views,
    skills: Option<Arc<Skills>>,
}

pub struct Room {
    pub slate: Arc<Slate>,
    pub mind: Box<dyn Mind>,
    topics: Mutex<BTreeMap<String, (Instant, Value)>>,
    off: Mutex<BTreeMap<String, String>>,
    learned: Mutex<BTreeMap<String, String>>,
    taught: Mutex<Taught>,
    thinking: Mutex<()>,
    asked: Mutex<VecDeque<(Request, Understood)>>,
}

impl Room {
    pub fn new(slate: Arc<Slate>, mind: Box<dyn Mind>) -> Self {
        let learned = fs::read(slate.folder.join(LEARNED))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            slate,
            mind,
            topics: Mutex::default(),
            off: Mutex::default(),
            learned: Mutex::new(learned),
            taught: Mutex::default(),
            thinking: Mutex::default(),
            asked: Mutex::default(),
        }
    }

    fn read(&self, topics: &[&str], fresh: bool) {
        match self.slate.read(topics, fresh) {
            Ok(mut read) => {
                let now = Instant::now();
                let mut known = self.topics.lock().unwrap();
                let mut off = self.off.lock().unwrap();
                for topic in topics {
                    let value = read["values"][*topic].take();
                    known.insert((*topic).to_owned(), (now, value));
                    match read["off"][*topic].as_str() {
                        Some(why) => drop(off.insert((*topic).to_owned(), why.to_owned())),
                        None => drop(off.remove(*topic)),
                    }
                }
            }
            Err(why) => eprintln!("{why}"),
        }
    }

    pub fn silent(&self) -> bool {
        self.slate.folder.join(SILENT).exists()
    }

    pub fn silence(&self, silent: bool) -> Result<(), String> {
        if silent {
            speak::hush();
        }
        let place = self.slate.folder.join(SILENT);
        let done = match (silent, place.exists()) {
            (true, false) => fs::write(place, ""),
            (false, true) => fs::remove_file(place),
            _ => Ok(()),
        };
        done.map_err(|error| format!("Could not save the change: {error}"))
    }

    pub fn voice(&self) -> &'static str {
        let chosen = fs::read_to_string(self.slate.folder.join(VOICE)).unwrap_or_default();
        let mut names = speak::VOICES.iter().map(|(name, _)| *name);
        names
            .find(|name| *name == chosen)
            .unwrap_or(speak::VOICES[0].0)
    }

    pub fn choose_voice(&self, name: &str) -> Result<(), String> {
        fs::write(self.slate.folder.join(VOICE), name)
            .map_err(|error| format!("Could not save the change: {error}"))?;
        self.silence(false)?;
        speak::say("This is how I sound.", name);
        Ok(())
    }

    fn change_voice(&self, wanted: &str) -> Result<(), String> {
        let now = self.voice();
        let mut others = speak::VOICES
            .iter()
            .cycle()
            .skip_while(|(name, _)| *name != now)
            .skip(1)
            .take(speak::VOICES.len());
        let (name, _) = others
            .find(|(_, about)| {
                let kind = about.split(',').next().unwrap_or_default();
                wanted == "another" || kind.eq_ignore_ascii_case(wanted)
            })
            .ok_or("Voice unavailable")?;
        self.choose_voice(name)
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        if message["act"] == "assistant.silent" {
            return self.silence(message["on"] == true).map(|()| Value::Null);
        }
        if message["act"] == "assistant.voice" {
            let wanted = message["voice"].as_str().unwrap_or_default();
            return self.change_voice(wanted).map(|()| Value::Null);
        }
        self.slate.act(message)
    }

    pub fn last(&self, topic: &str) -> Value {
        if topic == "assistant" {
            return json!({"silent": self.silent()});
        }
        let known = |topics: &BTreeMap<String, (Instant, Value)>| {
            topics
                .get(topic)
                .filter(|(at, _)| at.elapsed() < RECENT)
                .map(|(_, value)| value.clone())
        };
        if let Some(value) = known(&self.topics.lock().unwrap()) {
            return value;
        }
        self.read(&[topic], false);
        known(&self.topics.lock().unwrap()).unwrap_or_default()
    }

    pub fn read_now(&self, topics: &BTreeSet<&str>) {
        let topics = topics
            .iter()
            .copied()
            .filter(|topic| !["tablet", "assistant"].contains(topic))
            .collect::<Vec<_>>();
        if !topics.is_empty() {
            self.read(&topics, true);
        }
    }

    pub fn read_last(&self, topics: &BTreeSet<&str>) {
        self.read(&topics.iter().copied().collect::<Vec<_>>(), false);
    }

    pub fn off(&self, topic: &str) -> Option<String> {
        self.off.lock().unwrap().get(topic).cloned()
    }

    pub fn allows(&self, act: &str) -> bool {
        let family = act.split('.').next().unwrap_or_default();
        !self.last("off")["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|off| off == family || off == act)
    }

    pub fn refuses(&self, act: &str) -> Option<String> {
        if self.allows(act) {
            return None;
        }
        let family = act.split('.').next().unwrap_or_default();
        let off = self.last("off");
        let holds = |one: &&Value| {
            let mut held = one["actions"].as_array().into_iter().flatten();
            held.any(|held| held == family || held == act)
        };
        let name = off["mods"].as_array()?.iter().find(holds)?["name"].as_str()?;
        Some(format!(
            "That needs {name}, which is switched off in Slate on the PC"
        ))
    }

    pub fn learned(&self) -> BTreeMap<String, String> {
        self.learned.lock().unwrap().clone()
    }

    pub fn learn(&self, change: impl FnOnce(&mut BTreeMap<String, String>)) -> Result<(), String> {
        let mut learned = self.learned.lock().unwrap();
        change(&mut learned);
        fs::write(self.slate.folder.join(LEARNED), json!(*learned).to_string())
            .map_err(|error| format!("Could not save the change: {error}"))
    }

    pub fn teach(&self) -> Result<Arc<Skills>, String> {
        let lesson = conversation::lesson(self);
        let named = lesson.to_string();
        let mut taught = self.taught.lock().unwrap();
        if let Some(skills) = taught.skills.as_ref().filter(|_| taught.lesson == named) {
            return Ok(skills.clone());
        }
        let skills = serde_json::from_value::<Vec<Skill>>(lesson).map_err(|why| why.to_string())?;
        let examples = skills.iter().flat_map(Skill::examples).collect::<Vec<_>>();
        if !examples.iter().all(|one| taught.views.contains_key(one)) {
            taught.views = self.mind.views(&examples)?;
        }
        let skills = Arc::new(Skills::new(skills, &taught.views));
        taught.lesson = named;
        taught.skills = Some(skills.clone());
        self.asked.lock().unwrap().clear();
        Ok(skills)
    }

    pub fn understand(&self, question: &Value) -> Result<Understood, String> {
        let asked =
            serde_json::from_value::<Request>(question.clone()).map_err(|why| why.to_string())?;
        let skills = self.teach()?;
        let _alone = self.thinking.lock().unwrap();
        let known = |all: &VecDeque<(Request, Understood)>| {
            all.iter()
                .find(|(request, _)| *request == asked)
                .map(|(_, understood)| understood.clone())
        };
        if let Some(understood) = known(&self.asked.lock().unwrap()) {
            return Ok(understood);
        }
        let understood = skills.understand(&asked, &*self.mind)?;
        self.remember(asked, understood.clone());
        Ok(understood)
    }

    pub fn remember(&self, asked: Request, understood: Understood) {
        let mut all = self.asked.lock().unwrap();
        all.truncate(REMEMBERED - 1);
        all.push_front((asked, understood));
    }
}
