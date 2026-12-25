use super::kinds::{self, Kind};
use super::presets::presets;
use super::rules::{self, Condition, Engine, Event, Rule, Step};
use super::world::{self, Device, Power, World};
use crate::actions::{Actions, family};
use crate::collect::monitors::capital;
use crate::collect::{house, pad, senses, voice};
use crate::config::{self, Config};
use crate::hub::Hub;
use crate::input::Held;
use crate::overlay::{self, Tone};
use crate::server::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs;
use std::sync::mpsc::channel;
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock};
use std::time::Duration;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC};
use windows::core::w;

const PAUSE_MS: u64 = 3_600_000;
const HISTORY: &str = "ran.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Ran {
    at: u64,
    why: String,
    failed: Option<String>,
}

#[derive(Default)]
struct Shared {
    engine: Mutex<Engine>,
    changed: Condvar,
    actions: OnceLock<Arc<Actions>>,
    hub: OnceLock<Arc<Hub>>,
    power: Mutex<HashMap<String, Power>>,
    ran: Mutex<HashMap<String, Ran>>,
}

static SHARED: LazyLock<Shared> = LazyLock::new(Shared::default);

#[derive(Default)]
struct Probes {
    started: u64,
    running: Vec<String>,
    offline: bool,
    ticks: u64,
    fresh: u64,
}

fn filled(value: &Value, detail: &str) -> Value {
    match value {
        Value::String(text) => text.replace("{detail}", detail).into(),
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| (key.clone(), filled(value, detail)))
            .collect::<Map<_, _>>()
            .into(),
        other => other.clone(),
    }
}

fn request(step: &Step, detail: &str) -> Value {
    let mut run = filled(&step.run, detail);
    if run["act"] == "callout.send" && run["text"].is_null() {
        run["text"] = detail.into();
    }
    run
}

fn chime() -> Result<(), String> {
    if pad::sounding() {
        return Ok(());
    }
    unsafe { PlaySoundW(w!("SystemNotification"), None, SND_ALIAS | SND_ASYNC) }
        .as_bool()
        .then_some(())
        .ok_or_else(|| "Windows could not play the sound".to_owned())
}

pub fn perform(steps: &[Step], detail: &str, undoing: bool) -> Result<(), String> {
    let mut failed = Vec::new();
    for step in steps {
        let done = match step.kind.as_str() {
            "notify" => {
                overlay::tell(Tone::News, &step.text.replace("{detail}", detail));
                Ok(())
            }
            "sound" if step.device == "pc" => chime(),
            "run" => match SHARED.actions.get() {
                Some(actions) => {
                    let mut held = Held::default();
                    let message = request(step, detail);
                    let done = if undoing && family(&message) == "senses" {
                        actions.carry_out(&message, &mut held)
                    } else {
                        actions.run(&message, &mut held)
                    };
                    held.release();
                    done.map(drop)
                }
                None => Ok(()),
            },
            _ => Ok(()),
        };
        failed.extend(done.err());
    }
    failed
        .is_empty()
        .then_some(())
        .ok_or_else(|| failed.join(". "))
}

fn undone(rule: &Rule) -> Vec<Step> {
    rule.then
        .iter()
        .filter(|step| rule.back && step.run["act"] == "pushed.set")
        .map(|step| Step {
            kind: "run".to_owned(),
            run: json!({"act": "pushed.remove", "key": step.run["key"]}),
            ..Step::default()
        })
        .collect()
}

fn follow(event: &Event) -> Result<(), String> {
    let (Event::Started(rule) | Event::Ended(rule)) = event;
    let detail = SHARED.engine.lock().unwrap().detail(&rule.id).to_owned();
    let done = match event {
        Event::Started(rule) => perform(&rule.then, &detail, false),
        Event::Ended(rule) => perform(&[undone(rule), rule.after.clone()].concat(), &detail, true),
    };
    if matches!(event, Event::Started(_)) {
        let why = match detail.as_str() {
            "test" => "Tested".to_owned(),
            "" => rule
                .when
                .as_ref()
                .map_or_else(|| "Switched on".to_owned(), Condition::says),
            _ => detail,
        };
        SHARED.ran.lock().unwrap().insert(
            rule.id.clone(),
            Ran {
                at: now_ms(),
                why,
                failed: done.clone().err(),
            },
        );
    }
    done
}

