use super::hid::{Info, Line};
use super::{Battery, kind_of};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const VENDOR: u16 = 0x046d;
const SOFTWARE: u8 = 0x0a;
const PATIENCE: Duration = Duration::from_millis(250);
const RESCAN: Duration = Duration::from_secs(300);
const BATTERY_FEATURES: [u16; 4] = [0x1004, 0x1000, 0x1001, 0x1f20];

#[derive(Default)]
pub struct Known {
    scanned: Option<Instant>,
    indices: Vec<u8>,
    names: BTreeMap<u8, (String, &'static str)>,
}

fn report(index: u8, feature: u8, function: u8, parameters: &[u8]) -> [u8; 20] {
    let mut report = [0; 20];
    report[..4].copy_from_slice(&[0x11, index, feature, function << 4 | SOFTWARE]);
    report[4..4 + parameters.len()].copy_from_slice(parameters);
    report
}

fn reply<'a>(question: &[u8; 20], answer: &'a [u8]) -> Option<Option<&'a [u8]>> {
    if answer.len() < 7 || answer[0] != 0x11 || answer[1] != question[1] {
        return None;
    }
    if answer[2..4] == question[2..4] {
        return Some(Some(&answer[4..]));
    }
    (answer[2] == 0xff && answer[3..5] == question[2..4]).then_some(None)
}

fn call(line: &Line, index: u8, feature: u8, function: u8, parameters: &[u8]) -> Option<Vec<u8>> {
    let question = report(index, feature, function, parameters);
    line.ask(&question, PATIENCE, |answer| {
        reply(&question, answer).map(|found| found.map(<[u8]>::to_vec))
    })?
}

fn feature(line: &Line, index: u8, id: u16) -> Option<Option<u8>> {
    call(line, index, 0, 0, &id.to_be_bytes()).map(|found| Some(found[0]).filter(|at| *at > 0))
}

pub fn charge_from_volts(millivolts: u16) -> u8 {
    const CURVE: [(u16, u16); 7] = [
        (3500, 0),
        (3600, 5),
        (3720, 20),
        (3780, 40),
        (3850, 60),
        (4000, 80),
        (4180, 100),
    ];
    let volts = millivolts.clamp(3500, 4180);
    CURVE
        .windows(2)
        .find(|step| volts <= step[1].0)
        .map_or(100, |step| {
            let ((low, from), (high, to)) = (step[0], step[1]);
            (from + (volts - low) * (to - from) / (high - low)) as u8
        })
}

fn level(feature: u16, data: &[u8]) -> Option<(u8, bool)> {
    let volts = || Some(u16::from_be_bytes([data[0], data[1]])).filter(|volts| *volts > 2_000);
    let (level, charging) = match feature {
        0x1004 => {
            let level = match (data[0], data[1]) {
                (0, flags) => [(8, 90), (4, 55), (2, 20), (1, 5)]
                    .into_iter()
                    .find_map(|(flag, level)| (flags & flag != 0).then_some(level))?,
                (level, _) => level,
            };
            (level, (1..=3).contains(&data[2]))
        }
        0x1000 => (data[0], (1..=4).contains(&data[2])),
        0x1001 => (charge_from_volts(volts()?), data[2] & 0x80 != 0),
        _ => {
            if data[2] & 1 == 0 {
                return None;
            }
            (charge_from_volts(volts()?), data[2] & 2 != 0)
        }
    };
    (1..=100).contains(&level).then_some((level, charging))
}

fn named(line: &Line, index: u8) -> Option<(String, &'static str)> {
    let at = feature(line, index, 0x0005)??;
    let length = usize::from(call(line, index, at, 0, &[])?[0]);
    let mut name = Vec::new();
    while name.len() < length {
        let part = call(line, index, at, 1, &[name.len() as u8])?;
        name.extend(part.into_iter().take(length - name.len()));
    }
    let name = String::from_utf8_lossy(&name).trim().to_owned();
    let kind = match call(line, index, at, 2, &[])?[0] {
        0 | 2 => "keyboard",
        3..=5 => "mouse",
        8 => "headphones",
        _ => kind_of(&name),
    };
    Some((name, kind))
}

pub fn read(info: &Info, known: &mut Known) -> Vec<Battery> {
    let Some(line) = Line::open(info) else {
        return Vec::new();
    };
    let everything = known.scanned.is_none_or(|at| at.elapsed() > RESCAN);
    if everything {
        known.scanned = Some(Instant::now());
    }
    let indices = if everything {
        std::iter::once(0xff).chain(1..=6).collect()
    } else {
        known.indices.clone()
    };
    let mut found = Vec::new();
    for index in indices {
        let mut battery = None;
        for id in BATTERY_FEATURES {
            match feature(&line, index, id) {
                None => break,
                Some(Some(at)) => {
                    battery = Some((id, at));
                    break;
                }
                Some(None) => {}
            }
        }
        let Some((id, at)) = battery else {
            continue;
        };
        if !known.indices.contains(&index) {
            known.indices.push(index);
        }
        let function = u8::from(id == 0x1004);
        let Some((level, charging)) =
            call(&line, index, at, function, &[]).and_then(|data| level(id, &data))
        else {
            continue;
        };
        if !known.names.contains_key(&index)
            && let Some(name) = named(&line, index)
        {
            known.names.insert(index, name);
        }
        let (name, kind) = known.names.get(&index).cloned().unwrap_or_else(|| {
            let name = line.name().unwrap_or_else(|| "Logitech device".to_owned());
            let kind = kind_of(&name);
            (name, kind)
        });
        found.push(Battery::new(name, level, kind, Some(charging)));
    }
    found
}

