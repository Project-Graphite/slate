use crate::collect::people::feeds;
use crate::credentials::{self, STRATA as ENTRY};
use serde_json::{Map, Value, json};
use std::time::Duration;
use ureq::Agent;
use ureq::http::Request;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};

const STRATA: &str = "https://strata.project-graphite.com";
const DAY: i64 = 864_000_000_000;
const NOBODY: &str = "00000000-0000-0000-0000-000000000000";
const DETAILS: [&str; 4] = ["description", "location", "meetingUrl", "guests"];

pub fn connected() -> bool {
    credentials::read(ENTRY).is_some()
}

pub fn token_page() -> String {
    format!("{STRATA}/settings/developer")
}

pub fn connect(copied: &str) -> Result<bool, String> {
    let token = copied.trim();
    if !token.starts_with("strata_pat_") {
        return Ok(false);
    }
    agenda(token, &day_from_today(-37), &day_from_today(45)).map_err(|error| match error {
        ureq::Error::StatusCode(401 | 403) => "Strata did not accept the copied token.".to_owned(),
        error => format!("Strata did not answer: {error}"),
    })?;
    credentials::write(ENTRY, token).map_err(|error| error.message())?;
    Ok(true)
}

pub fn read() -> Option<Value> {
    let mut found = strata()?;
    let (feeds, problems) = feeds::events(&day_from_today(-37), &day_from_today(45));
    found["feeds"] = feeds.into();
    found["problems"] = problems.into();
    Some(found)
}

fn strata() -> Option<Value> {
    let Some(token) = credentials::read(ENTRY) else {
        return Some(json!({"strata": "off"}));
    };
    let refreshed = agent()
        .post(format!("{STRATA}/api/v1/me/calendars/refresh"))
        .header("Authorization", format!("Bearer {token}"))
        .send_empty();
    if let Err(error) = refreshed {
        crate::log::write(&format!("calendar: Strata kept its last copy: {error}"));
    }
    match agenda(&token, &day_from_today(-37), &day_from_today(45)) {
        Ok(events) => Some(
            json!({"strata": "on", "writable": writable(&token), "from": day_from_today(-37), "to": day_from_today(45), "events": events}),
        ),
        Err(ureq::Error::StatusCode(401 | 403)) => Some(json!({"strata": "refused"})),
        Err(error) => {
            crate::log::write(&format!("calendar: {error}"));
            None
        }
    }
}

pub fn look(message: &Value) -> Result<Value, String> {
    let token = token()?;
    match message["act"].as_str() {
        Some("agenda.range") => {
            agenda(&token, day(message, "from")?, day(message, "to")?).map_err(|error| said(&error))
        }
        Some("agenda.details") => {
            let path = match message["kind"].as_str() {
                Some("external") => format!(
                    "calendars/{}/event?uid={}",
                    id(message, "calendarId")?,
                    encoded(message["uid"].as_str().ok_or("agenda.details needs uid")?)
                ),
                Some("task") => format!("tasks/{}", id(message, "id")?),
                _ => format!("events/{}", id(message, "id")?),
            };
            let found = send(&token, "GET", &path, None).map_err(|error| said(&error))?;
            Ok(details(&found))
        }
        _ => Err("unknown agenda action".to_owned()),
    }
}

pub fn act(message: &Value) -> Result<Value, String> {
    let token = token()?;
    let call = |method: &str, path: &str, body: Option<&Value>| {
        send(&token, method, path, body).map_err(|error| said(&error))
    };
    let back = |id: &str| call("GET", &format!("tasks/{id}"), None);
    match message["act"].as_str() {
        Some("strata.done") => {
            let id = id(message, "id")?;
            let before = back(id)?;
            call("POST", &format!("tasks/{id}/complete"), None)?;
            finished(&before, &back(id)?)
        }
        Some("strata.reopen") => {
            let id = id(message, "id")?;
            call("POST", &format!("tasks/{id}/reopen"), None)?;
            let task = back(id)?;
            (task["status"] != "done")
                .then(|| format!("“{}” is open again", title(&task)))
                .ok_or_else(|| "Strata still shows it as done".to_owned())
        }
        Some("strata.create") => {
            let mut body = due(message)?;
            body.insert(
                "title".to_owned(),
                message["title"]
                    .as_str()
                    .map(str::trim)
                    .filter(|title| !title.is_empty())
                    .ok_or("A task needs a title")?
                    .into(),
            );
            let made = call("POST", "me/tasks", Some(&Value::Object(body)))?;
            let task = back(made["id"].as_str().ok_or("Strata did not add the task")?)?;
            Ok(format!("Added “{}”{}", title(&task), when(&task)))
        }
        Some("strata.move") => {
            let id = id(message, "id")?;
            let body = due(message)?;
            call("PATCH", &format!("tasks/{id}"), Some(&Value::Object(body)))?;
            let task = back(id)?;
            (task["dueDate"] == message["date"])
                .then(|| format!("“{}” is now due{}", title(&task), when(&task)))
                .ok_or_else(|| "Strata did not move the task".to_owned())
        }
        _ => Err("unknown Strata action".to_owned()),
    }
    .map(Value::from)
}

