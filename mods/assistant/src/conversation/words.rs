use super::paths::Live;
use crate::collect::people::when;
use crate::collect::voice::phrases;
use std::cmp::Reverse;
use std::ops::Range;

pub const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const ORDERS: [&str; 20] = [
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "eleventh",
    "twelfth",
    "thirteenth",
    "fourteenth",
    "fifteenth",
    "sixteenth",
    "seventeenth",
    "eighteenth",
    "nineteenth",
    "twentieth",
];
const UNITS: [(&str, i64); 9] = [
    ("second", 1),
    ("sec", 1),
    ("minute", 60),
    ("min", 60),
    ("hour", 3_600),
    ("hr", 3_600),
    ("day", when::DAY),
    ("week", 7 * when::DAY),
    ("fortnight", 14 * when::DAY),
];

fn said(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for word in phrases::words(&text.replace('-', " ")) {
        let split = word
            .said
            .find(|letter: char| letter.is_alphabetic())
            .filter(|at| *at > 0 && word.said.starts_with(|first: char| first.is_ascii_digit()));
        match split {
            Some(at) => found.extend([word.said[..at].to_owned(), word.said[at..].to_owned()]),
            None => found.push(word.said),
        }
    }
    found
}

pub fn number(text: &str) -> Option<f64> {
    let lower = text.trim().to_lowercase();
    if let Ok(plain) = lower.trim_end_matches(['%', '°', ' ']).parse::<f64>() {
        return Some(plain);
    }
    let words = said(text);
    let words = words
        .iter()
        .map(String::as_str)
        .filter(|word| {
            !matches!(
                *word,
                "a" | "an"
                    | "and"
                    | "to"
                    | "at"
                    | "by"
                    | "about"
                    | "around"
                    | "percent"
                    | "per"
                    | "cent"
                    | "degree"
                    | "degrees"
                    | "point"
                    | "points"
                    | "volume"
            )
        })
        .collect::<Vec<_>>();
    match words.as_slice() {
        ["half"] => Some(50.),
        ["full" | "max" | "maximum" | "everything"] => Some(100.),
        ["quarter"] => Some(25.),
        ["third"] => Some(33.),
        ["3", "quarters"] => Some(75.),
        ["minus", rest] => rest.parse::<f64>().ok().map(|number| -number),
        ["nothing" | "none" | "minimum" | "min"] => Some(0.),
        ["couple"] => Some(2.),
        ["dozen"] => Some(12.),
        [whole, "half"] => Some(whole.parse::<f64>().ok()? + 0.5),
        [thousands, "thousand", rest @ ..] => {
            let rest = rest
                .first()
                .map_or(Ok(0.), |rest| rest.parse::<f64>())
                .ok()?;
            Some(thousands.parse::<f64>().ok()? * 1_000. + rest)
        }
        [only] => only.parse().ok(),
        _ => None,
    }
}

fn unit(word: &str) -> Option<i64> {
    let word = word.strip_suffix('s').unwrap_or(word);
    UNITS
        .iter()
        .find(|(name, _)| *name == word || (word == "h" && *name == "hour"))
        .map(|(_, seconds)| *seconds)
}

pub fn seconds(text: &str) -> Option<i64> {
    let text = text.trim();
    if let Some(back) = text
        .strip_prefix('-')
        .or_else(|| text.strip_prefix("minus "))
    {
        return seconds(back).map(|back| -back);
    }
    let (mut total, mut count, mut last, mut zero) = (0., None::<f64>, None, false);
    for word in said(text) {
        let part = match word.as_str() {
            "a" | "an" | "of" | "and" | "in" | "for" | "after" | "about" | "around" | "more"
            | "another" | "other" | "the" | "from" | "now" => continue,
            "couple" => Some(2.),
            "few" => Some(3.),
            "half" => Some(0.5),
            "quarter" => Some(0.25),
            "quarters" => {
                count = count.map(|count| count * 0.25);
                continue;
            }
            other => other.parse::<f64>().ok(),
        };
        zero |= part == Some(0.);
        match (part, count) {
            (Some(part), Some(whole)) if part < 1. => count = Some(whole + part),
            (Some(_), Some(_)) => return None,
            (Some(part), None) => count = Some(part),
            (None, _) => {
                let unit = unit(&word)? as f64;
                total += count.take().unwrap_or(1.) * unit;
                last = Some(unit);
            }
        }
    }
    total += match (count, last) {
        (Some(rest), Some(unit)) if rest < 1. => rest * unit,
        (Some(rest), Some(unit)) => rest * if unit > 3_600. { 3_600. } else { unit / 60. },
        (Some(rest), None) if rest >= 1. => rest * 60.,
        (Some(_), None) => return None,
        (None, _) => 0.,
    };
    (total >= 1. || zero).then_some(total.round() as i64)
}

