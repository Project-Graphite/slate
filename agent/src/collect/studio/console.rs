use super::key;
use crate::hub::Hub;
use crate::wait::until;
use serde_json::{Map, Value, json};
use std::ffi::{CStr, CString, c_void};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{HSTRING, PCSTR, w};

const REMOVAL: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\VB:Voicemeeter {17359A74-1236-5467}";
const PATIENCE: Duration = Duration::from_millis(600);

pub trait Engine: Send {
    fn kind(&self) -> Option<i32>;
    fn changed(&self) -> bool;
    fn get(&self, name: &str) -> Option<f32>;
    fn label(&self, name: &str) -> String;
    fn set(&self, name: &str, value: f32) -> bool;
    fn level(&self, kind: i32, channel: i32) -> f32;
}

struct Remote {
    logout: unsafe extern "system" fn() -> i32,
    kind: unsafe extern "system" fn(*mut i32) -> i32,
    dirty: unsafe extern "system" fn() -> i32,
    get: unsafe extern "system" fn(*const u8, *mut f32) -> i32,
    label: unsafe extern "system" fn(*const u8, *mut u8) -> i32,
    set: unsafe extern "system" fn(*const u8, f32) -> i32,
    level: unsafe extern "system" fn(i32, i32, *mut f32) -> i32,
}

fn library() -> Option<PathBuf> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(REMOVAL),
            w!("UninstallString"),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast::<c_void>()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    let length = text.iter().position(|unit| *unit == 0)?;
    let removal = String::from_utf16_lossy(&text[..length]);
    let found = PathBuf::from(removal.trim_matches('"'))
        .parent()?
        .join("VoicemeeterRemote64.dll");
    found.is_file().then_some(found)
}

impl Remote {
    fn load() -> Option<Self> {
        let library = unsafe { LoadLibraryW(&HSTRING::from(library()?.as_os_str())) }.ok()?;
        macro_rules! take {
            ($name:literal) => {
                unsafe {
                    std::mem::transmute_copy(&GetProcAddress(
                        library,
                        PCSTR(concat!($name, "\0").as_ptr()),
                    )?)
                }
            };
        }
        let login: unsafe extern "system" fn() -> i32 = take!("VBVMR_Login");
        let remote = Self {
            logout: take!("VBVMR_Logout"),
            kind: take!("VBVMR_GetVoicemeeterType"),
            dirty: take!("VBVMR_IsParametersDirty"),
            get: take!("VBVMR_GetParameterFloat"),
            label: take!("VBVMR_GetParameterStringA"),
            set: take!("VBVMR_SetParameterFloat"),
            level: take!("VBVMR_GetLevel"),
        };
        (unsafe { login() } >= 0).then_some(remote)
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        unsafe { (self.logout)() };
    }
}

fn parameter(name: &str) -> CString {
    CString::new(name).unwrap_or_default()
}

impl Engine for Remote {
    fn kind(&self) -> Option<i32> {
        unsafe { (self.dirty)() };
        let mut kind = 0;
        (unsafe { (self.kind)(&mut kind) } == 0).then_some(kind)
    }

    fn changed(&self) -> bool {
        unsafe { (self.dirty)() > 0 }
    }

    fn get(&self, name: &str) -> Option<f32> {
        let mut value = 0.;
        (unsafe { (self.get)(parameter(name).as_ptr().cast(), &mut value) } == 0).then_some(value)
    }

