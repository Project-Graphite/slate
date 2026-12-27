mod engine;
mod gate;
mod keyword;
mod listen;
mod mind;
pub mod model;
mod phrases;
mod ready;
mod shortcuts;
mod words;

use crate::actions::Actions;
use crate::apps;
use crate::collect::personal::Personal;
use crate::collect::routines::{self, Step};
use crate::config::Config;
use crate::hub::Hub;
use crate::icons;
use crate::mods::{DEVICES, Health, Mod};
use crate::registry::Registry;
use crate::server::now_ms;
use listen::Ask;
#[cfg(test)]
pub use listen::tests::speak;
pub use listen::{guarded, zone};
use phrases::{Lists, Named, SLOTS, Slots, Understood, check, fill, slots, understand};
use ready::{PC, READY, switches};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const OWN: &str = "Your own";
const REMEMBERED: usize = 20;
const ANSWERABLE: Duration = Duration::from_secs(12);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Own {
    id: String,
    name: String,
    on: bool,
    say: Vec<String>,
    then: Vec<Step>,
    ask: bool,
}

impl Default for Own {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            on: true,
            say: Vec::new(),
            then: Vec::new(),
            ask: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    off: BTreeSet<String>,
    said: BTreeMap<String, Vec<String>>,
    own: Vec<Own>,
    loud: bool,
    keys: String,
    dictation: String,
    keyword: String,
    words: Vec<words::Entry>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            off: BTreeSet::new(),
            said: BTreeMap::new(),
            own: Vec::new(),
            loud: false,
            keys: "win+`".to_owned(),
            dictation: "win+shift+`".to_owned(),
            keyword: String::new(),
            words: Vec::new(),
        }
    }
}

impl Kept {
    pub fn forget_removed(&mut self) {
        self.own.retain_mut(|one| routines::staying(&mut one.then));
    }
}

#[derive(Clone, Debug, Serialize)]
struct Command {
    id: String,
    group: String,
    name: String,
    on: bool,
    say: Vec<String>,
    then: Vec<Step>,
    ask: bool,
    own: bool,
    changed: bool,
}

#[derive(Clone, Debug, Serialize)]
struct Remembered {
    at: u64,
    text: String,
    did: Option<String>,
    failed: Option<String>,
}

static HEARD: Mutex<VecDeque<Remembered>> = Mutex::new(VecDeque::new());
static ASKED: Mutex<Option<(String, Instant)>> = Mutex::new(None);

static MOD: Mod = Mod::new(
    DEVICES,
    "voice",
    "Voice commands",
    "Hold a key or a widget and say what the PC should do",
    icons::MIC,
    &["voice", "dictation", words::TOPIC],
    &["voice", "dictation"],
)
.checked(health);

fn commands(kept: &Kept, personal: &[&'static Personal]) -> Vec<Command> {
    let own = kept.own.iter().map(|one| Command {
        id: one.id.clone(),
        group: OWN.to_owned(),
        name: one.name.clone(),
        on: one.on,
        say: one.say.clone(),
        then: one.then.clone(),
        ask: one.ask,
        own: true,
        changed: false,
    });
    let kept_as = |command: Command| {
        let said = kept.said.get(&command.id).cloned();
        Command {
            on: !kept.off.contains(&command.id),
            changed: said.is_some(),
            say: said.unwrap_or(command.say),
            ..command
        }
    };
    let ready = READY.iter().map(|one| Command {
        id: one.id.to_owned(),
        group: one.group.to_owned(),
        name: one.name.to_owned(),
        on: true,
        say: one.say.iter().map(|phrase| (*phrase).to_owned()).collect(),
        then: one.then.clone(),
        ask: one.ask,
        own: false,
        changed: false,
    });
    let switches = switches(personal).map(|one| Command {
        id: one.id,
        group: PC.to_owned(),
        name: one.name,
        on: true,
        say: one.say,
        then: vec![one.then],
        ask: false,
        own: false,
        changed: false,
    });
    own.chain(ready.chain(switches).map(kept_as)).collect()
}

fn usable(config: &Config) -> Vec<Command> {
    let mut all = config.read(|settings| commands(&settings.voice, &config.personal()));
    all.retain(|command| command.own || routines::allowed(&command.then));
    all
}

pub fn offered(config: &Config) -> impl Iterator<Item = (&'static str, String, Step)> {
    let switches = switches(&config.personal())
        .map(|one| (PC, one.name, one.then))
        .collect::<Vec<_>>();
    let ready = READY.iter().filter_map(|one| {
        let [step] = one.then.as_slice() else {
            return None;
        };
        let mut run = step.run.clone();
        if run["value"] == "{number}" {
            run["value"] = 50.into();
        }
        let changing = one
            .say
            .iter()
            .flat_map(|phrase| slots(phrase))
            .any(|slot| slot != "number");
        (!changing).then(|| {
            let step = Step {
                label: one.name.to_owned(),
                run,
                ..step.clone()
            };
            (one.group, one.name.to_owned(), step)
        })
    });
    ready.chain(switches)
}

fn listed(found: &Value) -> Vec<Named> {
    found
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| Some(Named::new(one["id"].clone(), one["name"].as_str()?)))
        .collect()
}