fn report(event: &Event) {
    let (Event::Started(rule) | Event::Ended(rule)) = event;
    if let Err(why) = follow(event) {
        crate::log::write(&format!("rule {}: {why}", rule.name));
        overlay::tell(Tone::Problem, &format!("{}: {why}", rule.name));
    }
}

fn keep_history(config: &Config) {
    let mut ran = SHARED.ran.lock().unwrap();
    config.read(|settings| {
        let rules = &settings.routines.rules;
        ran.retain(|id, _| senses::owns(id) || rules.iter().any(|rule| rule.id == *id));
    });
    let text = json!(*ran).to_string();
    if let Err(error) = config::write(&config.folder().join(HISTORY), text.as_bytes()) {
        crate::log::write(&format!("rules: the history was not kept: {error}"));
    }
}

fn recall(config: &Config) {
    let Ok(bytes) = fs::read(config.folder().join(HISTORY)) else {
        return;
    };
    match serde_json::from_slice(&bytes) {
        Ok(ran) => *SHARED.ran.lock().unwrap() = ran,
        Err(error) => crate::log::write(&format!("rules: the history is unreadable: {error}")),
    }
}

fn known(config: &Config) -> Vec<Rule> {
    let mut rules = if config.allows("rules") {
        config.read(|settings| settings.routines.rules.clone())
    } else {
        Vec::new()
    };
    rules.extend(senses::rules(config));
    rules
}

fn leaves(rules: &[Rule]) -> Vec<&Condition> {
    let mut leaves = Vec::new();
    for condition in rules
        .iter()
        .filter(|rule| rule.on)
        .filter_map(|rule| rule.when.as_ref())
    {
        condition.each(&mut |one| leaves.push(one));
    }
    leaves
}

fn kinds_of(leaves: &[&Condition]) -> impl Iterator<Item = &'static Kind> {
    leaves.iter().filter_map(|one| kinds::kind(&one.kind))
}

fn pace(topic: &str) -> u64 {
    match topic {
        "front" => 1_000,
        "sessions" | "discord" | "devices" | "capture" => 5_000,
        "network" => 10_000,
        "printers" | "batteries" | "screentime" | "monitors" | "github" => 60_000,
        "calendar" | "quotas" | "mail" | "trello" => 300_000,
        "weather" => 900_000,
        _ => 3_000,
    }
}

fn wanted(leaves: &[&Condition]) -> Map<String, Value> {
    kinds_of(leaves)
        .flat_map(|kind| kind.topics)
        .filter(|topic| !["home", "mqtt", "approvals", "senses"].contains(topic))
        .map(|topic| ((*topic).to_owned(), pace(topic).into()))
        .collect()
}

fn followed(leaves: &[&Condition], config: &Config, kind: &str) -> Vec<String> {
    let mut names = leaves
        .iter()
        .filter(|one| one.kind == kind && config.allows(kind))
        .map(|one| one.name.clone())
        .collect::<Vec<_>>();
    names.sort();
    names.dedup();
    names
}

fn read_back(names: &[String], read: fn(&str) -> Option<String>) -> HashMap<String, String> {
    names
        .iter()
        .filter_map(|name| Some((name.clone(), read(name)?)))
        .collect()
}

fn latest(hub: &Hub, leaves: &[&Condition]) -> HashMap<&'static str, Value> {
    kinds_of(leaves)
        .flat_map(|kind| kind.topics)
        .copied()
        .chain(["pc"])
        .filter_map(|topic| Some((topic, hub.last(topic)?)))
        .collect()
}

