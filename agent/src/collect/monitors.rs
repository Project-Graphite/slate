use crate::hub::Hub;
use crate::wait::until;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Devices::Display::{
    CapabilitiesRequestAndCapabilitiesReply, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, DestroyPhysicalMonitor,
    DisplayConfigGetDeviceInfo, GetCapabilitiesStringLength, GetDisplayConfigBufferSizes,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, PHYSICAL_MONITOR, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
    SetVCPFeature,
};
use windows::Win32::Foundation::{HANDLE, LPARAM, RECT};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::BOOL;

const BRIGHTNESS: u8 = 0x10;
const CONTRAST: u8 = 0x12;
const INPUT: u8 = 0x60;
const POWER: u8 = 0xd6;
const ON: u32 = 1;
const SETTLE: Duration = Duration::from_millis(700);
const PATIENCE: Duration = Duration::from_secs(3);

type Features = HashMap<u8, Vec<u8>>;

struct Screen {
    id: String,
    name: String,
    number: u32,
    primary: bool,
    handle: HANDLE,
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = unsafe { DestroyPhysicalMonitor(self.handle) };
    }
}

#[derive(Clone, Default)]
struct Shown {
    id: String,
    name: String,
    number: u32,
    primary: bool,
    brightness: Option<(u32, u32)>,
    contrast: Option<(u32, u32)>,
    input: Option<(u8, Vec<u8>)>,
    power: Option<(u32, Vec<u8>)>,
}

#[derive(Default)]
struct Known {
    features: HashMap<String, Option<Features>>,
    missed: HashMap<String, u8>,
    shown: Vec<Shown>,
    dragged: Option<Instant>,
    told: bool,
}

#[derive(Default)]
pub struct Monitors {
    known: Mutex<Known>,
}

impl Monitors {
    pub fn run(&self, hub: &Hub) -> ! {
        hub.collect("monitors", Duration::from_secs(30), || Some(self.state()))
    }

    fn state(&self) -> Value {
        loop {
            while let Some(left) = self.unsettled() {
                std::thread::sleep(left);
            }
            let started = Instant::now();
            let mut known = self.known.lock().unwrap();
            if !std::mem::take(&mut known.told) {
                known.refresh();
            }
            if known.dragged.is_none_or(|dragged| dragged < started) {
                return json!({"monitors": known.shown.iter().map(Shown::json).collect::<Vec<_>>()});
            }
        }
    }

    fn unsettled(&self) -> Option<Duration> {
        let dragged = self.known.lock().unwrap().dragged?;
        SETTLE
            .checked_sub(dragged.elapsed())
            .filter(|left| !left.is_zero())
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        let action = message["act"].as_str().unwrap_or_default();
        let mut known = self.known.lock().unwrap();
        if known.shown.is_empty() {
            known.refresh();
        }
        match action {
            "monitor.brightness" => known.level(message, BRIGHTNESS, "brightness"),
            "monitor.contrast" => known.level(message, CONTRAST, "contrast"),
            "monitor.input" | "monitor.on" | "monitor.off" => {
                let id = message["monitor"]
                    .as_str()
                    .ok_or_else(|| format!("{action} needs monitor"))?;
                match action {
                    "monitor.input" => {
                        let wanted = message["value"]
                            .as_u64()
                            .ok_or("monitor.input needs value")?;
                        known.input(id, wanted)
                    }
                    _ => known.power(id, action == "monitor.on"),
                }
                .map(Value::from)
            }
            _ => Err(format!("unknown action {action}")),
        }
    }
}

impl Known {
    fn refresh(&mut self) {
        self.shown = screens()
            .iter()
            .map(|screen| {
                let features = self
                    .features
                    .entry(screen.id.clone())
                    .or_insert_with(|| capabilities(screen.handle).map(|text| features(&text)));
                let shown = probe(screen, features.as_ref());
                if features.is_none() && shown.brightness.is_some() {
                    let missed = self.missed.entry(screen.id.clone()).or_default();
                    if *missed < 3 {
                        *missed += 1;
                        self.features.remove(&screen.id);
                    }
                }
                shown
            })
            .collect();
    }