fn routines_by_name() -> Result<Vec<Named>, String> {
    let choices = routines::ask(&json!({"act": "routine.choices"}))?;
    Ok(choices
        .as_array()
        .into_iter()
        .flatten()
        .filter(|choice| choice["act"] != "routine.range")
        .filter_map(|choice| {
            let mut run = choice["with"].clone();
            run["act"] = choice["act"].clone();
            Some(Named::new(run, choice["label"].as_str()?))
        })
        .collect())
}

fn lists(config: &Config, commands: &[Command], pages: &Value) -> Lists {
    let used = commands
        .iter()
        .flat_map(|command| &command.say)
        .flat_map(|phrase| slots(phrase))
        .collect::<BTreeSet<_>>();
    let mut lists = Lists::from([("page", listed(pages))]);
    let mut add = |slot, found: Result<Vec<Named>, String>| match found {
        Ok(found) => drop(lists.insert(slot, found)),
        Err(error) => crate::log::write(&format!("voice: no {slot} by name: {error}")),
    };
    if used.contains("app") {
        add("app", apps::known().map(|apps| listed(&apps)));
        thread::spawn(|| {
            if let Err(error) = apps::list() {
                crate::log::write(&format!("voice: {}", error.message()));
            }
        });
    }
    if used.contains("game") && config.allows("games") {
        add(
            "game",
            routines::ask(&json!({"act": "game.list"})).map(|games| listed(&games)),
        );
    }
    if used.contains("routine") {
        add("routine", routines_by_name());
    }
    lists
}