fn gather(hub: &Hub, config: &Config, leaves: &[&Condition], probes: &mut Probes) -> World {
    let has = |kind: &str| leaves.iter().any(|one| one.kind == kind);
    let clock = world::clock();
    let idle = world::idle_seconds();
    if has("running") && probes.ticks.is_multiple_of(5) {
        probes.running = world::programs();
    }
    if has("offline") && probes.ticks.is_multiple_of(10) {
        probes.offline = world::offline();
    }
    probes.ticks += 1;
    let topics = latest(hub, leaves);
    let now = now_ms();
    let locked = topics.get("pc").is_some_and(|pc| pc["locked"] == true);
    if has("newday")
        && idle < 60
        && !locked
        && config.read(|settings| settings.routines.day != clock.day)
    {
        match config.update(|settings| settings.routines.day = clock.day) {
            Ok(()) => probes.fresh = now + 60_000,
            Err(error) => crate::log::write(&format!("rules: {error}")),
        }
    }
    let (plugged, level) = world::power();
    let power = SHARED.power.lock().unwrap().clone();
    World {
        topics,
        now,
        started: probes.started,
        minute: clock.minute,
        weekday: clock.weekday,
        idle,
        plugged,
        level,
        offline: probes.offline,
        kept: has("kept") && world::kept_awake(),
        running: probes.running.clone(),
        new_day: now < probes.fresh,
        home: read_back(&followed(leaves, config, "home"), house::home_state),
        mqtt: read_back(&followed(leaves, config, "mqtt"), house::mqtt_value),
        devices: hub
            .present()
            .into_iter()
            .map(|(id, name)| Device {
                power: power.get(&id).copied(),
                name,
            })
            .collect(),
        senses: senses::now(config, now, idle, clock.day),
    }
}

fn unready(topics: &HashMap<&'static str, Value>, config: &Config, topic: &str) -> Option<String> {
    let state = topics.get(topic)?;
    let add = |what: &str| Some(format!("Add {what} in Slate on the PC, under Mods"));
    let why = || state["why"].as_str().filter(|why| !why.is_empty());
    match topic {
        "mail" if state["state"] == "off" => add("a mail account"),
        "trello" if state["state"] == "off" => add("your Trello key"),
        "websites" if state["setup"] == false => add("a website"),
        "printers" if config.accounts("printer").is_empty() => add("a printer"),
        "weather" if state["place"].is_null() && state["days"].is_null() => {
            Some("Choose a place for the weather in Slate on the PC".to_owned())
        }
        "screentime" if state["on"] == false => {
            Some("Switch on computer time in Slate on the PC, under Routines".to_owned())
        }
        "home" | "mqtt" if state["state"] != "ok" && state["state"] != "connected" => {
            why().map(str::to_owned)
        }
        "obs" if state["connected"] == false => why().map(str::to_owned),
        _ => None,
    }
}

fn blocked(
    topics: &HashMap<&'static str, Value>,
    config: &Config,
    actions: &Actions,
    rule: &Rule,
) -> Option<String> {
    let mut leaves = Vec::new();
    if let Some(condition) = &rule.when {
        condition.each(&mut |one| leaves.push(one));
    }
    let waited = kinds_of(&leaves).find_map(|kind| {
        let off = kind
            .topics
            .iter()
            .map(|topic| actions.mods.hides(topic))
            .collect::<Vec<_>>();
        if !off.is_empty() && off.iter().all(Option::is_some) {
            off.into_iter().flatten().next()
        } else {
            unready(topics, config, kind.topics.first()?)
        }
    });
    waited
        .or_else(|| senses::missing(&leaves))
        .or_else(|| refused(actions, rule.then.iter().chain(&rule.after)))
}

fn refused<'a>(actions: &Actions, steps: impl IntoIterator<Item = &'a Step>) -> Option<String> {
    steps
        .into_iter()
        .filter(|step| step.kind == "run")
        .find_map(|step| actions.mods.refuses(step.run["act"].as_str()?))
}

