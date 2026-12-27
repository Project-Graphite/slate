mod automations;
mod doing;
mod leaving;
mod paper;
mod presence;
mod record;
mod signs;

use crate::actions::Actions;
use crate::collect::routines::{self, Condition, Rule, Step};
use crate::config::Config;
use crate::hub::Hub;
use crate::icons;
use crate::mods::{DEVICES, Health, Mod};
use crate::overlay::{self, Tone};
use crate::registry::Registry;
use crate::server::now_ms;
use automations::{Automation, Chosen, PREFIX, automations, knocked};
use doing::Doing;
use leaving::{Leaving, Left, Signs, Watch};
use presence::{Desk, Found, Presence};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use signs::{CAMERA, LOOKING_AT, SENSORS, SIGHT, SIGNS, awaited, here, sensors, title, unknown};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

pub use signs::{names, sign};

const STALE: u64 = 25_000;
const HEARD: u64 = 2_000;
const LOOKING: u64 = 300_000;
const OPEN: u64 = 30_000;
const REMEMBERED: usize = 30;
const DESK: &str = "desk.json";
const RECORD: &str = "sensed";
const SEEN: &str = "seen.txt";
const USED: u64 = 3;
const TOUCHED: u64 = 12_000;
const LINGER: u64 = 4_000;
const REPORTED: u64 = 8_000;
const ROUNDED: u64 = 10_000;
const LOOK: &str = "look";
const ABSENT: &str = "No device is sensing. Open Slate on one";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    on: BTreeSet<String>,
    tuned: BTreeMap<String, u8>,
    chosen: Chosen,
    record: Option<bool>,
    leaving: Leaving,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Report {
    states: BTreeSet<String>,
    present: Option<bool>,
    touched: Option<u64>,
    left: Option<u64>,
    unseen: bool,
    knows: bool,
    watching: BTreeSet<String>,
    missing: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Signal {
    pub name: String,
    pub at: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Now {
    pub found: Found,
    pub states: BTreeSet<String>,
    pub signals: Vec<Signal>,
}

#[derive(Default)]
struct Room {
    reports: HashMap<String, (u64, Report)>,
    heard: VecDeque<Signal>,
    presence: Presence,
    now: Now,
    looking: (u64, BTreeSet<String>),
    open: u64,
    desk: Option<Desk>,
    used: u64,
    stayed: u64,
    until: u64,
}

#[derive(Default)]
struct Shared {
    doing: Mutex<Doing>,
    room: Mutex<Room>,
    noted: Mutex<Value>,
    watch: Mutex<Watch>,
}

static SHARED: LazyLock<Shared> = LazyLock::new(Shared::default);

static MOD: Mod = Mod::new(
    DEVICES,
    "senses",
    "Senses",
    "What a device sees and feels starts things on the PC",
    icons::SPARKLE,
    &["senses", "sensing", leaving::TOPIC],
    &["senses"],
)
.checked(health)
.off_at_first();

impl Now {
    pub fn heard(&self, wanted: &str) -> impl Iterator<Item = &Signal> {
        self.signals
            .iter()
            .filter(move |signal| names(wanted).any(|name| name == signal.name))
    }
}

impl Room {
    fn fresh(&self, now: u64) -> impl Iterator<Item = &Report> {
        self.reports
            .values()
            .filter(move |(at, _)| now.saturating_sub(*at) < STALE)
            .map(|(_, report)| report)
    }

    fn looked(&self, now: u64) -> BTreeSet<String> {
        if now < self.looking.0 {
            self.looking.1.clone()
        } else {
            BTreeSet::new()
        }
    }

    fn camera(&self, now: u64) -> Option<bool> {
        self.fresh(now).filter_map(|report| report.present).max()
    }

    fn touched(&self) -> u64 {
        self.reports
            .values()
            .filter_map(|(at, report)| Some(at.saturating_sub(report.touched?)))
            .max()
            .unwrap_or_default()
    }

    fn signs(&self, now: u64, used: u64) -> Signs {
        let seen = self.camera(now) == Some(true);
        Signs {
            used: used.max(self.touched()).max(self.stayed),
            left: self
                .reports
                .values()
                .filter(|(at, _)| !seen && now.saturating_sub(*at) < REPORTED)
                .filter_map(|(at, report)| {
                    Some(Left {
                        since: at.saturating_sub(report.left?),
                        unseen: report.unseen,
                    })
                })
                .max_by_key(|left| left.since),
            seen,
            busy: false,
        }
    }

    fn opens(&mut self, now: u64, quiet: u64) -> bool {
        if now.saturating_sub(self.used) >= quiet {
            self.until = now + LINGER;
        }
        now < self.until
    }

    fn step(&mut self, now: u64, idle: u64) -> Now {
        let camera = self.camera(now);
        let used = now.saturating_sub(idle * 1_000).max(self.touched());
        self.used = used;
        self.now.found = self.presence.step(now, camera, used);
        self.now.states = self
            .fresh(now)
            .flat_map(|report| report.states.clone())
            .collect();
        self.now.signals = self
            .heard
            .iter()
            .filter(|signal| now.saturating_sub(signal.at) <= HEARD)
            .cloned()
            .collect();
        self.now.clone()
    }

    fn hear(&mut self, name: &str, at: u64) {
        self.heard.truncate(REMEMBERED - 1);
        self.heard.push_front(Signal {
            name: name.to_owned(),
            at,
        });
    }
}

fn all(config: &Config) -> Vec<Automation> {
    automations(&Chosen::new(), &config.personal())
}

fn known(config: &Config, id: &str) -> Result<Automation, String> {
    all(config)
        .into_iter()
        .find(|one| one.id == id)
        .ok_or_else(|| "That automation is gone".to_owned())
}

pub fn rules(config: &Config) -> Vec<Rule> {
    if !config.allows(MOD.id) {
        return Vec::new();
    }
    let (on, all) = config.read(|settings| {
        (
            settings.senses.on.clone(),
            automations(&settings.senses.chosen, &config.personal()),
        )
    });
    all.into_iter()
        .map(|one| Rule {
            on: on.contains(one.id),
            ..one.rule
        })
        .collect()
}

pub fn owns(id: &str) -> bool {
    id.starts_with(PREFIX)
}

pub fn recording(config: &Config) -> bool {
    config.allows(MOD.id) && config.read(|settings| settings.senses.record) == Some(true)
}

pub fn busy(config: &Config, now: u64) -> bool {
    let room = SHARED.room.lock().unwrap();
    let closing = now < room.until && now.saturating_sub(room.used) < LINGER;
    now < room.open || now < room.looking.0 || closing || recording(config)
}

pub fn reads(config: &Config, rules: &[Rule]) -> BTreeSet<&'static str> {
    let open = config.allows(MOD.id) && now_ms() < SHARED.room.lock().unwrap().open;
    rules
        .iter()
        .filter(|rule| rule.on || open)
        .flat_map(|rule| rule.then.iter().chain(&rule.after))
        .flat_map(|step| doing::reads(step.run["act"].as_str().unwrap_or_default()))
        .chain(
            recording(config)
                .then_some(["audio", "front", "games", "media"].iter())
                .into_iter()
                .flatten(),
        )
        .chain(SHARED.watch.lock().unwrap().reads())
        .copied()
        .collect()
}

pub fn wanted(config: &Config, leaves: &[&Condition], now: u64) -> Value {
    let allowed = config.allows(MOD.id);
    let kept = config.read(|settings| settings.senses.clone());
    let leaving = allowed && kept.leaving.on;
    let recording = recording(config);
    let away = SHARED.watch.lock().unwrap().away();
    let mut room = SHARED.room.lock().unwrap();
    let looked = room.looked(now);
    let sensors = leaves
        .iter()
        .flat_map(|leaf| sensors(leaf))
        .chain(leaving.then_some(CAMERA))
        .chain(
            SENSORS
                .iter()
                .map(|(id, _)| *id)
                .filter(|id| *id != SIGHT && recording),
        )
        .filter(|_| allowed)
        .map(str::to_owned)
        .chain(looked.iter().cloned())
        .collect::<BTreeSet<_>>();
    let told = SIGNS
        .iter()
        .filter(|sign| recording || looked.contains(sign.sensor) || awaited(leaves, sign.name))
        .map(|sign| sign.name)
        .collect::<BTreeSet<_>>();
    let glance = kept.on.contains(LOOK)
        && !recording
        && !looked.contains(CAMERA)
        && leaves
            .iter()
            .filter(|leaf| awaited(&[**leaf], LOOKING_AT))
            .count()
            == 1;
    let quiet = [
        leaving.then(|| kept.leaving.quiet()),
        leaves.iter().any(|leaf| here(leaf)).then_some(TOUCHED),
    ];
    let open = quiet
        .into_iter()
        .flatten()
        .min()
        .is_some_and(|quiet| room.opens(now, quiet));
    json!({
        "wants": sensors,
        "signs": told,
        "glance": glance,
        "leaving": leaving,
        "open": open
            || told.contains(LOOKING_AT) && !glance
            || sensors.contains(SIGHT),
        "used": if open && !away { room.used - room.used % ROUNDED } else { 0 },
        "tuned": kept.tuned,
        "record": recording,
    })
}

fn unseeing() -> Option<String> {
    let room = SHARED.room.lock().unwrap();
    let reports = room.fresh(now_ms()).collect::<Vec<_>>();
    if reports
        .iter()
        .any(|report| report.knows && report.watching.contains(CAMERA))
    {
        return None;
    }
    if reports
        .iter()
        .any(|report| report.watching.contains(CAMERA))
    {
        return Some("The camera has not seen you yet. Turn it to your seat".to_owned());
    }
    reports
        .iter()
        .find_map(|report| report.missing.get(CAMERA).cloned())
        .or_else(|| Some(ABSENT.to_owned()))
}

pub fn now(config: &Config, now: u64, idle: u64, day: u32) -> Now {
    let mut room = SHARED.room.lock().unwrap();
    if let Some(desk) = &mut room.desk
        && let Err(error) = desk.keep(day, now, &config.folder().join(DESK))
    {
        crate::log::write(&error);
    }
    if !config.allows(MOD.id) {
        return room.step(now, idle);
    }
    let seen = config.folder().join(SEEN);
    room.presence.recall(&seen);
    room.presence.pause = config.read(|settings| {
        let seconds = settings.senses.chosen.get("break")?.get("pause")?;
        Some(seconds.parse::<u64>().ok()? * 1_000)
    });
    let found = room.step(now, idle);
    if let Err(error) = room.presence.remember(&seen) {
        crate::log::write(&error);
    }
    found
}

pub fn note(hub: &Hub, config: &Config, now: &Now, idle: u64) {
    let mut noted = SHARED.noted.lock().unwrap();
    if !recording(config) {
        *noted = Value::Null;
        return;
    }
    let last = |topic: &str| hub.last(topic).unwrap_or_default();
    let mut seen = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "tuned": config.read(|settings| settings.senses.tuned.clone()),
        "used": idle < USED,
        "here": now.found.here,
        "states": now.states,
        "heard": now.signals,
        "held": all(config)
            .iter()
            .filter(|one| routines::track(&one.rule.id).0)
            .map(|one| one.id)
            .collect::<Vec<_>>(),
        "locked": last("pc")["locked"],
        "playing": last("media")["playing"],
        "volume": last("audio")["output"]["volume"],
        "full": last("front")["full"],
        "game": last("games")["running"]["name"].is_string(),
    });
    if *noted == seen {
        return;
    }
    noted.clone_from(&seen);
    seen["at"] = now_ms().into();
    if let Err(error) = record::add(
        &config.folder().join(RECORD),
        "pc.jsonl",
        format!("{seen}\n").as_bytes(),
    ) {
        crate::log::write(&error);
    }
}

