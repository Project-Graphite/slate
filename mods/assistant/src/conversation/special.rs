use super::paths::{Given, Live, inside, same, text};
use super::words;
use crate::collect::pad::clock::MINUTE;
use crate::collect::people::when;
use serde_json::{Value, json};

const AHEAD: i64 = 60;

pub fn topics(name: &str) -> &'static [&'static str] {
    match name {
        "output" | "input" | "route" | "route_chat" | "next_output" => &["sonar", "audio"],
        "channel" => &["sonar"],
        "position" | "seek" => &["media"],
        "lyrics" => &["lyrics"],
        "note" | "items" => &["notes"],
        "timers" | "alarms" | "alarmtime" | "countdowndate" | "timerlength" | "timermore"
        | "timerless" => &["timers"],
        "days" => &["weather"],
        "devices" => &["batteries", "monitors", "audio"],
        "state" => &["stats", "processes", "drives", "health", "machine"],
        "holding" | "rules" => &["rules"],
        "events" | "tasks" | "event" | "taskdate" | "tasktime" => &["calendar"],
        "dayafter" => &["calendar"],
        _ => &[],
    }
}

fn given<'a>(given: &'a Given, key: &str) -> &'a Value {
    given.get(key).map_or(&Value::Null, |held| &held.value)
}

fn found(list: &Value, id: &Value) -> Vec<Value> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter(|one| same(&one["id"], id))
        .cloned()
        .collect()
}

fn output(live: &Live) -> Vec<Value> {
    let sonar = live.topic("sonar");
    if sonar["running"] == true {
        let id = if sonar["mode"] == "stream" {
            &sonar["streams"]["monitoring"]
        } else {
            &sonar["routes"]["game"]
        };
        return found(&sonar["outputs"], id);
    }
    let output = &live.topic("audio")["output"];
    found(&output["devices"], &output["id"])
}

fn route(live: &Live, channel: &str) -> Vec<Value> {
    let sonar = live.topic("sonar");
    if sonar["running"] == true {
        let list = if channel == "mic" {
            "inputs"
        } else {
            "outputs"
        };
        return found(&sonar[list], &sonar["routes"][channel]);
    }
    let input = &live.topic("audio")["input"];
    if channel == "mic" {
        found(&input["devices"], &input["id"])
    } else {
        output(live)
    }
}

fn devices(live: &Live) -> Vec<Value> {
    let batteries = live.topic("batteries");
    let mut found = batteries
        .as_array()
        .into_iter()
        .flatten()
        .filter(|one| one["away"] != true && one["hidden"] != true)
        .map(|one| json!({"name": one["name"], "level": one["level"]}))
        .collect::<Vec<_>>();
    let monitors = live.list("monitors.monitors", &Given::new());
    for one in output(live).iter().chain(&monitors) {
        let name = text(&one["name"]);
        if !found
            .iter()
            .any(|known| name.contains(&text(&known["name"])))
        {
            found.push(json!({"name": name}));
        }
    }
    found
}

fn state(live: &Live) -> Vec<Value> {
    let mut stats = Value::clone(&live.topic("stats"));
    if stats.is_null() {
        return Vec::new();
    }
    let over = |value: &Value, most: f64| value.as_f64().is_some_and(|value| value >= most);
    let share = |one: &Value| Some(one["used"].as_f64()? / one["total"].as_f64()?);
    let mut wrong = [
        (over(&stats["cpu"], 90.), "The processor is at its limit"),
        (over(&stats["cpuTemp"], 95.), "The processor is very hot"),
        (
            over(&stats["gpu"]["load"], 95.),
            "The graphics card is at its limit",
        ),
        (
            over(&stats["gpu"]["temp"], 87.),
            "The graphics card is very hot",
        ),
        (share(&stats) >= Some(0.9), "The memory is almost full"),
        (
            live.topic("machine")["restart"].is_string(),
            "Windows waits for a restart",
        ),
    ]
    .into_iter()
    .filter(|(is_wrong, _)| *is_wrong)
    .map(|(_, what)| what.to_owned())
    .collect::<Vec<_>>();
    let drives = live.list("drives", &Given::new());
    let full = drives.iter().filter(|one| share(one) >= Some(0.95));
    wrong.extend(full.map(|one| format!("{} is almost full", text(&one["name"]))));
    let failing = live.list("health.disks[healthy=false]", &Given::new());
    wrong.extend(
        failing
            .iter()
            .map(|one| format!("{} reports a problem", text(&one["name"]))),
    );
    let processes = live.list("processes", &Given::new());
    let busiest = processes
        .iter()
        .filter(|one| over(&one["cpu"], 1.))
        .max_by_key(|one| one["cpu"].as_f64().unwrap_or_default() as i64);
    stats["problem"] = wrong.join(". ").into();
    stats["busiest"] = busiest.map_or(Value::Null, |one| one["name"].clone());
    vec![stats]
}