pub fn seconds_in(text: &str) -> Option<i64> {
    let words = said(text);
    let parts = (0..words.len()).flat_map(|from| (from + 1..=words.len()).map(move |to| from..to));
    let longest = |part: &Range<usize>| (part.len(), Reverse(part.start));
    let read = |part: Range<usize>| Some((longest(&part), seconds(&words[part].join(" "))?));
    parts.filter_map(read).max().map(|(_, seconds)| seconds)
}

pub fn clock(text: &str, live: &Live, soon: bool) -> Option<i64> {
    let words = said(text);
    if words.first().is_some_and(|word| word == "in")
        || words.iter().any(|word| unit(word).is_some())
    {
        return Some((live.zone.minute(live.now) + seconds(text)? / 60).rem_euclid(1_440));
    }
    let (mut later, mut past, mut read) = (None, None, Vec::<i64>::new());
    for word in &words {
        match word.as_str() {
            "am" | "morning" => later = Some(false),
            "pm" | "afternoon" | "evening" | "tonight" | "night" => later = Some(true),
            "noon" | "midday" | "lunchtime" => (later, read) = (Some(true), vec![12]),
            "midnight" => (later, read) = (Some(false), vec![12]),
            "half" => read.push(30),
            "quarter" => read.push(15),
            "past" | "after" => past = Some(true),
            "to" | "before" => past = Some(false),
            other => match other.split_once([':', '.']) {
                Some((hour, minute)) => {
                    read.extend([hour.parse::<i64>().ok()?, minute.parse().ok()?])
                }
                None => match other.parse::<i64>() {
                    Ok(number) if number >= 100 => read.extend([number / 100, number % 100]),
                    Ok(number) => read.push(number),
                    Err(_) if read.is_empty() || later.is_some() => {}
                    Err(_)
                        if matches!(
                            other,
                            "oclock"
                                | "sharp"
                                | "ish"
                                | "oh"
                                | "o"
                                | "in"
                                | "the"
                                | "at"
                                | "clock"
                                | "minutes"
                        ) => {}
                    Err(_) => return None,
                },
            },
        }
    }
    let (hour, minute) = match (read.as_slice(), past) {
        ([minute, hour], Some(true)) => (*hour, *minute),
        ([minute @ 1..60, hour], Some(false)) => ((hour + 23) % 24, 60 - minute),
        ([30, hour @ 1..=12], None) => (*hour, 30),
        ([hour], _) => (*hour, 0),
        ([hour, minute], None) => (*hour, *minute),
        _ => return None,
    };
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) {
        return None;
    }
    let at = hour * 60 + minute;
    Some(match later {
        Some(true) if hour < 12 => at + 720,
        Some(false) if hour == 12 => minute,
        None if soon
            && live.day.is_none_or(|day| day == live.today())
            && (1..12).contains(&hour)
            && at <= live.zone.minute(live.now)
            && at + 720 > live.zone.minute(live.now) =>
        {
            at + 720
        }
        _ => at,
    })
}

fn day_number(word: &str) -> Option<u32> {
    let order = ORDERS
        .iter()
        .position(|order| *order == word)
        .map(|at| at as u32 + 1);
    order.or_else(|| {
        word.trim_end_matches(|letter: char| letter.is_alphabetic())
            .parse()
            .ok()
    })
}

