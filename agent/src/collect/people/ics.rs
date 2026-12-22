use super::when::{DAY, civil, date, days, iso, month_length, weekday};
use std::collections::HashSet;
use windows::Win32::Globalization::{
    U_ZERO_ERROR, UCAL_GREGORIAN, ucal_clear, ucal_close, ucal_getCanonicalTimeZoneID,
    ucal_getMillis, ucal_getTimeZoneIDForWindowsID, ucal_open, ucal_setDateTime,
};
use windows::core::PCSTR;

const PERIODS: i64 = 40_000;

struct Zone(*mut *mut core::ffi::c_void);

fn known(name: &str) -> Option<Vec<u16>> {
    let wide = name.encode_utf16().collect::<Vec<_>>();
    let mut out = [0u16; 128];
    let mut status = U_ZERO_ERROR;
    let mut system = 0;
    let length = unsafe {
        ucal_getCanonicalTimeZoneID(
            wide.as_ptr(),
            wide.len() as i32,
            out.as_mut_ptr(),
            out.len() as i32,
            &mut system,
            &mut status,
        )
    };
    if status.0 <= 0 && length > 0 {
        return Some(wide);
    }
    let mut status = U_ZERO_ERROR;
    let length = unsafe {
        ucal_getTimeZoneIDForWindowsID(
            wide.as_ptr(),
            wide.len() as i32,
            PCSTR::null(),
            out.as_mut_ptr(),
            out.len() as i32,
            &mut status,
        )
    };
    (status.0 <= 0 && length > 0).then(|| out[..length as usize].to_vec())
}

impl Zone {
    fn open(name: Option<&str>) -> Self {
        let found = name.and_then(|name| {
            known(name).or_else(|| {
                let tail = name
                    .rsplitn(3, '/')
                    .take(2)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("/");
                known(&tail)
            })
        });
        let mut status = U_ZERO_ERROR;
        let (pointer, length) = found
            .as_ref()
            .map_or((std::ptr::null(), 0), |id| (id.as_ptr(), id.len() as i32));
        Self(unsafe { ucal_open(pointer, length, PCSTR::null(), UCAL_GREGORIAN, &mut status) })
    }

    fn epoch(&self, day: i64, second: i64) -> i64 {
        let (year, month, date) = civil(day);
        let mut status = U_ZERO_ERROR;
        let millis = unsafe {
            ucal_clear(self.0);
            ucal_setDateTime(
                self.0,
                year as i32,
                month as i32 - 1,
                date as i32,
                (second / 3600) as i32,
                (second / 60 % 60) as i32,
                (second % 60) as i32,
                &mut status,
            );
            ucal_getMillis(self.0.cast_const().cast(), &mut status)
        };
        (millis / 1000.) as i64
    }
}

impl Drop for Zone {
    fn drop(&mut self) {
        unsafe { ucal_close(self.0) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Moment {
    day: i64,
    second: i64,
    all_day: bool,
    utc: bool,
}

struct Prop<'a> {
    name: String,
    params: Vec<(String, &'a str)>,
    value: &'a str,
}

impl Prop<'_> {
    fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.trim_matches('"'))
    }
}

fn prop(line: &str) -> Option<Prop<'_>> {
    let mut quoted = false;
    let mut cuts = Vec::new();
    let colon = line.char_indices().find_map(|(at, c)| {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => cuts.push(at),
            ':' if !quoted => return Some(at),
            _ => {}
        }
        None
    })?;
    let head = &line[..colon];
    let name_end = cuts.first().copied().unwrap_or(colon);
    let params = cuts
        .iter()
        .enumerate()
        .filter_map(|(index, cut)| {
            let end = cuts.get(index + 1).copied().unwrap_or(colon);
            let (key, value) = head[cut + 1..end].split_once('=')?;
            Some((key.to_ascii_uppercase(), value))
        })
        .collect();
    Some(Prop {
        name: line[..name_end].to_ascii_uppercase(),
        params,
        value: &line[colon + 1..],
    })
}

fn moment(text: &str) -> Option<Moment> {
    let text = text.trim();
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<u32>().ok();
    let month = number(4, 6)?;
    if !(1..=12).contains(&month) {
        return None;
    }
    let day = days(i64::from(number(0, 4)?), month, number(6, 8)?);
    if text.len() == 8 {
        return Some(Moment {
            day,
            second: 0,
            all_day: true,
            utc: false,
        });
    }
    Some(Moment {
        day,
        second: i64::from(number(9, 11)? * 3600 + number(11, 13)? * 60 + number(13, 15)?),
        all_day: false,
        utc: text.ends_with('Z'),
    })
}

