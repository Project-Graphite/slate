use super::clock::Zone;
use super::due;
use super::prayer::{self, METHODS, Place};
use super::state::Pad;
use serde_json::{Value, json};

pub struct Seen<'a> {
    pub zone: Zone,
    pub now: i64,
    pub place: Option<&'a Place>,
    pub wake_problem: Option<&'a str>,
}

fn praying(pad: &Pad, seen: &Seen) -> Value {
    let settings = &pad.prayer;
    let today = seen.zone.day(seen.now);
    let day = |ahead: i64| {
        seen.place.map(|place| {
            prayer::times(
                today + ahead,
                place,
                &settings.method,
                settings.asr == "hanafi",
                settings.high == "midnight",
            )
        })
    };
    let list = |times: &Option<prayer::Times>| {
        times
            .iter()
            .flat_map(|times| prayer::NAMES.iter().zip(times.at))
            .map(|(name, at)| json!({"name": name, "at": at}))
            .collect::<Vec<_>>()
    };
    let (first, second) = (day(0), day(1));
    json!({
        "method": settings.method,
        "asr": settings.asr,
        "high": settings.high,
        "notice": settings.notice,
        "typed": settings.place,
        "place": seen.place.map(|place| place.name.as_str()),
        "estimated": first.as_ref().is_some_and(|times| times.estimated),
        "today": list(&first),
        "tomorrow": list(&second),
        "methods": METHODS,
    })
}

pub fn topics(pad: &Pad, seen: &Seen) -> [(&'static str, Value); 4] {
    let today = seen.zone.day(seen.now);
    let session = &pad.pomodoro;
    let mut pomodoro = json!(session);
    pomodoro["length"] = session.length().into();
    pomodoro["title"] = session.phase.title().into();
    pomodoro["breaks"] = (session.breaks != Some(false)).into();
    pomodoro["runs"] = i32::from(session.running()).into();
    let quiet = &pad.quiet;
    let next = pad
        .timers
        .iter()
        .map(|timer| timer.ends_at)
        .chain([session.ends_at])
        .chain(due::alarms_at(pad))
        .filter(|&at| at > 0)
        .min();
    let timers = json!({
        "timers": pad.timers,
        "pomodoro": pomodoro,
        "quiet": {
            "discord": quiet.discord,
            "music": quiet.music.as_ref().map(|music| &music.title),
            "deafened": quiet.deafened,
            "started": quiet.started.is_some(),
            "why": quiet.why,
        },
        "stopwatch": pad.stopwatch,
        "alarms": pad.alarms,
        "dates": pad.dates,
        "ringing": pad.ringing,
        "missed": pad.missed,
        "wake": pad.wake,
        "wakeProblem": pad.wake.then_some(seen.wake_problem).flatten(),
        "next": next,
    });
    let notes = pad
        .notes
        .iter()
        .map(|note| {
            let mut note = note.clone();
            note.turn(today);
            json!(note)
        })
        .collect::<Vec<_>>();
    [
        ("timers", timers),
        ("notes", json!({"book": pad.book, "notes": notes})),
        ("prayers", praying(pad, seen)),
        ("keyson", json!({"on": pad.on})),
    ]
}
