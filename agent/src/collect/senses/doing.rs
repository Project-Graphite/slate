use super::SHARED;
use crate::collect::routines::ask;
use crate::collect::sensors::abilities;
use crate::collect::stagehand::Stagehand;
use crate::hub::Hub;
use crate::overlay::{self, Tone};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use windows::Win32::System::Power::{
    ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};

#[derive(Default)]
pub struct Doing {
    pausing: BTreeSet<String>,
    paused: bool,
    muted: bool,
    darkened: bool,
    left: Option<Left>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Left {
    mail: u64,
    reviews: BTreeSet<String>,
    agents: BTreeSet<String>,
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

fn pause(hub: &Hub, by: &str, on: bool) -> Result<Value, String> {
    let playing = playing(hub);
    let toggle = {
        let mut doing = SHARED.doing.lock().unwrap();
        if on {
            doing.paused |= playing;
            doing.pausing.insert(by.to_owned());
            playing
        } else {
            doing.pausing.remove(by);
            let resume = doing.paused && doing.pausing.is_empty();
            if resume {
                doing.paused = false;
            }
            resume && !playing
        }
    };
    if toggle {
        ask(&json!({"act": "media.toggle"}))
    } else {
        Ok(Value::Null)
    }
}

fn mute(hub: &Hub, on: bool) -> Result<Value, String> {
    let change = if on {
        in_call(hub)
            && hub
                .last("discord")
                .is_some_and(|discord| discord["mute"] != true)
    } else {
        SHARED.doing.lock().unwrap().muted
    };
    if !change {
        return Ok(Value::Null);
    }
    SHARED.doing.lock().unwrap().muted = on;
    ask(&json!({"act": "discord.mute", "value": on}))
}

fn hush(hub: &Hub, on: bool) -> Result<Value, String> {
    pause(hub, "hush", on)?;
    mute(hub, on)
}

fn lights(on: bool) -> Result<Value, String> {
    let lit = Stagehand::default()
        .get("shortcuts")
        .ok_or("Stagehand is not running on the PC")?["Lights"]
        .as_bool()
        .ok_or("Stagehand does not say whether the lights are on")?;
    if SHARED.doing.lock().unwrap().switches(on, lit) {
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
        let text = format!("While you were away: {news}");
        overlay::tell(Tone::News, &text);
        tell_devices(hub, "say", json!({"text": text}));
    }
    Value::Null
}

pub fn reads(act: &str) -> &'static [&'static str] {
    match act {
        "senses.pause" => &["media"],
        "senses.hush" => &["media", "discord"],
        "senses.knock" => &["games", "discord"],
        "senses.leave" | "senses.missed" => &["mail", "github", "agents", "sessions"],
        _ => &[],
    }
}

pub fn act(hub: &Hub, message: &Value) -> Option<Result<Value, String>> {
    let on = message["on"] != false;
    let told = |what: &str, more: Value| {
        tell_devices(hub, what, more);
        Ok(Value::Null)
    };
    Some(match message["act"].as_str().unwrap_or_default() {
        "senses.pause" => pause(hub, message["by"].as_str().unwrap_or_default(), on),
        "senses.hush" => hush(hub, on),
        "senses.lights" => lights(on),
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