pub fn allowed(steps: &[Step]) -> bool {
    SHARED
        .actions
        .get()
        .is_none_or(|actions| refused(actions, steps).is_none())
}

pub fn ask(message: &Value) -> Result<Value, String> {
    let actions = SHARED.actions.get().ok_or("Slate is still starting")?;
    let mut held = Held::default();
    let done = actions.run(message, &mut held);
    held.release();
    done
}

pub fn track(id: &str) -> (bool, Value) {
    let held = SHARED.engine.lock().unwrap().holding(id).is_some();
    (held, json!(SHARED.ran.lock().unwrap().get(id)))
}

pub fn trouble(config: &Config, rule: &Rule) -> Option<String> {
    let mut leaves = Vec::new();
    if let Some(condition) = &rule.when {
        condition.each(&mut |one| leaves.push(one));
    }
    let topics = latest(SHARED.hub.get()?, &leaves);
    blocked(&topics, config, SHARED.actions.get()?, rule)
}

pub fn attempt(config: &Config, id: &str) -> Result<Value, String> {
    act(config, &json!({"act": "rules.test", "id": id}))
}

fn holding<'a>(engine: &Engine, rules: impl Iterator<Item = &'a Rule>) -> Vec<Value> {
    rules
        .filter_map(|rule| {
            let held = engine.held(&rule.id)?;
            Some(json!({"id": rule.id, "since": held.since, "fired": held.acted, "detail": held.detail}))
        })
        .collect()
}

fn sensing(config: &Config, engine: &Engine, known: &[Rule], leaves: &[&Condition]) -> Value {
    let held = known
        .iter()
        .filter(|rule| senses::owns(&rule.id) && engine.held(&rule.id).is_some())
        .collect::<Vec<_>>();
    json!({
        "wants": senses::wants(config, leaves, now_ms()),
        "tuned": senses::tuned(config),
        "record": senses::recording(config),
        "holding": holding(engine, held.iter().copied()),
        "rules": held,
    })
}

fn state(
    topics: &HashMap<&'static str, Value>,
    config: &Config,
    engine: &Engine,
    leaves: &[&Condition],
) -> Value {
    let (rules, devices) = config.read(|settings| {
        (
            settings.routines.rules.clone(),
            settings
                .devices
                .iter()
                .map(|device| json!({"id": device.id, "name": device.name}))
                .collect::<Vec<_>>(),
        )
    });
    let ran = SHARED.ran.lock().unwrap();
    let power = leaves
        .iter()
        .any(|one| ["battery", "charging", "devicetemp"].contains(&one.kind.as_str()));
    json!({
        "paused": engine.paused,
        "devices": devices,
        "wants": power.then_some("power").into_iter().collect::<Vec<_>>(),
        "holding": holding(engine, rules.iter()),
        "rules": rules
            .iter()
            .map(|rule| {
                let mut shown = json!(rule);
                shown["says"] = rule.says().into();
                shown["ran"] = json!(ran.get(&rule.id));
                shown["blocked"] = json!(
                    SHARED
                        .actions
                        .get()
                        .filter(|_| rule.on)
                        .and_then(|actions| blocked(topics, config, actions, rule))
                );
                shown
            })
            .collect::<Vec<_>>(),
    })
}

pub fn wake() {
    SHARED.changed.notify_all();
}

