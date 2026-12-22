pub const DAY: i64 = 86_400;

pub fn days(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let month = i64::from((month + 9) % 12);
    let of_year = (153 * month + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

pub fn civil(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * month + 2) / 5 + 1) as u32;
    let month = if month < 10 { month + 3 } else { month - 9 } as u32;
    (year + era * 400 + i64::from(month <= 2), month, day)
}

pub fn weekday(days: i64) -> u32 {
    (days + 3).rem_euclid(7) as u32
}

pub fn month_length(year: i64, month: u32) -> u32 {
    let next = if month == 12 {
        days(year + 1, 1, 1)
    } else {
        days(year, month + 1, 1)
    };
    (next - days(year, month, 1)) as u32
}

pub fn date(day: i64) -> String {
    let (year, month, day) = civil(day);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn iso(epoch: i64) -> String {
    let second = epoch.rem_euclid(DAY);
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        date(epoch.div_euclid(DAY)),
        second / 3600,
        second / 60 % 60,
        second % 60
    )
}

pub fn day_of(text: &str) -> Option<i64> {
    let mut parts = text.get(..10)?.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    (1..=12).contains(&month).then(|| days(year, month, day))
}

pub fn epoch(text: &str) -> Option<i64> {
    let day = day_of(text)?;
    let time = text.get(11..19)?;
    let mut parts = time.split(':').map(|part| part.parse::<i64>().ok());
    let clock = parts.next()?? * 3600 + parts.next()?? * 60 + parts.next()??;
    let zone = text[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.split_at_checked(1) {
        Some((sign @ ("+" | "-"), rest)) => {
            let (hours, minutes) = rest.split_once(':')?;
            let value = hours.parse::<i64>().ok()? * 3600 + minutes.parse::<i64>().ok()? * 60;
            if sign == "+" { value } else { -value }
        }
        _ => 0,
    };
    Some(day * DAY + clock - offset)
}

pub fn utc(value: &serde_json::Value) -> Option<String> {
    value.as_str().and_then(epoch).map(iso)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_dates_agree_across_leap_years() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(date(days(2028, 2, 29)), "2028-02-29");
        assert_eq!(month_length(2026, 2), 28);
        assert_eq!(weekday(days(2026, 12, 22)), 1);
        assert_eq!(
            utc(&"2026-03-01T01:30:00.5+02:00".into()).unwrap(),
            "2026-02-28T23:30:00Z"
        );
    }
}
