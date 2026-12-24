use super::SHARED;
use crate::collect::routines::{ask, clock, epoch_ms};
use crate::collect::sensors::abilities;
use crate::collect::stagehand::Stagehand;
use crate::hub::Hub;
use crate::overlay::{self, Tone};
use crate::server::now_ms;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use windows::Win32::System::Power::{
    ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

#[derive(Default)]
struct Stopped {
    by: BTreeSet<String>,
    did: bool,
}

#[derive(Default)]
pub struct Doing {
    paused: Stopped,
    muted: Stopped,
    darkened: bool,
    left: Option<Left>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Left {
    mail: u64,
    reviews: BTreeSet<String>,
    agents: BTreeSet<String>,
}

impl Stopped {
    fn stop(&mut self, by: &str, on: bool) -> bool {
        self.did |= on;
        self.by.insert(by.to_owned());
        on
    }

    fn resume(&mut self, by: &str) -> bool {
        self.by.remove(by);
        self.by.is_empty() && std::mem::take(&mut self.did)
    }
}

impl Doing {
    fn switches(&mut self, on: bool, lit: bool) -> bool {
        if on {
            return std::mem::take(&mut self.darkened) && !lit;
        }
        self.darkened |= lit;
        lit
    }
}

fn tell_devices(hub: &Hub, what: &str, more: Value) {
    let mut line = json!({"t": "sense", "do": what});
    if let (Some(line), Value::Object(more)) = (line.as_object_mut(), more) {
        line.extend(more);
    }
    hub.broadcast(format!("{line}\n").into());
}

fn playing(hub: &Hub) -> bool {
    hub.last("media")
        .is_some_and(|media| media["playing"] == true)
}

fn in_call(hub: &Hub) -> bool {
    hub.last("discord")
        .is_some_and(|discord| discord["call"].is_object())
}

fn in_game(hub: &Hub) -> bool {
    hub.last("games")
        .is_some_and(|games| games["running"]["name"].is_string())
}

fn pause(hub: &Hub, by: &str, on: bool, back: bool) -> Result<Value, String> {
    let playing = playing(hub);
    let toggle = {
        let paused = &mut SHARED.doing.lock().unwrap().paused;
        if !on {
            paused.resume(by) && !playing
        } else if back {
            paused.stop(by, playing)
        } else {
            playing
        }
    };
    if toggle {
        ask(&json!({"act": "media.toggle"}))
    } else {
        Ok(Value::Null)
    }
}

fn mute(hub: &Hub, by: &str, on: bool, back: bool) -> Result<Value, String> {
    let heard = in_call(hub)
        && hub
            .last("discord")
            .is_some_and(|discord| discord["mute"] != true);
    let change = {
        let muted = &mut SHARED.doing.lock().unwrap().muted;
        if !on {
            muted.resume(by)
        } else if back {
            muted.stop(by, heard)
        } else {
            heard
        }
    };
    if change {
        ask(&json!({"act": "discord.mute", "value": on}))
    } else {
        Ok(Value::Null)
    }
}

fn hush(hub: &Hub, on: bool, what: &str) -> Result<Value, String> {
    if what != "mute" {
        pause(hub, "hush", on, true)?;
    }
    if what != "pause" {
        mute(hub, "hush", on, true)?;
    }
    Ok(Value::Null)
}

fn lights(on: bool, back: bool) -> Result<Value, String> {
    let lit = Stagehand::default()
        .get("shortcuts")
        .ok_or("Stagehand is not running on the PC")?["Lights"]
        .as_bool()
        .ok_or("Stagehand does not say whether the lights are on")?;
    let switch = if back {
        SHARED.doing.lock().unwrap().switches(on, lit)
    } else {
        lit != on
    };
    if switch {
        ask(&json!({"act": "stagehand.lights"}))
    } else {
        Ok(Value::Null)
    }
}

fn displays() -> Result<Value, String> {
    unsafe { SetThreadExecutionState(ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
    if !abilities::now().locked {
        ask(&json!({"act": "input.move", "dx": 1, "dy": 0}))?;
        ask(&json!({"act": "input.move", "dx": -1, "dy": 0}))?;
    }
    Ok(Value::Null)
}

fn knock(hub: &Hub) -> Result<Value, String> {
    ask(&if in_game(hub) {
        json!({"act": "capture.clip"})
    } else if in_call(hub) {
        json!({"act": "discord.mute"})
    } else {
        json!({"act": "media.next"})
    })
}

fn unread(mail: &Value) -> u64 {
    mail["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|account| account["unread"].as_u64())
        .sum()
}

fn standing(hub: &Hub) -> Left {
    let list = |topic: &str, key: &str| {
        hub.last(topic)
            .and_then(|mut state| match state[key].take() {
                Value::Array(list) => Some(list),
                _ => None,
            })
            .unwrap_or_default()
    };
    let word = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_owned();
    Left {
        mail: hub.last("mail").map_or(0, |mail| unread(&mail)),
        reviews: list("github", "reviews")
            .iter()
            .map(|pull| format!("{}#{}", word(pull, "repo"), pull["number"]))
            .collect(),
        agents: list("agents", "sessions")
            .iter()
            .filter(|one| word(one, "state").starts_with("needs_"))
            .chain(
                list("sessions", "sessions")
                    .iter()
                    .filter(|one| one["state"] == "waiting"),
            )
            .map(|one| word(one, "project"))
            .collect(),
    }
}

fn many(count: usize, one: &str, more: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { more })
}

fn news(before: &Left, now: &Left) -> Option<String> {
    let mail = now.mail.saturating_sub(before.mail) as usize;
    let reviews = now.reviews.difference(&before.reviews).collect::<Vec<_>>();
    let agents = now.agents.difference(&before.agents).collect::<Vec<_>>();
    let mut parts = Vec::new();
    if let [only] = agents.as_slice() {
        parts.push(format!("{only} needs you"));
    } else if !agents.is_empty() {
        parts.push(format!("{} agents need you", agents.len()));
    }
    if mail > 0 {
        parts.push(many(mail, "new mail", "new mails"));
    }
    if !reviews.is_empty() {
        parts.push(many(reviews.len(), "new review", "new reviews"));
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn missed(hub: &Hub) -> Value {
    let Some(before) = SHARED.doing.lock().unwrap().left.take() else {
        return Value::Null;
    };
    if let Some(news) = news(&before, &standing(hub)) {
        say(hub, &format!("While you were away: {news}"));
    }
    Value::Null
}

fn degrees(value: &Value) -> Option<String> {
    Some(format!("{:.0}°", value.as_f64()?))
}

fn sky(weather: &Value) -> Option<String> {
    let mut said = format!("It is {}", degrees(&weather["temp"])?);
    let today = &weather["days"][0];
    if let (Some(low), Some(high)) = (degrees(&today["low"]), degrees(&today["high"])) {
        said.push_str(&format!(", {low} to {high} today"));
    }
    if let Some(chance) = today["chance"].as_f64().filter(|chance| *chance >= 30.0) {
        said.push_str(&format!(", {chance:.0} % chance of rain"));
    }
    Some(said)
}

fn agenda(calendar: &Value, now: u64, minute: u64) -> Option<String> {
    let midnight = now + (1_440 - minute) * 60_000;
    let mut events = ["events", "feeds"]
        .iter()
        .flat_map(|key| calendar[key].as_array().into_iter().flatten())
        .filter(|event| event["kind"] != "task" && event["allDay"] != true)
        .filter_map(|event| {
            Some((
                epoch_ms(event["start"].as_str()?)?,
                event["title"].as_str()?,
            ))
        })
        .filter(|(start, _)| (now..midnight).contains(start))
        .collect::<Vec<_>>();
    events.sort_unstable();
    events.dedup();
    let (start, title) = events.first()?;
    let next = format!("{title} at {}", at(minute + (start - now) / 60_000));
    Some(if events.len() == 1 {
        next
    } else {
        format!("{} events today, first {next}", events.len())
    })
}

fn at(minute: u64) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

fn day(hub: &Hub) -> Value {
    let now = now_ms();
    let waits = standing(hub);
    let count = |list: &BTreeSet<String>, one, more| {
        (!list.is_empty()).then(|| many(list.len(), one, more))
    };
    let parts = [
        hub.last("weather").and_then(|weather| sky(&weather)),
        hub.last("calendar")
            .and_then(|calendar| agenda(&calendar, now - now % 60_000, clock().minute.into())),
        count(&waits.reviews, "review waits", "reviews wait"),
        count(&waits.agents, "agent needs you", "agents need you"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    if !parts.is_empty() {
        say(hub, &parts.join(". "));
    }
    Value::Null
}

fn lasted(seconds: u64) -> String {
    let minutes = seconds / 60;
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {} min", minutes / 60, minutes % 60)
    }
}

fn late(hub: &Hub) -> Value {
    let seated = SHARED.room.lock().unwrap().now.found.seated;
    say(
        hub,
        &format!(
            "It is {}. You have sat here for {}",
            at(clock().minute.into()),
            lasted(seated)
        ),
    );
    Value::Null
}

fn say(hub: &Hub, text: &str) {
    overlay::tell(Tone::News, text);
    tell_devices(hub, "say", json!({"text": text}));
}

pub fn reads(act: &str) -> &'static [&'static str] {
    match act {
        "senses.pause" => &["media"],
        "senses.mute" => &["discord"],
        "senses.day" => &["weather", "calendar", "github", "agents", "sessions"],
        "senses.hush" => &["media", "discord"],
        "senses.knock" => &["games", "discord"],
        "senses.leave" | "senses.missed" => &["mail", "github", "agents", "sessions"],
        _ => &[],
    }
}

pub fn act(hub: &Hub, message: &Value) -> Option<Result<Value, String>> {
    let (on, back) = (message["on"] != false, message["back"] != false);
    let text = |key: &str| message[key].as_str().unwrap_or_default();
    let told = |what: &str, more: Value| {
        tell_devices(hub, what, more);
        Ok(Value::Null)
    };
    Some(match message["act"].as_str().unwrap_or_default() {
        "senses.pause" => pause(hub, text("by"), on, back),
        "senses.mute" => mute(hub, text("by"), on, back),
        "senses.hush" => hush(hub, on, text("what")),
        "senses.day" => Ok(day(hub)),
        "senses.late" => Ok(late(hub)),
        "senses.lights" => lights(on, back),
        "senses.displays" => displays(),
        "senses.knock" => knock(hub),
        "senses.leave" => {
            let now = standing(hub);
            SHARED.doing.lock().unwrap().left = Some(now);
            Ok(Value::Null)
        }
        "senses.missed" => Ok(missed(hub)),
        "senses.photo" => told("photo", json!({"why": message["why"]})),
        "senses.trackpad" => told("trackpad", json!({"on": on})),
        "senses.wake" => told("wake", json!({"on": message["on"]})),
        "senses.rest" => {
            hub.broadcast("{\"t\":\"rest\"}\n".into());
            Ok(Value::Null)
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lights_come_back_only_when_leaving_switched_them_off() {
        let mut doing = Doing::default();
        assert!(!doing.switches(true, false));
        assert!(doing.switches(false, true));
        assert!(doing.switches(true, false));
        assert!(!doing.switches(true, false));
        assert!(!doing.switches(false, false));
        assert!(!doing.switches(true, false));
        assert!(doing.switches(false, true));
        assert!(!doing.switches(true, true));
    }

    #[test]
    fn what_was_stopped_goes_on_when_the_last_reason_ends() {
        let mut stopped = Stopped::default();
        assert!(stopped.stop("hush", true));
        assert!(!stopped.stop("leave", false));
        assert!(!stopped.resume("hush"));
        assert!(stopped.resume("leave"));
        assert!(!stopped.resume("leave"));
        assert!(!stopped.stop("leave", false));
        assert!(!stopped.resume("leave"));
    }

    #[test]
    fn your_day_starts_with_the_weather_and_the_next_event_of_today() {
        let weather = json!({"temp": 14.4, "days": [{"low": 9.6, "high": 19.2, "chance": 60}]});
        assert_eq!(
            sky(&weather).as_deref(),
            Some("It is 14°, 10° to 19° today, 60 % chance of rain")
        );
        assert_eq!(
            sky(&json!({"temp": 14.4, "days": []})).as_deref(),
            Some("It is 14°")
        );
        assert_eq!(sky(&json!({"why": "No place"})), None);
        let now = epoch_ms("2026-12-24T07:30:00Z").unwrap();
        let calendar = json!({
            "events": [
                {"title": "Tomorrow", "start": "2026-12-25T09:00:00Z"},
                {"title": "Review", "start": "2026-12-24T13:00:00Z"},
                {"title": "Trip", "start": "2026-12-24", "allDay": true},
                {"title": "Over", "start": "2026-12-24T06:00:00Z"},
            ],
            "feeds": [{"title": "Standup", "start": "2026-12-24T09:15:00Z"}],
        });
        assert_eq!(
            agenda(&calendar, now, 8 * 60 + 30).as_deref(),
            Some("2 events today, first Standup at 10:15")
        );
        let only = json!({"events": [{"title": "Review", "start": "2026-12-24T13:00:00Z"}]});
        assert_eq!(
            agenda(&only, now, 8 * 60 + 30).as_deref(),
            Some("Review at 14:00")
        );
        assert_eq!(agenda(&json!({}), now, 8 * 60 + 30), None);
    }

    #[test]
    fn only_what_is_new_since_you_left_is_told() {
        let before = Left {
            mail: 4,
            reviews: BTreeSet::from(["o/r#1".to_owned()]),
            agents: BTreeSet::new(),
        };
        assert_eq!(news(&before, &before), None);
        let now = Left {
            mail: 6,
            reviews: BTreeSet::from(["o/r#1".to_owned(), "o/r#2".to_owned()]),
            agents: BTreeSet::from(["slate".to_owned()]),
        };
        assert_eq!(
            news(&before, &now).as_deref(),
            Some("slate needs you, 2 new mails, 1 new review")
        );
        assert_eq!(news(&now, &before), None);
    }
}
