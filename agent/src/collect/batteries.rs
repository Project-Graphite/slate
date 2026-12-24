mod hid;
mod logitech;
mod others;
mod system;

use crate::config;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, DIGCF_PRESENT, HDEVINFO, SETUP_DI_GET_CLASS_DEVS_FLAGS,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiEnumDeviceInterfaces,
    SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW, SetupDiGetDeviceInterfaceDetailW,
    SetupDiGetDevicePropertyW,
};
use windows::Win32::Devices::HumanInterfaceDevice::{HidD_GetFeature, HidD_SetFeature};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_FriendlyName, DEVPROPTYPE};
use windows::Win32::Foundation::{CloseHandle, DEVPROPKEY, HANDLE};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::core::{GUID, PCWSTR};

const BLUETOOTH_LEVEL: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};
const BLUETOOTH_CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
    pid: 15,
};
const RAZER: u16 = 0x1532;
const RAZER_REPORT: usize = 91;
const HEADSET_REPORT: usize = 64;
const HEADSET_QUESTION: [u8; 10] = [0x51, 0x08, 0x00, 0x03, 0x1a, 0x00, 0x03, 0x00, 0x04, 0x0a];
const POINTS: usize = 500;
const DAY: u64 = 86_400;
const GONE_AFTER: u64 = 14 * DAY;
const ICONS: [&str; 7] = [
    "headphones",
    "mouse",
    "keyboard",
    "controller",
    "phone",
    "laptop",
    "other",
];

struct Battery {
    name: String,
    level: u8,
    kind: &'static str,
    charging: Option<bool>,
    away: bool,
    seen: Option<u64>,
}

impl Battery {
    fn new(name: String, level: u8, kind: &'static str, charging: Option<bool>) -> Self {
        Self {
            name,
            level,
            kind,
            charging,
            away: false,
            seen: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Point {
    at: u64,
    level: u8,
    charging: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    points: Vec<Point>,
    label: Option<String>,
    icon: Option<String>,
    warn: Option<u8>,
    hidden: bool,
    pinned: bool,
    seen: Option<u64>,
}

impl Kept {
    fn last_seen(&self) -> Option<u64> {
        self.seen
            .or_else(|| self.points.last().map(|point| point.at))
    }

    fn gone(&self, seen: Option<u64>, now: u64) -> bool {
        !self.pinned && seen.is_some_and(|seen| now.saturating_sub(seen) > GONE_AFTER)
    }
}

#[derive(Default)]
pub struct Store {
    file: PathBuf,
    kept: Mutex<BTreeMap<String, Kept>>,
}

impl Store {
    pub fn open(folder: &std::path::Path) -> Self {
        let file = folder.join("batteries.json");
        let kept = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                crate::log::write(&format!("batteries: {error}"));
                BTreeMap::new()
            }),
            Err(_) => BTreeMap::new(),
        };
        Self {
            file,
            kept: Mutex::new(kept),
        }
    }

    fn save(&self, kept: &BTreeMap<String, Kept>) -> Result<(), String> {
        serde_json::to_vec(kept)
            .map_err(std::io::Error::from)
            .and_then(|bytes| config::write(&self.file, &bytes))
            .map_err(|error| format!("The PC could not save it: {error}"))
    }