fn duration(text: &str) -> Option<i64> {
    let mut seconds = 0;
    let mut number = 0;
    let negative = text.starts_with('-');
    for c in text.chars() {
        let unit = match c {
            '0'..='9' => {
                number = number * 10 + i64::from(c as u8 - b'0');
                continue;
            }
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => continue,
        };
        seconds += number * unit;
        number = 0;
    }
    (!negative).then_some(seconds)
}

fn unescaped(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[derive(Default)]
struct Rule {
    frequency: String,
    interval: i64,
    count: Option<u32>,
    until: Option<Moment>,
    by_day: Vec<(i64, u32)>,
    by_month_day: Vec<i64>,
    by_month: Vec<u32>,
    by_position: Vec<i64>,
    week_start: u32,
}

fn weekday_named(text: &str) -> Option<u32> {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
        .iter()
        .position(|day| *day == text)
        .map(|day| day as u32)
}

fn rule(text: &str) -> Rule {
    let mut rule = Rule {
        interval: 1,
        ..Default::default()
    };
    for (key, value) in text.split(';').filter_map(|part| part.split_once('=')) {
        let numbers = || value.split(',').filter_map(|part| part.trim().parse().ok());
        match key.to_ascii_uppercase().as_str() {
            "FREQ" => rule.frequency = value.to_ascii_uppercase(),
            "INTERVAL" => rule.interval = value.parse().unwrap_or(1).max(1),
            "COUNT" => rule.count = value.parse().ok(),
            "UNTIL" => rule.until = moment(value),
            "BYDAY" => {
                rule.by_day = value
                    .split(',')
                    .filter_map(|part| {
                        let (order, day) = part.split_at_checked(part.len().checked_sub(2)?)?;
                        Some((order.parse().unwrap_or(0), weekday_named(day)?))
                    })
                    .collect();
            }
            "BYMONTHDAY" => rule.by_month_day = numbers().collect(),
            "BYMONTH" => rule.by_month = numbers().map(|month: i64| month as u32).collect(),
            "BYSETPOS" => rule.by_position = numbers().collect(),
            "WKST" => rule.week_start = weekday_named(value).unwrap_or(0),
            _ => {}
        }
    }
    rule
}

fn pick(span: &[i64], orders: &[(i64, u32)]) -> Vec<i64> {
    orders
        .iter()
        .flat_map(|(order, wanted)| {
            let mut found = span
                .iter()
                .copied()
                .filter(|day| weekday(*day) == *wanted)
                .collect::<Vec<_>>();
            if *order != 0 {
                let at = if *order > 0 {
                    usize::try_from(order - 1).ok()
                } else {
                    found.len().checked_sub(order.unsigned_abs() as usize)
                };
                found = at
                    .and_then(|at| found.get(at).copied())
                    .into_iter()
                    .collect();
            }
            found
        })
        .collect()
}

fn in_month(rule: &Rule, year: i64, month: u32, usual: u32) -> Vec<i64> {
    let length = i64::from(month_length(year, month));
    let first = days(year, month, 1);
    let numbered = rule
        .by_month_day
        .iter()
        .map(|day| if *day < 0 { length + 1 + day } else { *day })
        .filter(|day| (1..=length).contains(day))
        .map(|day| first + day - 1)
        .collect::<Vec<_>>();
    if !rule.by_day.is_empty() {
        let span = (first..first + length).collect::<Vec<_>>();
        let mut found = pick(&span, &rule.by_day);
        if !rule.by_month_day.is_empty() {
            found.retain(|day| numbered.contains(day));
        }
        found
    } else if !rule.by_month_day.is_empty() {
        numbered
    } else if i64::from(usual) <= length {
        vec![first + i64::from(usual) - 1]
    } else {
        Vec::new()
    }
}

fn period(rule: &Rule, start: i64, step: i64) -> Option<(i64, Vec<i64>)> {
    let (year, month, day) = civil(start);
    let months = |month: u32| rule.by_month.is_empty() || rule.by_month.contains(&month);
    let (from, mut found) = match rule.frequency.as_str() {
        "DAILY" => {
            let at = start + step * rule.interval;
            let (year, month, day) = civil(at);
            let length = i64::from(month_length(year, month));
            let fits = months(month)
                && (rule.by_day.is_empty()
                    || rule.by_day.iter().any(|(_, wanted)| *wanted == weekday(at)))
                && (rule.by_month_day.is_empty()
                    || rule.by_month_day.iter().any(|wanted| {
                        let wanted = if *wanted < 0 {
                            length + 1 + wanted
                        } else {
                            *wanted
                        };
                        wanted == i64::from(day)
                    }));
            (at, if fits { vec![at] } else { Vec::new() })
        }
        "WEEKLY" => {
            let back = i64::from((weekday(start) + 7 - rule.week_start) % 7);
            let first = start - back + step * rule.interval * 7;
            let found = (first..first + 7)
                .filter(|at| {
                    if rule.by_day.is_empty() {
                        weekday(*at) == weekday(start)
                    } else {
                        rule.by_day
                            .iter()
                            .any(|(_, wanted)| *wanted == weekday(*at))
                    }
                })
                .filter(|at| months(civil(*at).1))
                .collect();
            (first, found)
        }
        "MONTHLY" => {
            let total = year * 12 + i64::from(month) - 1 + step * rule.interval;
            let (year, month) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
            let found = if months(month) {
                in_month(rule, year, month, day)
            } else {
                Vec::new()
            };
            (days(year, month, 1), found)
        }
        "YEARLY" => {
            let year = year + step * rule.interval;
            let found = if !rule.by_month.is_empty() {
                rule.by_month
                    .iter()
                    .filter(|month| (1..=12).contains(*month))
                    .flat_map(|month| in_month(rule, year, *month, day))
                    .collect()
            } else if !rule.by_day.is_empty() {
                let span = (days(year, 1, 1)..days(year + 1, 1, 1)).collect::<Vec<_>>();
                pick(&span, &rule.by_day)
            } else {
                in_month(rule, year, month, day)
            };
            (days(year, 1, 1), found)
        }
        _ => return None,
    };
    found.sort_unstable();
    found.dedup();
    if !rule.by_position.is_empty() {
        let length = found.len() as i64;
        let mut kept = rule
            .by_position
            .iter()
            .map(|at| if *at < 0 { length + at } else { at - 1 })
            .filter_map(|at| found.get(usize::try_from(at).ok()?).copied())
            .collect::<Vec<_>>();
        kept.sort_unstable();
        found = kept;
    }
    Some((from, found))
}

fn occurrences(rule: &Rule, start: Moment, zone: &Zone, from: i64, to: i64) -> Vec<i64> {
    let longest = match rule.frequency.as_str() {
        "DAILY" => 1,
        "WEEKLY" => 7,
        "MONTHLY" => 31,
        _ => 366,
    } * rule.interval;
    let skipped = if rule.count.is_none() {
        ((from - start.day) / longest - 2).max(0)
    } else {
        0
    };
    let mut found = Vec::new();
    let mut counted = 0;
    for step in skipped..skipped + PERIODS {
        let Some((first, matches)) = period(rule, start.day, step) else {
            return vec![start.day];
        };
        if first > to {
            break;
        }
        for day in matches {
            if day < start.day {
                continue;
            }
            let past = rule.until.is_some_and(|until| {
                if until.all_day {
                    day > until.day
                } else if until.utc {
                    zone.epoch(day, start.second) > until.day * DAY + until.second
                } else {
                    (day, start.second) > (until.day, until.second)
                }
            });
            if past || rule.count.is_some_and(|count| counted >= count) {
                return found;
            }
            counted += 1;
            if day >= from && day <= to {
                found.push(day);
            }
        }
    }
    found
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub title: String,
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub location: Option<String>,
    pub notes: Option<String>,
    pub link: Option<String>,
}

fn blocks(text: &str) -> Vec<Vec<String>> {
    let mut lines = Vec::<String>::new();
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    let mut blocks = Vec::new();
    let mut current: Option<Vec<String>> = None;
    let mut nested = 0u32;
    for line in lines {
        let upper = line.get(..6).unwrap_or(&line).to_ascii_uppercase();
        if line.eq_ignore_ascii_case("BEGIN:VEVENT") {
            current = Some(Vec::new());
            nested = 0;
        } else if line.eq_ignore_ascii_case("END:VEVENT") {
            blocks.extend(current.take());
        } else if upper == "BEGIN:" {
            nested += 1;
        } else if upper.starts_with("END:") {
            nested = nested.saturating_sub(1);
        } else if nested == 0
            && let Some(block) = &mut current
        {
            block.push(line);
        }
    }
    blocks
}

fn zone_of(prop: &Prop, at: Moment) -> Zone {
    Zone::open(if at.utc {
        Some("Etc/UTC")
    } else {
        prop.param("TZID").filter(|_| !at.all_day)
    })
}

fn instant(prop: &Prop, value: &str) -> Option<i64> {
    let at = moment(value)?;
    Some(if at.all_day {
        at.day * DAY
    } else {
        zone_of(prop, at).epoch(at.day, at.second)
    })
}

pub fn events(text: &str, from: i64, to: i64) -> Vec<Event> {
    let blocks = blocks(text);
    let parsed = blocks
        .iter()
        .map(|block| {
            block
                .iter()
                .filter_map(|line| prop(line))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let one = |props: &[Prop], name: &str| {
        props
            .iter()
            .find(|prop| prop.name == name)
            .map(|prop| prop.value.to_owned())
    };
    let moved = parsed
        .iter()
        .filter_map(|props| {
            let original = props.iter().find(|prop| prop.name == "RECURRENCE-ID")?;
            Some((one(props, "UID")?, instant(original, original.value)?))
        })
        .collect::<HashSet<_>>();
    let mut found = Vec::new();
    for props in &parsed {
        if one(props, "STATUS").is_some_and(|status| status.eq_ignore_ascii_case("CANCELLED")) {
            continue;
        }
        let Some(begin) = props.iter().find(|prop| prop.name == "DTSTART") else {
            continue;
        };
        let Some(start) = moment(begin.value) else {
            continue;
        };
        let zone = zone_of(begin, start);
        let first = if start.all_day {
            start.day * DAY
        } else {
            zone.epoch(start.day, start.second)
        };
        let length = props
            .iter()
            .find(|prop| prop.name == "DTEND")
            .and_then(|end| instant(end, end.value))
            .map(|end| end - first)
            .or_else(|| one(props, "DURATION").and_then(|text| duration(&text)))
            .unwrap_or(if start.all_day { DAY } else { 0 })
            .clamp(0, 366 * DAY);
        let reach = length / DAY + 2;
        let repeats = props
            .iter()
            .find(|prop| prop.name == "RRULE")
            .filter(|_| !props.iter().any(|prop| prop.name == "RECURRENCE-ID"));
        let mut starts = match repeats {
            Some(repeats) => occurrences(&rule(repeats.value), start, &zone, from - reach, to + 1),
            None => vec![start.day],
        }
        .into_iter()
        .map(|day| {
            if start.all_day {
                day * DAY
            } else {
                zone.epoch(day, start.second)
            }
        })
        .collect::<Vec<_>>();
        for extra in props.iter().filter(|prop| prop.name == "RDATE") {
            starts.extend(
                extra
                    .value
                    .split(',')
                    .filter_map(|value| instant(extra, value)),
            );
        }
        let uid = one(props, "UID").unwrap_or_default();
        let dropped = props
            .iter()
            .filter(|prop| prop.name == "EXDATE")
            .flat_map(|prop| {
                prop.value
                    .split(',')
                    .filter_map(|value| instant(prop, value))
            })
            .collect::<HashSet<_>>();
        starts.sort_unstable();
        starts.dedup();
        let words = |name: &str| {
            one(props, name)
                .map(|value| unescaped(&value).trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        for begins in starts {
            if dropped.contains(&begins)
                || repeats.is_some() && moved.contains(&(uid.clone(), begins))
            {
                continue;
            }
            let ends = begins + length;
            let (first_day, last_day) = (
                begins.div_euclid(DAY),
                (ends - 1).max(begins).div_euclid(DAY),
            );
            if last_day < from || first_day > to {
                continue;
            }
            found.push(Event {
                title: words("SUMMARY").unwrap_or_else(|| "No title".to_owned()),
                start: if start.all_day {
                    date(first_day)
                } else {
                    iso(begins)
                },
                end: if start.all_day {
                    date(last_day)
                } else {
                    iso(ends)
                },
                all_day: start.all_day,
                location: words("LOCATION"),
                notes: words("DESCRIPTION").map(|text| text.chars().take(1_500).collect()),
                link: words("URL").filter(|url| url.starts_with("https://")),
            });
        }
    }
    found.sort_by(|a, b| a.start.cmp(&b.start));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starts(body: &str, from: &str, to: &str) -> Vec<String> {
        let day = |text: &str| super::super::when::day_of(text).unwrap();
        let text = format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\n{body}\r\nEND:VEVENT\r\nEND:VCALENDAR"
        );
        events(&text, day(from), day(to))
            .into_iter()
            .map(|event| event.start)
            .collect()
    }

    #[test]
    fn a_weekly_meeting_keeps_its_clock_time_across_a_daylight_change() {
        let body = "DTSTART;TZID=Europe/London:20260319T090000\r\nDTEND;TZID=Europe/London:20260319T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=TH;COUNT=3";
        assert_eq!(
            starts(body, "2026-03-01", "2026-04-30"),
            [
                "2026-03-19T09:00:00Z",
                "2026-03-26T09:00:00Z",
                "2026-04-02T08:00:00Z"
            ]
        );
    }

    #[test]
    fn windows_zone_names_from_outlook_are_understood() {
        let body = "DTSTART;TZID=\"Eastern Standard Time\":20260110T120000";
        assert_eq!(
            starts(body, "2026-01-01", "2026-01-31"),
            ["2026-01-10T17:00:00Z"]
        );
    }

    #[test]
    fn the_usual_rules_fall_on_the_right_days() {
        let all_day = |rule: &str, from: &str, to: &str| {
            starts(
                &format!("DTSTART;VALUE=DATE:20260105\r\nRRULE:{rule}"),
                from,
                to,
            )
        };
        assert_eq!(
            all_day("FREQ=MONTHLY;BYDAY=-1FR", "2026-01-01", "2026-03-31"),
            ["2026-01-30", "2026-02-27", "2026-03-27"]
        );
        assert_eq!(
            all_day(
                "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
                "2026-05-01",
                "2026-05-31"
            ),
            ["2026-05-29"]
        );
        assert_eq!(
            all_day(
                "FREQ=YEARLY;BYMONTH=11;BYDAY=4TH",
                "2027-01-01",
                "2027-12-31"
            ),
            ["2027-11-25"]
        );
        assert_eq!(
            all_day(
                "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE",
                "2026-01-05",
                "2026-01-21"
            ),
            ["2026-01-05", "2026-01-07", "2026-01-19", "2026-01-21"]
        );
        assert_eq!(
            all_day("FREQ=DAILY;UNTIL=20260107", "2026-01-01", "2026-02-01"),
            ["2026-01-05", "2026-01-06", "2026-01-07"]
        );
        assert_eq!(
            all_day("FREQ=DAILY", "2030-06-01", "2030-06-02"),
            ["2030-06-01", "2030-06-02"]
        );
        assert_eq!(
            all_day(
                "FREQ=MONTHLY;BYMONTHDAY=31;COUNT=3",
                "2026-01-01",
                "2026-12-31"
            ),
            ["2026-01-31", "2026-03-31", "2026-05-31"]
        );
    }

    #[test]
    fn moved_cancelled_and_excluded_times_are_respected() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:Stand\\, up\nDTSTART:20260105T090000Z\nDURATION:PT15M\nRRULE:FREQ=DAILY;COUNT=4\nEXDATE:20260106T090000Z\nBEGIN:VALARM\nDTSTART:19990101T000000Z\nEND:VALARM\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:Later\nRECURRENCE-ID:20260107T090000Z\nDTSTART:20260107T130000Z\nDTEND:20260107T131500Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20260108T090000Z\nDTSTART:20260108T090000Z\nSTATUS:CANCELLED\nEND:VEVENT\nEND:VCALENDAR";
        let found = events(text, days(2026, 1, 1), days(2026, 1, 31));
        let shown = found
            .iter()
            .map(|event| (event.title.as_str(), event.start.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            shown,
            [
                ("Stand, up", "2026-01-05T09:00:00Z"),
                ("Later", "2026-01-07T13:00:00Z")
            ]
        );
        assert_eq!(found[0].end, "2026-01-05T09:15:00Z");
    }

    #[test]
    fn a_long_event_that_began_earlier_still_shows() {
        let body = "DTSTART;VALUE=DATE:20260101\r\nDTEND;VALUE=DATE:20260111";
        assert_eq!(starts(body, "2026-01-08", "2026-01-31"), ["2026-01-01"]);
        assert!(starts(body, "2026-01-11", "2026-01-31").is_empty());
    }
}
