pub mod display;
pub mod driver;
pub mod guard;
pub mod picture;
mod touch;

use crate::actions::Actions;
use crate::collect::monitors;
use crate::config::{Access, Config, Settings};
use crate::hotkeys::Hotkeys;
use crate::hub::Hub;
use crate::icons;
use crate::keys;
use crate::mods::{CONTROL, Health, Mod};
use crate::overlay::{self, Tone};
use crate::registry::{Apart, Pipe, Registry};
use display::{Shown, Size, Wanted};
use guard::Mouse;
use picture::{Event, Film};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use touch::Fingers;
use windows::Win32::Foundation::RECT;

const CHECK: Duration = Duration::from_secs(1);
const GRACE: Duration = Duration::from_secs(15);
const HOLD: Duration = Duration::from_millis(40);
const SHARPEN: Duration = Duration::from_millis(33);
const SHARPENINGS: u8 = 8;
const ON_THE_WAY: u64 = 2;
const PACE: Duration = Duration::from_micros(16_750);
const NOTE: u32 = 1 << 31;
const USUAL_KEYS: &str = "ctrl+win+`";

static KEYS: Hotkeys<1> = Hotkeys::new();

static MOD: Mod = Mod::new(
    CONTROL,
    "extrascreen",
    "Extra screen",
    "Use your device as a touchscreen display for this PC",
    icons::MONITOR,
    &[],
    &["extrascreen"],
)
.checked(health);

#[derive(Default)]
struct Turn {
    number: u64,
    device: Option<Value>,
    wanted: Option<Wanted>,
    borrowed: bool,
}

static TURN: Mutex<Turn> = Mutex::new(Turn {
    number: 0,
    device: None,
    wanted: None,
    borrowed: false,
});

fn health(_: &Actions) -> Health {
    if !driver::installed() {
        Health::Setup("Needs the screen driver. Install it below".to_owned())
    } else if TURN.lock().unwrap().device.is_some() {
        Health::Ready("In use".to_owned())
    } else {
        Health::Ready("Ready".to_owned())
    }
}

fn shortcut(config: &Config) -> String {
    config
        .read(|settings| settings.extra_keys.clone())
        .unwrap_or_else(|| USUAL_KEYS.to_owned())
}

pub fn choose(config: &Config, wanted: &str) -> Result<(), String> {
    if !wanted.is_empty() {
        keys::shortcut(wanted)?;
    }
    config
        .update(|settings| settings.extra_keys = Some(wanted.to_owned()))
        .map_err(|error| format!("Settings not saved: {error}"))?;
    KEYS.renew();
    Ok(())
}

fn screen_for(settings: &Settings, here: &HashSet<String>) -> Option<String> {
    let mut able = settings
        .devices
        .iter()
        .filter(|one| one.access == Access::Everything && here.contains(&one.id))
        .map(|one| &one.id);
    let first = able.clone().next();
    able.find(|id| settings.extra_device.as_ref() == Some(id))
        .or(first)
        .cloned()
}

fn call(hub: &Hub, config: &Config) -> Result<(), String> {
    if !driver::installed() {
        return Err("Open Mods in Slate and install the driver under Extra screen".to_owned());
    }
    tell(hub, config, &json!({"t": "extrascreen"}))
}

pub fn tell(hub: &Hub, config: &Config, message: &Value) -> Result<(), String> {
    let here = hub.devices();
    config
        .read(|settings| screen_for(settings, &here))
        .filter(|device| hub.send(device, format!("{message}\n").into()))
        .map(|_| ())
        .ok_or_else(|| "No device is connected".to_owned())
}

pub fn state(config: &Config) -> Value {
    let [trouble] = KEYS.trouble();
    json!({
        "keys": shortcut(config),
        "trouble": trouble,
        "on": driver::installed(),
        "ours": driver::ours(),
        "roams": config.read(|settings| settings.mouse_roams),
    })
}

pub fn switch(on: bool) -> Result<String, String> {
    driver::switch(on)
}

fn wanted(hello: &Value) -> Option<Wanted> {
    let number = |value: &Value| {
        value
            .as_u64()
            .filter(|number| (1..=16_384).contains(number))
            .map(|number| number as u32)
    };
    Some(Wanted {
        screen: Size {
            width: number(&hello["width"])?,
            height: number(&hello["height"])?,
        },
        decodes: (number(&hello["decodes"][0])?, number(&hello["decodes"][1])?),
        density: hello["density"].as_f64()?,
    })
}