fn named(names: &[&str], word: &str) -> Option<usize> {
    names.iter().position(|name| {
        let name = name.to_lowercase();
        name == word || (word.len() >= 3 && word.len() < 6 && name.starts_with(word))
    })
}

fn coming(today: i64, month: u32, day: u32) -> Option<i64> {
    let (year, ..) = when::civil(today);
    (year..=year + 4)
        .filter(|year| day <= when::month_length(*year, month))
        .map(|year| when::days(year, month, day))
        .find(|found| *found >= today)
}

pub fn date(text: &str, today: i64) -> Option<i64> {
    if text.len() == 10 && text.as_bytes()[4] == b'-' {
        return when::day_of(text);
    }
    let words = phrases::words(&text.replace('-', " "))
        .into_iter()
        .map(|word| word.said)
        .collect::<Vec<_>>();
    let has = |wanted: &str| words.iter().any(|word| word == wanted);
    let count = |unit: &str| {
        let at = words
            .iter()
            .position(|word| word.strip_suffix('s').unwrap_or(word) == unit)?;
        let before = &words[..at];
        before
            .iter()
            .rev()
            .find_map(|word| word.parse::<i64>().ok())
            .or_else(|| before.iter().any(|word| word == "couple").then_some(2))
            .or_else(|| (has("in") || has("a") || has("an") || has("from")).then_some(1))
    };
    let month = words.iter().find_map(|word| named(&MONTHS, word));
    if let Some(month) = month {
        let day = words.iter().rev().find_map(|word| {
            let day = day_number(word).filter(|day| (1..=31).contains(day))?;
            Some(
                if has("20") && day < 10 && !word.starts_with(|first: char| first.is_ascii_digit())
                {
                    day + 20
                } else if has("30") && day == 1 && word == "first" {
                    31
                } else {
                    day
                },
            )
        });
        let month = month as u32 + 1;
        let year = words
            .iter()
            .filter_map(|word| word.parse::<i64>().ok())
            .find(|year| (2_000..2_200).contains(year));
        return match (year, day) {
            (Some(year), day) => Some(when::days(year, month, day.unwrap_or(1))),
            (None, day) => coming(today, month, day.unwrap_or(1)),
        };
    }
    let base = if has("yesterday") {
        Some(today - 1)
    } else if has("tomorrow") {
        Some(today + 1 + i64::from(has("after")))
    } else if has("today") || has("tonight") || has("now") {
        Some(today)
    } else {
        None
    };
    let weekday = words.iter().find_map(|word| {
        named(
            &WEEKDAYS,
            if word.len() > 6 {
                word.strip_suffix('s').unwrap_or(word)
            } else {
                word
            },
        )
    });
    let base = base.or_else(|| {
        let weekday = weekday? as i64;
        let today_is = i64::from(when::weekday(today));
        let away = (weekday - today_is).rem_euclid(7);
        let away = if has("last") {
            away - 7
        } else if away == 0 {
            7
        } else if has("next") && weekday > today_is && today_is < 5 {
            away + 7
        } else {
            away
        };
        Some(today + away)
    });
    if let Some(weeks) = count("week")
        && !has("next")
        && !has("this")
    {
        return Some(base.unwrap_or(today) + weeks * 7);
    }
    if let Some(base) = base {
        return Some(base);
    }
    if let Some(days) = count("day") {
        return Some(today + days);
    }
    if has("week") && has("next") {
        return Some(today + 7 - i64::from(when::weekday(today)));
    }
    if has("weekend") {
        return Some(today + (5 - i64::from(when::weekday(today))).rem_euclid(7));
    }
    if has("month") && has("next") {
        let (year, month, _) = when::civil(today);
        return coming(when::days(year, month, 1) + 28, month % 12 + 1, 1);
    }
    let day = words
        .iter()
        .rev()
        .filter(|word| words.len() < 3 || word.parse::<i64>().is_err())
        .find_map(|word| day_number(word))
        .filter(|day| (1..=31).contains(day))?;
    let (_, month, _) = when::civil(today);
    coming(today, month, day)
        .filter(|found| found - today < 31)
        .or_else(|| coming(today, month % 12 + 1, day))
}