    fn level(&mut self, message: &Value, code: u8, what: &str) -> Result<Value, String> {
        let only = message["monitor"].as_str();
        let (value, step) = (message["value"].as_i64(), message["step"].as_i64());
        if value.is_none() && step.is_none() {
            return Err(format!("monitor.{what} needs value"));
        }
        let screens = screens();
        let mut said = Vec::new();
        for shown in &mut self.shown {
            if only.is_some_and(|id| id != shown.id) {
                continue;
            }
            let slot = match code {
                BRIGHTNESS => &mut shown.brightness,
                _ => &mut shown.contrast,
            };
            let Some((current, max)) = *slot else {
                continue;
            };
            let Some(screen) = screens.iter().find(|screen| screen.id == shown.id) else {
                continue;
            };
            let wanted = value
                .unwrap_or_else(|| {
                    let now = read(screen.handle, code).map_or(current, |(now, _)| now);
                    i64::from(percent(now, max)) + step.unwrap_or_default()
                })
                .clamp(0, 100) as u32;
            let raw = (wanted * max + 50) / 100;
            set(screen.handle, code, raw)
                .then_some(())
                .ok_or_else(|| format!("{} did not take the {what}. Try again", shown.name))?;
            *slot = Some((raw, max));
            if message["drag"] == true {
                self.dragged = Some(Instant::now());
            } else if !until(PATIENCE, || {
                read(screen.handle, code).is_some_and(|(now, _)| now == raw)
            }) {
                return Err(format!("{} did not change its {what}", shown.name));
            }
            said.push((shown.name.clone(), percent(raw, max)));
        }
        let Some((name, level)) = said.first() else {
            return Err(format!("No monitor lets the PC change its {what}"));
        };
        if message["drag"] == true {
            return Ok(Value::Null);
        }
        self.dragged = None;
        self.told = true;
        Ok(if said.len() == 1 {
            format!("{name} {what} is {level}%")
        } else if said.iter().all(|(_, other)| other == level) {
            format!("{} is {level}% on every monitor", capital(what))
        } else {
            format!("Changed the {what} of {} monitors", said.len())
        }
        .into())
    }

    fn input(&mut self, id: &str, wanted: u64) -> Result<String, String> {
        let screens = screens();
        let (screen, shown) = find(&screens, &mut self.shown, id)?;
        let Some((current, choices)) = &mut shown.input else {
            return Err(format!("{} does not let the PC pick its input", shown.name));
        };
        let wanted = u8::try_from(wanted)
            .ok()
            .filter(|wanted| choices.contains(wanted))
            .ok_or_else(|| format!("{} does not have that input", shown.name))?;
        let (name, source) = (&shown.name, input_name(wanted));
        set(screen.handle, INPUT, wanted.into())
            .then_some(())
            .ok_or_else(|| format!("{name} did not take the input. Try again"))?;
        let mut seen = None;
        until(PATIENCE, || {
            seen = read(screen.handle, INPUT).map(|(now, _)| now as u8);
            seen == Some(wanted)
        });
        match seen {
            Some(now) if now != wanted => Err(format!(
                "{name} stayed on {}. Check that {source} has a signal",
                input_name(now)
            )),
            seen => {
                *current = wanted;
                Ok(match seen {
                    Some(_) => format!("{name} shows {source}"),
                    None => format!("{name} was told to show {source}"),
                })
            }
        }
    }

    fn power(&mut self, id: &str, on: bool) -> Result<String, String> {
        let screens = screens();
        let (screen, shown) = find(&screens, &mut self.shown, id)?;
        let name = &shown.name;
        let Some((state, choices)) = &mut shown.power else {
            return Err(format!("{name} does not let the PC turn it off"));
        };
        let wanted = if on { ON } else { off_value(choices) };
        set(screen.handle, POWER, wanted)
            .then_some(())
            .ok_or_else(|| format!("{name} did not answer. Use its power button"))?;
        let mut seen = None;
        until(PATIENCE, || {
            seen = read(screen.handle, POWER).map(|(now, _)| now & 0xff);
            seen.is_some_and(|now| (now == ON) == on)
        });
        match seen {
            Some(now) if (now == ON) != on => {
                Err(format!("{name} stayed {}", if on { "off" } else { "on" }))
            }
            None if on => Err(format!("{name} did not answer. Use its power button")),
            _ => {
                *state = wanted;
                Ok(format!("{name} is {}", if on { "on" } else { "off" }))
            }
        }
    }
}

fn find<'a>(
    screens: &'a [Screen],
    shown: &'a mut [Shown],
    id: &str,
) -> Result<(&'a Screen, &'a mut Shown), String> {
    screens
        .iter()
        .find(|screen| screen.id == id)
        .zip(shown.iter_mut().find(|shown| shown.id == id))
        .ok_or_else(|| "That monitor is not connected".to_owned())
}

