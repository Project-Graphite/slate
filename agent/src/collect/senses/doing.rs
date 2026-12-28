use super::SHARED;
use crate::collect::routines::{ask, clock, epoch_ms};
use crate::collect::sensors::abilities;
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

fn day(hub: &Hub) -> Option<String> {
    let now = now_ms();
    let parts = [
        hub.last("weather").and_then(|weather| sky(&weather)),
        hub.last("calendar")
            .and_then(|calendar| agenda(&calendar, now - now % 60_000, clock().minute.into())),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    (!parts.is_empty()).then(|| parts.join(". "))
}

fn lasted(seconds: u64) -> String {
    let minutes = seconds / 60;
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {} min", minutes / 60, minutes % 60)
    }
}

fn late() -> String {
    let seated = SHARED.room.lock().unwrap().now.found.seated;
    format!(
        "It is {}. You’ve been sitting for {}",
        at(clock().minute.into()),
        lasted(seated)
    )
}

fn say(hub: &Hub, text: &str) {
    overlay::tell_later(Tone::News, text);
    tell_devices(hub, "say", json!({"text": text}));
}

pub fn reads(act: &str) -> &'static [&'static str] {
    match act {
        "senses.pause" => &["media"],
        "senses.mute" => &["discord"],
        "senses.day" => &["weather", "calendar"],
        "senses.hush" => &["media", "discord"],
        "senses.knock" => &["games", "discord"],
        _ => &[],
    }
}

pub fn act(hub: &Hub, message: &Value) -> Option<Result<Value, String>> {
    let (on, back) = (message["on"] != false, message["back"] != false);
    let text = |key: &str| message[key].as_str().unwrap_or_default();
    let tells = |text: Option<String>| match text {
        Some(text) if message["quiet"] == true => Ok(text.into()),
        Some(text) => {
            say(hub, &text);
            Ok(Value::Null)
        }
        None => Ok(Value::Null),
    };
    let told = |what: &str, more: Value| {
        if hub.present().is_empty() && message["quiet"] != true {
            return Err("No device is connected".to_owned());
        }
        tell_devices(hub, what, more);
        Ok(Value::Null)
    };
    Some(match message["act"].as_str().unwrap_or_default() {
        "senses.pause" => pause(hub, text("by"), on, back),
        "senses.mute" => mute(hub, text("by"), on, back),
        "senses.hush" => hush(hub, on, text("what")),
        "senses.day" => tells(day(hub)),
        "senses.late" => tells(Some(late())),
        "senses.displays" => displays(),
        "senses.knock" => knock(hub),
        "senses.photo" => told("photo", json!({"why": message["why"]})),
        "senses.see" => told("see", Value::Null),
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
    fn what_only_a_device_can_do_needs_one_unless_it_may_be_left_out() {
        let done = |quiet: bool| {
            act(
                &Hub::default(),
                &json!({"act": "senses.see", "quiet": quiet}),
            )
        };
        assert_eq!(done(false), Some(Err("No device is connected".to_owned())));
        assert_eq!(done(true), Some(Ok(Value::Null)));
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
}