fn idle_timer() -> Result<String, String> {
    let pad = routines::ask(&json!({"act": "pad.state"}))?;
    let used = |id: &str| {
        pad["timers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|timer| timer["id"] == id)
            .any(|timer| {
                [&timer["endsAt"], &timer["left"]]
                    .iter()
                    .any(|at| at.as_i64() > Some(0))
            })
    };
    Ok((1..)
        .map(|number| format!("voice {number}"))
        .find(|id| !used(id))
        .unwrap_or_default())
}

fn prepared(step: &Step, slots: &Slots) -> Step {
    let words = |text: &str| match fill(&text.into(), slots, false) {
        Value::String(text) => text,
        other => other.to_string(),
    };
    Step {
        label: words(&step.label),
        text: words(&step.text),
        page: words(&step.page),
        run: fill(&step.run, slots, step.run["act"] == "link"),
        key: fill(&step.key, slots, false),
        ..step.clone()
    }
}

fn tell(hub: &Hub, device: Option<&str>, message: &Value) {
    let line = format!("{message}\n").into();
    match device {
        Some(device) => {
            hub.send(device, line);
        }
        None => hub.broadcast(line),
    }
}

fn carry_out(
    hub: &Hub,
    command: &Command,
    mut slots: Slots,
    device: Option<&str>,
) -> Result<Value, String> {
    let wanted = json!(command.then).to_string();
    if wanted.contains("{timer}") {
        slots.insert("timer".to_owned(), idle_timer()?.into());
    }
    if wanted.contains("{new}") {
        slots.insert("new".to_owned(), routines::fresh().into());
    }
    let steps = command
        .then
        .iter()
        .map(|step| prepared(step, &slots))
        .collect::<Vec<_>>();
    let mut said = None;
    let mut here = Vec::new();
    for step in &steps {
        match step.kind.as_str() {
            "run" => said = routines::ask(&step.run)?.as_str().map(str::to_owned),
            "notify" => routines::perform(std::slice::from_ref(step), "", false)?,
            "sound" if step.device == "pc" => {
                routines::perform(std::slice::from_ref(step), "", false)?;
            }
            _ if step.device.is_empty() || Some(step.device.as_str()) == device => here.push(step),
            _ => tell(
                hub,
                Some(&step.device),
                &json!({"t": "voice", "then": [step]}),
            ),
        }
    }
    if device.is_none() && !here.is_empty() {
        tell(hub, None, &json!({"t": "voice", "then": here}));
    }
    let last = |steps: &[Step]| steps.last().map_or("", |step| &step.label).to_owned();
    let telling = last(&command.then).contains('{');
    let did = match said.filter(|_| steps.len() == 1 && !telling) {
        Some(said) => said,
        None if command.own || last(&steps).is_empty() => command.name.clone(),
        None => last(&steps),
    };
    Ok(json!({"did": did, "then": here}))
}

fn remember(text: &str, did: Option<&str>, failed: Option<&str>) {
    let mut heard = HEARD.lock().unwrap();
    heard.truncate(REMEMBERED - 1);
    heard.push_front(Remembered {
        at: now_ms(),
        text: text.to_owned(),
        did: did.map(str::to_owned),
        failed: failed.map(str::to_owned),
    });
}

struct Ready {
    commands: Vec<Command>,
    says: Vec<Vec<String>>,
    lists: Lists,
    spelling: words::Spelling,
}

impl Ready {
    fn understand<'a>(&self, texts: &'a [String]) -> Understood<'a> {
        let mut understood = understand(texts, &self.says, &self.lists);
        if let Understood::Sure(heard) = &mut understood
            && let Some(Value::String(text)) = heard.slots.get_mut("text")
        {
            *text = self.spelling.taught(text);
        }
        understood
    }

    fn readings(&self, said: String) -> Vec<String> {
        let spelled = words::joined(&self.spelling.spelled(&said));
        let mut texts = vec![said];
        if spelled != texts[0] && matches!(self.understand(&texts), Understood::Unsure(_)) {
            texts.push(spelled);
        }
        texts
    }
}

fn switched_on(config: &Config) -> Vec<Command> {
    let mut commands = config.read(|settings| commands(&settings.voice, &config.personal()));
    commands.retain(|command| command.on);
    commands
}

fn ready(hub: &Hub, config: &Config, pages: &Value) -> Ready {
    let commands = switched_on(config);
    Ready {
        says: commands.iter().map(|command| command.say.clone()).collect(),
        lists: lists(config, &commands, pages),
        spelling: words::Spelling::new(hub, config),
        commands,
    }
}

fn texts(message: &Value) -> Vec<String> {
    message
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect()
}

fn agrees(text: &str) -> Option<bool> {
    match text.replace(['.', ',', '!'], "").to_lowercase().as_str() {
        "yes" | "yes please" | "yes do it" | "do it" | "yeah" | "yep" | "sure" | "okay" | "ok"
        | "go ahead" => Some(true),
        "no" | "no thanks" | "nope" | "cancel" | "never mind" | "nevermind" | "stop"
        | "leave it" => Some(false),
        _ => None,
    }
}

fn ends(text: &str) -> bool {
    matches!(
        text.replace(['.', ',', '!', '\''], "")
            .to_lowercase()
            .as_str(),
        "thanks"
            | "thank you"
            | "thats all"
            | "thanks thats all"
            | "thank you thats all"
            | "nothing"
    )
}

fn reply(device: Option<&str>, text: &str) -> Option<bool> {
    let asked = ASKED
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|(_, at)| at.elapsed() < ANSWERABLE);
    agrees(text).filter(|_| asked || mind::waits(device))
}

fn noted(said: &str, answer: Result<Value, String>) -> Result<Value, String> {
    if let Ok(answer) = &answer
        && answer["unknown"] == true
    {
        remember(said, None, answer["answer"].as_str());
        return Ok(answer.clone());
    }
    let did = answer.as_ref().ok().and_then(|answer| {
        [
            &answer["did"],
            &answer["answer"],
            &answer["ask"],
            &answer["sure"],
        ]
        .into_iter()
        .find_map(Value::as_str)
    });
    remember(said, did, answer.as_ref().err().map(String::as_str));
    answer
}

