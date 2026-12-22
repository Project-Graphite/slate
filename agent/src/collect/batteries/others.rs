use super::hid::{self, Info, Line};
use super::{Battery, kind_of};
use std::collections::BTreeMap;
use std::time::Duration;
use windows::Win32::UI::Input::XboxController::{
    BATTERY_DEVTYPE_GAMEPAD, BATTERY_TYPE_DISCONNECTED, BATTERY_TYPE_WIRED,
    XINPUT_BATTERY_INFORMATION, XInputGetBatteryInformation,
};

const PATIENCE: Duration = Duration::from_millis(300);
const CORSAIR: u16 = 0x1b1c;
const STEELSERIES: u16 = 0x1038;
const HP: u16 = 0x03f0;
const SONY: u16 = 0x054c;

fn found(line: &Line, fallback: &str, level: u8, charging: Option<bool>) -> Battery {
    let name = line.name().unwrap_or_else(|| fallback.to_owned());
    Battery::new(name, level.min(100), "headphones", charging)
}

struct Arctis {
    products: &'static [u16],
    ask: [u8; 2],
    level: usize,
    most: u8,
    status: Option<(usize, u8, &'static [u8])>,
}

const ARCTIS: [Arctis; 7] = [
    Arctis {
        products: &[0x12b3, 0x12b6, 0x12d5, 0x12d7],
        ask: [0x06, 0x12],
        level: 3,
        most: 100,
        status: Some((2, 0x01, &[])),
    },
    Arctis {
        products: &[0x1252, 0x1260, 0x1280, 0x12ad],
        ask: [0x06, 0x18],
        level: 2,
        most: 100,
        status: None,
    },
    Arctis {
        products: &[0x220e, 0x2212, 0x2216, 0x2236],
        ask: [0x00, 0xb0],
        level: 2,
        most: 4,
        status: Some((1, 0x01, &[(3)])),
    },
    Arctis {
        products: &[0x2202, 0x2206, 0x223a, 0x227a, 0x22a4],
        ask: [0x00, 0xb0],
        level: 2,
        most: 4,
        status: Some((3, 0x00, &[1, 2])),
    },
    Arctis {
        products: &[0x2258, 0x227e, 0x229e, 0x22a1, 0x22a5, 0x22a9, 0x22ad],
        ask: [0x00, 0xb0],
        level: 2,
        most: 100,
        status: Some((3, 0x00, &[1, 2])),
    },
    Arctis {
        products: &[0x2232, 0x2253, 0x2269, 0x226d],
        ask: [0x00, 0xb0],
        level: 3,
        most: 100,
        status: Some((4, 0xff, &[1])),
    },
    Arctis {
        products: &[0x12e0, 0x12e5],
        ask: [0x06, 0xb0],
        level: 6,
        most: 8,
        status: Some((15, 0x01, &[2])),
    },
];

fn arctis_level(model: &Arctis, answer: &[u8]) -> Option<(u8, Option<bool>)> {
    if answer.len() <= model.level.max(model.status.map_or(0, |status| status.0)) {
        return None;
    }
    if model.products.contains(&0x2232) && answer[1] == 0x02 {
        return None;
    }
    if let Some((at, off, _)) = model.status
        && answer[at] == off
        && !model.products.contains(&0x2232)
    {
        return None;
    }
    let level = u16::from(answer[model.level].min(model.most)) * 100 / u16::from(model.most);
    Some((
        level as u8,
        model
            .status
            .filter(|status| !status.2.is_empty())
            .map(|(at, _, charging)| charging.contains(&answer[at])),
    ))
}

fn steelseries(info: &Info) -> Option<Battery> {
    let model = ARCTIS
        .iter()
        .find(|model| model.products.contains(&info.product))?;
    if !matches!(info.page, 0xff43 | 0xffc0) || info.output == 0 {
        return None;
    }
    let line = Line::open(info)?;
    let (level, charging) = line.ask(&model.ask, PATIENCE, |answer| arctis_level(model, answer))?;
    Some(found(&line, "SteelSeries headset", level, charging))
}

fn hyperx(info: &Info) -> Option<Battery> {
    if info.page < 0xff00 || info.output == 0 {
        return None;
    }
    let line = Line::open(info)?;
    let (level, charging) = match info.product {
        0x018b | 0x0696 => {
            let ask = |command: u8, at: usize| {
                line.ask(&[0x06, 0xff, 0xbb, command, 0], PATIENCE, |answer| {
                    (answer.len() > at && answer[..4] == [0x06, 0xff, 0xbb, command])
                        .then(|| answer[at])
                })
            };
            (ask(2, 7)?, ask(3, 4)? == 1)
        }
        0x098d => {
            let ask = |command: u8| {
                line.ask(&[0x21, 0xbb, command], PATIENCE, |answer| {
                    (answer.len() > 3 && answer[..3] == [0x21, 0xbb, command]).then(|| answer[3])
                })
            };
            (ask(0x0b)?, ask(0x0c)? == 1)
        }
        _ => return None,
    };
    (level <= 100 && level > 0).then(|| found(&line, "HyperX headset", level, Some(charging)))
}

const CORSAIR_DIRECT: u8 = 0x08;
const CORSAIR_DEVICES: [(u16, &str, &str); 45] = [
    (0x0a3d, "Virtuoso SE", "headphones"),
    (0x0a3f, "Virtuoso SE", "headphones"),
    (0x0a41, "Virtuoso", "headphones"),
    (0x0a43, "Virtuoso", "headphones"),
    (0x0a62, "Virtuoso RGB Wireless XT", "headphones"),
    (0x0a69, "HS80 RGB Wireless", "headphones"),
    (0x1b4c, "Ironclaw RGB Wireless", "mouse"),
    (0x1b5e, "Harpoon Wireless", "mouse"),
    (0x1b7e, "Dark Core RGB Pro SE", "mouse"),
    (0x1b80, "Dark Core RGB Pro", "mouse"),
    (0x1b98, "Sabre RGB Pro Wireless", "mouse"),
    (0x1bb2, "Darkstar RGB Wireless", "mouse"),
    (0x1bb5, "M65 RGB Ultra Wireless", "mouse"),
    (0x1bb8, "Nightsabre Wireless", "mouse"),
    (0x1bd6, "M65 RGB Ultra Wireless", "mouse"),
    (0x1bdb, "Scimitar RGB Elite Wireless", "mouse"),
    (0x1bf1, "M75 Wireless", "mouse"),
    (0x1bf2, "M75 Air Wireless", "mouse"),
    (0x2b08, "M75 Wireless", "mouse"),
    (0x2b22, "Scimitar Elite Wireless SE", "mouse"),
    (0x2b2e, "Harpoon V2", "mouse"),
    (0x2b32, "Ironclaw Wireless SE", "mouse"),
    (0x1b6e, "K57 RGB Wireless", "keyboard"),
    (0x1bab, "K100 Air", "keyboard"),
    (0x1bb6, "K70 Pro Mini", "keyboard"),
    (0x2b02, "K70 Core TKL", "keyboard"),
    (0x2b04, "MAKR 75", "keyboard"),
    (0x2b10, "K65 Plus Wireless", "keyboard"),
    (0x2b11, "K65 Plus Wireless", "keyboard"),
    (0x2b23, "K65 Plus Wireless", "keyboard"),
    (0x0a3e, "", ""),
    (0x0a40, "", ""),
    (0x0a42, "", ""),
    (0x0a44, "", ""),
    (0x0a64, "", ""),
    (0x0a6b, "", ""),
    (0x0a73, "", ""),
    (0x1b65, "", ""),
    (0x1b7f, "", ""),
    (0x1b81, "", ""),
    (0x1ba6, "", ""),
    (0x1bdc, "", ""),
    (0x2b00, "", ""),
    (0x2b07, "", ""),
    (0x0000, "", ""),
];

#[derive(Default)]
pub struct Slots {
    connected: u16,
    silent: BTreeMap<u8, u8>,
}

fn bragi_reply(answer: &[u8], target: u8) -> Option<(u8, u16)> {
    (answer.len() >= 6 && answer[1] == target - CORSAIR_DIRECT && answer[2] == 0x02)
        .then(|| (answer[3], u16::from_le_bytes([answer[4], answer[5]])))
}

fn bragi(line: &Line, target: u8, property: u8) -> Option<(u8, u16)> {
    line.ask(&[0x02, target, 0x02, property], PATIENCE, |answer| {
        bragi_reply(answer, target)
    })
}

fn bragi_value(line: &Line, target: u8, property: u8) -> Option<u16> {
    bragi(line, target, property).and_then(|(status, value)| (status == 0).then_some(value))
}

fn bragi_battery(line: &Line, target: u8) -> Option<(u8, bool)> {
    let level = bragi_value(line, target, 0x0f).filter(|level| (10..=1000).contains(level))?;
    let state = bragi_value(line, target, 0x10).filter(|state| (1..=3).contains(state))?;
    (bragi_value(line, target, 0x0f)? == level)
        .then(|| (((level + 5) / 10) as u8, matches!(state, 1 | 3)))
}

fn corsair_battery(product: u16, line: &Line, level: u8, charging: bool) -> Battery {
    match CORSAIR_DEVICES
        .iter()
        .find(|device| device.0 == product && !device.1.is_empty())
    {
        Some((_, name, kind)) => {
            Battery::new(format!("Corsair {name}"), level, kind, Some(charging))
        }
        None => {
            let name = line.name().unwrap_or_else(|| "Corsair device".to_owned());
            let kind = kind_of(&name);
            Battery::new(name, level, kind, Some(charging))
        }
    }
}

fn corsair(info: &Info, slots: &mut Slots) -> Vec<Battery> {
    let listed = CORSAIR_DEVICES
        .iter()
        .find(|device| device.0 == info.product);
    let Some(line) = Line::open(info).filter(|_| listed.is_some()) else {
        return Vec::new();
    };
    if listed.is_some_and(|device| !device.1.is_empty()) {
        return bragi_battery(&line, CORSAIR_DIRECT)
            .map(|(level, charging)| corsair_battery(info.product, &line, level, charging))
            .into_iter()
            .collect();
    }
    let Some(connected) =
        bragi_value(&line, CORSAIR_DIRECT, 0x36).filter(|connected| connected & !0x3e == 0)
    else {
        return Vec::new();
    };
    let settled = connected & std::mem::replace(&mut slots.connected, connected);
    let mut found = Vec::new();
    for slot in 1..=5 {
        let target = CORSAIR_DIRECT + slot;
        if connected & (1 << slot) == 0 {
            slots.silent.remove(&target);
        }
        if settled & (1 << slot) == 0
            || slots.silent.get(&target).is_some_and(|missed| *missed >= 2)
        {
            continue;
        }
        let Some((_, product)) = bragi(&line, target, 0x12).filter(|reply| reply.0 == 0) else {
            *slots.silent.entry(target).or_default() += 1;
            continue;
        };
        slots.silent.remove(&target);
        if let Some((level, charging)) = bragi_battery(&line, target) {
            found.push(corsair_battery(product, &line, level, charging));
        }
    }
    found
}

fn corsair_void(info: &Info) -> Option<Battery> {
    let line = Line::open(info)?;
    let (level, charging) = line.ask(&[0xc9, 0x64], PATIENCE, |answer| {
        (answer.len() >= 5 && answer[0] == 0x64 && answer[4] != 0)
            .then(|| (answer[2] & 0x7f, matches!(answer[4], 4 | 5)))
    })?;
    Some(found(&line, "Corsair headset", level, Some(charging)))
}

fn sonix_frame() -> [u8; 33] {
    let mut frame = [0; 33];
    frame[1..3].copy_from_slice(&[0x20, 0x01]);
    frame[32] = checksum(&frame);
    frame
}

fn checksum(frame: &[u8]) -> u8 {
    frame[1..32]
        .iter()
        .fold(0u8, |sum, byte| sum.wrapping_add(*byte))
}

fn sonix_level(answer: &[u8]) -> Option<u8> {
    (answer.len() >= 33
        && answer[1..3] == [0x20, 0x01]
        && answer[32] == checksum(answer)
        && (1..=100).contains(&answer[4]))
    .then(|| answer[4])
}

fn sonix(info: &Info) -> Option<Battery> {
    let line = Line::open(info)?;
    let level = line.ask(&sonix_frame(), PATIENCE, sonix_level)?;
    let name = line.name().map_or_else(
        || "Wireless keyboard".to_owned(),
        |name| {
            [" Dongle", " 2.4G", " Receiver"]
                .iter()
                .fold(name.as_str(), |name, suffix| name.trim_end_matches(suffix))
                .to_owned()
        },
    );
    Some(Battery::new(name, level, "keyboard", None))
}

fn sony_level(product: u16, report: &[u8]) -> Option<(u8, bool)> {
    let dualsense = matches!(product, 0x0ce6 | 0x0df2);
    let at = match (dualsense, report.first()?, report.len()) {
        (true, 0x01, 64) => 53,
        (true, 0x31, _) => 54,
        (false, 0x01, 64) => 30,
        (false, 0x11, _) => 32,
        _ => return None,
    };
    let state = *report.get(at)?;
    let tens = state & 0x0f;
    if dualsense {
        let level = match state >> 4 {
            0 | 1 => (tens * 10 + 5).min(100),
            2 => 100,
            _ => return None,
        };
        Some((level, state >> 4 == 1))
    } else {
        let cable = state & 0x10 != 0;
        (tens <= 11).then(|| ((tens * 10 + 5).min(100), cable && tens < 11))
    }
}

fn sony(info: &Info) -> Option<Battery> {
    let (level, charging) = sony_level(info.product, &hid::input_report(info)?)?;
    let name = if matches!(info.product, 0x0ce6 | 0x0df2) {
        "DualSense controller"
    } else {
        "DualShock 4 controller"
    };
    Some(Battery::new(
        name.to_owned(),
        level,
        "controller",
        Some(charging),
    ))
}

pub fn read(info: &Info, slots: &mut BTreeMap<String, Slots>) -> Vec<Battery> {
    let one = match (info.vendor, info.page, info.usage) {
        (CORSAIR, 0xff42, 1) => {
            return corsair(info, slots.entry(info.path.clone()).or_default());
        }
        (CORSAIR, 0xffc5, _) => corsair_void(info),
        (0x05ac, 0xff60, 0x61) if info.product == 0x024f && info.output == 33 => sonix(info),
        (0x0c45, 0xff60, 0x61) if info.product == 0xfefe && info.output == 33 => sonix(info),
        (STEELSERIES, ..) => steelseries(info),
        (HP, ..) => hyperx(info),
        (SONY, 0x01, 0x05) if matches!(info.product, 0x05c4 | 0x09cc | 0x0ce6 | 0x0df2) => {
            sony(info)
        }
        _ => None,
    };
    one.into_iter().collect()
}

pub fn xbox() -> Vec<Battery> {
    let mut found = Vec::new();
    for player in 0..4 {
        let mut about = XINPUT_BATTERY_INFORMATION::default();
        if unsafe { XInputGetBatteryInformation(player, BATTERY_DEVTYPE_GAMEPAD, &mut about) } != 0
            || about.BatteryType == BATTERY_TYPE_WIRED
            || about.BatteryType == BATTERY_TYPE_DISCONNECTED
        {
            continue;
        }
        let name = match found.len() {
            0 => "Xbox controller".to_owned(),
            more => format!("Xbox controller {}", more + 1),
        };
        let level = [5, 25, 60, 100][usize::from(about.BatteryLevel.0.min(3))];
        found.push(Battery::new(name, level, "controller", None));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_headset_that_is_off_has_no_level() {
        let nova = &ARCTIS[3];
        assert_eq!(arctis_level(nova, &[0, 0, 3, 1]), Some((75, Some(true))));
        assert_eq!(arctis_level(nova, &[0, 0, 3, 0]), None);
        let five = &ARCTIS[5];
        assert_eq!(
            arctis_level(five, &[0, 0, 0, 80, 0]),
            Some((80, Some(false)))
        );
        assert_eq!(arctis_level(five, &[0, 2, 0, 80, 0]), None);
    }

    #[test]
    fn corsair_and_sonix_answers_are_checked_before_they_are_believed() {
        assert_eq!(bragi_reply(&[2, 1, 2, 0, 0x2c, 0x01], 9), Some((0, 300)));
        assert_eq!(bragi_reply(&[2, 0, 2, 0, 0x2c, 0x01], 9), None);
        let mut answer = sonix_frame();
        answer[4] = 80;
        assert_eq!(sonix_level(&answer), None);
        answer[32] = checksum(&answer);
        assert_eq!(sonix_level(&answer), Some(80));
    }

    #[test]
    fn a_sony_pad_reports_its_charge_in_its_input() {
        let mut report = [0; 64];
        report[0] = 1;
        report[53] = 0x17;
        assert_eq!(sony_level(0x0ce6, &report), Some((75, true)));
        report[30] = 0x0a;
        assert_eq!(sony_level(0x09cc, &report), Some((100, false)));
        assert_eq!(sony_level(0x09cc, &report[..10]), None);
    }
}
