use super::ics;
use super::rest::{Api, Body};
use super::when::day_of;
use crate::config::Config;
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_secs(900);
static FEEDS: OnceLock<Feeds> = OnceLock::new();

pub static SERVICE: Service = Service {
    id: "calendars",
    name: "Calendar links",
    about: "Events from a calendar's private ICS address",
    group: "Work and people",
    help: "Google Calendar: Settings, your calendar, Secret address in iCal format. Outlook.com: Settings, Calendar, Shared calendars, Publish, ICS link. iCloud: share the calendar as a public calendar and copy the link. Anyone with the link can read the calendar, so Slate keeps it as a secret.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "name",
            title: "Name",
            ask: Ask::Text("Family"),
            needed: true,
        },
        Field {
            key: "address",
            title: "ICS address",
            ask: Ask::Secret("https:// or webcal://"),
            needed: true,
        },
    ],
    topics: &["calendar"],
    check: |account| {
        let text = download(&Api::new("The calendar"), account)?;
        let today = (super::rest::now() / 86_400) as i64;
        Ok(format!(
            "Read. {} events in the next six weeks",
            ics::events(&text, today, today + 45).len()
        ))
    },
};

fn download(api: &Api, account: &Account) -> Result<String, String> {
    let address = account.secret("address").ok_or("Fill in the ICS address")?;
    let address = match address.strip_prefix("webcal://") {
        Some(rest) => format!("https://{rest}"),
        None => address,
    };
    let reply = api.send("GET", &address, &[], Body::None)?;
    match reply.body {
        Value::String(text) if reply.status == 200 && text.contains("BEGIN:VCALENDAR") => Ok(text),
        _ => Err("That address did not give a calendar".to_owned()),
    }
}

struct Feed {
    at: Instant,
    address: String,
    text: Result<String, String>,
    failed: Option<String>,
}

impl Feed {
    fn after(last: Option<&Feed>, address: String, mut text: Result<String, String>) -> Self {
        let mut failed = None;
        if text.is_err()
            && let Some(Feed {
                address: known,
                text: Ok(old),
                ..
            }) = last
            && *known == address
        {
            failed = std::mem::replace(&mut text, Ok(old.clone())).err();
        }
        Self {
            at: Instant::now(),
            address,
            text,
            failed,
        }
    }
}

pub struct Feeds {
    config: Arc<Config>,
    api: Api,
    kept: Mutex<HashMap<String, Feed>>,
}

impl Feeds {
    fn read(&self, from: i64, to: i64) -> (Vec<Value>, Vec<String>) {
        let mut kept = self.kept.lock().unwrap();
        let mut events = Vec::new();
        let mut problems = Vec::new();
        for account in self.config.accounts("calendars") {
            let address = account.secret("address").unwrap_or_default();
            let stale = kept
                .get(&account.id)
                .is_none_or(|feed| feed.address != address || feed.at.elapsed() >= FRESH);
            if stale {
                let text = download(&self.api, &account);
                let feed = Feed::after(kept.get(&account.id), address, text);
                kept.insert(account.id.clone(), feed);
            }
            let name = account.text("name");
            if let Some(why) = &kept[&account.id].failed {
                problems.push(format!("{name}: {why}. This is what it said last"));
            }
            match &kept[&account.id].text {
                Ok(text) => events.extend(ics::events(text, from, to).into_iter().map(|event| {
                    json!({
                        "title": event.title,
                        "start": event.start,
                        "end": event.end,
                        "allDay": event.all_day,
                        "location": event.location,
                        "notes": event.notes,
                        "link": event.link,
                        "calendar": name,
                        "calendarId": account.id,
                    })
                })),
                Err(why) => problems.push(format!("{name}: {why}")),
            }
        }
        (events, problems)
    }
}

pub fn start(config: Arc<Config>) {
    let _ = FEEDS.set(Feeds {
        config,
        api: Api::new("The calendar"),
        kept: Mutex::default(),
    });
}

pub fn events(from: &str, to: &str) -> (Vec<Value>, Vec<String>) {
    match (FEEDS.get(), day_of(from), day_of(to)) {
        (Some(feeds), Some(from), Some(to)) => feeds.read(from, to),
        _ => (Vec::new(), Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_copy_is_kept_with_the_reason_it_is_old() {
        let first = Feed::after(None, "a".to_owned(), Ok("old".to_owned()));
        let later = Feed::after(Some(&first), "a".to_owned(), Err("Away".to_owned()));
        assert_eq!(later.text.as_deref(), Ok("old"));
        assert_eq!(later.failed.as_deref(), Some("Away"));
        let moved = Feed::after(Some(&first), "b".to_owned(), Err("Away".to_owned()));
        assert!(moved.text.is_err() && moved.failed.is_none());
    }
}