fn token() -> Result<String, String> {
    credentials::read(ENTRY).ok_or_else(|| {
        "Strata is not connected. Choose Connect Strata in Slate on the PC.".to_owned()
    })
}

fn writable(token: &str) -> bool {
    !matches!(
        send(token, "PATCH", &format!("tasks/{NOBODY}"), Some(&json!({}))),
        Err(ureq::Error::StatusCode(401 | 403))
    )
}

fn said(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(401) => {
            "Strata did not accept the token. Connect Strata again on the PC.".to_owned()
        }
        ureq::Error::StatusCode(403) => {
            "The Strata token can only read. Make one that can change items and connect again."
                .to_owned()
        }
        ureq::Error::StatusCode(404) => "Strata no longer has that item".to_owned(),
        ureq::Error::StatusCode(code) => format!("Strata refused with code {code}"),
        error => format!("Strata did not answer: {error}"),
    }
}

fn finished(before: &Value, after: &Value) -> Result<String, String> {
    if after["status"] == "done" {
        Ok(format!("Finished “{}”", title(after)))
    } else if after["dueDate"] != before["dueDate"] {
        Ok(format!(
            "Finished “{}”. It is due again{}",
            title(after),
            when(after)
        ))
    } else {
        Err("Strata still shows it as open".to_owned())
    }
}

fn title(task: &Value) -> &str {
    task["title"].as_str().unwrap_or_default()
}

fn when(task: &Value) -> String {
    match (task["dueDate"].as_str(), task["dueTime"].as_str()) {
        (Some(date), Some(time)) => format!(" on {date} at {time}"),
        (Some(date), None) => format!(" on {date}"),
        _ => String::new(),
    }
}

fn due(message: &Value) -> Result<Map<String, Value>, String> {
    let time = message["time"].as_str();
    if time.is_some_and(|time| {
        time.len() != 5 || !time.chars().all(|c| c.is_ascii_digit() || c == ':')
    }) {
        return Err("A time looks like 09:30".to_owned());
    }
    Ok(Map::from_iter([
        ("dueDate".to_owned(), day(message, "date")?.into()),
        ("dueTime".to_owned(), time.into()),
    ]))
}

fn day<'a>(message: &'a Value, key: &str) -> Result<&'a str, String> {
    message[key]
        .as_str()
        .filter(|day| day.len() == 10 && day.chars().all(|c| c.is_ascii_digit() || c == '-'))
        .ok_or_else(|| format!("A date is needed as {key}"))
}

fn id<'a>(message: &'a Value, key: &str) -> Result<&'a str, String> {
    message[key]
        .as_str()
        .filter(|id| id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .ok_or_else(|| "That item is not known".to_owned())
}

fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent("slate")
        .build()
        .into()
}

fn send(token: &str, method: &str, path: &str, body: Option<&Value>) -> Result<Value, ureq::Error> {
    let request = Request::builder()
        .method(method)
        .uri(format!("{STRATA}/api/v1/{path}"))
        .header("Authorization", format!("Bearer {token}"));
    match body {
        Some(body) => agent().run(
            request
                .header("Content-Type", "application/json")
                .body(body.to_string())?,
        ),
        None => agent().run(request.body(())?),
    }?
    .body_mut()
    .read_json()
}

fn agenda(token: &str, from: &str, to: &str) -> Result<Value, ureq::Error> {
    let entries = send(token, "GET", &format!("agenda?from={from}&to={to}"), None)?;
    Ok(shape(&entries))
}