impl Shown {
    fn json(&self) -> Value {
        let mut shown = Map::from_iter([
            ("id".to_owned(), self.id.clone().into()),
            ("name".to_owned(), self.name.clone().into()),
            ("number".to_owned(), self.number.into()),
            ("primary".to_owned(), self.primary.into()),
        ]);
        for (key, level) in [("brightness", self.brightness), ("contrast", self.contrast)] {
            if let Some((current, max)) = level {
                shown.insert(key.to_owned(), percent(current, max).into());
            }
        }
        if let Some((current, choices)) = &self.input {
            let choices = choices
                .iter()
                .map(|value| json!({"value": value, "name": input_name(*value)}))
                .collect::<Vec<_>>();
            shown.insert(
                "input".to_owned(),
                json!({"value": current, "name": input_name(*current), "choices": choices}),
            );
        }
        if let Some((state, _)) = self.power {
            shown.insert("on".to_owned(), (state == ON).into());
        }
        shown.into()
    }
}

fn probe(screen: &Screen, features: Option<&Features>) -> Shown {
    let listed = |code| features.and_then(|features| features.get(&code));
    let level = |code| {
        (features.is_none() || listed(code).is_some())
            .then(|| read(screen.handle, code))
            .flatten()
            .filter(|(_, max)| *max > 0)
    };
    let choice = |code, mask: u32| {
        let choices = listed(code).filter(|choices| !choices.is_empty())?;
        let (current, _) = read(screen.handle, code)?;
        Some((current & mask, choices.clone()))
    };
    Shown {
        id: screen.id.clone(),
        name: screen.name.clone(),
        number: screen.number,
        primary: screen.primary,
        brightness: level(BRIGHTNESS),
        contrast: level(CONTRAST),
        input: choice(INPUT, 0xff).map(|(current, choices)| (current as u8, choices)),
        power: choice(POWER, 0xff),
    }
}

fn percent(current: u32, max: u32) -> u32 {
    (current.min(max) * 100 + max / 2) / max
}

fn off_value(choices: &[u8]) -> u32 {
    if choices.contains(&4) { 4 } else { 5 }
}

pub fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn input_name(value: u8) -> String {
    let (kind, number) = match value {
        0x01 | 0x02 => ("VGA", value),
        0x03 | 0x04 => ("DVI", value - 2),
        0x0f | 0x10 => ("DisplayPort", value - 0x0e),
        0x11 | 0x12 => ("HDMI", value - 0x10),
        0x1b => return "USB-C".to_owned(),
        _ => return format!("Input {value}"),
    };
    format!("{kind} {number}")
}

fn features(capabilities: &str) -> Features {
    let mut found = Features::new();
    let Some(start) = capabilities.find("vcp(") else {
        return found;
    };
    let mut depth = 0;
    let mut code = None;
    let mut word = String::new();
    for letter in capabilities[start + 4..].chars() {
        if letter.is_ascii_hexdigit() {
            word.push(letter);
            if word.len() < 2 {
                continue;
            }
        }
        if let Ok(value) = u8::from_str_radix(&word, 16) {
            if depth == 0 {
                found.entry(value).or_default();
                code = Some(value);
            } else if depth == 1
                && let Some(choices) = code.and_then(|code| found.get_mut(&code))
            {
                choices.push(value);
            }
        }
        word.clear();
        match letter {
            '(' => depth += 1,
            ')' if depth == 0 => break,
            ')' => depth -= 1,
            _ => {}
        }
    }
    found
}

fn twice<T>(mut ask: impl FnMut() -> Option<T>) -> Option<T> {
    ask().or_else(|| {
        std::thread::sleep(Duration::from_millis(60));
        ask()
    })
}

fn read(handle: HANDLE, code: u8) -> Option<(u32, u32)> {
    twice(|| {
        let (mut current, mut max) = (0, 0);
        (unsafe {
            GetVCPFeatureAndVCPFeatureReply(handle, code, None, &mut current, Some(&mut max))
        } != 0)
            .then_some((current, max))
    })
}

fn set(handle: HANDLE, code: u8, value: u32) -> bool {
    twice(|| (unsafe { SetVCPFeature(handle, code, value) } != 0).then_some(())).is_some()
}

fn capabilities(handle: HANDLE) -> Option<String> {
    twice(|| unsafe {
        let mut length = 0;
        if GetCapabilitiesStringLength(handle, &mut length) == 0 || length == 0 {
            return None;
        }
        let mut text = vec![0; length as usize];
        (CapabilitiesRequestAndCapabilitiesReply(handle, &mut text) != 0)
            .then(|| String::from_utf8_lossy(&text).into_owned())
    })
}

fn wide(text: &[u16]) -> String {
    let end = text.iter().position(|letter| *letter == 0);
    String::from_utf16_lossy(&text[..end.unwrap_or(text.len())])
}

