use crate::when::{date, day_of};
use serde_json::{Map, Value, json};
use slate_mod::Slate;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::LazyLock;
use std::time::Duration;
use ureq::Agent;
use ureq::http::Request;

pub const ADDRESS: &str = "https://strata.project-graphite.com";
const NOBODY: &str = "00000000-0000-0000-0000-000000000000";
const DETAILS: [&str; 12] = [
    "title",
    "description",
    "location",
    "meetingUrl",
    "guests",
    "startsOn",
    "startTime",
    "endsOn",
    "endTime",
    "timeZone",
    "repeatRule",
    "dueDate",
];
const AGENDA: [&str; 9] = [
    "kind",
    "title",
    "allDay",
    "start",
    "end",
    "location",
    "itemId",
    "calendarId",
    "uid",
];

#[derive(Debug)]
pub struct Refused {
    pub status: u16,
    pub why: String,
}

impl Refused {
    fn silent(error: ureq::Error) -> Self {
        Self {
            status: 0,
            why: format!("Strata did not answer: {error}"),
        }
    }

    fn answered(status: u16, body: &Value) -> Self {
        let why = match status {
            401 => "Strata rejected the token. Create a new one and connect it under Mods on the PC".to_owned(),
            403 => "The Strata token can only read. Make one with items:write and connect it on the PC, under Mods".to_owned(),
            404 => "Strata no longer has that item".to_owned(),
            _ => body["message"]
                .as_str()
                .or_else(|| body["message"][0].as_str())
                .map_or_else(|| format!("Strata refused with code {status}"), str::to_owned),
        };
        Self { status, why }
    }
}

impl From<Refused> for String {
    fn from(refused: Refused) -> Self {
        refused.why
    }
}

pub struct Strata {
    base: String,
    token: String,
}

impl Strata {
    pub fn at(address: &str, token: String) -> Self {
        let address = address.trim().trim_end_matches('/');
        let base = if address.is_empty() {
            ADDRESS.to_owned()
        } else if address.contains("://") {
            address.to_owned()
        } else {
            format!("https://{address}")
        };
        Self { base, token }
    }

    pub fn of(slate: &Slate) -> Option<Self> {
        Some(slate.setting("token"))
            .filter(|token| !token.is_empty())
            .map(|token| Self::at(&slate.setting("address"), token))
    }