fn keep(entry: &Value, keys: &[&str]) -> Value {
    keys.iter()
        .filter(|key| !entry[**key].is_null())
        .map(|key| ((*key).to_owned(), entry[*key].clone()))
        .collect()
}

fn details(found: &Value) -> Value {
    let mut kept = keep(found, &DETAILS);
    if let Some(guests) = found["guests"].as_array() {
        kept["guests"] = guests
            .iter()
            .map(|guest| keep(guest, &["name", "response"]))
            .collect();
    }
    kept
}

fn shape(entries: &Value) -> Value {
    entries
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            keep(
                entry,
                &[
                    "kind",
                    "title",
                    "allDay",
                    "start",
                    "end",
                    "location",
                    "itemId",
                    "calendarId",
                    "uid",
                ],
            )
        })
        .collect()
}

fn day_from_today(days: i64) -> String {
    let mut date = SYSTEMTIME::default();
    unsafe {
        let mut time = FILETIME::default();
        let today = GetLocalTime();
        let _ = SystemTimeToFileTime(&today, &mut time);
        let ticks =
            ((i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime)) + days * DAY;
        time.dwHighDateTime = (ticks >> 32) as u32;
        time.dwLowDateTime = ticks as u32;
        let _ = FileTimeToSystemTime(&time, &mut date);
    }
    format!("{:04}-{:02}-{:02}", date.wYear, date.wMonth, date.wDay)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_written_the_way_strata_reads_them() {
        let days = [-37, 0, 45].map(day_from_today);
        assert!(days.is_sorted());
        assert!(
            days.iter()
                .all(|day| day.len() == 10 && day.starts_with("20"))
        );
    }

    #[test]
    fn only_what_the_tablet_shows_is_sent() {
        let shaped = shape(
            &json!([{"kind": "event", "itemId": "x", "title": "Standup", "allDay": false,
            "start": "2026-12-22T09:00:00.000Z", "end": null, "location": null}]),
        );
        assert_eq!(shaped[0]["title"], "Standup");
        assert_eq!(shaped[0]["itemId"], "x");
    }

    #[test]
    fn account_ids_and_addresses_stay_on_the_pc() {
        let shaped = shape(
            &json!([{"kind": "event", "itemId": "x", "title": "Standup", "allDay": false,
            "start": "2026-12-22T09:00:00.000Z", "end": null, "location": null, "spaceId": "s"}]),
        );
        assert!(shaped[0].get("spaceId").is_none());
        let shown = details(&json!({"description": "Notes", "ownerId": "x",
            "guests": [{"name": "Sam", "email": "a@b", "response": "yes"}]}));
        assert_eq!(
            shown,
            json!({"description": "Notes", "guests": [{"name": "Sam", "response": "yes"}]})
        );
    }

    #[test]
    fn anything_but_a_strata_token_is_left_alone() {
        assert_eq!(connect("a shopping list"), Ok(false));
    }

    #[test]
    fn finishing_says_whether_it_stays_done_or_comes_back() {
        let open = json!({"title": "Water", "status": "open", "dueDate": "2026-12-22"});
        let done = json!({"title": "Water", "status": "done", "dueDate": "2026-12-22"});
        let again = json!({"title": "Water", "status": "open", "dueDate": "2026-12-29"});
        assert_eq!(finished(&open, &done).unwrap(), "Finished “Water”");
        assert_eq!(
            finished(&open, &again).unwrap(),
            "Finished “Water”. It is due again on 2026-12-29"
        );
        assert!(finished(&open, &open).is_err());
    }

    #[test]
    fn dates_times_and_ids_are_checked_before_they_reach_strata() {
        let good = json!({"date": "2026-12-23", "time": "09:30"});
        assert_eq!(due(&good).unwrap()["dueTime"], "09:30");
        assert!(due(&json!({"date": "tomorrow"})).is_err());
        assert!(due(&json!({"date": "2026-12-23", "time": "9am"})).is_err());
        assert!(id(&json!({"id": "../me"}), "id").is_err());
        assert_eq!(encoded("a b@c"), "a%20b%40c");
    }

    #[test]
    #[ignore = "reads the connected Strata account"]
    fn prints_the_live_agenda() {
        let value = read().unwrap();
        println!(
            "{} writable {} entries {}",
            value["strata"],
            value["writable"],
            value["events"].as_array().map_or(0, Vec::len)
        );
    }
}