unsafe extern "system" fn gather(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    unsafe { &mut *(list.0 as *mut Vec<HMONITOR>) }.push(monitor);
    true.into()
}

pub fn any_dims() -> bool {
    screens()
        .iter()
        .any(|screen| read(screen.handle, 0x10).is_some())
}

fn attached() -> Vec<(HMONITOR, MONITORINFOEXW)> {
    let mut monitors = Vec::<HMONITOR>::new();
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(gather),
            LPARAM((&raw mut monitors) as isize),
        )
    };
    monitors
        .into_iter()
        .filter_map(|monitor| {
            let mut about = MONITORINFOEXW::default();
            about.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            unsafe { GetMonitorInfoW(monitor, (&raw mut about).cast::<MONITORINFO>()) }
                .as_bool()
                .then_some((monitor, about))
        })
        .collect()
}

pub fn shared_tile(place: usize) -> Option<usize> {
    let attached = attached();
    let (_, about) = attached.get(place.checked_sub(1)?)?;
    let listed = attached
        .iter()
        .map(|(_, about)| wide(&about.szDevice))
        .collect::<Vec<_>>();
    let directx = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }.map_or_else(
        |_| Vec::new(),
        |factory| {
            (0..)
                .map_while(|at| unsafe { factory.EnumAdapters1(at) }.ok())
                .flat_map(|adapter| {
                    (0..).map_while(move |at| unsafe { adapter.EnumOutputs(at) }.ok())
                })
                .filter_map(|output| unsafe { output.GetDesc() }.ok())
                .filter(|output| output.AttachedToDesktop.as_bool())
                .map(|output| wide(&output.DeviceName))
                .collect()
        },
    );
    tile(&wide(&about.szDevice), &listed, &directx)
}

fn tile(wanted: &str, listed: &[String], directx: &[String]) -> Option<usize> {
    let order = match listed {
        [_] => listed,
        _ if listed.len() == directx.len() => directx,
        _ => return None,
    };
    order
        .iter()
        .position(|name| name == wanted)
        .map(|at| at + 1)
}

fn id(source: &str, targets: &[(String, String, String)]) -> String {
    targets
        .iter()
        .find(|target| target.0 == source)
        .map_or(source, |target| &target.2)
        .to_owned()
}

pub fn named(name: &str) -> Option<(HMONITOR, RECT)> {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    attached()
        .into_iter()
        .find(|(_, about)| wide(&about.szDevice) == name)
        .map(|(monitor, about)| (monitor, about.monitorInfo.rcMonitor))
}

pub fn areas() -> Vec<RECT> {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    attached()
        .into_iter()
        .map(|(_, about)| about.monitorInfo.rcMonitor)
        .collect()
}

pub fn choices() -> Vec<Value> {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let targets = targets();
    let mut found = attached().into_iter().zip(1..).collect::<Vec<_>>();
    found.sort_by_key(|((_, about), _)| {
        let work = about.monitorInfo.rcWork;
        (work.left, work.top)
    });
    found
        .iter()
        .zip(1..)
        .map(|(((_, about), place), number)| {
            let (source, area) = (wide(&about.szDevice), about.monitorInfo.rcMonitor);
            let screen = format!("Screen {number}");
            let size = format!("{} × {}", area.right - area.left, area.bottom - area.top);
            let main = about.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
            json!({
                "screen": place,
                "id": id(&source, &targets),
                "name": targets
                    .iter()
                    .find(|target| target.0 == source && !target.1.is_empty())
                    .map_or(&screen, |target| &target.1),
                "detail": format!("{screen}, {size}{}", if main { ", main" } else { "" }),
            })
        })
        .collect()
}

fn screens() -> Vec<Screen> {
    let targets = targets();
    let mut screens = Vec::new();
    let mut attached = attached();
    attached.sort_by_key(|(_, about)| {
        let work = about.monitorInfo.rcWork;
        (work.left, work.top)
    });
    for ((monitor, about), number) in attached.into_iter().zip(1..) {
        let source = wide(&about.szDevice);
        let mut count = 0;
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count) }.is_err() {
            continue;
        }
        let mut physical = vec![PHYSICAL_MONITOR::default(); count as usize];
        if unsafe { GetPhysicalMonitorsFromHMONITOR(monitor, &mut physical) }.is_err() {
            continue;
        }
        let mut named = targets.iter().filter(|target| target.0 == source);
        for (index, physical) in physical.iter().enumerate() {
            let target = named.next();
            screens.push(Screen {
                id: target.map_or_else(|| format!("{source}#{index}"), |target| target.2.clone()),
                name: target
                    .map(|target| target.1.clone())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| format!("Display {number}")),
                number,
                primary: about.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                handle: physical.hPhysicalMonitor,
            });
        }
    }
    screens
}