    pub fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, Refused> {
        static AGENT: LazyLock<Agent> = LazyLock::new(|| {
            Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(15)))
                .http_status_as_error(false)
                .user_agent("Slate")
                .build()
                .into()
        });
        let request = Request::builder()
            .method(method)
            .uri(format!("{}/api/v1/{path}", self.base))
            .header("Authorization", format!("Bearer {}", self.token));
        let run = || -> Result<_, ureq::Error> {
            match body {
                Some(body) => AGENT.run(
                    request
                        .header("Content-Type", "application/json")
                        .body(body.to_string())?,
                ),
                None if method == "GET" || method == "DELETE" => AGENT.run(request.body(())?),
                None => AGENT.run(request.body(String::new())?),
            }
        };
        let mut response = run().map_err(Refused::silent)?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_string()
            .map_err(Refused::silent)?;
        let found = serde_json::from_str(&text).unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            Ok(found)
        } else {
            Err(Refused::answered(status, &found))
        }
    }

    pub fn refresh(&self) -> Result<Value, Refused> {
        self.send("POST", "me/calendars/refresh", None)
    }

    pub fn agenda(&self, from: &str, to: &str) -> Result<Vec<Value>, Refused> {
        let entries = self.send("GET", &format!("agenda?from={from}&to={to}"), None)?;
        Ok(entries
            .as_array()
            .into_iter()
            .flatten()
            .map(shape)
            .collect())
    }

    pub fn followed(&self) -> Result<Vec<Value>, Refused> {
        let found = self.send("GET", "me/calendars", None)?;
        Ok(found.as_array().cloned().unwrap_or_default())
    }

    pub fn google(&self) -> Result<Vec<Value>, Refused> {
        let found = self.send("GET", "me/google/calendars", None)?;
        Ok(goes_to(&found))
    }

    pub fn writable(&self) -> bool {
        !matches!(
            self.send("PATCH", &format!("tasks/{NOBODY}"), Some(&json!({}))),
            Err(Refused {
                status: 401 | 403,
                ..
            })
        )
    }

    pub fn account(&self) -> String {
        let mut hasher = DefaultHasher::new();
        (&self.base, &self.token).hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }

    pub fn check(&self, from: &str, to: &str) -> Result<String, String> {
        if !self.token.starts_with("strata_pat_") {
            return Err("That is not a Strata access token. It starts with strata_pat_".to_owned());
        }
        let found = self.agenda(from, to)?.len();
        Ok(if self.writable() {
            format!("Connected. {found} entries read, and changes work")
        } else {
            format!(
                "Connected. {found} entries read. This token can only read: tick items:write to change things"
            )
        })
    }

    pub fn look(&self, message: &Value) -> Result<Value, String> {
        let mut page = None;
        let path = match message["kind"].as_str() {
            Some("external") => format!(
                "calendars/{}/event?uid={}",
                id(message, "calendarId")?,
                encoded(message["uid"].as_str().ok_or("agenda.details needs uid")?)
            ),
            Some("task") => format!("tasks/{}", id(message, "id")?),
            _ => {
                let id = id(message, "id")?;
                page = Some(format!("{}/events/{id}", self.base));
                format!("events/{id}")
            }
        };
        let mut found = details(&self.send("GET", &path, None)?);
        if let Some(page) = page {
            found["page"] = page.into();
        }
        Ok(found)
    }

    pub fn act(&self, message: &Value) -> Result<String, String> {
        match message["act"].as_str() {
            Some("agenda.done") => {
                let id = id(message, "id")?;
                let before = self.task(id)?;
                self.send("POST", &format!("tasks/{id}/complete"), None)?;
                finished(&before, &self.task(id)?)
            }
            Some("agenda.reopen") => {
                let id = id(message, "id")?;
                self.send("POST", &format!("tasks/{id}/reopen"), None)?;
                let task = self.task(id)?;
                (task["status"] != "done")
                    .then(|| format!("“{}” is open again", title(&task)))
                    .ok_or_else(|| "Strata still shows it as done".to_owned())
            }
            Some("agenda.create") => {
                let mut body = due(message)?;
                body.insert("title".to_owned(), named(message, "A task")?.into());
                let made = self.send("POST", "me/tasks", Some(&Value::Object(body)))?;
                let task = self.task(made["id"].as_str().ok_or("Strata did not add the task")?)?;
                Ok(format!("Added “{}”{}", title(&task), when(&task)))
            }
            Some("agenda.move") => {
                let id = id(message, "id")?;
                let body = Value::Object(due(message)?);
                self.send("PATCH", &format!("tasks/{id}"), Some(&body))?;
                let task = self.task(id)?;
                (task["dueDate"] == message["date"])
                    .then(|| format!("“{}” is now due{}", title(&task), when(&task)))
                    .ok_or_else(|| "Strata did not move the task".to_owned())
            }
            Some("agenda.rename") => {
                let id = id(message, "id")?;
                let name = named(message, "A task")?;
                self.send(
                    "PATCH",
                    &format!("tasks/{id}"),
                    Some(&json!({"title": name})),
                )?;
                let task = self.task(id)?;
                (title(&task) == name)
                    .then(|| format!("Renamed to “{name}”"))
                    .ok_or_else(|| "Strata did not rename the task".to_owned())
            }
            Some("agenda.delete") => {
                let id = id(message, "id")?;
                self.send("POST", &format!("items/{id}/trash"), None)?;
                let item = self.send("GET", &format!("items/{id}"), None)?;
                (!item["trashedAt"].is_null())
                    .then(|| format!("“{}” is in Strata's trash", title(&item)))
                    .ok_or_else(|| "Strata did not delete it".to_owned())
            }
            Some("agenda.event") => self.save_event(message),
            Some("agenda.shift") => self.shift(message),
            Some("agenda.invite") => self.invite(message),
            Some("agenda.uninvite") => {
                let (id, guest) = (id(message, "id")?, id(message, "guest")?);
                self.send("DELETE", &format!("events/{id}/guests/{guest}"), None)?;
                let event = self.event(id)?;
                (!invited(&event, guest))
                    .then(|| "The guest is removed".to_owned())
                    .ok_or_else(|| "Strata still lists the guest".to_owned())
            }
            Some("agenda.default") => {
                let id = id(message, "id")?;
                self.send("POST", &format!("me/google/calendars/{id}/default"), None)?;
                self.google()?
                    .iter()
                    .find(|calendar| calendar["id"] == id && calendar["default"] == true)
                    .map(|calendar| {
                        format!(
                            "New events now go to {}",
                            calendar["name"].as_str().unwrap_or_default()
                        )
                    })
                    .ok_or_else(|| "Strata did not change where new events go".to_owned())
            }
            _ => Err("unknown agenda action".to_owned()),
        }
    }

    fn task(&self, id: &str) -> Result<Value, Refused> {
        self.send("GET", &format!("tasks/{id}"), None)
    }

    fn event(&self, id: &str) -> Result<Value, Refused> {
        self.send("GET", &format!("events/{id}"), None)
    }

    fn save_event(&self, message: &Value) -> Result<String, String> {
        let known = (!message["id"].is_null())
            .then(|| id(message, "id"))
            .transpose()?;
        let body = event_body(message, known.is_none())?;
        let saved = match known {
            Some(id) => self.send("PATCH", &format!("events/{id}"), Some(&body))?,
            None => self.send("POST", "me/events", Some(&body))?,
        };
        let event = self.event(
            saved["id"]
                .as_str()
                .ok_or("Strata could not save the event")?,
        )?;
        if ["title", "startsOn", "startTime"]
            .iter()
            .any(|key| event[*key] != body[*key])
        {
            return Err("Strata could not save the changes".to_owned());
        }
        Ok(format!(
            "{} “{}” on {}",
            if known.is_some() { "Saved" } else { "Added" },
            title(&event),
            starting(&event)
        ))
    }

    fn shift(&self, message: &Value) -> Result<String, String> {
        let id = id(message, "id")?;
        let before = self.event(id)?;
        if before["repeatRule"].is_string() {
            return Err("This event repeats. Edit the series to change all occurrences".to_owned());
        }
        let body = shifted(
            &before,
            message["days"].as_i64().unwrap_or_default(),
            message["minutes"].as_i64().unwrap_or_default(),
        )?;
        self.send("PATCH", &format!("events/{id}"), Some(&body))?;
        let after = self.event(id)?;
        (after["startsOn"] == body["startsOn"] && after["startTime"] == body["startTime"])
            .then(|| format!("“{}” is now on {}", title(&after), starting(&after)))
            .ok_or_else(|| "Strata did not move the event".to_owned())
    }

    fn invite(&self, message: &Value) -> Result<String, String> {
        let id = id(message, "id")?;
        let name = message["name"]
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or("A guest needs a name")?;
        let mut body = json!({"name": name});
        if let Some(mail) = message["email"].as_str().map(str::trim)
            && !mail.is_empty()
        {
            body["email"] = mail.into();
        }
        let done = self.send("POST", &format!("events/{id}/guests"), Some(&body))?;
        let guest = done["guest"]["id"]
            .as_str()
            .ok_or("Strata did not add the guest")?;
        if !invited(&self.event(id)?, guest) {
            return Err("Strata did not add the guest".to_owned());
        }
        Ok(if done["emailed"] == true {
            format!("Invited {name} by email through Strata")
        } else {
            format!("Added {name} without sending an invitation")
        })
    }
}