fn centurion_frame(payload: &[u8]) -> [u8; 64] {
    let mut frame = [0; 64];
    frame[0] = 0x51;
    frame[1] = payload.len() as u8 + 1;
    frame[3..3 + payload.len()].copy_from_slice(payload);
    frame
}

fn centurion_payload(frame: &[u8]) -> Option<&[u8]> {
    let length = usize::from(*frame.get(1)?);
    (frame[0] == 0x51 && length > 1)
        .then(|| frame.get(3..2 + length))
        .flatten()
}

fn centurion_direct(line: &Line, feature: u8, parameters: &[u8]) -> Option<Vec<u8>> {
    let mut payload = vec![feature, SOFTWARE];
    payload.extend_from_slice(parameters);
    line.ask(&centurion_frame(&payload), PATIENCE, |answer| {
        let found = centurion_payload(answer)?;
        (found.len() > 2 && found[..2] == [feature, SOFTWARE]).then(|| found[2..].to_vec())
    })
}

fn bridge_answer(payload: &[u8], bridge: u8, feature: u8) -> Option<&[u8]> {
    (payload.len() > 7
        && payload[0] == bridge
        && payload[1] >> 4 == 1
        && payload[4] == 0
        && payload[5] == feature)
        .then(|| &payload[7..])
}

fn centurion_bridged(line: &Line, bridge: u8, feature: u8, parameters: &[u8]) -> Option<Vec<u8>> {
    let mut payload = vec![
        bridge,
        0x10 | SOFTWARE,
        0,
        parameters.len() as u8 + 3,
        0,
        feature,
        SOFTWARE,
    ];
    payload.extend_from_slice(parameters);
    line.ask(&centurion_frame(&payload), PATIENCE, |answer| {
        bridge_answer(centurion_payload(answer)?, bridge, feature).map(<[u8]>::to_vec)
    })
}

fn by_discovery(line: &Line) -> Option<(u8, bool)> {
    let battery = 0x0104u16.to_be_bytes();
    let bridge = centurion_direct(line, 0, &3u16.to_be_bytes())?[0];
    let data = if bridge > 0 {
        let at = Some(centurion_bridged(line, bridge, 0, &battery)?[0]).filter(|at| *at > 0)?;
        centurion_bridged(line, bridge, at, &[])?
    } else {
        let at = Some(centurion_direct(line, 0, &battery)?[0]).filter(|at| *at > 0)?;
        centurion_direct(line, at, &[])?
    };
    Some((
        Some(data[0]).filter(|level| *level <= 100)?,
        matches!(data.get(2), Some(1 | 2)),
    ))
}

pub fn headset(info: &Info) -> Option<Battery> {
    let line = Line::open(info)?;
    let (level, charging) = by_discovery(&line).or_else(|| {
        line.ask(&super::HEADSET_QUESTION, PATIENCE, |answer| {
            super::headset_level(answer.try_into().ok()?)
        })
    })?;
    let name = line.name().unwrap_or_else(|| "Logitech headset".to_owned());
    Some(Battery::new(name, level, "headphones", Some(charging)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidpp_replies_are_matched_to_their_question() {
        let question = report(1, 0, 0, &0x1004u16.to_be_bytes());
        assert_eq!(question[..6], [0x11, 1, 0, 0x0a, 0x10, 0x04]);
        let mut answer = question;
        answer[4] = 6;
        assert_eq!(reply(&question, &answer).unwrap().unwrap()[0], 6);
        answer[1] = 2;
        assert_eq!(reply(&question, &answer), None);
        answer[1..6].copy_from_slice(&[1, 0xff, 0, 0x0a, 2]);
        assert_eq!(reply(&question, &answer), Some(None));
    }

    #[test]
    fn every_battery_feature_becomes_a_percentage() {
        assert_eq!(level(0x1004, &[76, 4, 0]), Some((76, false)));
        assert_eq!(level(0x1004, &[0, 2, 1]), Some((20, true)));
        assert_eq!(level(0x1000, &[50, 30, 1]), Some((50, true)));
        assert_eq!(level(0x1001, &[0x0f, 0xa0, 0x80]), Some((80, true)));
        assert_eq!(level(0x1f20, &[0x0e, 0x88, 0x01]), Some((20, false)));
        assert_eq!(level(0x1f20, &[0x0e, 0x88, 0x00]), None);
        assert_eq!(charge_from_volts(4_300), 100);
        assert_eq!(charge_from_volts(3_000), 0);
    }

    #[test]
    fn a_bridged_headset_answer_carries_its_data_after_the_sub_feature() {
        let frame = centurion_frame(&[3, 0x10, 0, 6, 0, 4, 0, 76, 0, 2]);
        let payload = centurion_payload(&frame).unwrap();
        assert_eq!(bridge_answer(payload, 3, 4), Some(&[76, 0, 2][..]));
        assert_eq!(bridge_answer(payload, 3, 5), None);
    }
}