fn put_away(config: &Config, turn: &mut Turn) {
    turn.wanted = None;
    guard::forget();
    if std::mem::take(&mut turn.borrowed) {
        return;
    }
    let done = display::turn_off().and_then(|last| match last {
        Some(last) if config.read(|settings| settings.extra_screen) != Some(last) => config
            .update(|settings| settings.extra_screen = Some(last))
            .map_err(|error| error.to_string()),
        _ => Ok(()),
    });
    if let Err(why) = done {
        crate::log::write(&format!("extra screen: {why}"));
    }
}

pub fn settle(config: &Config) {
    let mut turn = TURN.lock().unwrap();
    if turn.wanted.is_none() && driver::ours() && display::is_on() {
        put_away(config, &mut turn);
    }
}

pub fn leave(config: &Config) {
    let mut turn = TURN.lock().unwrap();
    turn.number += 1;
    if turn.wanted.is_some() {
        put_away(config, &mut turn);
    }
}

fn refuse(pipe: &mut dyn Pipe, why: &str) {
    let _ = pipe.send(format!("{}\n", json!({"ok": false, "say": why})).as_bytes());
}

fn begin(config: &Config, hello: &Value) -> Result<(u64, Shown), String> {
    if !driver::installed() {
        return Err(
            "On the PC, open Mods in Slate and install the driver under Extra screen".to_owned(),
        );
    }
    let wanted = wanted(hello).ok_or("The device did not report its screen size")?;
    let mut turn = TURN.lock().unwrap();
    if turn
        .device
        .as_ref()
        .is_some_and(|owner| *owner != hello["device"])
    {
        return Err("Another device is already the extra screen".to_owned());
    }
    let keep = turn.wanted.as_ref() == Some(&wanted);
    if turn.wanted.is_none() {
        turn.borrowed = !driver::ours() && display::is_on();
    }
    let shown = display::turn_on(
        &wanted,
        config.read(|settings| settings.extra_screen),
        keep || turn.borrowed,
    );
    turn.wanted = Some(wanted);
    match shown {
        Ok(shown) => {
            turn.number += 1;
            turn.device = Some(hello["device"].clone());
            let device = hello["device"].as_str();
            if config.read(|settings| settings.extra_device.as_deref() != device)
                && let Err(error) =
                    config.update(|settings| settings.extra_device = device.map(str::to_owned))
            {
                crate::log::write(&format!("extra screen: {error}"));
            }
            Ok((turn.number, shown))
        }
        Err(why) => {
            put_away(config, &mut turn);
            Err(why)
        }
    }
}

fn end(config: &Arc<Config>, number: u64, stopped: bool) {
    let mut turn = TURN.lock().unwrap();
    if turn.number != number {
        return;
    }
    turn.device = None;
    if stopped {
        put_away(config, &mut turn);
        return;
    }
    let config = config.clone();
    thread::spawn(move || {
        thread::sleep(GRACE);
        let mut turn = TURN.lock().unwrap();
        if turn.number == number {
            put_away(&config, &mut turn);
        }
    });
}

fn show(config: &Arc<Config>, hello: &Value, pipe: &mut dyn Pipe) {
    let (number, shown) = match begin(config, hello) {
        Ok(begun) => begun,
        Err(why) => return refuse(pipe, &why),
    };
    let (events, inbox) = channel();
    let (send, told) = (pipe.apart(), events.clone());
    let (name, area, size) = (shown.name.clone(), shown.area, shown.size);
    let filming = thread::spawn({
        let monitor = display::Carried(shown);
        move || {
            if let Err(why) = film(monitor.open(), send, &told, &inbox) {
                crate::log::write(&format!("extra screen: {why}"));
            }
        }
    });
    let stopped = hold(config, number, pipe, &name, area, &events, || {
        filming.is_finished()
    });
    let _ = events.send(Event::Left);
    let _ = filming.join();
    crate::log::write(&format!(
        "the extra screen of {} × {} ended",
        size.width, size.height
    ));
    end(config, number, stopped);
}