fn invited(event: &Value, guest: &str) -> bool {
    event["guests"]
        .as_array()
        .is_some_and(|guests| guests.iter().any(|known| known["id"] == guest))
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

fn starting(event: &Value) -> String {
    let date = event["startsOn"].as_str().unwrap_or_default();
    match event["startTime"].as_str() {
        Some(time) => format!("{date} at {time}"),
        None => date.to_owned(),
    }
}

fn named<'a>(message: &'a Value, what: &str) -> Result<&'a str, String> {
    message["title"]
        .as_str()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .ok_or_else(|| format!("{what} needs a title"))
}

fn clock<'a>(message: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    let time = message[key].as_str();
    if time.is_some_and(|time| minute(time).is_none()) {
        return Err("Enter the time in 24-hour format, for example 09:30".to_owned());
    }
    Ok(time)
}

fn minute(time: &str) -> Option<i64> {
    let (hour, minute) = time.split_once(':')?;
    let part = |text: &str, most: i64| {
        (text.len() == 2)
            .then(|| text.parse::<i64>().ok())
            .flatten()
            .filter(|value| (0..=most).contains(value))
    };
    Some(part(hour, 23)? * 60 + part(minute, 59)?)
}

fn due(message: &Value) -> Result<Map<String, Value>, String> {
    let time = clock(message, "time")?;
    Ok(Map::from_iter([
        ("dueDate".to_owned(), day(message, "date")?.into()),
        ("dueTime".to_owned(), time.into()),
    ]))
}

