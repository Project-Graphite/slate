use crate::credentials::{self, STRATA as ENTRY};
use serde_json::{Value, json};
use std::time::Duration;
use ureq::Agent;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};

const STRATA: &str = "https://strata.project-graphite.com";
const DAY: i64 = 864_000_000_000;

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
    agenda(token).map_err(|error| match error {
        ureq::Error::StatusCode(401 | 403) => "Strata did not accept the copied token.".to_owned(),
        error => format!("Strata did not answer: {error}"),
    })?;
    credentials::write(ENTRY, token).map_err(|error| error.message())?;
    Ok(true)
}

pub fn read() -> Option<Value> {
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
    match agenda(&token) {
        Ok(events) => Some(json!({"strata": "on", "events": events})),
        Err(ureq::Error::StatusCode(401 | 403)) => Some(json!({"strata": "refused"})),
        Err(error) => {
            crate::log::write(&format!("calendar: {error}"));
            None
        }
    }
}

fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent("slate")
        .build()
        .into()
}

fn agenda(token: &str) -> Result<Value, ureq::Error> {
    let entries = agent()
        .get(format!(
            "{STRATA}/api/v1/agenda?from={}&to={}",
            day_from_today(-37),
            day_from_today(45)
        ))
        .header("Authorization", format!("Bearer {token}"))
        .call()?
        .body_mut()
        .read_json()?;
    Ok(shape(&entries))
}

fn shape(entries: &Value) -> Value {
    entries
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            ["kind", "title", "allDay", "start", "end", "location"]
                .into_iter()
                .map(|key| (key.to_owned(), entry[key].clone()))
                .collect::<Value>()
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
        assert!(shaped[0].get("itemId").is_none());
    }

    #[test]
    fn anything_but_a_strata_token_is_left_alone() {
        assert_eq!(connect("a shopping list"), Ok(false));
    }
}