    fn record(&self, found: &[Battery], now: u64) {
        let mut kept = self.kept.lock().unwrap();
        let mut changed = false;
        for battery in found.iter().filter(|battery| !battery.away) {
            let device = kept.entry(battery.name.clone()).or_default();
            if device
                .seen
                .is_none_or(|seen| now.saturating_sub(seen) >= DAY)
            {
                device.seen = Some(now);
                changed = true;
            }
            let points = &mut device.points;
            let point = Point {
                at: now,
                level: battery.level,
                charging: battery.charging == Some(true),
            };
            if points
                .last()
                .is_none_or(|last| (last.level, last.charging) != (point.level, point.charging))
            {
                points.push(point);
                points.drain(..points.len().saturating_sub(POINTS));
                changed = true;
            }
        }
        if changed && let Err(error) = self.save(&kept) {
            crate::log::write(&format!("batteries: {error}"));
        }
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        if action == "batteries.report" {
            return Ok(Value::from(report(
                &self.kept.lock().unwrap(),
                crate::server::now_ms() / 1_000,
            )));
        }
        let mut kept = self.kept.lock().unwrap();
        if action == "batteries.list" {
            return Ok(kept
                .iter()
                .map(|(name, device)| {
                    json!({"name": name, "label": device.label, "warn": device.warn, "hidden": device.hidden})
                })
                .collect());
        }
        let name = message["name"].as_str().ok_or("a device is needed")?;
        let Some(device) = kept.get(name) else {
            return Err("The PC has not seen that device yet".to_owned());
        };
        match action {
            "batteries.history" => Ok(json!({"points": device.points})),
            "batteries.set" => {
                let next = changed(device, message)?;
                let said = said(name, &next, message);
                let before = kept.insert(name.to_owned(), next);
                if let Err(error) = self.save(&kept) {
                    kept.extend(before.map(|device| (name.to_owned(), device)));
                    return Err(error);
                }
                Ok(Value::from(said))
            }
            _ => Err(format!("unknown action {action}")),
        }
    }
}

fn changed(device: &Kept, message: &Value) -> Result<Kept, String> {
    let mut next = device.clone();
    if let Some(label) = message["label"].as_str() {
        next.label =
            Some(label.trim().chars().take(40).collect()).filter(|l: &String| !l.is_empty());
    }
    if let Some(icon) = message["icon"].as_str() {
        next.icon = Some(icon.to_owned()).filter(|icon| ICONS.contains(&icon.as_str()));
    }
    if let Some(warn) = message["warn"].as_u64() {
        if warn > 90 {
            return Err("The warning level goes up to 90%".to_owned());
        }
        next.warn = Some(warn as u8).filter(|warn| *warn > 0);
    }
    if let Some(hidden) = message["hidden"].as_bool() {
        next.hidden = hidden;
    }
    if let Some(pinned) = message["pinned"].as_bool() {
        next.pinned = pinned;
    }
    Ok(next)
}

fn said(name: &str, device: &Kept, message: &Value) -> String {
    let name = device.label.as_deref().unwrap_or(name);
    if message["hidden"].is_boolean() {
        format!(
            "{name} is {}",
            if device.hidden { "hidden" } else { "shown" }
        )
    } else if message["pinned"].is_boolean() {
        format!(
            "{name} is {}",
            if device.pinned {
                "pinned"
            } else {
                "not pinned"
            }
        )
    } else if message["warn"].is_u64() {
        match device.warn {
            Some(warn) => format!("{name} warns at {warn}%"),
            None => format!("{name} uses the usual warning level"),
        }
    } else if message["icon"].is_string() {
        format!("The icon of {name} is changed")
    } else {
        format!("The device is called {name}")
    }
}

fn report(kept: &BTreeMap<String, Kept>, now: u64) -> String {
    kept.iter()
        .filter(|(_, device)| !device.hidden && !device.gone(device.last_seen(), now))
        .filter_map(|(name, device)| {
            Some((
                device.points.last()?.level,
                device.label.as_ref().unwrap_or(name),
            ))
        })
        .min()
        .map_or_else(
            || "No device has reported a level yet".to_owned(),
            |(level, name)| format!("{name} is at {level}%"),
        )
}

fn last_charged(points: &[Point]) -> Option<u64> {
    points
        .iter()
        .rev()
        .find(|point| point.charging)
        .map(|point| point.at)
}

fn seconds_left(points: &[Point], now: u64) -> Option<u64> {
    let last = points.last().filter(|point| !point.charging)?;
    let first = points
        .iter()
        .rev()
        .zip(points.iter().rev().skip(1))
        .take_while(|(later, earlier)| !earlier.charging && earlier.level >= later.level)
        .last()
        .map(|(_, earlier)| earlier)?;
    let dropped = u64::from(first.level - last.level);
    let took = last.at.saturating_sub(first.at);
    if dropped < 2 || took < 600 {
        return None;
    }
    let left = (u64::from(last.level) * took / dropped).saturating_sub(now.saturating_sub(last.at));
    Some(left / 600 * 600).filter(|left| *left > 0)
}