    fn label(&self, name: &str) -> String {
        let mut text = [0u8; 512];
        if unsafe { (self.label)(parameter(name).as_ptr().cast(), text.as_mut_ptr()) } != 0 {
            return String::new();
        }
        CStr::from_bytes_until_nul(&text)
            .map(|text| text.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn set(&self, name: &str, value: f32) -> bool {
        unsafe { (self.set)(parameter(name).as_ptr().cast(), value) == 0 }
    }

    fn level(&self, kind: i32, channel: i32) -> f32 {
        let mut level = 0.;
        unsafe { (self.level)(kind, channel, &mut level) };
        level
    }
}

#[derive(Clone, Copy)]
struct Layout {
    edition: &'static str,
    hardware_strips: usize,
    virtual_strips: usize,
    hardware_buses: usize,
    virtual_buses: usize,
}

fn layout(kind: i32) -> Option<Layout> {
    let (edition, hardware_strips, virtual_strips, hardware_buses, virtual_buses) = match kind {
        1 => ("Voicemeeter", 2, 1, 1, 1),
        2 => ("Voicemeeter Banana", 3, 2, 3, 2),
        3 => ("Voicemeeter Potato", 5, 3, 5, 3),
        _ => return None,
    };
    Some(Layout {
        edition,
        hardware_strips,
        virtual_strips,
        hardware_buses,
        virtual_buses,
    })
}

impl Layout {
    fn strips(self) -> usize {
        self.hardware_strips + self.virtual_strips
    }

    fn buses(self) -> usize {
        self.hardware_buses + self.virtual_buses
    }

    fn routes(self) -> Vec<String> {
        (1..=self.hardware_buses)
            .map(|at| format!("A{at}"))
            .chain((1..=self.virtual_buses).map(|at| format!("B{at}")))
            .collect()
    }

    fn strip_channels(self, strip: usize) -> (i32, i32) {
        let hardware = strip.min(self.hardware_strips);
        let first = hardware * 2 + (strip - hardware) * 8;
        let width = if strip < self.hardware_strips { 2 } else { 8 };
        (first as i32, width)
    }

    fn allows(self, id: &str, what: &str) -> bool {
        let within = |prefix: &str, count: usize| {
            id.strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|at| at.parse::<usize>().ok())
                .is_some_and(|at| at < count)
        };
        if within("Strip[", self.strips()) {
            ["Gain", "Mute", "Solo"].contains(&what) || self.routes().iter().any(|one| one == what)
        } else {
            within("Bus[", self.buses()) && ["Gain", "Mute"].contains(&what)
        }
    }
}

fn decibels(position: f64) -> f32 {
    (-60. + position.clamp(0., 100.) * 0.72) as f32
}

fn position(decibels: f32) -> u32 {
    ((decibels + 60.) / 0.72).round().clamp(0., 100.) as u32
}

fn read(engine: &dyn Engine, layout: Layout) -> Value {
    let channel = |id: String, plain: String, hardware: bool| {
        let gain = engine.get(&format!("{id}.Gain")).unwrap_or_default();
        let label = engine.label(&format!("{id}.Label"));
        json!({
            "id": id,
            "name": if label.is_empty() { plain } else { label },
            "hardware": hardware,
            "volume": position(gain),
            "db": (gain * 10.).round() / 10.,
            "muted": engine.get(&format!("{id}.Mute")) == Some(1.),
        })
    };
    let strips = (0..layout.strips())
        .map(|at| {
            let hardware = at < layout.hardware_strips;
            let plain = if hardware {
                format!("Input {}", at + 1)
            } else {
                format!("Virtual {}", at + 1 - layout.hardware_strips)
            };
            let id = format!("Strip[{at}]");
            let mut strip = channel(id.clone(), plain, hardware);
            strip["solo"] = (engine.get(&format!("{id}.Solo")) == Some(1.)).into();
            strip["routes"] = layout
                .routes()
                .into_iter()
                .map(|route| {
                    let on = engine.get(&format!("{id}.{route}")) == Some(1.);
                    (route, on.into())
                })
                .collect::<Map<_, _>>()
                .into();
            strip
        })
        .collect::<Vec<_>>();
    let routes = layout.routes();
    let buses = (0..layout.buses())
        .map(|at| {
            channel(
                format!("Bus[{at}]"),
                routes[at].clone(),
                at < layout.hardware_buses,
            )
        })
        .collect::<Vec<_>>();
    json!({"installed": true, "running": true, "edition": layout.edition, "strips": strips, "buses": buses})
}

fn levels(engine: &dyn Engine, layout: Layout) -> Value {
    let loudest = |kind: i32, first: i32, width: i32| {
        let peak = (first..first + width)
            .map(|channel| engine.level(kind, channel))
            .fold(0., f32::max);
        super::obs::fader(peak.into())
    };
    let strips = (0..layout.strips()).map(|at| {
        let (first, width) = layout.strip_channels(at);
        (format!("Strip[{at}]"), loudest(2, first, width))
    });
    let buses = (0..layout.buses()).map(|at| (format!("Bus[{at}]"), loudest(3, at as i32 * 8, 8)));
    strips
        .chain(buses)
        .map(|(id, level)| (id, level.into()))
        .collect::<Map<_, _>>()
        .into()
}

fn act_on(engine: &dyn Engine, message: &Value) -> Result<String, String> {
    let closed = || "Voicemeeter is not running".to_owned();
    let layout = engine.kind().and_then(layout).ok_or_else(closed)?;
    let action = message["act"].as_str().unwrap_or_default();
    if action == "console.restart" {
        return if engine.set("Command.Restart", 1.) {
            Ok("The Voicemeeter audio engine is restarting".to_owned())
        } else {
            Err("Voicemeeter refused to restart".to_owned())
        };
    }
    let id = message["id"].as_str().unwrap_or_default();
    let what = match action {
        "console.volume" => "Gain",
        "console.toggle" => message["what"].as_str().unwrap_or("Mute"),
        other => return Err(format!("unknown Voicemeeter action {other}")),
    };
    if !layout.allows(id, what) {
        return Err(format!("{} has no {id} {what}", layout.edition));
    }
    let name = format!("{id}.{what}");
    engine.changed();
    let wanted = if what == "Gain" {
        decibels(message["value"].as_f64().ok_or("a level is needed")?)
    } else {
        match message["value"].as_bool() {
            Some(on) => f32::from(u8::from(on)),
            None => f32::from(u8::from(engine.get(&name) != Some(1.))),
        }
    };
    if !engine.set(&name, wanted) {
        return Err("Voicemeeter refused that".to_owned());
    }
    if what == "Gain" {
        return Ok(String::new());
    }
    if !until(PATIENCE, || {
        engine.changed();
        engine.get(&name) == Some(wanted)
    }) {
        return Err("Voicemeeter did not change it".to_owned());
    }
    let label = engine.label(&format!("{id}.Label"));
    let called = if label.is_empty() { id } else { &label };
    Ok(format!(
        "{called}: {what} is {}",
        if wanted == 1. { "on" } else { "off" }
    ))
}

fn keys(state: &Value) -> Vec<Value> {
    ["strips", "buses"]
        .iter()
        .flat_map(|side| state[*side].as_array().into_iter().flatten())
        .flat_map(|channel| {
            let with = |what: &str| {
                let with = json!({"id": channel["id"], "what": what, "name": channel["name"]});
                key("console.toggle", with)
            };
            let routes = channel["routes"].as_object().into_iter().flatten();
            std::iter::once(with("Mute"))
                .chain(routes.map(|(route, _)| with(route)))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[derive(Default)]
pub struct Console {
    remote: Mutex<Option<Box<dyn Engine>>>,
}

impl Console {
    fn with<T>(&self, work: impl FnOnce(&dyn Engine) -> T) -> Option<T> {
        let mut remote = self.remote.lock().unwrap();
        if remote.is_none() {
            *remote = Remote::load().map(|remote| Box::new(remote) as Box<dyn Engine>);
        }
        remote.as_deref().map(work)
    }

    pub fn leave(&self) {
        self.remote.lock().unwrap().take();
    }

    pub fn run(&self, hub: &Hub) -> ! {
        loop {
            hub.wait_watched("console");
            let read_now = self.with(|engine| {
                let Some(layout) = engine.kind().and_then(layout) else {
                    return (json!({"installed": true, "running": false}), None);
                };
                let meters = hub.watched("consolelevels").then(|| levels(engine, layout));
                (read(engine, layout), meters)
            });
            let (state, meters) = read_now.unwrap_or((json!({"installed": false}), None));
            hub.publish("console", &state);
            let pause = if let Some(meters) = meters {
                hub.publish("consolelevels", &meters);
                100
            } else if state["running"] == true {
                250
            } else {
                3_000
            };
            hub.rest("console", Duration::from_millis(pause));
        }
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        self.with(|engine| {
            if message["act"] == "console.keys" {
                Ok(engine
                    .kind()
                    .and_then(layout)
                    .map_or_else(Vec::new, |layout| keys(&read(engine, layout)))
                    .into())
            } else {
                act_on(engine, message).map(Value::from)
            }
        })
        .unwrap_or_else(|| Err("Voicemeeter is not installed on this PC".to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::mpsc::channel;

    struct Fake {
        kind: i32,
        read_already: bool,
        values: Mutex<HashMap<String, f32>>,
    }

    impl Engine for Fake {
        fn kind(&self) -> Option<i32> {
            (self.kind > 0).then_some(self.kind)
        }
        fn changed(&self) -> bool {
            !self.read_already
        }
        fn get(&self, name: &str) -> Option<f32> {
            Some(*self.values.lock().unwrap().get(name).unwrap_or(&0.))
        }
        fn label(&self, _: &str) -> String {
            String::new()
        }
        fn set(&self, name: &str, value: f32) -> bool {
            self.values.lock().unwrap().insert(name.to_owned(), value);
            true
        }
        fn level(&self, _: i32, channel: i32) -> f32 {
            if channel == 6 { 1. } else { 0. }
        }
    }

    fn fake(kind: i32) -> Fake {
        Fake {
            kind,
            read_already: false,
            values: Mutex::default(),
        }
    }

    #[test]
    fn each_edition_has_its_own_strips_buses_and_routes() {
        for (kind, strips, buses) in [(1, 3, 2), (2, 5, 5), (3, 8, 8)] {
            let state = read(&fake(kind), layout(kind).unwrap());
            assert_eq!(state["strips"].as_array().unwrap().len(), strips);
            assert_eq!(state["buses"].as_array().unwrap().len(), buses);
        }
        let banana = layout(2).unwrap();
        assert_eq!(banana.routes(), ["A1", "A2", "A3", "B1", "B2"]);
        assert_eq!(banana.strip_channels(3), (6, 8));
        assert_eq!(levels(&fake(2), banana)["Strip[3]"], 100);
    }

    #[test]
    fn a_change_reaches_the_device_after_the_changed_flag_was_used_up() {
        let console = Arc::new(Console {
            remote: Mutex::new(Some(Box::new(Fake {
                read_already: true,
                ..fake(1)
            }))),
        });
        let hub = Arc::new(Hub::default());
        let (out, lines) = channel();
        let id = hub.join("a".into(), "Tablet".into(), out);
        hub.know("console");
        hub.watch(id, &json!({"console": 250}));
        let (running, watched) = (console.clone(), hub.clone());
        std::thread::spawn(move || running.run(&watched));
        let next = || lines.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(next().contains(r#""muted":false"#));
        console
            .act(&json!({"act": "console.toggle", "id": "Strip[0]"}))
            .unwrap();
        assert!(next().contains(r#""muted":true"#));
    }

    #[test]
    fn a_toggle_is_read_back_and_what_the_edition_lacks_is_refused() {
        let engine = fake(1);
        let toggle = json!({"act": "console.toggle", "id": "Strip[2]", "what": "B1"});
        assert_eq!(act_on(&engine, &toggle).unwrap(), "Strip[2]: B1 is on");
        assert_eq!(act_on(&engine, &toggle).unwrap(), "Strip[2]: B1 is off");
        for (id, what) in [
            ("Strip[3]", "Mute"),
            ("Strip[0]", "A2"),
            ("Bus[0]", "Solo"),
            ("Command", "Shutdown"),
        ] {
            let asked = json!({"act": "console.toggle", "id": id, "what": what});
            assert!(act_on(&engine, &asked).is_err(), "{id} {what}");
        }
        act_on(
            &engine,
            &json!({"act": "console.volume", "id": "Bus[1]", "value": 100}),
        )
        .unwrap();
        assert_eq!(engine.get("Bus[1].Gain"), Some(12.));
        assert!(act_on(&fake(0), &toggle).is_err());
    }
}
