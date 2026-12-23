mod automations;
mod doing;
mod paper;
mod presence;
mod signs;
mod voice;

use crate::actions::Actions;
use crate::collect::people::mime;
use crate::collect::routines::{self, Condition, Rule};
use crate::config::Config;
use crate::hub::Hub;
use crate::icons;
use crate::mods::{DEVICES, Health, Mod};
use crate::overlay::{self, Tone};
use crate::registry::Registry;
use crate::server::now_ms;
use automations::{Automation, PREFIX, automations};
use doing::Doing;
use presence::{Desk, Found, Presence};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use signs::{SENSORS, sensors, unknown};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::Duration;

pub use signs::{names, sign};

const STALE: u64 = 25_000;
const HEARD: u64 = 2_000;
const LOOKING: u64 = 300_000;
const OPEN: u64 = 30_000;
const REMEMBERED: usize = 30;
const LIGHT_STEP: i64 = 10;
const DESK: &str = "desk.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    on: BTreeSet<String>,
    tuned: BTreeMap<String, u8>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Report {
    states: BTreeSet<String>,
    lux: Option<f64>,
    noise: Option<f64>,
    present: Option<bool>,
    watching: BTreeSet<String>,
    missing: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Signal {
    pub name: String,
    pub detail: String,
    pub at: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Now {
    pub found: Found,
    pub states: BTreeSet<String>,
    pub lux: Option<f64>,
    pub shifted: u64,
    pub noise: Option<f64>,
    pub signals: Vec<Signal>,
}

#[derive(Default)]
struct Room {
    reports: HashMap<String, (u64, Report)>,
    heard: VecDeque<Signal>,
    presence: Presence,
    now: Now,
    level: Option<i64>,
    looking: (u64, BTreeSet<String>),
    open: u64,
    desk: Option<Desk>,
}

#[derive(Default)]
struct Shared {
    doing: Mutex<Doing>,
    room: Mutex<Room>,
}

static SHARED: LazyLock<Shared> = LazyLock::new(Shared::default);
static ALL: LazyLock<Vec<Automation>> = LazyLock::new(automations);

static MOD: Mod = Mod::new(
    DEVICES,
    "senses",
    "Senses",
    "What a device sees, hears and feels starts things on the PC",
    icons::SPARKLE,
    &["senses", "sensing"],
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

    fn step(&mut self, now: u64, idle: u64) -> Now {
        let camera = self.camera(now);
        self.now.found = self.presence.step(now, camera, idle);
        self.now.states = self
            .fresh(now)
            .flat_map(|report| report.states.clone())
            .collect();
        let hidden = |report: &&Report| {
            !["face down", "closed"]
                .iter()
                .any(|state| report.states.contains(*state))
        };
        let brightest = |read: fn(&Report) -> Option<f64>| {
            self.fresh(now)
                .filter(hidden)
                .filter_map(read)
                .max_by(f64::total_cmp)
        };
        let (lux, noise) = (
            brightest(|report| report.lux),
            brightest(|report| report.noise),
        );
        self.now.lux = lux;
        self.now.noise = noise;
        if let Some(level) = lux.map(doing::suited)
            && self
                .level
                .is_none_or(|before| (before - level).abs() >= LIGHT_STEP)
        {
            self.level = Some(level);
            self.now.shifted = now;
        }
        self.now.signals = self
            .heard
            .iter()
            .filter(|signal| now.saturating_sub(signal.at) <= HEARD)
            .cloned()
            .collect();
        self.now.clone()
    }

    fn hear(&mut self, name: &str, detail: &str, at: u64) {
        self.heard.truncate(REMEMBERED - 1);
        self.heard.push_front(Signal {
            name: name.to_owned(),
            detail: detail.to_owned(),
            at,
        });
    }
}

fn hear(name: &str, detail: &str) {
    SHARED.room.lock().unwrap().hear(name, detail, now_ms());
    routines::wake_rules();
}

fn known(id: &str) -> Result<&'static Automation, String> {
    ALL.iter()
        .find(|one| one.id == id)
        .ok_or_else(|| "That automation is gone".to_owned())
}

fn enabled(config: &Config) -> BTreeSet<String> {
    config.read(|settings| settings.senses.on.clone())
}

pub fn rules(config: &Config) -> Vec<Rule> {
    if !config.allows(MOD.id) {
        return Vec::new();
    }
    let on = enabled(config);
    ALL.iter()
        .map(|one| Rule {
            on: on.contains(one.id),
            ..one.rule.clone()
        })
        .collect()
}

pub fn owns(id: &str) -> bool {
    id.starts_with(PREFIX)
}

pub fn busy(now: u64) -> bool {
    let room = SHARED.room.lock().unwrap();
    now < room.open || now < room.looking.0
}

pub fn reads(config: &Config, rules: &[Rule]) -> BTreeSet<&'static str> {
    let open = config.allows(MOD.id) && now_ms() < SHARED.room.lock().unwrap().open;
    rules
        .iter()
        .filter(|rule| rule.on || open)
        .flat_map(|rule| rule.then.iter().chain(&rule.after))
        .flat_map(|step| doing::reads(step.run["act"].as_str().unwrap_or_default()))
        .copied()
        .collect()
}

