use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::thread;
use std::time::Duration;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO,
    SETUP_DI_GET_CLASS_DEVS_FLAGS, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
    SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW,
    SetupDiGetDeviceInterfaceDetailW, SetupDiGetDevicePropertyW,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetFeature, HidD_GetHidGuid,
    HidD_GetPreparsedData, HidD_GetProductString, HidD_SetFeature, HidP_GetCaps,
    PHIDP_PREPARSED_DATA,
};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_FriendlyName, DEVPROPTYPE};
use windows::Win32::Foundation::{
    CloseHandle, DEVPROPKEY, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{GUID, HSTRING, PCWSTR};

const BLUETOOTH_LEVEL: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};
const BLUETOOTH_CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
    pid: 15,
};
const RAZER: &str = "vid_1532";
const PRO_X_2: &str = "vid_046d&pid_0af7";
const RAZER_REPORT: usize = 91;
const HEADSET_REPORT: usize = 64;
const HEADSET_QUESTION: [u8; 10] = [0x51, 0x08, 0x00, 0x03, 0x1a, 0x00, 0x03, 0x00, 0x04, 0x0a];

struct Battery {
    name: String,
    level: u8,
    kind: &'static str,
    charging: Option<bool>,
    away: bool,
    seen: Option<u64>,
}

#[derive(Default)]
pub struct Shelf(BTreeMap<String, Battery>);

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
    pub fn read(&mut self) -> Value {
        let mut found = bluetooth();
        for path in hid_paths() {
            if path.contains(RAZER) {
                found.extend(razer(&path));
            } else if path.contains(PRO_X_2) {
                found.extend(pro_x_2(&path));
            }
        }
        found.extend(laptop());
        self.update(found, crate::server::now_ms() / 1_000)
    }

    fn update(&mut self, found: Vec<Battery>, now: u64) -> Value {
        for known in self.0.values_mut() {
            known.away = true;
        }
        for mut battery in found {
            battery.seen = if battery.away {
                self.0.get(&battery.name).and_then(|known| known.seen)
            } else {
                Some(now)
            };
            self.0.insert(battery.name.clone(), battery);
        }
        let mut list = self.0.values().collect::<Vec<_>>();
        list.sort_by_key(|battery| (battery.charging == Some(true), battery.level));
        list.into_iter()
            .map(|battery| {
                json!({
                    "name": battery.name,
                    "level": battery.level,
                    "kind": battery.kind,
                    "charging": battery.charging.filter(|_| !battery.away),
                    "away": battery.away,
                    "seen": battery.seen.filter(|_| battery.away),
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

fn hid_paths() -> Vec<String> {
    let class = unsafe { HidD_GetHidGuid() };
    let Some(set) = DeviceList::new(Some(&class), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) else {
        return Vec::new();
    };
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
            if SetupDiEnumDeviceInterfaces(set.0, None, &class, index, &mut interface).is_err() {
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

fn open(path: &str, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Option<Handle> {
    unsafe {
        CreateFileW(
            &HSTRING::from(path),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
        .ok()
        .map(Handle)
    }
}

fn capabilities(device: &Handle) -> Option<HIDP_CAPS> {
    unsafe {
        let mut data = PHIDP_PREPARSED_DATA::default();
        if !HidD_GetPreparsedData(device.0, &mut data) {
            return None;
        }
        let mut found = HIDP_CAPS::default();
        let status = HidP_GetCaps(data, &mut found);
        HidD_FreePreparsedData(data);
        (status == HIDP_STATUS_SUCCESS).then_some(found)
    }
}

fn product_name(device: &Handle) -> Option<String> {
    let mut buffer = [0u8; 252];
    unsafe {
        HidD_GetProductString(device.0, buffer.as_mut_ptr().cast(), buffer.len() as u32)
            .then(|| text(&buffer))
            .filter(|name| !name.is_empty())
    }
}

fn razer(path: &str) -> Option<Battery> {
    let device = open(path, 0, FILE_FLAGS_AND_ATTRIBUTES(0))?;
    if capabilities(&device)?.FeatureReportByteLength as usize != RAZER_REPORT {
        return None;
    }
    let level = razer_ask(&device, 0x80).filter(|raw| *raw != 0)?;
    let name = product_name(&device).unwrap_or_else(|| "Razer device".to_owned());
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

fn pro_x_2(path: &str) -> Option<Battery> {
    let device = open(path, 0, FILE_FLAGS_AND_ATTRIBUTES(0))?;
    let shape = capabilities(&device)?;
    if shape.UsagePage != 0xffa0
        || shape.OutputReportByteLength as usize != HEADSET_REPORT
        || shape.InputReportByteLength as usize != HEADSET_REPORT
    {
        return None;
    }
    let line = open(path, GENERIC_READ.0 | GENERIC_WRITE.0, FILE_FLAG_OVERLAPPED)?;
    let mut question = [0; HEADSET_REPORT];
    question[..HEADSET_QUESTION.len()].copy_from_slice(&HEADSET_QUESTION);
    transfer(&line, &mut question, true)?;
    let (level, charging) = (0..6).find_map(|_| {
        let mut answer = [0; HEADSET_REPORT];
        transfer(&line, &mut answer, false)?;
        headset_level(&answer)
    })?;
    Some(Battery {
        name: "PRO X 2 LIGHTSPEED".to_owned(),
        level,
        kind: "headphones",
        charging: Some(charging),
        away: false,
        seen: None,
    })
}

fn headset_level(answer: &[u8; HEADSET_REPORT]) -> Option<(u8, bool)> {
    (answer[0] == 0x51 && answer[1] == 0x0b && answer[8] == 0x04 && answer[10] <= 100)
        .then(|| (answer[10], answer[12] == 0x02))
}

fn transfer(device: &Handle, buffer: &mut [u8], write: bool) -> Option<usize> {
    unsafe {
        let event = Handle(CreateEventW(None, true, false, None).ok()?);
        let mut state = OVERLAPPED {
            hEvent: event.0,
            ..Default::default()
        };
        let started = if write {
            WriteFile(device.0, Some(buffer), None, Some(&mut state))
        } else {
            ReadFile(device.0, Some(buffer), None, Some(&mut state))
        };
        if let Err(error) = started
            && error.code() != ERROR_IO_PENDING.to_hresult()
        {
            return None;
        }
        let finished = WaitForSingleObject(event.0, 400) == WAIT_OBJECT_0;
        if !finished {
            let _ = CancelIoEx(device.0, Some(&state));
        }
        let mut length = 0;
        let completed = GetOverlappedResult(device.0, &state, &mut length, true).is_ok();
        (finished && completed).then_some(length as usize)
    }
}

fn laptop() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    (status.BatteryFlag & 128 == 0 && status.BatteryLifePercent <= 100).then(|| Battery {
        name: crate::server::computer_name(),
        level: status.BatteryLifePercent,
        kind: "laptop",
        charging: Some(status.ACLineStatus == 1),
        away: false,
        seen: None,
    })
}

const _: () = assert!(size_of::<*mut c_void>() == 8);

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
            json!({"name": "Phone", "level": 41, "kind": "phone", "charging": null, "away": false, "seen": null})
        );
        assert_eq!(
            list[1],
            json!({"name": "Xbox Wireless Controller", "level": 80, "kind": "controller", "charging": null, "away": true, "seen": null})
        );
        let later = shelf.update(Vec::new(), 160);
        assert_eq!(later[0]["away"], true);
        assert_eq!(later[0]["seen"], 100);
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