#[derive(Default)]
pub struct Shelf {
    found: BTreeMap<String, Battery>,
    store: std::sync::Arc<Store>,
    logitech: BTreeMap<String, logitech::Known>,
    corsair: BTreeMap<String, others::Slots>,
}

struct DeviceList(HDEVINFO);

impl DeviceList {
    fn new(class: Option<&GUID>, flags: SETUP_DI_GET_CLASS_DEVS_FLAGS) -> Option<Self> {
        unsafe { SetupDiGetClassDevsW(class.map(|class| class as *const _), None, None, flags) }
            .ok()
            .map(Self)
    }
}

impl Drop for DeviceList {
    fn drop(&mut self) {
        unsafe {
            let _ = SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Shelf {
    pub fn new(store: std::sync::Arc<Store>) -> Self {
        let found = store
            .kept
            .lock()
            .unwrap()
            .iter()
            .filter_map(|(name, device)| {
                let last = device.points.last()?;
                let mut battery = Battery::new(name.clone(), last.level, kind_of(name), None);
                battery.away = true;
                battery.seen = device.last_seen();
                Some((name.clone(), battery))
            })
            .collect();
        Self {
            store,
            found,
            ..Default::default()
        }
    }

    pub fn read(&mut self) -> Value {
        let mut found = bluetooth();
        let pad = found
            .iter()
            .any(|battery| battery.kind == "controller" && !battery.away);
        for info in hid::devices() {
            match (info.vendor, info.page) {
                (RAZER, _) => found.extend(razer(&info)),
                (logitech::VENDOR, 0xffa0) if info.input == HEADSET_REPORT => {
                    found.extend(logitech::headset(&info));
                }
                (logitech::VENDOR, 0xff00 | 0xff43) if info.output == 20 => {
                    let known = self.logitech.entry(info.path.clone()).or_default();
                    found.extend(logitech::read(&info, known));
                }
                _ => found.extend(others::read(&info, &mut self.corsair)),
            }
        }
        if !pad {
            found.extend(others::xbox());
        }
        found.extend(system::read());
        self.update(found, crate::server::now_ms() / 1_000)
    }

    fn update(&mut self, found: Vec<Battery>, now: u64) -> Value {
        self.store.record(&found, now);
        for known in self.found.values_mut() {
            known.away = true;
        }
        for mut battery in found {
            battery.seen = if battery.away {
                self.found.get(&battery.name).and_then(|known| known.seen)
            } else {
                Some(now)
            };
            self.found.insert(battery.name.clone(), battery);
        }
        let kept = self.store.kept.lock().unwrap();
        let mut list = self.found.values().collect::<Vec<_>>();
        list.sort_by_key(|battery| (battery.charging == Some(true), battery.level));
        list.into_iter()
            .filter(|battery| {
                !(battery.away
                    && kept
                        .get(&battery.name)
                        .is_some_and(|device| device.gone(battery.seen, now)))
            })
            .map(|battery| {
                let device = kept.get(&battery.name).cloned().unwrap_or_default();
                json!({
                    "name": battery.name,
                    "level": battery.level,
                    "kind": battery.kind,
                    "charging": battery.charging.filter(|_| !battery.away),
                    "away": battery.away,
                    "seen": battery.seen.filter(|_| battery.away),
                    "label": device.label,
                    "icon": device.icon,
                    "warn": device.warn,
                    "hidden": device.hidden,
                    "pinned": device.pinned,
                    "charged": last_charged(&device.points),
                    "left": seconds_left(&device.points, now).filter(|_| !battery.away),
                })
            })
            .collect()
    }
}

fn kind_of(name: &str) -> &'static str {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&[
        "buds",
        "headphone",
        "headset",
        "airpods",
        "pro x 2",
        "arctis",
        "blackshark",
        "wh-",
        "wf-",
    ]) {
        "headphones"
    } else if has(&[
        "mouse",
        "deathadder",
        "viper",
        "basilisk",
        "naga",
        "cobra",
        "mx master",
        "mx anywhere",
    ]) {
        "mouse"
    } else if has(&["keyboard", "keys", "blackwidow", "deathstalker"]) {
        "keyboard"
    } else if has(&["controller", "gamepad", "dualsense", "dualshock", "8bitdo"]) {
        "controller"
    } else if has(&["phone", "galaxy", "ultra", "pixel"]) {
        "phone"
    } else {
        "other"
    }
}