fn targets() -> Vec<(String, String, String)> {
    let header = |kind: DISPLAYCONFIG_DEVICE_INFO_TYPE, size, adapter, id| {
        DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: kind,
            size: size as u32,
            adapterId: adapter,
            id,
        }
    };
    let (mut paths, mut modes) = (0, 0);
    if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) }
        .is_err()
    {
        return Vec::new();
    }
    let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
    let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
    if unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path.as_mut_ptr(),
            &mut modes,
            mode.as_mut_ptr(),
            None,
        )
    }
    .is_err()
    {
        return Vec::new();
    }
    path.iter()
        .take(paths as usize)
        .filter_map(|path| {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: header(
                    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(),
                    path.sourceInfo.adapterId,
                    path.sourceInfo.id,
                ),
                ..Default::default()
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: header(
                    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(),
                    path.targetInfo.adapterId,
                    path.targetInfo.id,
                ),
                ..Default::default()
            };
            (unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } == 0
                && unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } == 0)
                .then(|| {
                    (
                        wide(&source.viewGdiDeviceName),
                        wide(&target.monitorFriendlyDeviceName),
                        wide(&target.monitorDevicePath),
                    )
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_pressed_in_the_order_discord_lists_the_screens() {
        let order = |names: [&str; 2]| names.map(str::to_owned);
        let (ab, ba) = (order(["a", "b"]), order(["b", "a"]));
        assert_eq!(super::tile("b", &ab, &ab), Some(2));
        assert_eq!(super::tile("b", &ab, &ba), Some(1));
        assert_eq!(super::tile("b", &ab, &ba[..1]), None);
        assert_eq!(super::tile("a", &ab[..1], &[]), Some(1));
    }

    #[test]
    fn capabilities_list_the_features_and_their_values() {
        let found = features(
            "(prot(monitor)type(lcd)model(X)cmds(01 02 03)vcp(02 04 10 12 14(05 08 0B) 60(0F 1112) D6(01 04 05) E0(00(01) 02))mccs_ver(2.1))",
        );
        assert_eq!(found[&BRIGHTNESS], Vec::<u8>::new());
        assert_eq!(found[&INPUT], [0x0f, 0x11, 0x12]);
        assert_eq!(found[&POWER], [1, 4, 5]);
        assert_eq!(found[&0xe0], [0, 2]);
        assert!(!found.contains_key(&0x01));
        assert!(features("(prot(monitor))").is_empty());
    }

    #[test]
    fn inputs_read_like_the_ports_and_off_uses_what_the_monitor_lists() {
        assert_eq!(input_name(0x0f), "DisplayPort 1");
        assert_eq!(input_name(0x12), "HDMI 2");
        assert_eq!(input_name(0x04), "DVI 2");
        assert_eq!(input_name(0x42), "Input 66");
        assert_eq!(off_value(&[1, 4, 5]), 4);
        assert_eq!(off_value(&[1, 5]), 5);
        assert_eq!(percent(128, 255), 50);
        assert_eq!(percent(300, 100), 100);
    }

    #[test]
    fn a_monitor_shows_only_what_it_supports() {
        let shown = Shown {
            brightness: Some((40, 80)),
            ..Shown::default()
        }
        .json();
        assert_eq!(shown["brightness"], 50);
        for missing in ["contrast", "input", "on"] {
            assert!(shown.get(missing).is_none(), "{missing}");
        }
    }

    #[test]
    fn a_change_is_told_without_reading_every_monitor_again() {
        let monitors = Monitors::default();
        *monitors.known.lock().unwrap() = Known {
            shown: vec![Shown {
                id: "made up".to_owned(),
                brightness: Some((30, 100)),
                ..Shown::default()
            }],
            told: true,
            ..Known::default()
        };
        assert_eq!(monitors.state()["monitors"][0]["brightness"], 30);
        assert!(!monitors.known.lock().unwrap().told);
    }

    #[test]
    #[ignore = "reads this PC's monitors"]
    fn show_the_monitors() {
        let monitors = Monitors::default();
        let started = Instant::now();
        println!("{:#}", monitors.state());
        println!("first read {:?}", started.elapsed());
        let started = Instant::now();
        monitors.state();
        println!("second read {:?}", started.elapsed());
        for (id, features) in &monitors.known.lock().unwrap().features {
            println!("{id}: {features:?}");
        }
    }
}