fn hold(
    config: &Config,
    number: u64,
    pipe: &mut dyn Pipe,
    name: &str,
    area: RECT,
    events: &Sender<Event>,
    filmed: impl Fn() -> bool,
) -> bool {
    let (busy, left) = channel();
    let clearing = thread::spawn({
        let name = name.to_owned();
        move || guard::keep_clear(&name, &left)
    });
    let stopped = match Fingers::on(area) {
        Ok(fingers) => follow(config, number, pipe, fingers, events, filmed, || {
            monitors::named(name).is_some_and(|(_, now)| now == area)
        }),
        Err(error) => {
            crate::log::write(&format!("extra screen: {}", error.message()));
            false
        }
    };
    drop(busy);
    let _ = clearing.join();
    stopped
}

fn follow(
    config: &Config,
    number: u64,
    pipe: &mut dyn Pipe,
    mut fingers: Fingers,
    events: &Sender<Event>,
    filmed: impl Fn() -> bool,
    in_place: impl Fn() -> bool,
) -> bool {
    let mut heard = Vec::new();
    let mut checked = Instant::now();
    let mut mouse = Mouse::around(fingers.area);
    let mut shown = false;
    loop {
        let Ok(bytes) = pipe.take(HOLD) else {
            return false;
        };
        if bytes.is_empty() {
            fingers.hold();
        }
        heard.extend(bytes);
        while let Some(end) = heard.iter().position(|byte| *byte == b'\n') {
            let line = heard.drain(..=end).collect::<Vec<_>>();
            let Ok(said) = serde_json::from_slice::<Value>(&line) else {
                return false;
            };
            if said["stop"] == true {
                return true;
            }
            if said["touch"].is_array() {
                fingers.touch(&said["touch"]);
            }
            if let Some(seen) = said["seen"].as_u64() {
                let _ = events.send(Event::Seen(seen));
            }
            if said["key"] == true {
                let _ = events.send(Event::Key);
            }
            if let Some(visible) = said["visible"].as_bool() {
                shown = visible;
                let _ = events.send(Event::Visible(visible));
            }
        }
        if let Some(here) = mouse.tick(shown || config.read(|settings| settings.mouse_roams)) {
            let _ = events.send(Event::Mouse(here));
        }
        if filmed() || heard.len() > 64 * 1024 {
            return false;
        }
        if checked.elapsed() > CHECK {
            if !pipe.alive()
                || !config.allows(MOD.id)
                || !in_place()
                || TURN.lock().unwrap().number != number
            {
                return false;
            }
            checked = Instant::now();
        }
    }
}

struct Flow {
    hungry: u32,
    inside: u64,
    sent: u64,
    seen: u64,
    fresh: bool,
    key: bool,
    visible: bool,
    sharpenings: u8,
}

impl Flow {
    fn new() -> Self {
        Self {
            hungry: 0,
            inside: 0,
            sent: 0,
            seen: 0,
            fresh: false,
            key: true,
            visible: true,
            sharpenings: 0,
        }
    }

    fn may_feed(&self) -> bool {
        self.fresh
            && self.visible
            && self.hungry > 0
            && self.inside + self.sent.saturating_sub(self.seen) < ON_THE_WAY
    }

    fn fed(&mut self) {
        self.hungry -= 1;
        self.inside += 1;
        self.fresh = false;
        self.key = false;
    }

    fn restart(&mut self) {
        self.key = true;
        self.fresh = true;
        self.seen = self.sent;
    }
}