pub fn missing(leaves: &[&Condition]) -> Option<String> {
    if let Some(why) = leaves.iter().find_map(|leaf| unknown(leaf)) {
        return Some(why);
    }
    let needed = leaves
        .iter()
        .flat_map(|leaf| sensors(leaf))
        .collect::<BTreeSet<_>>();
    if needed.is_empty() {
        return None;
    }
    let room = SHARED.room.lock().unwrap();
    let reports = room.fresh(now_ms()).collect::<Vec<_>>();
    if reports.is_empty() {
        return Some(ABSENT.to_owned());
    }
    needed
        .into_iter()
        .filter(|sensor| {
            !reports
                .iter()
                .any(|report| report.watching.contains(*sensor))
        })
        .find_map(|sensor| {
            reports
                .iter()
                .find_map(|report| report.missing.get(sensor).cloned())
        })
}

fn state(hub: &Hub, config: &Config, allowed: fn(&[Step]) -> bool) -> Value {
    let kept = config.read(|settings| settings.senses.clone());
    let personal = config.personal();
    let leaving = leaving::state(&kept.leaving, &personal, allowed, unseeing());
    let shown = automations(&kept.chosen, &personal)
        .iter()
        .filter(|one| {
            kept.on.contains(one.id)
                || allowed(&one.rule.then)
                || one.settings.iter().any(|setting| setting.id == "does")
        })
        .map(|one| {
            let mut leaves = Vec::new();
            if let Some(condition) = &one.rule.when {
                condition.each(&mut |leaf| leaves.push(leaf));
            }
            let needs = leaves
                .iter()
                .flat_map(|leaf| sensors(leaf))
                .collect::<BTreeSet<_>>();
            let on = kept.on.contains(one.id);
            let (held, ran) = routines::track(&one.rule.id);
            json!({
                "id": one.id,
                "group": one.group,
                "name": one.rule.name,
                "about": one.about,
                "says": one.rule.says(),
                "settings": one.settings.iter().map(|setting| json!({
                    "id": setting.id,
                    "title": setting.title,
                    "value": setting.value,
                    "choices": setting
                        .choices
                        .iter()
                        .filter(|(value, _)| setting.id != "does" || *value == setting.value || allowed(&knocked(value, &personal)))
                        .map(|(value, title)| json!({"value": value, "title": title}))
                        .collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
                "needs": needs,
                "covered": leaving::covers(one.id, &personal),
                "on": on,
                "held": held,
                "ran": ran,
                "blocked": on.then(|| routines::trouble(&one.rule)),
            })
        })
        .collect::<Vec<_>>();
    let now = now_ms();
    let mut room = SHARED.room.lock().unwrap();
    let days = room
        .desk
        .get_or_insert_with(|| Desk::open(&config.folder().join(DESK)))
        .counted(now)
        .iter()
        .rev()
        .take(14)
        .map(|(day, known)| json!({"day": day, "seconds": known.seconds, "stands": known.stands}))
        .collect::<Vec<_>>();
    json!({
        "leaving": leaving,
        "automations": shown,
        "sensors": SENSORS
            .iter()
            .map(|(id, title)| json!({"id": id, "title": title, "tuned": kept.tuned.get(*id).unwrap_or(&3)}))
            .collect::<Vec<_>>(),
        "heard": room
            .heard
            .iter()
            .map(|signal| json!({
                "title": sign(&signal.name).map(|sign| sign.title),
                "at": signal.at,
            }))
            .collect::<Vec<_>>(),
        "now": {
            "here": room.now.found.here,
            "gone": room.now.found.gone,
            "seated": room.now.found.seated,
            "states": room.now.states.iter().filter_map(|name| title(name)).collect::<Vec<_>>(),
        },
        "looking": room.looked(now),
        "devices": hub
            .present()
            .into_iter()
            .map(|(id, name)| {
                let report = room
                    .reports
                    .get(&id)
                    .filter(|(at, _)| now.saturating_sub(*at) < STALE)
                    .map(|(_, report)| report.clone())
                    .unwrap_or_default();
                json!({"id": id, "name": name, "watching": report.watching, "missing": report.missing})
            })
            .collect::<Vec<_>>(),
        "desk": days,
        "record": kept.record,
        "recorded": record::size(&config.folder().join(RECORD)),
    })
}

fn change(config: &Config, edit: impl FnOnce(&mut Kept)) -> Result<(), String> {
    config
        .update(|settings| edit(&mut settings.senses))
        .map_err(|error| format!("The settings were not saved: {error}"))?;
    leaving::wake();
    routines::wake_rules();
    Ok(())
}

fn look(message: &Value) -> Result<Value, String> {
    let wanted = message["sensors"]
        .as_array()
        .ok_or("senses.look needs sensors")?
        .iter()
        .filter_map(Value::as_str)
        .filter(|sensor| SENSORS.iter().any(|(id, _)| id == sensor))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    SHARED.room.lock().unwrap().looking = (now_ms() + LOOKING, wanted);
    routines::wake_rules();
    Ok(Value::Null)
}

fn decoded(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut held, mut bits) = (0u32, 0);
    for byte in text {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' | b',' => 63,
            b'=' => break,
            _ => continue,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    out
}

fn bytes(message: &Value, key: &str) -> Result<Vec<u8>, String> {
    let bytes = decoded(message[key].as_str().unwrap_or_default().as_bytes());
    if bytes.is_empty() {
        return Err("The device sent nothing".to_owned());
    }
    Ok(bytes)
}

fn act(hub: &Hub, config: &Config, message: &Value) -> Result<Value, String> {
    let text = |key: &str| message[key].as_str().unwrap_or_default();
    match message["act"].as_str().unwrap_or_default() {
        "senses.state" => {
            let opened = {
                let now = now_ms();
                let mut room = SHARED.room.lock().unwrap();
                let opened = room.open < now;
                room.open = now + OPEN;
                opened
            };
            if opened {
                routines::wake_rules();
            }
            Ok(state(hub, config, routines::allowed))
        }
        "senses.enable" => {
            let one = known(config, text("id"))?;
            let on = message["on"]
                .as_bool()
                .unwrap_or_else(|| !config.read(|settings| settings.senses.on.contains(one.id)));
            change(config, |kept| {
                if on {
                    kept.on.insert(one.id.to_owned());
                } else {
                    kept.on.remove(one.id);
                }
            })?;
            Ok(format!("{} is {}", one.rule.name, if on { "on" } else { "off" }).into())
        }
        "senses.set" => {
            let one = known(config, text("id"))?;
            let setting = one
                .settings
                .iter()
                .find(|setting| setting.id == text("setting"))
                .ok_or("That automation has no such setting")?;
            let (value, title) = setting
                .choices
                .iter()
                .find(|(value, _)| value == text("value"))
                .ok_or("That is not one of the choices")?;
            change(config, |kept| {
                kept.chosen
                    .entry(one.id.to_owned())
                    .or_default()
                    .insert(setting.id.to_owned(), value.clone());
            })?;
            Ok(format!("{}: {title}", one.rule.name).into())
        }
        "senses.try" => routines::attempt(config, &known(config, text("id"))?.rule.id),
        "senses.leaving" => {
            let mut leaving = config.read(|settings| settings.senses.leaving.clone());
            leaving.change(message, &leaving::ids(&config.personal()))?;
            change(config, |kept| kept.leaving = leaving)?;
            Ok(Value::Null)
        }
        "senses.rehearse" => {
            if hub.present().is_empty() {
                return Err("Open Slate on a device to see it there".to_owned());
            }
            SHARED.watch.lock().unwrap().rehearse(now_ms())?;
            Ok("Look at your device. Nothing is really done".into())
        }
        "senses.stay" => {
            SHARED.room.lock().unwrap().stayed = now_ms();
            SHARED.watch.lock().unwrap().stay();
            Ok(Value::Null)
        }
        "senses.none" => {
            change(config, |kept| {
                kept.on.clear();
                kept.leaving.on = false;
            })?;
            Ok("Every automation is off".into())
        }
        "senses.tune" => {
            let sensor = text("sensor");
            let value = message["value"]
                .as_u64()
                .filter(|value| (1..=5).contains(value))
                .ok_or("The sensitivity goes from 1 to 5")? as u8;
            if !SENSORS.iter().any(|(id, _)| *id == sensor) {
                return Err("There is no such sensor".to_owned());
            }
            change(config, |kept| {
                kept.tuned.insert(sensor.to_owned(), value);
            })?;
            Ok(Value::Null)
        }
        "senses.look" => look(message),
        "senses.record" => {
            if config.read(|settings| settings.senses.record.is_none()) {
                return Err("This PC does not record what the sensors read".to_owned());
            }
            let on = message["on"] == true;
            change(config, |kept| kept.record = Some(on))?;
            Ok(if on {
                "What the sensors read is kept on the PC"
            } else {
                "What the sensors read is no longer kept"
            }
            .into())
        }
        "senses.recorded" => {
            let device = message["client"]
                .as_u64()
                .and_then(|client| hub.who(client))
                .filter(|_| recording(config))
                .ok_or("Nothing is being recorded")?;
            record::add(
                &config.folder().join(RECORD),
                &format!("{device}.jsonl.gz"),
                &bytes(message, "lines")?,
            )?;
            Ok(Value::Null)
        }
        "senses.forget" => {
            record::forget(&config.folder().join(RECORD))?;
            Ok("The record is deleted".into())
        }
        "senses.report" => {
            let device = message["client"]
                .as_u64()
                .and_then(|client| hub.who(client))
                .ok_or("Only a device can report what it senses")?;
            let report = serde_json::from_value::<Report>(message.clone())
                .map_err(|_| "That report is not complete".to_owned())?;
            let news = {
                let mut room = SHARED.room.lock().unwrap();
                let before = room.reports.insert(device, (now_ms(), report.clone()));
                before.is_none_or(|(_, before)| {
                    before.states != report.states || before.present != report.present
                })
            };
            if news {
                leaving::wake();
                routines::wake_rules();
            }
            Ok(Value::Null)
        }
        "senses.heard" => {
            let name = text("name");
            sign(name)
                .filter(|sign| !sign.lasting)
                .ok_or_else(|| format!("“{name}” is not something a device notices"))?;
            SHARED.room.lock().unwrap().hear(name, now_ms());
            routines::wake_rules();
            Ok(Value::Null)
        }
        "senses.frame" => {
            let why = text("why");
            let said = paper::keep(&bytes(message, "jpeg")?, why, text("series"))?;
            if !why.is_empty() {
                overlay::tell(Tone::News, said.as_str().unwrap_or_default());
            }
            Ok(said)
        }
        "senses.scan" => paper::scan(&bytes(message, "jpeg")?, text("into"), text("language")),
        "senses.desk" => {
            let path = config.folder().join(DESK);
            let mut room = SHARED.room.lock().unwrap();
            let desk = room.desk.get_or_insert_with(|| Desk::open(&path));
            if message["on"] == false {
                desk.stand(now_ms(), &path)?;
            } else {
                desk.sit(routines::clock().day, now_ms());
            }
            Ok(Value::Null)
        }
        other => doing::act(hub, message)
            .unwrap_or_else(|| Err(format!("unknown senses action {other}"))),
    }
}

fn health(actions: &Actions) -> Health {
    match rules(actions.config())
        .iter()
        .filter(|rule| rule.on)
        .count()
        + usize::from(leaving::watches(actions.config()))
    {
        0 if recording(actions.config()) => {
            Health::Ready("What the sensors read is kept".to_owned())
        }
        0 => Health::Setup("Nothing is switched on yet".to_owned()),
        1 => Health::Ready("1 automation is on".to_owned()),
        count => Health::Ready(format!("{count} automations are on")),
    }
}

pub fn register(registry: &mut Registry) {
    registry.integration(&MOD);
    registry.hub.know("sensing");
    registry.hub.know(leaving::TOPIC);
    registry.switched(MOD.id, |_| leaving::wake());
    let config = registry.config.clone();
    registry.always(leaving::TOPIC, move |hub| leaving::run(&hub, &config));
    let (hub, config) = (registry.hub.clone(), registry.config.clone());
    registry.family("senses", &["senses"], move |message| {
        act(&hub, &config, message)
    });
    let config: Arc<Config> = registry.config.clone();
    registry.topic("senses", move |hub| {
        let shown = hub.clone();
        hub.collect("senses", Duration::from_secs(1), move || {
            Some(state(&shown, &config, routines::allowed))
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::personal::tests::helper;

    #[test]
    fn what_a_switched_off_mod_does_is_not_offered() {
        let (folder, config) = helper("senses");
        let without_lights = |steps: &[Step]| {
            !steps.iter().any(|step| {
                step.run["act"]
                    .as_str()
                    .is_some_and(|act| act.ends_with(".lights"))
            })
        };
        let shown = |allowed: fn(&[Step]) -> bool| {
            let state = state(&Hub::default(), &config, allowed);
            let shown = state["automations"].as_array().unwrap();
            let lights = shown
                .iter()
                .filter(|one| one["id"] == "helper.lights")
                .count();
            let knocks = shown
                .iter()
                .flat_map(|one| one["settings"].as_array().unwrap())
                .filter(|setting| setting["id"] == "does")
                .flat_map(|setting| setting["choices"].as_array().unwrap())
                .filter(|choice| choice["value"] == "helper.lights")
                .count();
            (shown.len(), lights, knocks)
        };
        let (every, lights, knocks) = shown(|_| true);
        assert_eq!((lights, knocks), (1, 2));
        assert_eq!(shown(without_lights), (every - 1, 0, 0));
        config
            .update(|settings| {
                settings.senses.on.insert("helper.lights".to_owned());
                let does = BTreeMap::from([("does".to_owned(), "helper.lights".to_owned())]);
                settings.senses.chosen.insert("knock-two".to_owned(), does);
            })
            .unwrap();
        assert_eq!(shown(without_lights), (every, 1, 1));
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn report(states: &[&str], present: Option<bool>, touched: Option<u64>) -> Report {
        Report {
            states: states.iter().map(|state| (*state).to_owned()).collect(),
            present,
            touched,
            ..Report::default()
        }
    }

    #[test]
    fn an_old_report_counts_for_nothing() {
        let mut room = Room::default();
        room.reports.insert(
            "a".to_owned(),
            (100_000, report(&["held"], Some(true), None)),
        );
        let now = room.step(101_000, 600);
        assert_eq!(now.found.here, Some(true));
        assert!(now.states.contains("held"));
        let later = room.step(101_000 + STALE, 700);
        assert!(later.states.is_empty());
        assert_eq!(later.found.here, None);
    }

    #[test]
    fn a_touch_on_the_device_counts_as_being_there() {
        let mut room = Room::default();
        room.step(1_000, 0);
        let mut told = |now: u64, touched: Option<u64>| {
            room.reports
                .insert("a".to_owned(), (now, report(&[], Some(false), touched)));
            room.step(now, now / 1_000).found
        };
        assert_eq!(told(200_000, None).here, Some(false));
        assert_eq!(told(205_000, Some(2_000)).here, Some(true));
        let later = told(300_000, Some(97_000));
        assert_eq!((later.here, later.gone), (Some(false), 97));
    }

    #[test]
    fn somebody_left_only_where_no_camera_sees_anybody() {
        let mut room = Room::default();
        let mut told = |device: &str, present: Option<bool>, left: Option<u64>| {
            let report = Report {
                left,
                ..report(&[], present, None)
            };
            room.reports.insert(device.to_owned(), (100_000, report));
            room.signs(103_000, 90_000)
        };
        assert_eq!(told("phone", None, None).left, None);
        let left = Left {
            since: 95_000,
            unseen: false,
        };
        let signs = told("tablet", Some(false), Some(5_000));
        assert_eq!((signs.left, signs.used), (Some(left), 90_000));
        let signs = told("phone", Some(true), None);
        assert_eq!((signs.left, signs.seen), (None, true));
        told("phone", None, None);
        assert_eq!(room.signs(100_000 + REPORTED, 90_000).left, None);
        room.stayed = 101_000;
        assert_eq!(room.signs(103_000, 90_000).used, 101_000);
    }

    #[test]
    fn the_camera_opens_when_nobody_types_and_closes_soon_after() {
        let mut room = Room::default();
        let mut opens = |now: u64, used: u64| {
            room.used = used;
            room.opens(now, 10_000)
        };
        assert!(!opens(100_000, 99_000));
        assert!(!opens(108_000, 99_000));
        assert!(opens(109_000, 99_000));
        assert!(opens(500_000, 99_000));
        assert!(opens(503_000, 502_000));
        assert!(!opens(504_000, 504_000));
        room.used = 600_000;
        assert!(room.opens(600_000, 0));
    }

    #[test]
    fn a_signal_is_heard_once_and_then_only_remembered() {
        let mut room = Room::default();
        for at in 0..40 {
            room.hear("moved", 1_000 + at);
        }
        room.hear("double knock", 5_000);
        let now = room.step(5_500, 0);
        assert_eq!(now.heard("double knock|triple knock").count(), 1);
        assert_eq!(now.heard("moved").count(), 0);
        assert_eq!(room.heard.len(), REMEMBERED);
        assert_eq!(room.heard[0].name, "double knock");
        assert!(room.step(9_000, 0).signals.is_empty());
    }
}