pub fn run(hub: &Arc<Hub>, config: &Arc<Config>, actions: Arc<Actions>) -> ! {
    let _ = SHARED.actions.set(actions);
    let _ = SHARED.hub.set(hub.clone());
    recall(config);
    let listener = hub.join(String::new(), String::new(), channel().0);
    let mut watching = Map::new();
    let mut told = (Vec::new(), Vec::new());
    let mut probes = Probes {
        started: now_ms(),
        ..Probes::default()
    };
    loop {
        let saved = known(config);
        let leaves = leaves(&saved);
        let mut wanted = wanted(&leaves);
        for topic in senses::reads(config, &saved) {
            wanted.entry(topic).or_insert_with(|| pace(topic).into());
        }
        if wanted != watching {
            watching = wanted;
            hub.watch(listener, &Value::Object(watching.clone()));
        }
        let names = (
            followed(&leaves, config, "home"),
            followed(&leaves, config, "mqtt"),
        );
        if names != told {
            told = names;
            house::follow(told.0.clone(), told.1.clone());
        }
        let world = gather(hub, config, &leaves, &mut probes);
        let events = {
            let mut engine = SHARED.engine.lock().unwrap();
            engine.step(&saved, &world, world.now)
        };
        events.iter().for_each(report);
        if events
            .iter()
            .any(|event| matches!(event, Event::Started(_)))
        {
            keep_history(config);
        }
        senses::note(hub, config, &world.senses, world.idle);
        let engine = SHARED.engine.lock().unwrap();
        hub.publish("rules", &state(&world.topics, config, &engine, &leaves));
        hub.publish("sensing", &sensing(config, &engine, &saved, &leaves));
        let timed = saved.iter().any(|rule| rule.on && rule.when.is_some())
            || engine.busy()
            || senses::busy(config, world.now);
        let rest = Duration::from_secs(if timed { 1 } else { 30 });
        drop(SHARED.changed.wait_timeout(engine, rest));
    }
}

fn report_power(message: &Value) -> Result<Value, String> {
    let device = message["client"]
        .as_u64()
        .and_then(|client| SHARED.hub.get()?.who(client))
        .ok_or("Only a device can report its battery")?;
    let power = serde_json::from_value::<Power>(message.clone())
        .ok()
        .filter(|power| power.level <= 100)
        .ok_or("That battery report is not complete")?;
    SHARED.power.lock().unwrap().insert(device, power);
    wake();
    Ok(Value::Null)
}

const YOURS: &str = "Your own";
const JOINED: [(&str, &str); 7] = [
    ("obs", "OBS Studio"),
    ("sound", "Soundboard"),
    ("radio", "Radio"),
    ("device", "Speakers and microphones"),
    ("console", "Voicemeeter"),
    ("midi", "MIDI and OSC"),
    ("osc", "MIDI and OSC"),
];

fn placed(group: &str, label: &str) -> (&'static str, String) {
    match group {
        "Window layouts" => ("Windows", format!("Layout: {label}")),
        "Screen profiles" => ("Windows", format!("Screens: {label}")),
        "Power plans" => ("The PC", format!("Power plan: {label}")),
        "Windows services" => (YOURS, format!("Start or stop {label}")),
        "Profiles" => (YOURS, format!("Profile: {label}")),
        _ => (YOURS, label.to_owned()),
    }
}

fn titled(act: &str, with: &Value) -> String {
    let what = act.split_once('.').map_or(act, |(_, what)| what);
    let Some(name) = with["name"].as_str() else {
        return capital(what);
    };
    match (what, with["what"].as_str()) {
        ("toggle" | "send", None) => name.to_owned(),
        ("toggle", Some(part)) => format!("{name}: {part}"),
        ("default", _) => format!("Use {name}"),
        _ => format!("{}: {name}", capital(what)),
    }
}

