use super::paths::{Given, Live, apart, closing, inside, same, text};
use super::tasks::{Telling, topics_of};
use super::words::{WEEKDAYS, dated, day_named, lasting, listed};
use crate::collect::people::when;
use serde_json::{Value, json};

const UNKNOWN: &str = "I cannot read that now";
const MOST_ALOUD: usize = 180;
const MOST_SHOWN: usize = 600;
pub const RESULT: &str = "result";

pub fn tell(how: &Telling, live: &Live, given: &Given) -> String {
    let skip = how
        .only
        .as_ref()
        .is_some_and(|only| live.list(only, given).is_empty());
    for way in how.ways.iter().skip(skip.into()) {
        let mut found = live.list(&way.read, given);
        if let Some(sort) = &how.sort {
            let (path, down) = match sort.strip_prefix('-') {
                Some(path) => (path, true),
                None => (sort.as_str(), false),
            };
            let at = |value: &Value| live.moment(&inside(value, path)).unwrap_or(i64::MAX);
            found.sort_by_key(|value| if down { -at(value) } else { at(value) });
        }
        if let Some(last) = how.last {
            found.drain(..found.len().saturating_sub(last));
        }
        let mut said = found
            .iter()
            .filter_map(|value| render(&way.say, value, live))
            .filter(|said| !said.trim().is_empty())
            .collect::<Vec<_>>();
        if said.is_empty() {
            continue;
        }
        let more = how.most.map_or(0, |most| said.len().saturating_sub(most));
        said.truncate(said.len() - more);
        let Some(lead) = how.lead.as_ref().filter(|_| !way.whole) else {
            return said.join(". ");
        };
        let sum = how.sum.as_ref().map_or(0., |path| {
            found
                .iter()
                .filter_map(|value| inside(value, path).as_f64())
                .sum()
        });
        if more > 0 {
            said.push(format!("{more} more"));
        }
        return render(lead, &json!({"sum": sum}), live).unwrap_or_default() + &listed(&said);
    }
    let topics = how
        .ways
        .iter()
        .flat_map(|way| topics_of(&way.read))
        .filter(|topic| *topic != RESULT)
        .collect::<Vec<_>>();
    let silent = !topics.is_empty() && topics.iter().all(|topic| live.topic(topic).is_null());
    how.none
        .as_deref()
        .filter(|_| !silent)
        .unwrap_or(UNKNOWN)
        .to_owned()
}

pub fn render(template: &str, value: &Value, live: &Live) -> Option<String> {
    let mut made = String::new();
    let mut rest = template;
    while let Some(at) = rest.find(['{', '[']) {
        let end = at + closing(&rest[at..]);
        made.push_str(&rest[..at]);
        let inner = &rest[at + 1..end];
        if rest[at..].starts_with('{') {
            made.push_str(&placed(inner, value, live)?);
        } else if let Some(part) = render(inner, value, live) {
            made.push_str(&part);
        }
        rest = &rest[end + 1..];
    }
    made.push_str(rest);
    Some(made)
}

fn placed(inner: &str, value: &Value, live: &Live) -> Option<String> {
    if let [test, rest @ ..] = apart(inner, "?").as_slice()
        && !rest.is_empty()
    {
        let rest = &inner[test.len() + 1..];
        let yes = apart(rest, ":")[0];
        let no = rest.get(yes.len() + 1..).unwrap_or_default();
        return render(if holds(test, value) { yes } else { no }, value, live);
    }
    let (path, format) = inner.split_once('|').unwrap_or((inner, ""));
    let found = if path.starts_with(['/', '@']) {
        live.first(path.trim_start_matches('/'), &Given::new())
    } else if let Some((one, other)) = path.split_once('-') {
        json!(inside(value, one).as_f64()? - inside(value, other).as_f64().unwrap_or_default())
    } else {
        inside(value, path)
    };
    (!found.is_null() && found != "")
        .then(|| written(&found, format, live))
        .filter(|text| !text.is_empty())
}

fn holds(test: &str, value: &Value) -> bool {
    if let Some((path, wanted)) = test.split_once('=') {
        return same(&inside(value, path), &wanted.into());
    }
    if let Some((path, least)) = test.split_once('>') {
        return inside(value, path).as_f64() > least.parse().ok();
    }
    match inside(value, test) {
        Value::Null | Value::Bool(false) => false,
        Value::String(text) => !text.is_empty(),
        Value::Number(number) => number.as_f64() != Some(0.),
        _ => true,
    }
}

fn sized(value: f64, units: &[&str], step: f64) -> String {
    let (mut value, mut at) = (value, 0);
    while value >= step && at + 1 < units.len() {
        value /= step;
        at += 1;
    }
    let shown = if value < 10. && at > 0 {
        text(&json!((value * 10.).round() / 10.))
    } else {
        format!("{value:.0}")
    };
    format!("{shown} {}", units[at])
}