fn hear(
    hub: &Hub,
    config: &Config,
    ready: &Ready,
    device: Option<&str>,
    texts: &[String],
    sure: bool,
) -> Result<Value, String> {
    let commands = &ready.commands;
    let first = texts.first().ok_or("Nothing was heard")?;
    let agreed = if sure { Some(true) } else { agrees(first) };
    let asked = ASKED
        .lock()
        .unwrap()
        .take()
        .filter(|(_, at)| at.elapsed() < ANSWERABLE);
    match (agreed, asked) {
        (Some(true), Some((text, _))) if !sure => {
            return hear(hub, config, ready, device, &[text], true);
        }
        (Some(false), Some(_)) => {
            return Ok(json!({"text": first, "did": "Cancelled", "then": []}));
        }
        _ => {}
    }
    let understood = ready.understand(texts);
    let known = match &understood {
        Understood::Sure(heard) => {
            json!({"id": commands[heard.at].id, "own": commands[heard.at].own, "slots": heard.slots})
        }
        Understood::Unsure(_) => Value::Null,
    };
    let idle =
        !sure && (ends(first) || agreed.is_some() && !["stop", "cancel"].contains(&first.as_str()));
    let said =
        json!({"text": first, "agreed": agreed, "sure": sure, "idle": idle, "command": known});
    if let Some(answer) = mind::hears(config, device, said) {
        return noted(first, answer);
    }
    let heard = match understood {
        Understood::Sure(heard) => heard,
        Understood::Unsure(_) if idle => {
            return Ok(json!({"text": first, "then": []}));
        }
        Understood::Unsure(near) => {
            remember(first, None, None);
            let maybe = near
                .into_iter()
                .map(|at| {
                    let command = &commands[at];
                    let plain = command.say.iter().find(|phrase| slots(phrase).is_empty());
                    json!({"name": command.name, "say": plain.or(command.say.first())})
                })
                .collect::<Vec<_>>();
            return Ok(json!({"text": first, "maybe": maybe}));
        }
    };
    let said = texts
        .iter()
        .find(|text| *text == heard.text)
        .unwrap_or(first);
    let command = &commands[heard.at];
    let asks = command.ask
        || heard
            .slots
            .get("routine.id")
            .is_some_and(|run| run["confirm"] == true);
    if asks && !sure {
        *ASKED.lock().unwrap() = Some((heard.text.to_owned(), Instant::now()));
        let name = heard.slots.get("routine").and_then(Value::as_str);
        return Ok(json!({"text": said, "sure": name.unwrap_or(&command.name)}));
    }
    let done = carry_out(hub, command, heard.slots, device);
    remember(
        said,
        Some(&command.name),
        done.as_ref().err().map(String::as_str),
    );
    let mut done = done?;
    done["text"] = said.as_str().into();
    Ok(done)
}

fn hush(config: &Config, on: bool) {
    if !config.allows("outputs") || on && config.read(|settings| settings.voice.loud) {
        return;
    }
    if let Err(error) = routines::ask(&json!({"act": "device.hush", "on": on})) {
        crate::log::write(&format!("voice: the sound was not lowered: {error}"));
    }
}

fn known(config: &Config, id: &str) -> Result<Command, String> {
    config
        .read(|settings| commands(&settings.voice, &config.personal()))
        .into_iter()
        .find(|command| command.id == id)
        .ok_or_else(|| "That command is gone".to_owned())
}

fn said(message: &Value) -> Result<Vec<String>, String> {
    let mut say = Vec::new();
    for phrase in message.as_array().into_iter().flatten() {
        let phrase = phrase.as_str().unwrap_or_default().trim();
        if phrase.is_empty() || say.iter().any(|known| known == phrase) {
            continue;
        }
        check(phrase)?;
        say.push(phrase.to_owned());
    }
    Ok(say)
}

fn fits(say: &[String], then: &[Step]) -> Result<(), String> {
    let does = json!(then).to_string();
    for (slot, _) in SLOTS {
        let used = [format!("{{{slot}}}"), format!("{{{slot}.")]
            .iter()
            .any(|key| does.contains(key));
        if let Some(phrase) = say
            .iter()
            .find(|phrase| used && !slots(phrase).iter().any(|known| known == slot))
        {
            return Err(format!(
                "What it does uses {{{slot}}}, so “{phrase}” needs {{{slot}}} too"
            ));
        }
    }
    Ok(())
}