fn next_output(live: &Live) -> Vec<Value> {
    let sonar = live.topic("sonar");
    let all = sonar["outputs"].as_array().cloned().unwrap_or_default();
    let now = &sonar["streams"]["monitoring"];
    let at = all.iter().position(|one| same(&one["id"], now));
    all.iter()
        .cycle()
        .skip(at.map_or(0, |at| at + 1))
        .take(all.len())
        .find(|one| one["excluded"] != true && !same(&one["id"], now))
        .map(|one| one["id"].clone())
        .into_iter()
        .collect()
}

fn titled(live: &Live, one: &Value, id: &str, other: &str) -> Value {
    let title = [&one["name"], &live.tablet["titles"][id]]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|name| !name.is_empty())
        .unwrap_or(other);
    let mut made = one.clone();
    made["id"] = id.into();
    made["name"] = title.into();
    made
}

fn titled_all(live: &Live, list: &Value, other: &str) -> Vec<Value> {
    match list {
        Value::Array(all) => all
            .iter()
            .map(|one| titled(live, one, one["id"].as_str().unwrap_or_default(), other))
            .collect(),
        Value::Object(map) => map
            .iter()
            .map(|(id, one)| titled(live, one, id, other))
            .collect(),
        _ => Vec::new(),
    }
}

fn alarms(live: &Live) -> Vec<Value> {
    live.topic("timers")["alarms"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|one| {
            let time = alarm_time(one);
            let mut made = one.clone();
            made["time"] = time.clone().into();
            if one["name"].as_str().is_none_or(str::is_empty) {
                made["name"] = time.into();
            }
            made
        })
        .collect()
}

fn alarm_time(one: &Value) -> String {
    format!(
        "{:02}:{:02}",
        one["hour"].as_i64().unwrap_or_default(),
        one["minute"].as_i64().unwrap_or_default()
    )
}

fn agenda(live: &Live, kind: &str) -> Vec<Value> {
    let today = live.today();
    let asked = live.ask(&json!({
        "act": "agenda.range",
        "from": when::date(today - 1),
        "to": when::date(today + AHEAD),
    }));
    let of = |known: &Value| {
        known["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|one| (one["kind"] == "task") == (kind == "task"))
            .cloned()
            .collect::<Vec<_>>()
    };
    asked.map_or_else(|_| of(&live.topic("calendar")), |known| of(&known))
}

fn notes(live: &Live, given: &Given) -> Vec<Value> {
    let notes = live.topic("notes")["notes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    match given.get("of") {
        Some(one) => notes
            .into_iter()
            .filter(|note| same(&note["name"], &one.value))
            .collect(),
        None => notes,
    }
}

fn note(live: &Live, given: &Given) -> Vec<Value> {
    notes(live, given)
        .iter()
        .take(1)
        .map(|note| {
            let items = note["items"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|item| text(&item["text"]))
                .collect::<Vec<_>>();
            json!({"text": if note["checklist"] == true { items.join(", ") } else { text(&note["text"]) }})
        })
        .collect()
}

fn setting(live: &Live) -> Vec<Value> {
    let said = live.said.to_lowercase();
    let likeness = |one: &Value| {
        text(&one["name"])
            .to_lowercase()
            .split(|letter: char| !letter.is_alphanumeric())
            .filter(|word| word.len() > 3 && said.contains(*word))
            .count()
    };
    live.tablet["named"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|one| likeness(one) > 0)
        .max_by_key(|one| likeness(one))
        .cloned()
        .into_iter()
        .collect()
}

fn weather_days(live: &Live) -> Vec<Value> {
    let first = live.day.unwrap_or_else(|| live.today());
    live.topic("weather")["days"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|one| one["date"].as_str().and_then(when::day_of) == Some(first))
        .cloned()
        .collect()
}

fn at_day(live: &Live, value: &Value) -> Option<String> {
    live.moment(value).map(|at| when::date(live.zone.day(at)))
}

fn at_time(live: &Live, value: &Value) -> Option<String> {
    live.moment(value).map(|at| live.zone.time(at))
}

fn event(live: &Live, given_to: &Given, part: &str) -> Value {
    let Some(known) = given_to.get("event").map(|held| &held.of) else {
        return Value::Null;
    };
    let whole = known["allDay"] == true;
    let now = |key: &str| given(given_to, key).clone();
    let old_day = at_day(live, &known["start"]);
    let old_end = at_day(live, &known["end"]);
    let or = |new: Value, old: Option<String>| if new.is_null() { json!(old) } else { new };
    let moved = |old: Option<String>| {
        let shift = now("date").as_str().and_then(when::day_of)?
            - old_day.as_deref().and_then(when::day_of)?;
        Some(when::date(old.as_deref().and_then(when::day_of)? + shift))
    };
    match part {
        "title" => or(now("title"), known["title"].as_str().map(str::to_owned)),
        "date" => or(now("date"), old_day),
        "time" => or(
            now("time"),
            at_time(live, &known["start"]).filter(|_| !whole),
        ),
        "endDate" => moved(old_end.clone()).or(old_end).into(),
        _ if now("end").is_null() && !now("time").is_null() => {
            let length = live.moment(&known["end"]).zip(live.moment(&known["start"]));
            let start = now("time")
                .as_str()
                .and_then(|time| words::clock(time, live, false));
            start
                .zip(length)
                .map(|(start, (end, from))| {
                    let at = (start + (end - from) / MINUTE).rem_euclid(1_440);
                    format!("{:02}:{:02}", at / 60, at % 60)
                })
                .into()
        }
        _ => or(now("end"), at_time(live, &known["end"]).filter(|_| !whole)),
    }
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| words::number(&text(value)))
}