fn event_body(message: &Value, new: bool) -> Result<Value, String> {
    let starts = day(message, "date")?;
    let ends = if message["endDate"].is_null() {
        starts
    } else {
        day(message, "endDate")?
    };
    let mut body = json!({
        "title": named(message, "An event")?,
        "startsOn": starts,
        "endsOn": ends,
        "startTime": clock(message, "time")?,
        "endTime": clock(message, "endTime")?,
    });
    for (given, sent) in [("location", "location"), ("meetingUrl", "meetingUrl")] {
        if let Some(text) = message[given].as_str() {
            body[sent] = Some(text.trim()).filter(|text| !text.is_empty()).into();
        }
    }
    if let Some(notes) = message["notes"].as_str() {
        body["description"] = notes.into();
    }
    if let Some(rule) = message["repeat"].as_str() {
        body["repeatRule"] = Some(rule).filter(|rule| !rule.is_empty()).into();
    }
    if new && let Some(zone) = message["zone"].as_str() {
        body["timeZone"] = zone.into();
    }
    Ok(body)
}

fn shifted(event: &Value, days: i64, minutes: i64) -> Result<Value, String> {
    let moved = |date_key: &str, time_key: &str| {
        let day = event[date_key]
            .as_str()
            .and_then(day_of)
            .ok_or("Strata did not say when the event is")?;
        let time = event[time_key].as_str().and_then(minute);
        let total = (day + days) * 1_440 + time.unwrap_or_default() + time.map_or(0, |_| minutes);
        let clock = time.map(|_| {
            let left = total.rem_euclid(1_440);
            format!("{:02}:{:02}", left / 60, left % 60)
        });
        Ok::<_, String>((date(total.div_euclid(1_440)), clock))
    };
    let (starts_on, start_time) = moved("startsOn", "startTime")?;
    let (ends_on, end_time) = moved("endsOn", "endTime")?;
    Ok(
        json!({"startsOn": starts_on, "startTime": start_time, "endsOn": ends_on, "endTime": end_time}),
    )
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

pub fn day<'a>(message: &'a Value, key: &str) -> Result<&'a str, String> {
    message[key]
        .as_str()
        .filter(|day| day.len() == 10 && day_of(day).is_some())
        .ok_or_else(|| format!("A date is needed as {key}"))
}

fn id<'a>(message: &'a Value, key: &str) -> Result<&'a str, String> {
    message[key]
        .as_str()
        .filter(|id| id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .ok_or_else(|| "That item is not known".to_owned())
}

fn keep(entry: &Value, keys: &[&str]) -> Value {
    keys.iter()
        .filter(|key| !entry[**key].is_null())
        .map(|key| ((*key).to_owned(), entry[*key].clone()))
        .collect()
}

fn details(found: &Value) -> Value {
    let mut kept = keep(found, &DETAILS);
    if let Some(fields) = kept.as_object_mut() {
        fields.retain(|key, value| key != "description" || value.is_string());
    }
    if let Some(guests) = found["guests"].as_array() {
        kept["guests"] = guests
            .iter()
            .map(|guest| keep(guest, &["id", "name", "response"]))
            .collect();
    }
    kept
}

fn shape(entry: &Value) -> Value {
    keep(entry, &AGENDA)
}