fn save(config: &Config, message: &Value) -> Result<Value, String> {
    let mut own = serde_json::from_value::<Own>(message.clone())
        .map_err(|_| "That command is not complete".to_owned())?;
    own.name = own.name.trim().to_owned();
    own.say = said(&message["say"])?;
    if own.say.is_empty() {
        return Err("Write what you want to say".to_owned());
    }
    if own.then.is_empty() {
        return Err("Add what it should do".to_owned());
    }
    fits(&own.say, &own.then)?;
    if own.name.is_empty() {
        own.name.clone_from(&own.say[0]);
    }
    if own.id.is_empty() {
        own.id = format!("own-{}", routines::fresh());
    }
    let name = own.name.clone();
    change(config, |kept| {
        match kept.own.iter_mut().find(|known| known.id == own.id) {
            Some(known) => *known = own,
            None => kept.own.push(own),
        }
    })?;
    Ok(format!("{name} is saved").into())
}

fn change(config: &Config, edit: impl FnOnce(&mut Kept)) -> Result<(), String> {
    config
        .update(|settings| edit(&mut settings.voice))
        .map_err(|error| format!("The settings were not saved: {error}"))
}

fn state(config: &Config) -> Value {
    let kept = config.read(|settings| settings.voice.clone());
    let [trouble, dictation_trouble] = shortcuts::trouble();
    json!({
        "commands": usable(config),
        "heard": *HEARD.lock().unwrap(),
        "quiet": !kept.loud,
        "keys": kept.keys,
        "dictation": kept.dictation,
        "keyword": kept.keyword,
        "trouble": trouble,
        "dictationTrouble": dictation_trouble,
        "model": model::state(config),
        "slots": SLOTS.map(|(slot, about)| json!({"slot": format!("{{{slot}}}"), "about": about})),
    })
}

fn act(hub: &Arc<Hub>, config: &Config, message: &Value) -> Result<Value, String> {
    let id = message["id"].as_str().unwrap_or_default();
    let command = || known(config, id);
    let device = || message["client"].as_u64().and_then(|one| hub.who(one));
    match message["act"].as_str().unwrap_or_default() {
        "voice.state" => Ok(state(config)),
        "voice.model" => {
            model::fetch(config);
            Ok(Value::Null)
        }
        "voice.listen" => {
            listen::start(hub, config, None, Ask::Start { dictates: false })?;
            listen::stop(hub, None, Ask::Stop { tap: true });
            Ok(Value::Null)
        }
        "voice.near" => {
            if let Some(device) = device() {
                listen::near(device, message);
            }
            Ok(Value::Null)
        }
        "voice.hold" => {
            let device = device();
            if message["on"] == true {
                let how = if message["learns"] == true {
                    Ask::Learn
                } else {
                    Ask::Start {
                        dictates: message["dictates"] == true,
                    }
                };
                listen::start(hub, config, device, how)?;
            } else if message["drop"] == true {
                *ASKED.lock().unwrap() = None;
                mind::drops(config, device.as_deref());
                listen::stop(hub, device, Ask::Drop);
            } else {
                let tap = message["tap"] == true;
                listen::stop(hub, device, Ask::Stop { tap });
            }
            Ok(Value::Null)
        }
        "voice.mind" => mind::asks(config, device(), message),
        "voice.keys" => {
            let keys = message["keys"].as_str().unwrap_or_default().trim();
            shortcuts::choose(config, keys, message["dictates"] == true)?;
            Ok(Value::Null)
        }
        "voice.keyword" => {
            keyword::choose(config, message["keyword"].as_str().unwrap_or_default())?;
            Ok(Value::Null)
        }
        "dictation.start" | "dictation.stop" | "dictation.toggle" => {
            let on = match message["act"].as_str() {
                Some("dictation.start") => true,
                Some("dictation.stop") => false,
                _ => !listen::dictating(),
            };
            listen::dictate(hub, config, device(), on).map(Value::from)
        }
        "dictation.words" => Ok(words::state(config)),
        "dictation.learn" => {
            if message["on"] == false {
                listen::stop(hub, device(), Ask::Drop);
            } else {
                listen::start(hub, config, device(), Ask::Learn)?;
                listen::stop(hub, None, Ask::Stop { tap: true });
            }
            Ok(Value::Null)
        }
        "dictation.word" => words::save(hub, config, message),
        "dictation.remove" => {
            words::remove(hub, config, message["write"].as_str().unwrap_or_default())
        }
        "dictation.clear" => {
            words::clear(hub);
            Ok(Value::Null)
        }
        "voice.heard" => {
            listen::stop(hub, device(), Ask::Drop);
            let ready = ready(hub, config, &message["pages"]);
            hear(
                hub,
                config,
                &ready,
                device().as_deref(),
                &texts(&message["texts"]),
                message["sure"] == true,
            )
        }
        "voice.enable" => {
            let command = command()?;
            let on = message["on"].as_bool().unwrap_or(!command.on);
            change(config, |kept| {
                if let Some(own) = kept.own.iter_mut().find(|own| own.id == command.id) {
                    own.on = on;
                } else if on {
                    kept.off.remove(&command.id);
                } else {
                    kept.off.insert(command.id.clone());
                }
            })?;
            Ok(format!("{} is {}", command.name, if on { "on" } else { "off" }).into())
        }
        "voice.say" => {
            let command = command()?;
            let say = said(&message["say"])?;
            fits(&say, &command.then)?;
            change(config, |kept| {
                if say.is_empty() {
                    kept.said.remove(&command.id);
                } else {
                    kept.said.insert(command.id.clone(), say);
                }
            })?;
            Ok(format!("{} is saved", command.name).into())
        }
        "voice.save" => save(config, &message["command"]),
        "voice.remove" => {
            let command = command()?;
            change(config, |kept| kept.own.retain(|own| own.id != command.id))?;
            Ok(format!("{} is removed", command.name).into())
        }
        "voice.quiet" => {
            let on = message["on"] == true;
            change(config, |kept| kept.loud = !on)?;
            Ok(Value::Null)
        }
        "voice.clear" => {
            HEARD.lock().unwrap().clear();
            Ok(Value::Null)
        }
        other => Err(format!("unknown voice action {other}")),
    }
}