fn offered(config: &Config) -> Value {
    let item =
        |group: &str, name: &str, step: Step| json!({"group": group, "name": name, "step": step});
    let runs = |(group, name): (&str, String), act: &Value, with: &Value| {
        let mut run = if with.is_object() {
            with.clone()
        } else {
            json!({})
        };
        run["act"] = act.clone();
        let step = Step {
            kind: "run".to_owned(),
            label: name.clone(),
            run,
            ..Step::default()
        };
        item(group, &name, step)
    };
    let actions = SHARED.actions.get();
    let allows = |act: &str| actions.is_none_or(|actions| actions.allows(act));
    let mut all = voice::offered(config)
        .filter(|(_, _, step)| step.run["act"].as_str().is_none_or(allows))
        .map(|(group, name, step)| item(group, &name, step))
        .collect::<Vec<_>>();
    for choice in super::choices(config).as_array().into_iter().flatten() {
        let (group, label) = (choice["group"].as_str(), choice["label"].as_str());
        let act = choice["act"].as_str().unwrap_or_default();
        if act != "routine.range" && allows(act) {
            all.push(runs(
                placed(group.unwrap_or_default(), label.unwrap_or_default()),
                &choice["act"],
                &choice["with"],
            ));
        }
    }
    for (family, group) in JOINED {
        let asked = json!({"act": format!("{family}.keys")});
        let keys = actions
            .filter(|_| allows(family))
            .and_then(|actions| actions.run(&asked, &mut Held::default()).ok());
        for key in keys.iter().filter_map(Value::as_array).flatten() {
            let act = key["act"].as_str().unwrap_or_default();
            all.push(runs(
                (group, titled(act, &key["with"])),
                &key["act"],
                &key["with"],
            ));
        }
    }
    all.into()
}

