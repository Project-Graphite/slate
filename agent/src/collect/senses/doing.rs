use super::SHARED;
use crate::collect::routines::{ask, clock, epoch_ms};
use crate::collect::sensors::abilities;
use crate::collect::stagehand::Stagehand;
use crate::hub::Hub;
use crate::overlay::{self, Tone};
use crate::server::now_ms;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Power::{
    ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, PowerClearRequest, PowerCreateRequest,
    PowerRequestDisplayRequired, PowerSetRequest, SetThreadExecutionState,
};
use windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::core::{PWSTR, w};

const STEP: i64 = 10;

#[derive(Default)]
pub struct Doing {
    pausing: BTreeSet<String>,
    paused: bool,
    muted: bool,
    request: Option<isize>,
    staying: BTreeSet<String>,
    brightness: Option<i64>,
    left: Option<Left>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Left {
    mail: u64,
    reviews: BTreeSet<String>,
    agents: BTreeSet<String>,
}

impl Doing {
    fn stay(&mut self, by: &str, on: bool) -> bool {
        let before = self.staying.is_empty();
        if on {
            self.staying.insert(by.to_owned());
        } else {
            self.staying.remove(by);
        }
        before != self.staying.is_empty()
    }
}

pub fn tell_devices(hub: &Hub, what: &str, more: Value) {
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
            doing.paused |= playing && !by.is_empty();
            if !by.is_empty() {
                doing.pausing.insert(by.to_owned());
            }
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

fn lights(on: Option<bool>) -> Result<Value, String> {
    let stagehand = Stagehand::default();
    let now = stagehand
        .get("shortcuts")
        .ok_or("Stagehand is not running on the PC")?["Lights"]
        .as_bool();
    if on.is_some() && on == now {
        return Ok(Value::Null);
    }
    ask(&json!({"act": "stagehand.lights"}))
}

fn displays() -> Result<Value, String> {
    unsafe { SetThreadExecutionState(ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
    if !abilities::now().locked {
        ask(&json!({"act": "input.move", "dx": 1, "dy": 0}))?;
        ask(&json!({"act": "input.move", "dx": -1, "dy": 0}))?;
    }
    Ok(Value::Null)
}

fn awake(by: &str, on: bool) -> Result<Value, String> {
    let mut doing = SHARED.doing.lock().unwrap();
    if !doing.stay(by, on) {
        return Ok(Value::Null);
    }
    let request = match doing.request {
        Some(request) => request,
        None => {
            let why = REASON_CONTEXT {
                Version: 0,
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 {
                    SimpleReasonString: PWSTR(w!("Somebody is at the desk").as_ptr().cast_mut()),
                },
            };
            let made = unsafe { PowerCreateRequest(&why) }.map_err(|error| error.message())?;
            *doing.request.insert(made.0 as isize)
        }
    };
    let request = HANDLE(request as *mut _);
    unsafe {
        if on {
            PowerSetRequest(request, PowerRequestDisplayRequired)
        } else {
            PowerClearRequest(request, PowerRequestDisplayRequired)
        }
    }
    .map(|()| Value::Null)
    .map_err(|error| error.message())
}

pub fn suited(lux: f64) -> i64 {
    const KNOWN: [(f64, f64); 6] = [
        (0.0, 15.0),
        (10.0, 25.0),
        (50.0, 40.0),
        (200.0, 60.0),
        (1_000.0, 85.0),
        (5_000.0, 100.0),
    ];
    let level = |lux: f64| (lux + 1.0).ln();
    KNOWN
        .windows(2)
        .find(|pair| lux <= pair[1].0)
        .map_or(100, |pair| {
            let share = (level(lux) - level(pair[0].0)) / (level(pair[1].0) - level(pair[0].0));
            (pair[0].1 + (pair[1].1 - pair[0].1) * share).round() as i64
        })
}

fn brightness(lux: Option<f64>) -> Result<Value, String> {
    let wanted = suited(lux.ok_or("The device sent no light level")?);
    {
        let mut doing = SHARED.doing.lock().unwrap();
        if doing
            .brightness
            .is_some_and(|now| (now - wanted).abs() < STEP)
        {
            return Ok(Value::Null);
        }
        doing.brightness = Some(wanted);
    }
    ask(&json!({"act": "monitor.brightness", "value": wanted}))
}

fn wave(hub: &Hub) -> Result<Value, String> {
    let ring = hub
        .last("timers")
        .and_then(|timers| timers["ringing"][0]["id"].as_str().map(str::to_owned));
    match ring {
        Some(id) => ask(&json!({"act": "pad.ring.snooze", "id": id})),
        None => ask(&json!({"act": "media.toggle"})),
    }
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

fn upcoming(hub: &Hub) -> Option<String> {
    let calendar = hub.last("calendar")?;
    let now = now_ms();
    let (start, title) = ["events", "feeds"]
        .iter()
        .filter_map(|key| calendar[key].as_array())
        .flatten()
        .filter(|event| event["allDay"] != true)
        .filter_map(|event| {
            let start = event["start"].as_str().and_then(epoch_ms)?;
            (start > now).then_some((start, event["title"].as_str()?))
        })
        .min()?;
    let away = (start - now) / 60_000;
    let ahead = if away < 60 {
        format!("in {}", many(away as usize, "minute", "minutes"))
    } else {
        let at = (u64::from(clock().minute) + away) % 1_440;
        if away >= 1_440 {
            return None;
        }
        format!("at {:02}:{:02}", at / 60, at % 60)
    };
    Some(format!("{title} {ahead}"))
}

fn briefing(hub: &Hub) -> String {
    let minute = clock().minute;
    let mut parts = vec![format!(
        "Good {}. It is {:02}:{:02}",
        match minute {
            300..720 => "morning",
            720..1_080 => "afternoon",
            _ => "evening",
        },
        minute / 60,
        minute % 60
    )];
    if let Some(weather) = hub.last("weather")
        && let (Some(temp), Some(high)) = (
            weather["temp"].as_f64(),
            weather["days"][0]["high"].as_f64(),
        )
    {
        parts.push(format!(
            "It is {temp:.0} degrees outside, up to {high:.0} today"
        ));
    }
    if let Some(next) = upcoming(hub) {
        parts.push(format!("Next is {next}"));
    }
    if let Some(waits) = news(&Left::default(), &standing(hub)) {
        parts.push(format!("Waiting for you: {waits}"));
    }
    parts.join(". ")
}

pub fn commands() -> Vec<(&'static str, Vec<Value>)> {
    vec![
        ("pause", vec![json!({"act": "senses.pause", "on": true})]),
        ("play", vec![json!({"act": "senses.play"})]),
        ("next song", vec![json!({"act": "media.next"})]),
        ("previous song", vec![json!({"act": "media.previous"})]),
        (
            "volume up",
            vec![json!({"act": "audio.step", "side": "output", "by": 10})],
        ),
        (
            "volume down",
            vec![json!({"act": "audio.step", "side": "output", "by": -10})],
        ),
        (
            "mute me",
            vec![json!({"act": "discord.mute", "value": true})],
        ),
        (
            "unmute me",
            vec![json!({"act": "discord.mute", "value": false})],
        ),
        (
            "lights on",
            vec![json!({"act": "senses.lights", "on": true})],
        ),
        (
            "lights off",
            vec![json!({"act": "senses.lights", "on": false})],
        ),
        ("save a clip", vec![json!({"act": "capture.clip"})]),
        (
            "lock the computer",
            vec![json!({"act": "system", "what": "lock"})],
        ),
        (
            "displays off",
            vec![json!({"act": "system", "what": "displays-off"})],
        ),
        ("what is next", vec![json!({"act": "senses.next"})]),
        ("brief me", vec![json!({"act": "senses.briefing"})]),
        (
            "good night",
            vec![
                json!({"act": "senses.pause", "on": true}),
                json!({"act": "system", "what": "displays-off"}),
                json!({"act": "senses.rest"}),
            ],
        ),
    ]
}

pub fn reads(act: &str) -> &'static [&'static str] {
    match act {
        "senses.pause" | "senses.play" => &["media"],
        "senses.hush" => &["media", "discord"],
        "senses.mute" => &["discord"],
        "senses.wave" => &["timers", "media"],
        "senses.knock" => &["games", "discord"],
        "senses.leave" | "senses.missed" => &["mail", "github", "agents", "sessions"],
        "senses.next" => &["calendar"],
        "senses.briefing" | "senses.obey" => &[
            "media", "weather", "calendar", "mail", "github", "agents", "sessions",
        ],
        _ => &[],
    }
}

fn obey(hub: &Hub, text: &str) -> Result<Value, String> {
    if text == "test" {
        tell_devices(
            hub,
            "speak",
            json!({"text": "Say Slate, and then a command"}),
        );
        return Ok(Value::Null);
    }
    let (_, steps) = commands()
        .into_iter()
        .find(|(phrase, _)| *phrase == text)
        .ok_or_else(|| format!("“{text}” is not a command"))?;
    for step in &steps {
        ask(step)?;
    }
    Ok(Value::Null)
}

pub fn act(hub: &Hub, message: &Value, lux: Option<f64>) -> Option<Result<Value, String>> {
    let on = message["on"].as_bool();
    let text = message["text"].as_str().unwrap_or_default();
    let by = message["by"].as_str().unwrap_or_default();
    Some(match message["act"].as_str().unwrap_or_default() {
        "senses.pause" => pause(hub, by, on != Some(false)),
        "senses.play" if playing(hub) => Ok(Value::Null),
        "senses.play" => ask(&json!({"act": "media.toggle"})),
        "senses.hush" => hush(hub, on != Some(false)),
        "senses.mute" => mute(hub, on != Some(false)),
        "senses.lights" => lights(on),
        "senses.displays" => displays(),
        "senses.awake" => awake(by, on != Some(false)),
        "senses.brightness" => brightness(lux),
        "senses.wave" => wave(hub),
        "senses.knock" => knock(hub),
        "senses.leave" => {
            let now = standing(hub);
            SHARED.doing.lock().unwrap().left = Some(now);
            Ok(Value::Null)
        }
        "senses.missed" => Ok(missed(hub)),
        "senses.briefing" => {
            tell_devices(hub, "speak", json!({"text": briefing(hub)}));
            Ok(Value::Null)
        }
        "senses.next" => {
            let next = upcoming(hub).unwrap_or_else(|| "Nothing more today".to_owned());
            tell_devices(hub, "speak", json!({"text": next}));
            Ok(Value::Null)
        }
        "senses.speak" => {
            tell_devices(hub, "speak", json!({"text": text}));
            Ok(Value::Null)
        }
        "senses.photo" => {
            tell_devices(hub, "photo", json!({"why": message["why"]}));
            Ok(Value::Null)
        }
        "senses.trackpad" => {
            tell_devices(hub, "trackpad", json!({"on": on != Some(false)}));
            Ok(Value::Null)
        }
        "senses.wake" => {
            tell_devices(hub, "wake", Value::Null);
            Ok(Value::Null)
        }
        "senses.rest" => {
            hub.broadcast("{\"t\":\"rest\"}\n".into());
            Ok(Value::Null)
        }
        "senses.obey" => obey(hub, text),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_rises_with_the_light_and_stays_in_range() {
        let levels = [0.0, 5.0, 18.0, 50.0, 300.0, 1_000.0, 9_000.0].map(suited);
        assert!(levels.is_sorted(), "{levels:?}");
        assert_eq!((levels[0], levels[6]), (15, 100));
        assert_eq!(suited(50.0), 40);
    }

    #[test]
    fn the_displays_stay_on_until_the_last_reason_ends() {
        let mut doing = Doing::default();
        assert!(doing.stay("here", true));
        assert!(!doing.stay("here", true));
        assert!(!doing.stay("film", true));
        assert!(!doing.stay("here", false));
        assert!(doing.stay("film", false));
        assert!(!doing.stay("film", false));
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

    #[test]
    fn the_briefing_says_what_is_known_and_leaves_out_the_rest() {
        let hub = Hub::default();
        let bare = briefing(&hub);
        assert!(bare.starts_with("Good ") && !bare.contains("degrees"));
        hub.publish("weather", &json!({"temp": 18.4, "days": [{"high": 21.0}]}));
        assert!(briefing(&hub).ends_with("It is 18 degrees outside, up to 21 today"));
    }
}
