use super::rules::{self, Condition, Engine, Event, Rule, Step};
use super::world::{self, World};
use crate::actions::Actions;
use crate::config::Config;
use crate::hub::Hub;
use crate::input::Held;
use crate::server::now_ms;
use crate::tray;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::channel;
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock};
use std::time::Duration;

const PAUSE_MS: u64 = 3_600_000;

#[derive(Default)]
struct Shared {
    engine: Mutex<Engine>,
    changed: Condvar,
    actions: OnceLock<Arc<Actions>>,
}

static SHARED: LazyLock<Shared> = LazyLock::new(Shared::default);

#[derive(Default)]
struct Probes {
    running: Vec<String>,
    offline: bool,
    ticks: u64,
    fresh: u64,
}

fn perform(steps: &[Step]) -> Result<(), String> {
    let mut failed = Vec::new();
    for step in steps {
        match step.kind.as_str() {
            "notify" => tray::tell(&step.text),
            "run" => {
                let Some(actions) = SHARED.actions.get() else {
                    continue;
                };
                let mut held = Held::default();
                if let Err(why) = actions.run(&step.run, &mut held) {
                    failed.push(why);
                }
                held.release();
            }
            _ => {}
        }
    }
    failed
        .is_empty()
        .then_some(())
        .ok_or_else(|| failed.join(". "))
}

fn follow(event: &Event) -> Result<(), String> {
    match event {
        Event::Started(rule) => perform(&rule.then),
        Event::Ended(rule) => perform(&rule.after),
    }
}

fn report(event: &Event) {
    let (Event::Started(rule) | Event::Ended(rule)) = event;
    if let Err(why) = follow(event) {
        crate::log::write(&format!("rule {}: {why}", rule.name));
        tray::tell(&format!("{}: {why}", rule.name));
    }
}

fn used(rules: &[Rule]) -> HashSet<String> {
    let mut used = HashSet::new();
    for condition in rules
        .iter()
        .filter(|rule| rule.on)
        .filter_map(|rule| rule.when.as_ref())
    {
        condition.each(&mut |one: &Condition| {
            used.insert(one.kind.clone());
        });
    }
    used
}

fn wanted(used: &HashSet<String>) -> Map<String, Value> {
    let mut wanted = Map::new();
    for id in used {
        let Some(topic) = rules::kind(id).map(|kind| kind.topic) else {
            continue;
        };
        if topic.is_empty() || topic == "pc" {
            continue;
        }
        let pace = match topic {
            "front" => 1_000,
            "calendar" => 300_000,
            "github" => 60_000,
            "batteries" => 60_000,
            _ => 3_000,
        };
        wanted.insert(topic.to_owned(), pace.into());
        if id == "cputemp" {
            wanted.insert("stats".to_owned(), pace.into());
        }
    }
    wanted
}

fn gather(hub: &Hub, config: &Config, used: &HashSet<String>, probes: &mut Probes) -> World {
    let has = |kind: &str| used.contains(kind);
    let clock = world::clock();
    let idle = world::idle_seconds();
    if has("running") && probes.ticks.is_multiple_of(5) {
        probes.running = world::programs();
    }
    if has("offline") && probes.ticks.is_multiple_of(10) {
        probes.offline = world::offline();
    }
    probes.ticks += 1;
    let mut topics = HashMap::new();
    for topic in used
        .iter()
        .filter_map(|id| rules::kind(id))
        .map(|kind| kind.topic)
        .chain(["pc", "stats"])
        .filter(|topic| !topic.is_empty())
    {
        if let Some(state) = hub.last(topic) {
            topics.insert(topic, state);
        }
    }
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
    World {
        topics,
        now,
        minute: clock.minute,
        weekday: clock.weekday,
        idle,
        plugged,
        level,
        offline: probes.offline,
        running: probes.running.clone(),
        new_day: now < probes.fresh,
    }
}

pub fn wake() {
    SHARED.changed.notify_all();
}

pub fn run(hub: &Arc<Hub>, config: &Arc<Config>, actions: Arc<Actions>) -> ! {
    let _ = SHARED.actions.set(actions);
    let listener = hub.join(String::new(), String::new(), channel().0);
    let mut watching = Map::new();
    let mut probes = Probes::default();
    loop {
        let saved = if config.allows("rules") {
            config.read(|settings| settings.routines.rules.clone())
        } else {
            Vec::new()
        };
        let used = used(&saved);
        let wanted = wanted(&used);
        if wanted != watching {
            watching = wanted;
            hub.watch(listener, &Value::Object(watching.clone()));
        }
        let world = gather(hub, config, &used, &mut probes);
        let events = {
            let mut engine = SHARED.engine.lock().unwrap();
            engine.step(&saved, &world, world.now)
        };
        events.iter().for_each(report);
        let engine = SHARED.engine.lock().unwrap();
        hub.publish("rules", &rules::state(config, &engine));
        let timed = saved.iter().any(|rule| rule.on && rule.when.is_some()) || engine.busy();
        if timed {
            drop(SHARED.changed.wait_timeout(engine, Duration::from_secs(1)));
        } else {
            drop(SHARED.changed.wait(engine));
        }
    }
}

pub fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let action = message["act"].as_str().unwrap_or_default();
    let wanted = || {
        let id = message["id"].as_str().or_else(|| message["name"].as_str());
        config
            .read(|settings| {
                settings
                    .routines
                    .rules
                    .iter()
                    .find(|rule| Some(rule.id.as_str()) == id || Some(rule.name.as_str()) == id)
                    .cloned()
            })
            .ok_or_else(|| "That rule is gone".to_owned())
    };
    let change = |edit: &mut dyn FnMut(&mut super::Kept) -> Result<String, String>| {
        super::change(config, edit)
    };
    let said = match action {
        "rules.kinds" => return Ok(json!(rules::KINDS)),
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
            let event = {
                let mut engine = SHARED.engine.lock().unwrap();
                let stop = action == "rules.stop"
                    || action == "rules.toggle" && engine.holding(&rule.id).is_some();
                if stop {
                    engine.stop(&rule.id)
                } else {
                    let until = (action == "rules.test").then(|| now + rules::TESTED);
                    engine.start(&rule, now, until)
                }
            };
            let said = match &event {
                Some(Event::Started(_)) => format!("{} is on", rule.name),
                Some(Event::Ended(_)) => format!("{} is off", rule.name),
                None => format!("{} already was", rule.name),
            };
            if let Some(event) = event {
                follow(&event).map_err(|why| format!("{said}, but {why}"))?;
            }
            said
        }
        other => return Err(format!("unknown rules action {other}")),
    };
    wake();
    Ok(said.into())
}
