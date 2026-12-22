pub const DAY: u64 = 86_400_000;

pub fn date(at: u64) -> String {
    let days = (at / DAY) as i64 + 719_468;
    let era = days / 146_097;
    let of_era = days - era * 146_097;
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year / 400;
    let year_of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + of_year;
    era * 146_097 + of_era - 719_468
}

pub fn read(text: &str) -> Option<u64> {
    let text = text.trim();
    let months = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let iso = text.len() >= 10 && text.as_bytes().get(4) == Some(&b'-');
    let (year, month, day, clock, zone) = if iso {
        let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
        let rest = text.get(10..)?.trim_start_matches(['T', 't']).trim_start();
        let at = rest.find(['Z', 'z', '+', '-', ' ']).unwrap_or(rest.len());
        let (clock, zone) = rest.split_at(at);
        (
            number(0, 4)?,
            number(5, 7)?,
            number(8, 10)?,
            clock,
            zone.trim(),
        )
    } else {
        let rest = text.split_once(',').map_or(text, |(_, rest)| rest);
        let mut words = rest.split_whitespace();
        let day = words.next()?.parse().ok()?;
        let name = words.next()?.get(..3)?.to_ascii_lowercase();
        let month = months.iter().position(|known| *known == name)? as i64 + 1;
        let year = words.next()?.parse::<i64>().ok()?;
        let year = match year {
            0..50 => year + 2_000,
            50..100 => year + 1_900,
            _ => year,
        };
        (
            year,
            month,
            day,
            words.next().unwrap_or_default(),
            words.next().unwrap_or_default(),
        )
    };
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut parts = clock
        .split(':')
        .map(|part| part.split('.').next().unwrap_or_default().parse::<i64>());
    let hour = parts.next().and_then(Result::ok).unwrap_or(0).clamp(0, 23);
    let minute = parts.next().and_then(Result::ok).unwrap_or(0).clamp(0, 59);
    let second = parts.next().and_then(Result::ok).unwrap_or(0).clamp(0, 59);
    let digits = zone.trim_start_matches(['+', '-']).replace(':', "");
    let offset = match zone.get(..1) {
        Some(sign @ ("+" | "-")) if digits.len() == 4 => {
            let number = digits.parse::<i64>().ok()?;
            let minutes = number / 100 * 60 + number % 100;
            if sign == "-" { -minutes } else { minutes }
        }
        _ => match zone {
            "EDT" => -240,
            "EST" | "CDT" => -300,
            "CST" | "MDT" => -360,
            "MST" | "PDT" => -420,
            "PST" => -480,
            _ => 0,
        },
    };
    let seconds = days(year, month, day) * 86_400 + hour * 3_600 + (minute - offset) * 60 + second;
    u64::try_from(seconds * 1_000).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_dates_are_read_in_both_styles() {
        let noon = 1_767_268_800_000;
        assert_eq!(date(noon), "2026-01-01");
        assert_eq!(read("Thu, 01 Jan 2026 12:00:00 GMT"), Some(noon));
        assert_eq!(read("1 Jan 2026 14:00:00 +0200"), Some(noon));
        assert_eq!(read("2026-01-01T12:00:00.123Z"), Some(noon));
        assert_eq!(read("2026-01-01T07:00:00-05:00"), Some(noon));
        assert_eq!(read("2026-01-01 20:00:00 +08:00"), Some(noon));
        assert_eq!(read("yesterday"), None);
        assert_eq!(date(1_772_323_200_000), "2026-03-01");
    }
}
