use super::clock::Zone;
use super::due;
use super::prayer::{self, METHODS, Place};
use super::state::{Habit, Pad, week};
use serde_json::{Map, Value, json};

pub struct Seen<'a> {
    pub zone: Zone,
    pub now: i64,
    pub place: Option<&'a Place>,
    pub wake_problem: Option<&'a str>,
    pub strata: Value,
}

fn habit(habit: &Habit, today: i64) -> Value {
    json!({
        "id": habit.id,
        "name": habit.name,
        "perWeek": habit.per_week,
        "done": habit.days.contains(&today),
        "yesterday": habit.days.contains(&(today - 1)),
        "thisWeek": habit.in_week(week(today)),
        "streak": habit.streak(today),
        "recent": (today - 6..=today).map(|day| habit.days.contains(&day)).collect::<Vec<_>>(),
    })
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

pub fn topics(pad: &Pad, seen: &Seen) -> [(&'static str, Value); 5] {
    let today = seen.zone.day(seen.now);
    let session = &pad.pomodoro;
    let mut pomodoro = json!(session);
    pomodoro["length"] = session.length().into();
    pomodoro["title"] = session.phase.title().into();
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
        "stopwatch": pad.stopwatch,
        "meetings": pad.meetings,
        "alarms": pad.alarms,
        "dates": pad.dates,
        "ringing": pad.ringing,
        "missed": pad.missed,
        "wake": pad.wake,
        "wakeProblem": pad.wake.then_some(seen.wake_problem).flatten(),
        "next": next,
        "nextAlarm": due::alarms_at(pad),
    });
    let notes = pad
        .notes
        .iter()
        .map(|note| {
            let mut note = note.clone();
            note.turn(today);
            note.strata = None;
            json!(note)
        })
        .collect::<Vec<_>>();
    let counts = pad
        .counts
        .iter()
        .map(|(id, count)| {
            (
                id.clone(),
                json!({"n": count.on(today), "daily": count.daily}),
            )
        })
        .collect::<Map<_, _>>();
    let days = |kept: &std::collections::BTreeMap<i64, i64>| {
        kept.iter()
            .map(|(day, amount)| json!([day, amount]))
            .collect::<Vec<_>>()
    };
    let water = &pad.water;
    let habits = json!({
        "day": today,
        "water": {
            "today": water.drunk.get(&today).copied().unwrap_or_default(),
            "goal": water.goal,
            "glass": water.glass,
            "remind": water.remind,
            "sound": water.sound,
            "days": days(&water.drunk),
        },
        "focus": {"goal": pad.focus_goal, "days": days(&pad.focus)},
        "counts": counts,
        "habits": pad.habits.iter().map(|one| habit(one, today)).collect::<Vec<_>>(),
        "strata": seen.strata,
    });
    [
        ("timers", timers),
        ("notes", json!({"notes": notes, "strata": seen.strata})),
        ("habits", habits),
        ("prayers", praying(pad, seen)),
        ("keyson", json!({"on": pad.on})),
    ]
}