pub fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let action = message["act"].as_str().unwrap_or_default();
    let wanted = || {
        let id = message["id"].as_str().or_else(|| message["name"].as_str());
        config
            .read(|settings| settings.routines.rules.clone())
            .into_iter()
            .chain(senses::rules(config))
            .find(|rule| Some(rule.id.as_str()) == id || Some(rule.name.as_str()) == id)
            .ok_or_else(|| "That rule is gone".to_owned())
    };
    let change = |edit: &mut dyn FnMut(&mut super::Kept) -> Result<String, String>| {
        super::change(config, edit)
    };
    let said = match action {
        "rules.kinds" => return Ok(json!(kinds::KINDS)),
        "rules.presets" => return Ok(json!(presets())),
        "rules.actions" => return Ok(offered(config)),
        "rules.power" => return report_power(message),
        "rules.save" => {
            let rule: Rule = serde_json::from_value(message["rule"].clone())
                .map_err(|_| "That rule is not complete".to_owned())?;
            change(&mut |kept| rules::save(kept, rule.clone()))?
        }
        "rules.remove" => {
            let rule = wanted()?;
            change(&mut |kept| {
                kept.rules.retain(|known| known.id != rule.id);
                Ok(format!("{} is removed", rule.name))
            })?
        }
        "rules.enable" => {
            let rule = wanted()?;
            let on = message["on"].as_bool().unwrap_or(!rule.on);
            change(&mut |kept| {
                kept.rules
                    .iter_mut()
                    .filter(|known| known.id == rule.id)
                    .for_each(|known| known.on = on);
                Ok(format!(
                    "{} is {}",
                    rule.name,
                    if on { "on" } else { "off" }
                ))
            })?
        }
        "rules.move" => {
            let rule = wanted()?;
            let by = message["by"].as_i64().ok_or("rules.move needs by")?;
            change(&mut |kept| {
                let at = kept
                    .rules
                    .iter()
                    .position(|known| known.id == rule.id)
                    .ok_or("That rule is gone")?;
                let to = at
                    .saturating_add_signed(by as isize)
                    .min(kept.rules.len() - 1);
                let moved = kept.rules.remove(at);
                kept.rules.insert(to, moved);
                Ok(format!("{} is moved", rule.name))
            })?
        }
        "rules.adopt" => {
            let back = message["back"] != false;
            change(&mut |kept| {
                rules::adopt(kept, &message["rules"], back)
                    .map(|added| format!("{added} page rules are now rules"))
            })?
        }
        "rules.pause" => {
            let mut engine = SHARED.engine.lock().unwrap();
            let pause = message["on"].as_bool().unwrap_or(engine.paused.is_none());
            engine.paused = pause.then(|| now_ms() + PAUSE_MS);
            drop(engine);
            if pause {
                "Rules are paused for an hour".to_owned()
            } else {
                "Rules are running".to_owned()
            }
        }
        "rules.start" | "rules.stop" | "rules.toggle" | "rules.test" => {
            let rule = wanted()?;
            let now = now_ms();
            let test = action == "rules.test";
            let event = {
                let mut engine = SHARED.engine.lock().unwrap();
                let stop = action == "rules.stop"
                    || action == "rules.toggle" && engine.holding(&rule.id).is_some();
                if stop {
                    engine.stop(&rule.id)
                } else {
                    let until = test.then(|| now + rules::TESTED);
                    engine.start(&rule, now, until)
                }
            };
            let said = match &event {
                Some(Event::Started(_)) if test => format!("Tried {}", rule.name),
                Some(Event::Started(_)) => format!("{} is on", rule.name),
                Some(Event::Ended(_)) => format!("{} is off", rule.name),
                None => format!("{} already was", rule.name),
            };
            if let Some(event) = event {
                let done = follow(&event);
                keep_history(config);
                done.map_err(|why| format!("{said}, but {why}"))?;
            }
            said
        }
        other => return Err(format!("unknown rules action {other}")),
    };
    wake();
    Ok(said.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_goes_into_what_a_rule_runs_and_a_set_value_is_taken_back() {
        let set = Step {
            kind: "run".to_owned(),
            run: json!({"act": "pushed.set", "key": "onair", "value": "{detail} on air"}),
            ..Step::default()
        };
        assert_eq!(request(&set, "Teams")["value"], "Teams on air");
        let call = Step {
            run: json!({"act": "callout.send", "id": "a"}),
            ..set.clone()
        };
        assert_eq!(request(&call, "Teams")["text"], "Teams");
        let rule = Rule {
            then: vec![set, call],
            ..Rule::default()
        };
        assert_eq!(
            undone(&rule)[0].run,
            json!({"act": "pushed.remove", "key": "onair"})
        );
        assert_eq!(undone(&rule).len(), 1);
        assert!(
            undone(&Rule {
                back: false,
                ..rule
            })
            .is_empty()
        );
    }

    #[test]
    fn offered_actions_have_a_kind_and_a_name_to_tell_them_apart() {
        let folder = std::env::temp_dir().join(format!("slate-offered-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        let offered = offered(&config);
        let all = offered.as_array().unwrap();
        let mut seen = std::collections::HashSet::new();
        for one in all {
            let (group, name) = (
                one["group"].as_str().unwrap(),
                one["name"].as_str().unwrap(),
            );
            assert!(!group.is_empty() && !name.is_empty());
            assert!(seen.insert((group, name)), "{group}: {name}");
            assert!(!one["step"]["run"].to_string().contains("\"{"), "{name}");
        }
        assert_eq!(
            all.iter()
                .find(|one| one["step"]["run"]["act"] == "audio.volume")
                .unwrap()["step"]["run"]["value"],
            50
        );
        assert_eq!(titled("obs.scene", &json!({"name": "Desk"})), "Scene: Desk");
        assert_eq!(
            titled("device.default", &json!({"name": "Headset"})),
            "Use Headset"
        );
        assert_eq!(placed("Screen profiles", "Desk").1, "Screens: Desk");
        drop(config);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_what_a_rule_that_is_on_waits_for_is_collected() {
        let rule = |kind: &str, on: bool| Rule {
            on,
            when: Some(Condition {
                kind: kind.to_owned(),
                ..Condition::default()
            }),
            ..Rule::default()
        };
        let rules = [
            rule("mail", true),
            rule("cpu", false),
            rule("agent", true),
            rule("home", true),
        ];
        let wanted = wanted(&leaves(&rules));
        assert_eq!(wanted["mail"], 300_000);
        assert!(wanted.contains_key("sessions"));
        for quiet in ["stats", "approvals", "home"] {
            assert!(!wanted.contains_key(quiet), "{quiet}");
        }
    }
}