fn goes_to(found: &Value) -> Vec<Value> {
    found["calendars"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|calendar| calendar["synced"] == true && calendar["writable"] == true)
        .map(|calendar| {
            json!({
                "id": calendar["id"],
                "name": calendar["name"],
                "colour": calendar["color"],
                "default": calendar["isDefault"],
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    const ID: &str = "11111111-2222-3333-4444-555555555555";

    fn at(replies: Vec<(u16, &str)>) -> (Strata, fake::Heard) {
        let (address, heard) = fake::server(
            replies
                .into_iter()
                .map(|(status, body)| (status, "", body.to_owned()))
                .collect(),
        );
        (Strata::at(&address, "strata_pat_test".to_owned()), heard)
    }

    #[test]
    fn only_what_the_tablet_shows_is_sent() {
        let shaped = shape(
            &json!({"kind": "event", "itemId": "x", "title": "Standup", "allDay": false,
            "start": "2026-12-22T09:00:00.000Z", "end": null, "location": null}),
        );
        assert_eq!(shaped["title"], "Standup");
        assert_eq!(shaped["itemId"], "x");
    }

    #[test]
    fn account_ids_and_addresses_stay_on_the_pc() {
        let shaped = shape(
            &json!({"kind": "event", "itemId": "x", "title": "Standup", "allDay": false,
            "start": "2026-12-22T09:00:00.000Z", "end": null, "location": null, "spaceId": "s"}),
        );
        assert!(shaped.get("spaceId").is_none());
        let shown = details(&json!({"description": "Notes", "ownerId": "x",
            "guests": [{"name": "Sam", "email": "a@b", "response": "yes"}]}));
        assert_eq!(
            shown,
            json!({"description": "Notes", "guests": [{"name": "Sam", "response": "yes"}]})
        );
    }

    #[test]
    fn anything_but_a_strata_token_never_leaves_the_pc() {
        let strata = Strata::at("http://127.0.0.1:9", "a shopping list".to_owned());
        assert!(
            strata
                .check("2026-12-01", "2026-12-02")
                .unwrap_err()
                .starts_with("That is not")
        );
    }

    #[test]
    fn a_strata_of_your_own_can_be_named_with_or_without_https() {
        let base = |address| Strata::at(address, String::new()).base;
        assert_eq!(base(""), ADDRESS);
        assert_eq!(base(" strata.example/ "), "https://strata.example");
        assert_eq!(base("http://127.0.0.1:4"), "http://127.0.0.1:4");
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
    fn a_new_event_is_read_back_before_it_is_called_added() {
        let saved = r#"{"id":"11111111-2222-3333-4444-555555555555","title":"Review","startsOn":"2026-12-23","startTime":"10:00"}"#;
        let (strata, heard) = at(vec![(201, saved), (200, saved)]);
        let message = json!({"act": "agenda.event", "title": " Review ", "date": "2026-12-23",
            "time": "10:00", "endTime": "11:00", "location": "", "notes": "Bring it", "repeat": "FREQ=WEEKLY", "zone": "Europe/Paris"});
        assert_eq!(
            strata.act(&message).unwrap(),
            "Added “Review” on 2026-12-23 at 10:00"
        );
        let heard = heard.lock().unwrap();
        assert!(heard[0].starts_with("POST /api/v1/me/events "));
        assert!(heard[0].contains(r#""repeatRule":"FREQ=WEEKLY""#));
        assert!(heard[0].contains(r#""location":null"#));
        assert!(heard[1].starts_with(&format!("GET /api/v1/events/{ID} ")));
    }

    #[test]
    fn an_event_strata_refuses_says_why() {
        let (strata, _) = at(vec![(
            400,
            r#"{"message":"An event cannot end before it starts"}"#,
        )]);
        let message =
            json!({"act": "agenda.event", "id": ID, "title": "Review", "date": "2026-12-23"});
        assert_eq!(
            strata.act(&message).unwrap_err(),
            "An event cannot end before it starts"
        );
        let (strata, _) = at(vec![(403, "{}")]);
        assert!(strata.act(&message).unwrap_err().contains("can only read"));
    }

    #[test]
    fn deleting_goes_to_the_trash_and_is_checked() {
        let item = r#"{"title":"Old","trashedAt":"2026-12-22T10:00:00Z"}"#;
        let (strata, heard) = at(vec![(204, ""), (200, item)]);
        assert_eq!(
            strata
                .act(&json!({"act": "agenda.delete", "id": ID}))
                .unwrap(),
            "“Old” is in Strata's trash"
        );
        assert!(heard.lock().unwrap()[0].starts_with(&format!("POST /api/v1/items/{ID}/trash ")));
    }

    #[test]
    fn moving_an_event_keeps_its_length_across_midnight_and_leaves_series_alone() {
        let event = json!({"startsOn": "2026-12-31", "startTime": "23:30", "endsOn": "2027-01-01", "endTime": "00:30"});
        assert_eq!(
            shifted(&event, 0, 60).unwrap(),
            json!({"startsOn": "2027-01-01", "startTime": "00:30", "endsOn": "2027-01-01", "endTime": "01:30"})
        );
        let whole = json!({"startsOn": "2026-12-23", "startTime": null, "endsOn": "2026-12-24", "endTime": null});
        assert_eq!(shifted(&whole, 7, 60).unwrap()["startsOn"], "2026-12-30");
        let (strata, _) = at(vec![(200, r#"{"repeatRule":"FREQ=DAILY"}"#)]);
        assert!(
            strata
                .act(&json!({"act": "agenda.shift", "id": ID, "days": 1}))
                .unwrap_err()
                .contains("repeats")
        );
    }

    #[test]
    fn only_google_calendars_that_can_be_written_take_new_events() {
        let found = json!({"calendars": [
            {"id": "a", "name": "Mine", "writable": true, "synced": true, "isDefault": true, "color": "#111111"},
            {"id": "b", "name": "Holidays", "writable": false, "synced": true},
            {"id": null, "name": "Unused", "writable": true, "synced": false},
        ]});
        let kept = goes_to(&found);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0]["default"], true);
    }
}