fn film(
    shown: &Shown,
    mut send: Apart,
    events: &Sender<Event>,
    inbox: &Receiver<Event>,
) -> Result<(), String> {
    let mut film = match Film::start(shown, events) {
        Ok(film) => film,
        Err(why) => {
            let _ = send(format!("{}\n", json!({"ok": false, "say": why})).as_bytes());
            return Err(why);
        }
    };
    let hello = json!({
        "ok": true,
        "say": "This device is an extra screen",
        "width": shown.size.width,
        "height": shown.size.height,
    });
    if send(format!("{hello}\n").as_bytes()).is_err() {
        return Ok(());
    }
    let mut flow = Flow::new();
    let mut spoke = Instant::now();
    let mut due = Instant::now();
    loop {
        let patience = if flow.may_feed() {
            due.saturating_duration_since(Instant::now())
        } else if flow.sharpenings > 0 {
            SHARPEN
        } else {
            CHECK
        };
        match inbox.recv_timeout(patience) {
            Ok(Event::Drawn) => {
                if film.draw()? {
                    flow.fresh = true;
                    flow.sharpenings = SHARPENINGS;
                }
            }
            Ok(Event::Wants) => flow.hungry += 1,
            Ok(Event::Ready) => {
                if let Some(picture) = film.take()? {
                    flow.inside = flow.inside.saturating_sub(1);
                    flow.sent += 1;
                    let mut packet = (picture.len() as u32).to_be_bytes().to_vec();
                    packet.extend(picture);
                    if send(&packet).is_err() {
                        return Ok(());
                    }
                    spoke = Instant::now();
                }
            }
            Ok(Event::Seen(seen)) => flow.seen = seen,
            Ok(Event::Key) => flow.restart(),
            Ok(Event::Visible(visible)) => flow.visible = visible,
            Ok(Event::Mouse(here)) => {
                if send(&(NOTE | u32::from(here)).to_be_bytes()).is_err() {
                    return Ok(());
                }
            }
            Ok(Event::Failed) => return Err("the picture stopped".to_owned()),
            Ok(Event::Left) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {
                if flow.sharpenings > 0 && !flow.may_feed() {
                    flow.sharpenings -= 1;
                    flow.fresh = true;
                }
            }
        }
        let now = Instant::now();
        if flow.may_feed() && now >= due {
            due = if now - due < PACE { due } else { now } + PACE;
            if film.feed(flow.key)? {
                flow.fed();
            }
        }
        if spoke.elapsed() > CHECK {
            if send(&0u32.to_be_bytes()).is_err() {
                return Ok(());
            }
            spoke = Instant::now();
        }
    }
}