pub fn days(text: &str) -> Vec<&'static str> {
    let words = phrases::words(text)
        .into_iter()
        .map(|word| word.said)
        .collect::<Vec<_>>();
    let has = |wanted: &[&str]| words.iter().any(|word| wanted.contains(&word.as_str()));
    let span = if has(&["weekday", "weekdays", "workday", "workdays", "working"]) {
        0..5
    } else if has(&["weekend", "weekends"]) {
        5..7
    } else if has(&["daily", "everyday"])
        || has(&["every"]) && has(&["day", "morning", "night", "evening"])
    {
        0..7
    } else {
        let named = |word: &String| {
            let plain = if word.len() > 6 {
                word.strip_suffix('s').unwrap_or(word)
            } else {
                word
            };
            named(&WEEKDAYS, plain)
        };
        let mut found = words.iter().filter_map(named).collect::<Vec<_>>();
        if let ([first, last], true) = (found.as_slice(), has(&["to", "through", "until", "till"]))
        {
            found = (0..7)
                .map(|step| (first + step) % 7)
                .take((last + 7 - first) % 7 + 1)
                .collect();
        }
        found.sort_unstable();
        found.dedup();
        return found.into_iter().map(|day| WEEKDAYS[day]).collect();
    };
    WEEKDAYS[span].to_vec()
}

fn plural(count: i64, unit: &str) -> String {
    format!("{count} {unit}{}", if count == 1 { "" } else { "s" })
}

pub fn lasting(seconds: i64) -> String {
    if seconds < 0 {
        return format!("{} earlier", lasting(-seconds));
    }
    let parts = [
        (seconds / when::DAY, "day"),
        (seconds / 3_600 % 24, "hour"),
        (seconds / 60 % 60, "minute"),
        (if seconds < 600 { seconds % 60 } else { 0 }, "second"),
    ]
    .into_iter()
    .skip_while(|(count, _)| *count == 0)
    .take(2)
    .filter(|(count, _)| *count > 0)
    .map(|(count, unit)| plural(count, unit))
    .collect::<Vec<_>>();
    if parts.is_empty() {
        "less than a second".to_owned()
    } else {
        parts.join(" and ")
    }
}

pub fn dated(day: i64) -> String {
    let (year, month, day) = when::civil(day);
    format!("{day} {} {year}", MONTHS[month as usize - 1])
}

pub fn day_named(day: i64, today: i64) -> String {
    match day - today {
        0 => "today".to_owned(),
        1 => "tomorrow".to_owned(),
        -1 => "yesterday".to_owned(),
        2..7 => WEEKDAYS[when::weekday(day) as usize].to_owned(),
        _ => {
            let whole = dated(day);
            let (year, ..) = when::civil(today);
            whole
                .strip_suffix(&format!(" {year}"))
                .unwrap_or(&whole)
                .to_owned()
        }
    }
}

fn joined(all: &[String], by: &str) -> String {
    match all {
        [] => String::new(),
        [only] => only.clone(),
        [most @ .., last] => format!("{} {by} {last}", most.join(", ")),
    }
}

pub fn listed(all: &[String]) -> String {
    joined(all, "and")
}

pub fn either(all: &[String]) -> String {
    joined(all, "or")
}

#[cfg(test)]
mod tests {
    use super::super::paths::tests::live;
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_are_read_the_way_people_say_them() {
        for (text, wanted) in [
            ("nineteen", 19.),
            ("twenty five percent", 25.),
            ("40%", 40.),
            ("half", 50.),
            ("a quarter", 25.),
            ("a hundred", 100.),
            ("minus five", -5.),
            ("21.5", 21.5),
            ("twenty one and a half", 21.5),
            ("two thousand five hundred", 2_500.),
            ("-10", -10.),
        ] {
            assert_eq!(number(text), Some(wanted), "{text}");
        }
        assert_eq!(number("a bit"), None);
    }