fn health(actions: &Actions) -> Health {
    if !model::here(actions.config()) {
        return Health::Setup("Download the speech model once, under Voice".to_owned());
    }
    let on = usable(actions.config())
        .iter()
        .filter(|command| command.on)
        .count();
    Health::Ready(format!("{on} commands"))
}

pub fn register(registry: &mut Registry) {
    registry.integration(&MOD);
    for (family, topics) in [("voice", &["voice"][..]), ("dictation", &["dictation"])] {
        let (hub, config) = (registry.hub.clone(), registry.config.clone());
        registry.family(family, topics, move |message| act(&hub, &config, message));
    }
    let config = registry.config.clone();
    registry.always("voice-keys", move |hub| shortcuts::watch(&hub, &config));
    let config = registry.config.clone();
    registry.always("voice-words", move |hub| words::forget(&hub, &config));
    registry.switched("voice", |_| shortcuts::renew());
    let (hub, config) = (registry.hub.clone(), registry.config.clone());
    registry.stream("voice", move |hello, pipe| {
        listen::listen(&hub, &config, hello, pipe);
    });
    registry.topic("dictation", |hub| {
        hub.collect("dictation", Duration::from_secs(1), || {
            Some(json!({"running": listen::dictating()}))
        })
    });
    let config = registry.config.clone();
    registry.topic(words::TOPIC, move |hub| {
        hub.collect(words::TOPIC, Duration::from_secs(1), move || {
            Some(words::state(&config))
        })
    });
    let config = registry.config.clone();
    registry.topic("voice", move |hub| {
        hub.collect("voice", Duration::from_secs(1), move || {
            Some(state(&config))
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(own: bool, then: Vec<Step>) -> Command {
        Command {
            id: "a".to_owned(),
            group: String::new(),
            name: "Tea time".to_owned(),
            on: true,
            say: Vec::new(),
            then,
            ask: false,
            own,
            changed: false,
        }
    }

    fn step(kind: &str, device: &str) -> Step {
        Step {
            kind: kind.to_owned(),
            device: device.to_owned(),
            label: "Page {page}".to_owned(),
            page: "{page.id}".to_owned(),
            ..Step::default()
        }
    }

    #[test]
    fn what_a_device_does_itself_goes_back_to_the_one_that_heard_it() {
        let hub = Hub::default();
        let (out, lines) = std::sync::mpsc::channel();
        hub.join("other".to_owned(), "Other".to_owned(), out);
        let slots = Slots::from_iter([
            ("page".to_owned(), json!("Home")),
            ("page.id".to_owned(), json!("p1")),
        ]);
        let steps = vec![step("page", ""), step("page", "other")];
        let done = carry_out(&hub, &command(false, steps), slots.clone(), Some("mine")).unwrap();
        assert_eq!(done["did"], "Page Home");
        assert_eq!(done["then"].as_array().unwrap().len(), 1);
        assert_eq!(done["then"][0]["page"], "p1");
        let sent = serde_json::from_str::<Value>(&lines.try_recv().unwrap()).unwrap();
        assert_eq!(
            (&sent["t"], &sent["then"][0]["page"]),
            (&json!("voice"), &json!("p1"))
        );
        assert!(lines.try_recv().is_err());

        let done = carry_out(&hub, &command(true, vec![step("page", "")]), slots, None).unwrap();
        assert_eq!(done["did"], "Tea time");
        assert!(lines.try_recv().is_ok());
    }

    #[test]
    fn the_dictionary_only_helps_a_command() {
        let named = |names: &[&str]| {
            listed(
                &names
                    .iter()
                    .map(|name| json!({"id": name, "name": name}))
                    .collect(),
            )
        };
        let ready = Ready {
            commands: Vec::new(),
            says: ["open {app}", "show {page}", "remind me to {text}"]
                .map(|say| vec![say.to_owned()])
                .to_vec(),
            lists: Lists::from([("app", named(&["Katerina"])), ("page", named(&["Siobhan"]))]),
            spelling: words::tests::spelling(&[
                ("Katarina", &["Katerina"]),
                ("Siobhan", &["wobble"]),
            ]),
        };
        let slots = |said: &str| {
            let texts = ready.readings(said.to_owned());
            match ready.understand(&texts) {
                Understood::Sure(heard) => (texts.len(), heard.slots),
                Understood::Unsure(_) => panic!("{said}"),
            }
        };
        let (readings, app) = slots("Open Katerina.");
        assert_eq!((readings, &app["app"]), (1, &json!("Katerina")));
        let (readings, page) = slots("Show wobble.");
        assert_eq!((readings, &page["page"]), (2, &json!("Siobhan")));
        let (readings, text) = slots("Remind me to call Katerina");
        assert_eq!((readings, &text["text"]), (1, &json!("call Katarina")));
    }

    #[test]
    #[ignore = "matches phrases with the apps on this PC, without opening one"]
    fn show_which_app_is_understood() {
        let lists = Lists::from([("app", listed(&apps::known().unwrap()))]);
        for said in [
            "open chrome",
            "open spotify",
            "open discord",
            "open vs code",
            "open visual studio code",
            "open notepad",
            "open file explorer",
            "open settings",
            "open calculator",
            "open steam",
            "open terminal",
            "open power point",
            "open edge",
            "open task manager",
        ] {
            let texts = [said.to_owned()];
            let found = understand(&texts, &[vec!["open {app}".to_owned()]], &lists);
            let name = match &found {
                Understood::Sure(heard) => heard.slots["app"].clone(),
                Understood::Unsure(_) => Value::Null,
            };
            println!("{said}: {name}");
        }
    }

    #[test]
    fn what_a_command_uses_has_to_be_in_every_phrase() {
        let steps = [Step {
            run: json!({"act": "audio.volume", "value": "{number}"}),
            ..Step::default()
        }];
        let say = |phrases: &[&str]| {
            phrases
                .iter()
                .map(|phrase| (*phrase).to_owned())
                .collect::<Vec<_>>()
        };
        assert!(fits(&say(&["loud {number}", "sound {number}"]), &steps).is_ok());
        assert!(fits(&say(&["loud {number}", "loud"]), &steps).is_err());
        assert!(fits(&say(&["loud"]), &[]).is_ok());
        assert_eq!(
            said(&json!(["  tea ", "tea", ""])).unwrap(),
            ["tea".to_owned()]
        );
        assert!(said(&json!(["{text}"])).is_err());
    }
}