pub fn register(registry: &mut Registry) {
    registry.integration(&MOD);
    let config = registry.config.clone();
    registry.always("extrascreen", move |_| settle(&config));
    let config = registry.config.clone();
    registry.stream("extrascreen", move |hello, pipe| show(&config, hello, pipe));
    let config = registry.config.clone();
    registry.always("extrascreen-keys", move |hub| {
        KEYS.watch(
            |_| {
                if config.allows(MOD.id) {
                    shortcut(&config)
                } else {
                    String::new()
                }
            },
            |_, _| {
                if let Err(why) = call(&hub, &config) {
                    overlay::tell(Tone::Problem, &why);
                }
            },
        );
    });
    registry.switched(MOD.id, |_| KEYS.renew());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_wait_until_the_device_has_seen_the_earlier_ones() {
        let mut flow = Flow::new();
        flow.hungry = 10;
        for _ in 0..ON_THE_WAY {
            flow.fresh = true;
            assert!(flow.may_feed());
            flow.fed();
            flow.inside -= 1;
            flow.sent += 1;
        }
        flow.fresh = true;
        assert!(!flow.may_feed());
        flow.seen = 1;
        assert!(flow.may_feed());
        flow.visible = false;
        assert!(!flow.may_feed());
        flow.visible = true;
        flow.seen = 0;
        flow.restart();
        assert!(flow.key && flow.may_feed());
    }

    struct Watcher {
        said: Arc<Mutex<Vec<u8>>>,
        told: u64,
        until: Instant,
    }

    fn packets(bytes: &[u8]) -> (Value, Vec<Vec<u8>>) {
        let Some(end) = bytes.iter().position(|byte| *byte == b'\n') else {
            return (Value::Null, Vec::new());
        };
        let mut rest = &bytes[end + 1..];
        let mut found = Vec::new();
        while let Some((length, more)) = rest.split_first_chunk::<4>() {
            let length = match u32::from_be_bytes(*length) {
                note if note >= NOTE => 0,
                length => length as usize,
            };
            if more.len() < length {
                break;
            }
            if length > 0 {
                found.push(more[..length].to_vec());
            }
            rest = &more[length..];
        }
        (serde_json::from_slice(&bytes[..end]).unwrap(), found)
    }

    impl Pipe for Watcher {
        fn send(&mut self, bytes: &[u8]) -> std::io::Result<()> {
            self.said.lock().unwrap().extend_from_slice(bytes);
            Ok(())
        }

        fn take(&mut self, _: Duration) -> std::io::Result<Vec<u8>> {
            thread::sleep(Duration::from_millis(3));
            if Instant::now() > self.until {
                return Ok(b"{\"stop\":true}\n".to_vec());
            }
            let seen = packets(&self.said.lock().unwrap()).1.len() as u64;
            if seen == self.told {
                return Ok(Vec::new());
            }
            self.told = seen;
            Ok(format!("{{\"seen\":{seen}}}\n").into_bytes())
        }

        fn alive(&self) -> bool {
            true
        }

        fn apart(&self) -> Apart {
            let said = self.said.clone();
            Box::new(move |bytes| {
                said.lock().unwrap().extend_from_slice(bytes);
                Ok(())
            })
        }
    }

    #[test]
    #[ignore = "films the extra screen of this PC for some seconds into SLATE_FILM"]
    fn the_extra_screen_is_filmed() {
        let folder = std::env::temp_dir().join(format!("slate-film-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let said = Arc::new(Mutex::default());
        let mut watcher = Watcher {
            said: Arc::clone(&said),
            told: 0,
            until: Instant::now() + Duration::from_secs(8),
        };
        let hello = json!({"device": "test", "width": 2000, "height": 1200, "density": 1.5, "decodes": [1920, 1088]});
        show(&config, &hello, &mut watcher);
        let (reply, pictures) = packets(&said.lock().unwrap());
        println!("{reply}");
        let bytes = pictures.iter().map(Vec::len).sum::<usize>();
        println!(
            "{} pictures, {} kB, first {} B, keys at {:?}",
            pictures.len(),
            bytes / 1000,
            pictures.first().map_or(0, Vec::len),
            pictures
                .iter()
                .enumerate()
                .filter(|(_, one)| picture::has_setup(one))
                .map(|(at, _)| at)
                .collect::<Vec<_>>()
        );
        if let Some(file) = std::env::var_os("SLATE_FILM") {
            std::fs::write(file, pictures.concat()).unwrap();
        }
        println!("last place {:?}", config.read(|kept| kept.extra_screen));
        std::fs::remove_dir_all(folder).unwrap();
        assert!(!display::is_on());
        assert!(picture::has_setup(&pictures[0]));
    }

    #[test]
    fn the_shortcut_goes_to_the_device_that_was_the_screen_last() {
        let device = |id: &str, access| crate::config::Device {
            id: id.to_owned(),
            name: id.to_owned(),
            token_hash: String::new(),
            access,
        };
        let mut settings = Settings {
            devices: vec![
                device("viewer", Access::Look),
                device("phone", Access::Everything),
                device("tablet", Access::Everything),
            ],
            ..Settings::default()
        };
        let chosen = |settings: &Settings, here: &[&str]| {
            screen_for(settings, &here.iter().map(|id| (*id).to_owned()).collect())
        };
        let all = ["viewer", "phone", "tablet"];
        assert_eq!(chosen(&settings, &all).as_deref(), Some("phone"));
        settings.extra_device = Some("tablet".to_owned());
        assert_eq!(chosen(&settings, &all).as_deref(), Some("tablet"));
        assert_eq!(
            chosen(&settings, &["viewer", "phone"]).as_deref(),
            Some("phone")
        );
        assert_eq!(chosen(&settings, &["viewer"]), None);
    }

    #[test]
    fn the_usual_shortcut_can_be_changed_and_removed() {
        let folder = std::env::temp_dir().join(format!("slate-keys-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        assert!(keys::shortcut(&shortcut(&config)).is_ok());
        choose(&config, "ctrl+alt+e").unwrap();
        assert_eq!(shortcut(&config), "ctrl+alt+e");
        assert!(choose(&config, "e").is_err());
        choose(&config, "").unwrap();
        assert_eq!(shortcut(&config), "");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_device_has_to_describe_its_screen() {
        let whole = json!({"width": 2000, "height": 1200, "density": 1.5, "decodes": [1920, 1088]});
        assert_eq!(wanted(&whole).unwrap().decodes, (1920, 1088));
        for (key, value) in [
            ("width", json!(0)),
            ("height", json!(90_000)),
            ("density", Value::Null),
            ("decodes", json!([1920])),
        ] {
            let mut broken = whole.clone();
            broken[key] = value;
            assert!(wanted(&broken).is_none(), "{key}");
        }
    }
}