fn property(set: &DeviceList, device: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut kind = DEVPROPTYPE::default();
    let mut buffer = [0; 512];
    let mut length = 0;
    unsafe {
        SetupDiGetDevicePropertyW(
            set.0,
            device,
            key,
            &mut kind,
            Some(&mut buffer),
            Some(&mut length),
            0,
        )
        .ok()?;
    }
    (length > 0).then(|| buffer[..length as usize].to_vec())
}

fn text(bytes: &[u8]) -> String {
    let letters = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|letter| *letter != 0)
        .collect::<Vec<_>>();
    String::from_utf16_lossy(&letters).trim().to_owned()
}

fn bluetooth_address(id: &str) -> Option<String> {
    id.to_ascii_uppercase()
        .split(['_', '&', '\\'])
        .find(|part| part.len() == 12 && part.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(str::to_owned)
}

struct Node {
    address: String,
    name: String,
    level: Option<u8>,
    connected: Option<bool>,
}

fn bluetooth() -> Vec<Battery> {
    let Some(set) = DeviceList::new(None, DIGCF_PRESENT | DIGCF_ALLCLASSES) else {
        return Vec::new();
    };
    let mut nodes = Vec::new();
    for index in 0.. {
        let mut device = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        let mut id = [0; 400];
        unsafe {
            if SetupDiEnumDeviceInfo(set.0, index, &mut device).is_err() {
                break;
            }
            if SetupDiGetDeviceInstanceIdW(set.0, &device, Some(&mut id), None).is_err() {
                continue;
            }
        }
        let id = String::from_utf16_lossy(&id);
        let id = id.trim_end_matches('\0');
        if !id.to_ascii_uppercase().starts_with("BTH") {
            continue;
        }
        let Some(address) = bluetooth_address(id) else {
            continue;
        };
        let connected = property(&set, &device, &BLUETOOTH_CONNECTED).map(|value| value[0] != 0);
        let level = property(&set, &device, &BLUETOOTH_LEVEL).map(|value| value[0]);
        if level.is_some() || connected == Some(true) {
            nodes.push(Node {
                address,
                name: property(&set, &device, &DEVPKEY_Device_FriendlyName)
                    .map(|name| text(&name))
                    .unwrap_or_default(),
                level,
                connected,
            });
        }
    }
    known_batteries(nodes)
}

fn known_batteries(nodes: Vec<Node>) -> Vec<Battery> {
    let connected = nodes
        .iter()
        .filter(|node| node.connected == Some(true))
        .map(|node| node.address.clone())
        .collect::<Vec<_>>();
    let mut best = BTreeMap::<String, Node>::new();
    for node in nodes {
        if !node.level.is_some_and(|level| level <= 100) {
            continue;
        }
        let rank = |node: &Node| {
            (
                node.connected == Some(true),
                kind_of(&node.name) != "other",
                std::cmp::Reverse(node.name.len()),
            )
        };
        match best.get(&node.address) {
            Some(known) if rank(known) >= rank(&node) => {}
            _ => {
                best.insert(node.address.clone(), node);
            }
        }
    }
    best.into_values()
        .filter_map(|node| {
            let name = node
                .name
                .trim_end_matches(" Hands-Free AG")
                .trim_end_matches(" Hands-Free")
                .trim_end_matches(" Avrcp Transport")
                .to_owned();
            Some(Battery {
                kind: kind_of(&name),
                level: node.level?,
                away: !connected.contains(&node.address),
                name,
                charging: None,
                seen: None,
            })
        })
        .collect()
}

fn interfaces(set: &DeviceList, class: &GUID) -> Vec<String> {
    let mut paths = Vec::new();
    for index in 0.. {
        let mut interface = SP_DEVICE_INTERFACE_DATA {
            cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        let mut buffer = [0u64; 256];
        let detail = buffer
            .as_mut_ptr()
            .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        unsafe {
            if SetupDiEnumDeviceInterfaces(set.0, None, class, index, &mut interface).is_err() {
                break;
            }
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                set.0,
                &interface,
                Some(detail),
                size_of_val(&buffer) as u32,
                None,
                None,
            )
            .is_ok()
            {
                let path = PCWSTR(std::ptr::addr_of!((*detail).DevicePath).cast());
                paths.push(path.to_string().unwrap_or_default().to_lowercase());
            }
        }
    }
    paths
}

fn razer(info: &hid::Info) -> Option<Battery> {
    let device = hid::open(&info.path, 0, FILE_FLAGS_AND_ATTRIBUTES(0))?;
    if info.feature != RAZER_REPORT {
        return None;
    }
    let level = razer_ask(&device, 0x80).filter(|raw| *raw != 0)?;
    let name = hid::product_name(&device).unwrap_or_else(|| "Razer device".to_owned());
    Some(Battery {
        kind: kind_of(&name),
        level: (f64::from(level) * 100. / 255.).round() as u8,
        name,
        charging: razer_ask(&device, 0x84).map(|raw| raw != 0),
        away: false,
        seen: None,
    })
}

fn razer_ask(device: &Handle, command: u8) -> Option<u8> {
    [0x1f, 0x3f, 0xff].into_iter().find_map(|transaction| {
        let mut question = razer_report(transaction, command);
        for _ in 0..4 {
            unsafe {
                if !HidD_SetFeature(device.0, question.as_mut_ptr().cast(), RAZER_REPORT as u32) {
                    return None;
                }
                thread::sleep(Duration::from_millis(20));
                let mut answer = [0u8; RAZER_REPORT];
                if !HidD_GetFeature(device.0, answer.as_mut_ptr().cast(), RAZER_REPORT as u32) {
                    return None;
                }
                match answer[1] {
                    2 if answer[7] == 0x07 && answer[8] == command => return Some(answer[10]),
                    1 => thread::sleep(Duration::from_millis(30)),
                    _ => return None,
                }
            }
        }
        None
    })
}

fn razer_report(transaction: u8, command: u8) -> [u8; RAZER_REPORT] {
    let mut report = [0; RAZER_REPORT];
    report[2] = transaction;
    report[6] = 0x02;
    report[7] = 0x07;
    report[8] = command;
    report[89] = report[3..=88].iter().fold(0, |sum, byte| sum ^ byte);
    report
}

fn headset_level(answer: &[u8; HEADSET_REPORT]) -> Option<(u8, bool)> {
    (answer[0] == 0x51 && answer[1] == 0x0b && answer[8] == 0x04 && answer[10] <= 100)
        .then(|| (answer[10], answer[12] == 0x02))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(address: &str, name: &str, level: Option<u8>, connected: Option<bool>) -> Node {
        Node {
            address: address.to_owned(),
            name: name.to_owned(),
            level,
            connected,
        }
    }

    #[test]
    fn a_device_that_is_away_keeps_its_last_level() {
        let found = known_batteries(vec![
            node("AA", "Phone", None, Some(true)),
            node("AA", "Phone Hands-Free AG", Some(41), None),
            node("BB", "Xbox Wireless Controller", Some(80), Some(false)),
        ]);
        let mut shelf = Shelf::default();
        let list = shelf.update(found, 100);
        assert_eq!(
            list[0],
            json!({"name": "Phone", "level": 41, "kind": "phone", "charging": null, "away": false, "seen": null, "label": null, "icon": null, "warn": null, "hidden": false, "pinned": false, "charged": null, "left": null})
        );
        assert_eq!(
            list[1],
            json!({"name": "Xbox Wireless Controller", "level": 80, "kind": "controller", "charging": null, "away": true, "seen": null, "label": null, "icon": null, "warn": null, "hidden": false, "pinned": false, "charged": null, "left": null})
        );
        let later = shelf.update(Vec::new(), 160);
        assert_eq!(later[0]["away"], true);
        assert_eq!(later[0]["seen"], 100);
    }

    #[test]
    fn a_device_that_sleeps_through_a_restart_keeps_its_last_level() {
        let store = std::sync::Arc::new(Store::default());
        store.kept.lock().unwrap().insert(
            "Razer Viper".to_owned(),
            Kept {
                points: vec![point(100, 74, false), point(200, 73, false)],
                ..Default::default()
            },
        );
        let mut shelf = Shelf::new(store);
        let asleep = shelf.update(Vec::new(), 300);
        assert_eq!(
            [&asleep[0]["name"], &asleep[0]["kind"]],
            ["Razer Viper", "mouse"]
        );
        assert_eq!(asleep[0]["level"], 73);
        assert_eq!(asleep[0]["away"], true);
        assert_eq!(asleep[0]["seen"], 200);
        let awake = Battery::new("Razer Viper".to_owned(), 72, "mouse", Some(false));
        let list = shelf.update(vec![awake], 400);
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["level"], 72);
        assert_eq!(list[0]["away"], false);
    }

    #[test]
    fn a_device_not_seen_for_weeks_is_left_out_until_it_returns() {
        let store = std::sync::Arc::new(Store::default());
        for (name, level, pinned) in [("Old Mouse", 3, false), ("Pinned Mouse", 5, true)] {
            store.kept.lock().unwrap().insert(
                name.to_owned(),
                Kept {
                    points: vec![point(100, level, false)],
                    pinned,
                    ..Default::default()
                },
            );
        }
        let mut shelf = Shelf::new(store.clone());
        let later = 101 + GONE_AFTER;
        let list = shelf.update(Vec::new(), later);
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["name"], "Pinned Mouse");
        assert_eq!(
            report(&store.kept.lock().unwrap(), later),
            "Pinned Mouse is at 5%"
        );
        let back = Battery::new("Old Mouse".to_owned(), 3, "mouse", Some(false));
        let list = shelf.update(vec![back], later);
        assert_eq!(list.as_array().unwrap().len(), 2);
        assert_eq!(
            report(&store.kept.lock().unwrap(), later),
            "Old Mouse is at 3%"
        );
    }

    fn point(at: u64, level: u8, charging: bool) -> Point {
        Point {
            at,
            level,
            charging,
        }
    }

    #[test]
    fn time_left_comes_from_the_drain_since_the_last_charge() {
        let points = [
            point(0, 100, true),
            point(1_000, 90, false),
            point(4_600, 80, false),
        ];
        assert_eq!(seconds_left(&points, 4_600), Some(28_800));
        assert_eq!(last_charged(&points), Some(0));
        assert_eq!(seconds_left(&points[..2], 1_000), None);
        assert_eq!(seconds_left(&[point(0, 50, true)], 10), None);
    }

    #[test]
    fn a_device_keeps_the_name_and_warning_it_was_given() {
        let next = changed(
            &Kept::default(),
            &json!({"label": " Desk mouse ", "warn": 30, "icon": "nonsense"}),
        )
        .unwrap();
        assert_eq!(next.label.as_deref(), Some("Desk mouse"));
        assert_eq!((next.warn, next.icon), (Some(30), None));
        assert!(changed(&Kept::default(), &json!({"warn": 100})).is_err());
    }

    #[test]
    fn addresses_come_from_both_bluetooth_id_shapes() {
        assert_eq!(
            bluetooth_address(r"BTHENUM\DEV_0011223344AA\7&1").as_deref(),
            Some("0011223344AA")
        );
        assert_eq!(
            bluetooth_address(r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0001\7&1&0&0011223344AA_C00000000").as_deref(),
            Some("0011223344AA")
        );
    }

    #[test]
    fn the_razer_checksum_covers_the_command() {
        assert_eq!(razer_report(0x1f, 0x80)[89], 0x02 ^ 0x07 ^ 0x80);
    }

    #[test]
    fn headset_answers_are_told_apart_from_events() {
        let mut answer = [0; HEADSET_REPORT];
        answer[..13].copy_from_slice(&[0x51, 0x0b, 0, 0x03, 0x1a, 0, 0, 0, 0x04, 0, 76, 0, 2]);
        assert_eq!(headset_level(&answer), Some((76, true)));
        answer[1] = 0x05;
        assert_eq!(headset_level(&answer), None);
    }

    #[test]
    #[ignore = "prints the batteries of the devices on this PC"]
    fn show_this_pc() {
        println!("{:#}", Shelf::default().read());
    }
}
