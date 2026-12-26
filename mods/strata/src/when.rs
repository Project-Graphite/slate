use windows::Win32::System::SystemInformation::GetLocalTime;

fn days(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let month = i64::from((month + 9) % 12);
    let of_year = (153 * month + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn civil(days: i64) -> (i64, u32, u32) {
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

pub fn date(day: i64) -> String {
    let (year, month, day) = civil(day);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn day_of(text: &str) -> Option<i64> {
    let mut parts = text.get(..10)?.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    (1..=12).contains(&month).then(|| days(year, month, day))
}

pub fn day_from_today(days: i64) -> String {
    let today = unsafe { GetLocalTime() };
    let text = format!("{:04}-{:02}-{:02}", today.wYear, today.wMonth, today.wDay);
    date(day_of(&text).unwrap_or_default() + days)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_dates_agree_across_leap_years() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(date(days(2028, 2, 29)), "2028-02-29");
    }

    #[test]
    fn days_are_written_year_first() {
        let days = [-37, 0, 45].map(day_from_today);
        assert!(days.is_sorted());
        assert!(
            days.iter()
                .all(|day| day.len() == 10 && day.starts_with("20"))
        );
    }
}