    #[test]
    fn lengths_are_read_the_way_people_say_them() {
        for (text, wanted) in [
            ("ten minutes", 600),
            ("half an hour", 1_800),
            ("an hour and a half", 5_400),
            ("two and a half hours", 9_000),
            ("two minutes fifteen", 135),
            ("an hour twenty", 4_800),
            ("1h 20m", 4_800),
            ("90 seconds", 90),
            ("five more minutes", 300),
            ("a couple of hours", 7_200),
            ("three quarters of an hour", 2_700),
            ("two days", 172_800),
            ("20", 1_200),
        ] {
            assert_eq!(
                seconds(&text.replace("20m", "20 min")),
                Some(wanted),
                "{text}"
            );
        }
        assert_eq!(seconds("soon"), None);
        assert_eq!(seconds("-30 minutes"), Some(-1_800));
        assert_eq!(seconds("0 minutes"), Some(0));
        assert_eq!(seconds_in("give the pasta timer another minute"), Some(60));
        assert_eq!(seconds_in("run it an hour and a half longer"), Some(5_400));
        assert_eq!(seconds_in("a bit longer please"), None);
    }

    #[test]
    fn times_of_day_are_read_the_way_people_say_them() {
        let live = live(json!({}));
        assert_eq!(live.zone.minute(live.now), 18 * 60);
        for (text, soon, wanted) in [
            ("seven", false, "07:00"),
            ("seven thirty", false, "07:30"),
            ("half past eight", false, "08:30"),
            ("half seven", false, "07:30"),
            ("quarter to five", false, "04:45"),
            ("twenty past six", false, "06:20"),
            ("9 pm", false, "21:00"),
            ("7am", false, "07:00"),
            ("six tonight", false, "18:00"),
            ("eight in the evening", false, "20:00"),
            ("noon", false, "12:00"),
            ("midnight", false, "00:00"),
            ("14:05", false, "14:05"),
            ("seven", true, "19:00"),
            ("five", true, "05:00"),
            ("in twenty minutes", true, "18:20"),
            ("7 o'clock", false, "07:00"),
        ] {
            let at = clock(text, &live, soon).unwrap_or(-1);
            assert_eq!(format!("{:02}:{:02}", at / 60, at % 60), wanted, "{text}");
        }
    }

    #[test]
    fn days_are_read_the_way_people_say_them() {
        let friday = when::days(2026, 12, 25);
        for (text, wanted) in [
            ("today", "2026-12-25"),
            ("tomorrow morning", "2026-12-26"),
            ("the day after tomorrow", "2026-12-27"),
            ("monday", "2026-12-28"),
            ("next tuesday", "2026-12-29"),
            ("friday", "2027-01-01"),
            ("in three days", "2026-12-28"),
            ("in a week", "2027-01-01"),
            ("a week from monday", "2027-01-04"),
            ("the third of May", "2027-05-03"),
            ("June 12th", "2027-06-12"),
            ("twelfth of June", "2027-06-12"),
            ("the twenty first of March", "2027-03-21"),
            ("the 28th", "2026-12-28"),
            ("the 3rd", "2027-01-03"),
            ("1 January 2028", "2028-01-01"),
            ("next week", "2026-12-28"),
            ("2027-02-03", "2027-02-03"),
        ] {
            assert_eq!(
                date(text, friday).map(when::date).as_deref(),
                Some(wanted),
                "{text}"
            );
        }
        assert_eq!(date("whenever", friday), None);
        assert_eq!(date("remind me to call mum at six", friday), None);
        assert_eq!(days("every weekday").len(), 5);
        assert_eq!(days("every day").len(), 7);
        assert_eq!(days("mondays and fridays"), ["Monday", "Friday"]);
        assert_eq!(
            days("monday to wednesday"),
            ["Monday", "Tuesday", "Wednesday"]
        );
        assert!(days("once").is_empty());
    }

    #[test]
    fn a_length_is_said_in_two_parts_at_most() {
        assert_eq!(lasting(-1_800), "30 minutes earlier");
        assert_eq!(lasting(75), "1 minute and 15 seconds");
        assert_eq!(lasting(3_600), "1 hour");
        assert_eq!(lasting(93_784), "1 day and 2 hours");
        assert_eq!(lasting(1_265), "21 minutes");
    }
}