pub fn wants(config: &Config, leaves: &[&Condition], now: u64) -> BTreeSet<String> {
    if !config.allows(MOD.id) {
        return BTreeSet::new();
    }
    leaves
        .iter()
        .flat_map(|leaf| sensors(leaf))
        .map(str::to_owned)
        .chain(SHARED.room.lock().unwrap().looked(now))
        .collect()
}

pub fn tuned(config: &Config) -> BTreeMap<String, u8> {
    config.read(|settings| settings.senses.tuned.clone())
}

pub fn now(config: &Config, now: u64, idle: u64, day: u32) -> Now {
    let mut room = SHARED.room.lock().unwrap();
    if let Some(desk) = &mut room.desk
        && let Err(error) = desk.keep(day, now, &config.folder().join(DESK))
    {
        crate::log::write(&error);
    }
    room.step(now, idle)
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
        return Some("No device is sensing. Open Slate on one".to_owned());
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

fn state(hub: &Hub, config: &Config) -> Value {
    let kept = config.read(|settings| settings.senses.clone());
    let shown = ALL
        .iter()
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
                "needs": needs,
                "on": on,
                "held": held,
                "ran": ran,
                "blocked": on.then(|| routines::trouble(config, &one.rule)),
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
        "automations": shown,
        "sensors": SENSORS
            .iter()
            .map(|(id, title)| json!({"id": id, "title": title, "tuned": kept.tuned.get(*id).unwrap_or(&3)}))
            .collect::<Vec<_>>(),
        "heard": room
            .heard
            .iter()
            .map(|signal| json!({
                "title": sign(&signal.name).map_or(signal.name.as_str(), |sign| sign.title),
                "detail": signal.detail,
                "at": signal.at,
            }))
            .collect::<Vec<_>>(),
        "now": {
            "here": room.now.found.here,
            "gone": room.now.found.gone,
            "seated": room.now.found.seated,
            "lux": room.now.lux,
            "noise": room.now.noise,
            "states": room.now.states.iter().filter_map(|name| sign(name)).map(|sign| sign.title).collect::<Vec<_>>(),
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
        "commands": doing::commands().iter().map(|(phrase, _)| *phrase).collect::<Vec<_>>(),
    })
}

fn change(config: &Config, edit: impl FnOnce(&mut Kept)) -> Result<(), String> {
    config
        .update(|settings| edit(&mut settings.senses))
        .map_err(|error| format!("The settings were not saved: {error}"))?;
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

fn listen(sound: &[u8]) {
    let commands = doing::commands();
    let phrases = commands
        .iter()
        .map(|(phrase, _)| *phrase)
        .collect::<Vec<_>>();
    match voice::understood(sound, &phrases) {
        Ok(Some(command)) => hear("spoken command", &command),
        Ok(None) => hear("Words that are no command", ""),
        Err(why) => crate::log::write(&format!("senses: {why}")),
    }
}

fn bytes(message: &Value, key: &str) -> Result<Vec<u8>, String> {
    let bytes = mime::base64(message[key].as_str().unwrap_or_default().as_bytes());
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
            Ok(state(hub, config))
        }
        "senses.enable" => {
            let one = known(text("id"))?;
            let on = message["on"]
                .as_bool()
                .unwrap_or_else(|| !enabled(config).contains(one.id));
            change(config, |kept| {
                if on {
                    kept.on.insert(one.id.to_owned());
                } else {
                    kept.on.remove(one.id);
                }
            })?;
            Ok(format!("{} is {}", one.rule.name, if on { "on" } else { "off" }).into())
        }
        "senses.try" => routines::attempt(config, &known(text("id"))?.rule.id),
        "senses.none" => {
            change(config, |kept| kept.on.clear())?;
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
                routines::wake_rules();
            }
            Ok(Value::Null)
        }
        "senses.heard" => {
            let name = text("name");
            sign(name)
                .filter(|sign| !sign.lasting)
                .ok_or_else(|| format!("“{name}” is not something a device can hear"))?;
            hear(name, text("detail"));
            Ok(Value::Null)
        }
        "senses.clip" => {
            let sound = bytes(message, "sound")?;
            thread::spawn(move || listen(&sound));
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
        other => {
            let lux = SHARED.room.lock().unwrap().now.lux;
            doing::act(hub, message, lux)
                .unwrap_or_else(|| Err(format!("unknown senses action {other}")))
        }
    }
}