fn rounded(number: f64) -> Value {
    if number.fract() == 0. {
        json!(number as i64)
    } else {
        json!(number)
    }
}

pub fn read(live: &Live, special: &str, given_to: &Given) -> Vec<Value> {
    let (name, first) = special.split_once(':').unwrap_or((special, ""));
    let whole = |value: Value| (!value.is_null()).then_some(value).into_iter().collect();
    let value = |key: &str| given(given_to, key).clone();
    match name {
        "output" => output(live),
        "input" => route(live, "mic"),
        "route" => route(live, &text(&value("channel"))),
        "route_chat" => route(live, "chat"),
        "next_output" => next_output(live),
        "channel" => live.topic("sonar")["channels"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|channel| {
                channel["apps"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|app| {
                        given_to
                            .get("of")
                            .is_none_or(|of| same(&app["name"], &of.value))
                    })
                    .map(|app| json!({"app": app["name"], "channel": channel["name"]}))
                    .collect::<Vec<_>>()
            })
            .collect(),
        "position" => {
            let media = live.topic("media");
            whole(position(live, &media).map_or(Value::Null, rounded))
        }
        "seek" => {
            let by = number(&value(first)).unwrap_or_default() * 1_000.;
            whole(
                position(live, &live.topic("media"))
                    .map_or(Value::Null, |at| rounded((at + by).max(0.))),
            )
        }
        "lyrics" => {
            let lines = live.topic("lyrics")["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|line| text(&line["text"]))
                .collect::<Vec<_>>();
            whole(if lines.is_empty() {
                Value::Null
            } else {
                json!({"text": lines.join("\n")})
            })
        }
        "can" => vec![super::can::said(live).into()],
        "devices" => devices(live),
        "state" => state(live),
        "note" => note(live, given_to),
        "items" => notes(live, given_to)
            .iter()
            .filter(|note| note["checklist"] == true)
            .flat_map(|note| note["items"].as_array().cloned().unwrap_or_default())
            .filter(|item| item["done"] != true)
            .collect(),
        "timers" => titled_all(live, &live.topic("timers")["timers"], "timer"),
        "alarms" => alarms(live),
        "desk" => {
            let day = live.day.unwrap_or_else(|| live.today());
            live.ask(&json!({"act": "senses.state"}))
                .unwrap_or_default()["desk"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|one| one["day"] == day || one["day"] == when::date(day))
                .cloned()
                .collect()
        }
        "days" if first.is_empty() => weather_days(live),
        "holding" => {
            let rules = live.topic("rules");
            rules["holding"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|held| found(&rules["rules"], &held["id"]))
                .collect()
        }
        "rules" => live.topic("rules")["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|one| {
                given_to
                    .get("of")
                    .is_none_or(|of| same(&one["name"], &of.value))
            })
            .map(|one| json!({"name": one["name"], "on": one["on"] != false}))
            .collect(),
        "setting" => setting(live),
        "events" => agenda(live, "event"),
        "tasks" => agenda(live, "task"),
        "photo" => live.list("tablet.page.widgets[kind=PHOTO]", &Given::new()),
        "alarmtime" => whole(
            given_to
                .get("alarm")
                .map_or(Value::Null, |held| alarm_time(&held.of).into()),
        ),
        "timerlength" => whole(
            given_to
                .get("timer")
                .and_then(|held| Some(held.of["millis"].as_i64()? / 1_000))
                .into(),
        ),
        "timermore" | "timerless" => whole(
            given_to
                .get("timer")
                .and_then(|held| {
                    let field = |key: &str| held.of[key].as_i64().filter(|one| *one > 0);
                    let ends = field("endsAt").map(|at| at - live.now);
                    let left = ends.or(field("left")).or(field("millis"))?;
                    let by = (number(&value(first))?.abs() * 1_000.) as i64;
                    let changed = left + if name == "timermore" { by } else { -by };
                    Some(changed.max(1_000))
                })
                .into(),
        ),
        "countdowndate" => whole(
            given_to
                .get("countdown")
                .and_then(|held| held.of["day"].as_i64())
                .map(when::date)
                .into(),
        ),
        "taskdate" => whole(
            given_to
                .get("task")
                .and_then(|held| at_day(live, &held.of["start"]))
                .into(),
        ),
        "tasktime" => whole(
            given_to
                .get("task")
                .filter(|held| held.of["allDay"] != true)
                .and_then(|held| at_time(live, &held.of["start"]))
                .into(),
        ),
        "otherway" => whole(json!(match text(&value("to")).as_str() {
            "left" => "right",
            "previous" => "next",
            "next" => "previous",
            _ => "left",
        })),
        "now" => vec![live.now.into()],
        "pageafter" | "pagebefore" => {
            let pages = live.tablet["pages"].as_array().cloned().unwrap_or_default();
            let at = pages
                .iter()
                .position(|one| same(&one["id"], &live.tablet["page"]["id"]));
            let step = if name == "pageafter" {
                1
            } else {
                pages.len() - pages.len().min(1)
            };
            at.map(|at| pages[(at + step) % pages.len()]["id"].clone())
                .into_iter()
                .collect()
        }
        "pageto" => {
            let step = if value(first) == "earlier" { -1 } else { 1 };
            let pages = live.tablet["pages"].as_array().cloned().unwrap_or_default();
            let at = given_to.get("page").and_then(|held| {
                pages
                    .iter()
                    .position(|one| same(&one["id"], &held.of["id"]))
            });
            whole(at.map_or(Value::Null, |at| {
                json!((at as i64 + step).clamp(0, pages.len() as i64 - 1))
            }))
        }
        "millis" => whole(number(&value(first)).map_or(Value::Null, |one| rounded(one * 1_000.))),
        "hour" | "minute" => whole(
            value(first)
                .as_str()
                .and_then(|time| time.split_once(':'))
                .and_then(|(hour, minute)| {
                    if name == "hour" { hour } else { minute }
                        .parse::<i64>()
                        .ok()
                })
                .into(),
        ),
        "days" => whole(match value(first).as_str() {
            Some(said) => json!(
                words::days(said)
                    .iter()
                    .map(|day| day.to_uppercase())
                    .collect::<Vec<_>>()
            ),
            None if value(first).is_array() => value(first),
            None => json!([]),
        }),
        "epochday" => whole(value(first).as_str().and_then(when::day_of).into()),
        "dayafter" => whole(
            [value("to"), value("from")]
                .iter()
                .find_map(|day| day.as_str().and_then(when::day_of))
                .map(|day| when::date(day + 1))
                .into(),
        ),
        "zone" => whole(live.tablet["zone"].clone()),
        "event" => whole(event(live, given_to, first)),
        "screen" => {
            let wanted = number(&value(first)).unwrap_or(1.);
            live.ask(&json!({"act": "browse.screens"}))
                .unwrap_or_default()
                .as_array()
                .into_iter()
                .flatten()
                .find(|one| text(&one["detail"]).starts_with(&format!("Screen {wanted:.0}")))
                .map(|one| inside(one, "screen"))
                .into_iter()
                .collect()
        }
        _ => Vec::new(),
    }
}

fn position(live: &Live, media: &Value) -> Option<f64> {
    let at = media["position"].as_f64()?;
    let since = match media["updated"].as_f64() {
        Some(updated) if media["playing"] == true => live.now as f64 - updated,
        _ => 0.,
    };
    Some((at + since.max(0.)).round())
}
