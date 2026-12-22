use super::clock::{DAY_MS, MINUTE};
use crate::collect::people::when::civil;
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx};
use windows::core::w;

pub const NAMES: [&str; 6] = ["Fajr", "Sunrise", "Dhuhr", "Asr", "Maghrib", "Isha"];
pub const SUNRISE: usize = 1;

pub const METHODS: [(&str, &str); 6] = [
    ("mwl", "Muslim World League"),
    ("isna", "ISNA"),
    ("egypt", "Egyptian General Authority"),
    ("makkah", "Umm al-Qura"),
    ("diyanet", "Diyanet"),
    ("karachi", "Karachi"),
];

struct Method {
    fajr: f64,
    isha: f64,
    after: i64,
    ramadan: i64,
    offsets: [i64; 6],
}

fn method(name: &str) -> Method {
    let angles = |fajr, isha| Method {
        fajr,
        isha,
        after: 0,
        ramadan: 0,
        offsets: [0; 6],
    };
    match name {
        "isna" => angles(15.0, 15.0),
        "egypt" => angles(19.5, 17.5),
        "makkah" => Method {
            after: 90,
            ramadan: 120,
            ..angles(18.5, 0.0)
        },
        "diyanet" => Method {
            offsets: [0, -7, 5, 4, 7, 0],
            ..angles(18.0, 17.0)
        },
        "karachi" => angles(18.0, 18.0),
        _ => angles(18.0, 17.0),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub latitude: f64,
    pub longitude: f64,
    pub name: String,
}

pub fn place_of(text: &str) -> Option<Place> {
    let mut parts = text.splitn(3, ',').map(str::trim);
    let mut degrees = |limit: f64| {
        parts
            .next()?
            .parse::<f64>()
            .ok()
            .filter(|value| value.abs() <= limit)
    };
    let (latitude, longitude) = (degrees(90.0)?, degrees(180.0)?);
    Some(Place {
        latitude,
        longitude,
        name: parts.next().unwrap_or_default().to_owned(),
    })
}

pub struct Times {
    pub at: [i64; 6],
    pub estimated: bool,
}

fn sind(a: f64) -> f64 {
    a.to_radians().sin()
}

fn cosd(a: f64) -> f64 {
    a.to_radians().cos()
}

fn hours(value: f64) -> f64 {
    value - 24.0 * (value / 24.0).floor()
}

fn turn(value: f64) -> f64 {
    value - 360.0 * (value / 360.0).floor()
}

fn sun(julian: f64) -> (f64, f64) {
    let days = julian - 2451545.0;
    let anomaly = turn(357.529 + 0.98560028 * days);
    let mean = turn(280.459 + 0.98564736 * days);
    let longitude = turn(mean + 1.915 * sind(anomaly) + 0.020 * sind(2.0 * anomaly));
    let tilt = 23.439 - 0.00000036 * days;
    let ascension = (cosd(tilt) * sind(longitude))
        .atan2(cosd(longitude))
        .to_degrees()
        / 15.0;
    (
        (sind(tilt) * sind(longitude)).asin().to_degrees(),
        mean / 15.0 - hours(ascension),
    )
}

fn ramadan(day: i64) -> bool {
    let (year, month, date) = civil(day);
    let asked = SYSTEMTIME {
        wYear: year as u16,
        wMonth: month as u16,
        wDay: date as u16,
        ..Default::default()
    };
    let mut said = [0u16; 8];
    let length = unsafe {
        GetDateFormatEx(
            w!("ar-SA"),
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&asked),
            w!("M"),
            Some(&mut said),
            None,
        )
    };
    length > 1
        && said[..length as usize - 1]
            .iter()
            .map(|unit| u32::from(*unit))
            .fold(0, |month, unit| month * 10 + unit % 16)
            == 9
}