fn sky(code: i64) -> &'static str {
    match code {
        0 => "clear",
        1 => "mostly clear",
        2 => "partly cloudy",
        3 => "cloudy",
        45 | 48 => "foggy",
        51..=57 => "drizzling",
        61 | 66 | 80 => "light rain",
        63 | 81 => "rain",
        65 | 67 | 82 => "heavy rain",
        71 | 85 => "light snow",
        73 | 77 => "snow",
        75 | 86 => "heavy snow",
        95..=99 => "a thunderstorm",
        _ => "unsettled",
    }
}

fn word(kind: &str, value: &str) -> String {
    match (kind, value) {
        ("repeat", "track" | "one") => "It repeats this song",
        ("repeat", "list" | "all" | "context") => "It repeats the whole list",
        ("repeat", _) => "Repeat is off",
        ("plan", "sleep") => "go to sleep",
        ("plan", "hibernate") => "hibernate",
        ("plan", "restart") => "restart",
        ("plan", "shutdown" | "shut down") => "shut down",
        ("plan", "signout" | "sign out") => "sign out",
        ("checks", "passing") => "the checks passed",
        ("checks", "failing") => "a check failed",
        ("checks", "pending") => "the checks are still running",
        ("checks", _) => "there are no checks",
        ("review", "approved") => "approved",
        ("review", "changes") => "changes were asked for",
        ("review", "required") => "waiting for a review",
        ("review", _) => "no review is needed",
        ("agent", "starting") => "is starting",
        ("agent", "working") => "is working",
        ("agent", "stalled") => "has stalled",
        ("agent", "needs_permission") => "waits for your permission",
        ("agent", "needs_answer" | "needs_mcp_input") => "waits for your answer",
        ("agent", "needs_plan_approval") => "waits until you approve its plan",
        ("agent", "done") => "is done",
        ("agent", "idle") => "is idle",
        ("agent", "ended") => "has ended",
        (_, other) => return other.replace(['_', '-'], " "),
    }
    .to_owned()
}

fn each(value: &Value, say: impl Fn(&Value) -> Option<String>) -> String {
    listed(
        &value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(say)
            .collect::<Vec<_>>(),
    )
}

fn moment(value: &Value, live: &Live, within: bool) -> Option<String> {
    let at = live.moment(value)?;
    let day = live.zone.day(at);
    let time = live.zone.time(at);
    Some(if within || day == live.today() {
        time
    } else {
        format!("{} at {time}", day_named(day, live.today()))
    })
}

fn timed(at: String) -> String {
    if at.contains(" at ") {
        at
    } else {
        format!("at {at}")
    }
}