fn health(actions: &Actions) -> Health {
    match enabled(actions.config()).len() {
        0 => Health::Setup("Nothing is switched on yet".to_owned()),
        1 => Health::Ready("1 automation is on".to_owned()),
        count => Health::Ready(format!("{count} automations are on")),
    }
}

pub fn register(registry: &mut Registry) {
    registry.integration(&MOD);
    registry.hub.know("sensing");
    let (hub, config) = (registry.hub.clone(), registry.config.clone());
    registry.family("senses", &["senses"], move |message| {
        act(&hub, &config, message)
    });
    let config: Arc<Config> = registry.config.clone();
    registry.topic("senses", move |hub| {
        let shown = hub.clone();
        hub.collect("senses", Duration::from_secs(1), move || {
            Some(state(&shown, &config))
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(states: &[&str], lux: Option<f64>, present: Option<bool>) -> Report {
        Report {
            states: states.iter().map(|state| (*state).to_owned()).collect(),
            lux,
            present,
            ..Report::default()
        }
    }

    #[test]
    fn an_old_report_counts_for_nothing() {
        let mut room = Room::default();
        room.reports.insert(
            "a".to_owned(),
            (100_000, report(&["held"], Some(40.0), Some(true))),
        );
        let now = room.step(101_000, 600);
        assert_eq!(now.found.here, Some(true));
        assert!(now.states.contains("held"));
        assert_eq!(now.lux, Some(40.0));
        let later = room.step(101_000 + STALE, 700);
        assert!(later.states.is_empty() && later.lux.is_none());
        assert_eq!(later.found.here, None);
    }

    #[test]
    fn a_device_on_its_face_does_not_call_the_room_dark() {
        let mut room = Room::default();
        room.reports.insert(
            "a".to_owned(),
            (1_000, report(&["face down"], Some(0.0), None)),
        );
        assert_eq!(room.step(1_000, 0).lux, None);
        room.reports
            .insert("b".to_owned(), (1_000, report(&[], Some(120.0), None)));
        assert_eq!(room.step(1_000, 0).lux, Some(120.0));
    }

    #[test]
    fn only_a_real_change_of_light_counts_as_one() {
        let mut room = Room::default();
        let mut lit = |now: u64, lux: f64| {
            room.reports
                .insert("a".to_owned(), (now, report(&[], Some(lux), None)));
            room.step(now, 0).shifted
        };
        assert_eq!(lit(1_000, 50.0), 1_000);
        assert_eq!(lit(2_000, 60.0), 1_000);
        assert_eq!(lit(3_000, 400.0), 3_000);
        assert_eq!(lit(4_000, 380.0), 3_000);
    }

    #[test]
    fn a_signal_is_heard_once_and_then_only_remembered() {
        let mut room = Room::default();
        for at in 0..40 {
            room.hear("beeps", &format!("{at}"), 1_000 + at);
        }
        room.hear("double clap", "", 5_000);
        let now = room.step(5_500, 0);
        assert_eq!(now.heard("double knock|double clap").count(), 1);
        assert_eq!(now.heard("beeps").count(), 0);
        assert_eq!(room.heard.len(), REMEMBERED);
        assert_eq!(room.heard[0].name, "double clap");
        assert!(room.step(9_000, 0).signals.is_empty());
    }
}