pub fn times(day: i64, place: &Place, name: &str, hanafi: bool, midnight: bool) -> Times {
    let chosen = method(name);
    let latitude = place.latitude;
    let julian = day as f64 + 2440587.5 - place.longitude / 360.0;
    let noon = |part: f64| hours(12.0 - sun(julian + part).1);
    let at = |angle: f64, part: f64, before: bool| {
        let declination = sun(julian + part).0;
        let turned = (-sind(angle) - sind(declination) * sind(latitude))
            / (cosd(declination) * cosd(latitude));
        if !(-1.0..=1.0).contains(&turned) {
            return f64::NAN;
        }
        let half = turned.acos().to_degrees() / 15.0;
        noon(part) + if before { -half } else { half }
    };
    let fixed = (chosen.after != 0).then(|| {
        if ramadan(day) {
            chosen.ramadan
        } else {
            chosen.after
        }
    });
    let mut guess = [5.0, 6.0, 12.0, 13.0, 18.0, 18.0];
    let (mut found, mut risen) = (guess, true);
    for round in 0..2 {
        let part = guess.map(|hour| hour / 24.0);
        let shadow = if hanafi { 2.0 } else { 1.0 }
            + (latitude - sun(julian + part[3]).0)
                .abs()
                .to_radians()
                .tan();
        let asr = -(1.0 / shadow).atan().to_degrees();
        let sunset = at(0.833, part[4], false);
        found = [
            at(chosen.fajr, part[0], true),
            at(0.833, part[1], true),
            noon(part[2]),
            at(asr, part[3], false),
            sunset,
            match fixed {
                Some(after) => sunset + after as f64 / 60.0,
                None => at(chosen.isha, part[5], false),
            },
        ];
        if round == 0 {
            for (kept, value) in guess.iter_mut().zip(found) {
                if !value.is_nan() {
                    *kept = value;
                }
            }
        }
    }
    let [fajr, rise, dhuhr, asr, set, _] = found;
    risen &= !rise.is_nan() && !set.is_nan();
    let sunrise = if rise.is_nan() { dhuhr - 6.0 } else { rise };
    let sunset = if set.is_nan() { dhuhr + 6.0 } else { set };
    let night = hours(sunrise - sunset);
    let limit = |angle: f64| if midnight { 0.5 } else { angle / 60.0 } * night;
    let early = if fajr.is_nan() || hours(sunrise - fajr) > limit(chosen.fajr) {
        sunrise - limit(chosen.fajr)
    } else {
        fajr
    };
    let isha = match fixed {
        Some(after) => sunset + after as f64 / 60.0,
        None if guess[5].is_nan() || hours(guess[5] - sunset) > limit(chosen.isha) => {
            sunset + limit(chosen.isha)
        }
        None => guess[5],
    };
    let all = [
        early,
        sunrise,
        dhuhr,
        if asr.is_nan() {
            (dhuhr + sunset) / 2.0
        } else {
            asr
        },
        sunset,
        isha,
    ];
    Times {
        at: std::array::from_fn(|index| {
            day * DAY_MS
                + (((all[index] - place.longitude / 15.0) * 60.0).round() as i64
                    + chosen.offsets[index])
                    * MINUTE
        }),
        estimated: !risen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::people::when::day_of;

    fn near(expected: &str, found: i64, offset: i64) {
        let (hour, minute) = expected.split_once(':').unwrap();
        let wanted = hour.parse::<i64>().unwrap() * 60 + minute.parse::<i64>().unwrap();
        let seen = (found + offset * 3_600_000).rem_euclid(DAY_MS) / MINUTE;
        let off = (seen - wanted).abs();
        assert!(
            off.min(1_440 - off) <= 2,
            "expected {expected}, found {seen}"
        );
    }

    fn day(date: &str, latitude: f64, longitude: f64, method: &str) -> Times {
        let place = Place {
            latitude,
            longitude,
            name: String::new(),
        };
        times(day_of(date).unwrap(), &place, method, false, false)
    }

    fn all(expected: [&str; 6], found: Times, offset: i64) {
        for (expected, at) in expected.into_iter().zip(found.at) {
            near(expected, at, offset);
        }
    }

    #[test]
    fn prayer_times_match_published_ones() {
        all(
            ["04:31", "05:58", "12:02", "15:30", "18:07", "19:24"],
            day("2026-03-21", 30.0444, 31.2357, "egypt"),
            2,
        );
        all(
            ["04:11", "05:39", "12:22", "15:42", "19:06", "20:36"],
            day("2026-06-21", 21.4225, 39.8262, "makkah"),
            3,
        );
        let ramadan = day("2027-02-15", 21.4225, 39.8262, "makkah");
        near("18:18", ramadan.at[4], 3);
        near("20:18", ramadan.at[5], 3);
        all(
            ["05:57", "07:19", "12:05", "14:32", "16:52", "18:14"],
            day("2026-01-15", 40.7128, -74.0060, "isna"),
            -5,
        );
        let place = place_of("40.7128, -74.0060").unwrap();
        let hanafi = times(day_of("2026-01-15").unwrap(), &place, "isna", true, false);
        assert!((hanafi.at[3] - 5 * 3_600_000).rem_euclid(DAY_MS) / MINUTE > 14 * 60 + 57);
    }

    #[test]
    fn high_latitudes_still_get_times() {
        let oslo = day("2026-06-21", 59.9139, 10.7522, "mwl");
        near("02:21", oslo.at[0], 2);
        near("00:12", oslo.at[5], 2);
        let place = place_of("59.9139, 10.7522").unwrap();
        let halved = times(day_of("2026-06-21").unwrap(), &place, "mwl", false, true);
        near("01:18", halved.at[0], 2);
        assert!(day("2026-06-21", 69.6492, 18.9553, "mwl").estimated);
        assert_eq!(place_of("somewhere"), None);
        assert_eq!(place_of("95, 10"), None);
        assert_eq!(
            place_of("1.5, -2, Home"),
            Some(Place {
                latitude: 1.5,
                longitude: -2.0,
                name: "Home".to_owned()
            })
        );
    }
}