pub fn written(value: &Value, format: &str, live: &Live) -> String {
    let number = value.as_f64();
    let whole = number.unwrap_or_default().round() as i64;
    let made = match format {
        "" => Some(text(value)),
        "0" | "1" | "2" => number.map(|number| {
            let places = 10_f64.powi(format.parse().unwrap_or_default());
            text(&json!((number * places).round() / places))
        }),
        "two" => Some(format!("{whole:02}")),
        "clock" => moment(value, live, false),
        "clock s" => moment(&(whole * 1_000).into(), live, false),
        "time" => moment(value, live, true),
        "when" => moment(value, live, false).map(timed),
        "when s" => moment(&(whole * 1_000).into(), live, false).map(timed),
        "day" => live
            .moment(value)
            .map(|at| day_named(live.zone.day(at), live.today())),
        "date" => live.moment(value).map(|at| {
            let day = live.zone.day(at);
            format!("{}, {}", WEEKDAYS[when::weekday(day) as usize], dated(day))
        }),
        "date s" => Some(dated(live.zone.day(whole * 1_000))),
        "until" => live
            .moment(value)
            .map(|at| lasting((at - live.now) / 1_000)),
        "ago" => live
            .moment(value)
            .map(|at| lasting((live.now - at) / 1_000)),
        "ago s" => Some(lasting(live.now / 1_000 - whole)),
        "for ms" => Some(lasting(whole / 1_000)),
        "for s" => Some(lasting(whole)),
        "for min" => Some(lasting(whole * 60)),
        "rate" => {
            number.map(|number| sized(number, &["bytes", "KB", "MB", "GB"], 1_024.) + " a second")
        }
        "bytes" => number.map(|number| sized(number, &["bytes", "KB", "MB", "GB", "TB"], 1_024.)),
        "mb" => number.map(|number| sized(number, &["MB", "GB", "TB"], 1_024.)),
        "ghz" => number.map(|number| format!("{:.1} GHz", number / 1_000.)),
        "sky" => Some(sky(whole).to_owned()),
        "signed" => number.map(|number| {
            let shown = text(&json!((number.abs() * 100.).round() / 100.));
            format!("{} {shown}", if number < 0. { "down" } else { "up" })
        }),
        "plus" => Some(format!("{whole:+}")),
        "upper" => Some(text(value).to_uppercase()),
        "thousands" => number.map(|number| {
            sized(number, &["", "thousand", "million"], 1_000.)
                .trim_end()
                .to_owned()
        }),
        "days" => Some(match whole - live.today() {
            0 => "is today".to_owned(),
            1 => "is tomorrow".to_owned(),
            -1 => "was yesterday".to_owned(),
            2.. => format!("is in {} days", whole - live.today()),
            _ => format!("was {} days ago", live.today() - whole),
        }),
        "mix" => Some(match (number.unwrap_or_default() * 100.).round() as i64 {
            0 => "Game and voices are equally loud".to_owned(),
            voices @ 1.. => format!("The voices are {voices} % ahead of the game"),
            game => format!("The game is {} % ahead of the voices", -game),
        }),
        "repo" => text(value).rsplit('/').next().map(str::to_owned),
        "lines" => value.as_array().map(|all| {
            let from = all.len().saturating_sub(4);
            all[from..].iter().map(text).collect::<Vec<_>>().join(", ")
        }),
        "windows" => Some(each(value, |one| {
            Some(format!(
                "{} % of {}",
                text(&json!(one["used"].as_f64()?.round())),
                one["name"].as_str()?
            ))
        })),
        "resets" => Some(each(value, |one| {
            let at = moment(&one["resets"], live, false).map(timed)?;
            Some(format!("{} starts again {at}", one["name"].as_str()?))
        })),
        "heats" => Some(each(value, |one| {
            let target = one["target"].as_f64().filter(|target| *target > 0.);
            Some(format!(
                "{} at {:.0}{} degrees",
                one["name"].as_str()?,
                one["temp"].as_f64()?,
                target.map_or(String::new(), |target| format!(" of {target:.0}"))
            ))
        })),
        "names" => Some(each(value, |one| one["name"].as_str().map(str::to_owned))),
        "open" => Some(listed(
            &value
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|list| list["items"].as_array().into_iter().flatten())
                .filter(|item| item["done"] != true)
                .map(|item| text(&item["name"]))
                .collect::<Vec<_>>(),
        )),
        "trend" => value.as_array().and_then(|points| {
            let (first, last) = (points.first()?.as_f64()?, points.last()?.as_f64()?);
            Some(format!(
                "{} {} %, from {first} to {last}",
                if last < first { "Down" } else { "Up" },
                text(&json!(
                    ((last - first).abs() / first * 1_000.).round() / 10.
                ))
            ))
        }),
        "short" => {
            let whole = value.as_array().map_or_else(
                || text(value),
                |all| all.iter().map(text).collect::<Vec<_>>().join(" "),
            );
            let whole = whole.split_whitespace().collect::<Vec<_>>().join(" ");
            let kept = cut(&whole, MOST_SHOWN);
            Some(if kept.len() < whole.len() {
                format!("{} …", kept.trim_end())
            } else {
                whole
            })
        }
        "filaments" => Some(each(value, |one| {
            one["material"].as_str().map(str::to_owned)
        })),
        kind => Some(word(kind, &text(value).to_lowercase())),
    };
    made.unwrap_or_default()
}

fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let mut kept = String::new();
    for part in text.split_inclusive(". ") {
        if kept.chars().count() + part.chars().count() > most {
            break;
        }
        kept.push_str(part);
    }
    if kept.is_empty() {
        kept = text.chars().take(most).collect();
        kept.truncate(kept.rfind([',', ' ']).unwrap_or(kept.len()));
    }
    kept
}

fn brief(text: &str) -> String {
    let kept = cut(text, MOST_ALOUD);
    if kept == text {
        return kept;
    }
    format!(
        "{}. The rest is on the screen",
        kept.trim_end_matches([' ', '.'])
    )
}

pub fn spoken(text: &str) -> String {
    let mut said = brief(text).replace('\n', ". ");
    for (sign, word) in [
        (" %", " percent"),
        ("%", " percent"),
        (" °C", " degrees"),
        ("°", " degrees"),
        (" GB", " gigabytes"),
        (" MB", " megabytes"),
        (" KB", " kilobytes"),
        (" TB", " terabytes"),
        ("GHz", "gigahertz"),
        (" kbit/s", " kilobits a second"),
        (" Mbit/s", " megabits a second"),
        (" km/h", " kilometres an hour"),
        (" ml", " millilitres"),
        (" ms", " milliseconds"),
        (" rpm", " turns a minute"),
        ("“", ""),
        ("”", ""),
    ] {
        said = said.replace(sign, word);
    }
    said
}
