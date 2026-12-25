use super::clock::{MINUTE, Zone};
use super::prayer::{self, METHODS};
use super::state::{
    Alarm, Count, Countdown, Habit, Item, LATE, Meeting, Note, Pad, Ring, Run, Until, Weekday,
    added, steps,
};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

const NAME: usize = 80;
const LINE: usize = 500;
const PAGE: usize = 10_000;
const MANY: usize = 200;
const LONGEST: i64 = 100 * 60 * 60_000;
const SNOOZE: i64 = 10;

type Said = Result<String, String>;

fn text<'a>(message: &'a Value, key: &str) -> Result<&'a str, String> {
    message[key]
        .as_str()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("Fill in the {key}"))
}

fn words(message: &Value, key: &str, most: usize) -> Result<Option<String>, String> {
    match message[key].as_str() {
        Some(text) if text.chars().count() > most => {
            Err(format!("The {key} is longer than {most} letters"))
        }
        found => Ok(found.map(str::to_owned)),
    }
}

fn number(message: &Value, key: &str, range: std::ops::RangeInclusive<i64>) -> Result<i64, String> {
    message[key]
        .as_i64()
        .filter(|number| range.contains(number))
        .ok_or_else(|| format!("The {key} is between {} and {}", range.start(), range.end()))
}

fn maybe(
    message: &Value,
    key: &str,
    range: std::ops::RangeInclusive<i64>,
) -> Result<Option<i64>, String> {
    (!message[key].is_null())
        .then(|| number(message, key, range))
        .transpose()
}

fn read<T: DeserializeOwned>(value: &Value) -> Result<T, String> {
    serde_json::from_value(value.clone()).map_err(|error| error.to_string())
}

pub fn fresh() -> String {
    crate::server::random::<6>()
        .map(|bytes| crate::server::hex(&bytes))
        .expect("Windows gives random bytes")
}

fn id(message: &Value) -> Result<String, String> {
    Ok(words(message, "id", NAME)?
        .filter(|id| !id.is_empty())
        .unwrap_or_else(fresh))
}

fn slot<T>(
    list: &mut Vec<T>,
    found: Option<usize>,
    make: impl FnOnce() -> T,
) -> Result<&mut T, String> {
    let at = match found {
        Some(at) => at,
        None if list.len() >= MANY => return Err(format!("There are already {MANY} of them")),
        None => {
            list.push(make());
            list.len() - 1
        }
    };
    Ok(&mut list[at])
}

fn length(millis: i64) -> String {
    let seconds = millis / 1_000;
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, 0, _) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

fn hush(rings: &mut Vec<Ring>, from: &str, of: &str) {
    rings.retain(|ring| ring.from != from || ring.of != of);
}

fn timer(pad: &mut Pad, message: &Value, now: i64) -> Said {
    let id = id(message)?;
    let found = pad.timers.iter().position(|timer| timer.id == id);
    let millis = maybe(message, "millis", 1_000..=LONGEST)?;
    let name = words(message, "name", NAME)?;
    let act = message["act"].as_str().unwrap_or_default();
    if act == "pad.timer.remove" {
        let at = found.ok_or("That timer is gone")?;
        let gone = pad.timers.remove(at);
        hush(&mut pad.ringing, "timer", &id);
        hush(&mut pad.snoozed, "timer", &id);
        return Ok(format!("{} is deleted", gone.title()));
    }
    if found.is_none() && !matches!(act, "pad.timer.start" | "pad.timer.save") {
        return Err("That timer is gone".to_owned());
    }
    let timer = slot(&mut pad.timers, found, || Countdown {
        id: id.clone(),
        ..Countdown::default()
    })?;
    if let Some(name) = name {
        timer.name = name;
    }
    match act {
        "pad.timer.start" => {
            if let Some(millis) = millis {
                timer.millis = millis;
                timer.reset();
            }
            if !timer.running() {
                timer.start(now);
            }
            Ok(format!(
                "{} runs, {} left",
                timer.title(),
                length(timer.remaining(now))
            ))
        }
        "pad.timer.pause" => {
            timer.pause(now);
            Ok(format!("{} is paused", timer.title()))
        }
        "pad.timer.reset" => {
            timer.reset();
            Ok(format!("{} is reset", timer.title()))
        }
        "pad.timer.save" => {
            if let Some(millis) = millis
                && millis != timer.millis
            {
                timer.millis = millis;
                timer.reset();
            }
            if let Some(sound) = message["sound"].as_bool() {
                timer.sound = sound;
            }
            if message.get("then").is_some() {
                timer.then = message["then"].clone();
                timer.run = if message["run"].is_null() {
                    Vec::new()
                } else {
                    read::<Vec<Run>>(&message["run"])?
                };
            }
            Ok(format!("{} is saved", timer.title()))
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn pomodoro(pad: &mut Pad, message: &Value, now: i64) -> Said {
    let session = &mut pad.pomodoro;
    match message["act"].as_str().unwrap_or_default() {
        "pad.pomodoro.toggle" => {
            if session.running() {
                session.halt(now);
                Ok("The Pomodoro timer is paused".to_owned())
            } else {
                session.start(now);
                Ok(format!("{} runs", session.phase.title()))
            }
        }
        "pad.pomodoro.skip" => {
            let running = session.running();
            session.next(now);
            if !running {
                session.halt(now);
            }
            Ok(format!("{} is next", session.phase.title()))
        }
        "pad.pomodoro.reset" => {
            session.reset();
            Ok("The Pomodoro timer is reset".to_owned())
        }
        "pad.pomodoro.set" => {
            if let Some(work) = maybe(message, "work", 1..=600)? {
                session.work = work;
            }
            if let Some(pause) = maybe(message, "pause", 1..=600)? {
                session.pause = pause;
            }
            if let Some(rest) = maybe(message, "rest", 1..=600)? {
                session.rest = rest;
            }
            if let Some(rounds) = maybe(message, "rounds", 1..=24)? {
                session.rounds = rounds;
            }
            if let Some(sequence) = words(message, "sequence", LINE)? {
                session.sequence = sequence;
                session.step = 0;
                session.reset();
                if !session.sequence.trim().is_empty() && steps(&session.sequence).is_empty() {
                    return Ok(
                        "Saved, but Slate cannot read that sequence. Write it like 25, 5, 50, 10"
                            .to_owned(),
                    );
                }
            }
            Ok("Saved on the PC".to_owned())
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn stopwatch(pad: &mut Pad, message: &Value, now: i64) -> Said {
    let watch = &mut pad.stopwatch;
    match message["act"].as_str().unwrap_or_default() {
        "pad.stopwatch.toggle" => {
            watch.toggle(now);
            Ok(if watch.running() {
                "The stopwatch runs"
            } else {
                "The stopwatch is stopped"
            }
            .to_owned())
        }
        "pad.stopwatch.lap" => {
            if !watch.running() {
                return Err("The stopwatch is not running".to_owned());
            }
            if watch.laps.len() >= MANY {
                return Err(format!("There are already {MANY} laps"));
            }
            watch.laps.push(watch.total(now));
            Ok(format!("Lap {}", watch.laps.len()))
        }
        "pad.stopwatch.reset" => {
            *watch = Default::default();
            Ok("The stopwatch is reset".to_owned())
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn meeting(pad: &mut Pad, message: &Value, now: i64) -> Said {
    let id = id(message)?;
    if !pad.meetings.contains_key(&id) && pad.meetings.len() >= MANY {
        return Err(format!("There are already {MANY} meeting timers"));
    }
    let minutes = maybe(message, "minutes", 1..=1_440)?;
    let meeting = pad.meetings.entry(id).or_insert_with(|| Meeting {
        minutes: minutes.unwrap_or(25),
        ..Meeting::default()
    });
    if let Some(name) = words(message, "name", NAME)? {
        meeting.name = name;
    }
    match message["act"].as_str().unwrap_or_default() {
        "pad.meeting.toggle" => {
            if meeting.since > 0 {
                meeting.before = meeting.total(now);
                meeting.since = 0;
                Ok("The meeting timer is paused".to_owned())
            } else {
                meeting.since = now;
                Ok("The meeting timer runs".to_owned())
            }
        }
        "pad.meeting.reset" => {
            meeting.since = 0;
            meeting.before = 0;
            Ok("The meeting timer is reset".to_owned())
        }
        "pad.meeting.set" => {
            meeting.minutes = minutes.ok_or("Choose a length")?;
            Ok(format!("The meeting is {} min", meeting.minutes))
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn set_alarm(alarm: &mut Alarm, on: bool, now: i64, zone: Zone) -> String {
    alarm.at = if on { alarm.after(now, zone) } else { 0 };
    if on {
        format!("The alarm is set for {}", alarm.time())
    } else {
        format!("The {} alarm is off", alarm.time())
    }
}

fn alarm(pad: &mut Pad, message: &Value, now: i64, zone: Zone) -> Said {
    let act = message["act"].as_str().unwrap_or_default();
    if act == "pad.alarm.wake" {
        pad.wake = message["on"].as_bool().ok_or("Say on or off")?;
        return Ok(if pad.wake {
            "Alarms wake this PC"
        } else {
            "Alarms no longer wake this PC"
        }
        .to_owned());
    }
    let id = id(message)?;
    let found = pad.alarms.iter().position(|alarm| alarm.id == id);
    if message["on"] == false {
        hush(&mut pad.snoozed, "alarm", &id);
    }
    match act {
        "pad.alarm.save" => {
            let hour = maybe(message, "hour", 0..=23)?;
            let minute = maybe(message, "minute", 0..=59)?;
            let name = words(message, "name", NAME)?;
            let days = (!message["days"].is_null())
                .then(|| read::<BTreeSet<Weekday>>(&message["days"]))
                .transpose()?;
            let made = found.is_none();
            let alarm = slot(&mut pad.alarms, found, || Alarm {
                id: id.clone(),
                ..Alarm::default()
            })?;
            let retimed = hour.is_some() || minute.is_some() || days.is_some() || made;
            alarm.hour = hour.unwrap_or(alarm.hour);
            alarm.minute = minute.unwrap_or(alarm.minute);
            if let Some(days) = days {
                alarm.days = days;
            }
            if let Some(name) = name {
                alarm.name = name;
            }
            Ok(match message["on"].as_bool() {
                Some(on) => set_alarm(alarm, on, now, zone),
                None if retimed => set_alarm(alarm, true, now, zone),
                None => "Saved on the PC".to_owned(),
            })
        }
        "pad.alarm.on" => {
            let on = message["on"].as_bool().ok_or("Say on or off")?;
            let alarm = &mut pad.alarms[found.ok_or("That alarm is gone")?];
            Ok(set_alarm(alarm, on, now, zone))
        }
        "pad.alarm.remove" => {
            pad.alarms.remove(found.ok_or("That alarm is gone")?);
            hush(&mut pad.ringing, "alarm", &id);
            hush(&mut pad.snoozed, "alarm", &id);
            Ok("The alarm is deleted".to_owned())
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn ring(pad: &mut Pad, message: &Value, now: i64) -> Said {
    let id = text(message, "id")?;
    let find = |list: &[Ring]| list.iter().position(|ring| ring.id == id);
    let act = message["act"].as_str().unwrap_or_default();
    if act == "pad.ring.stop" {
        if let Some(at) = find(&pad.missed) {
            pad.missed.remove(at);
            return Ok("Cleared".to_owned());
        }
        return Ok(match find(&pad.ringing) {
            Some(at) => format!("{} is stopped", pad.ringing.remove(at).title),
            None => "It has already stopped".to_owned(),
        });
    }
    let at = find(&pad.ringing).ok_or("It has already stopped")?;
    match act {
        "pad.ring.snooze" => {
            let minutes = maybe(message, "minutes", 1..=60)?.unwrap_or(SNOOZE);
            let mut ring = pad.ringing.remove(at);
            ring.at = now + minutes * MINUTE;
            ring.id = format!("{} {} {}", ring.from, ring.of, ring.at);
            ring.run.clear();
            ring.then = Value::Null;
            let said = format!("{} rings again in {minutes} min", ring.title);
            pad.snoozed.push(ring);
            Ok(said)
        }
        "pad.ring.again" => {
            let ring = &pad.ringing[at];
            let timer = pad
                .timers
                .iter_mut()
                .find(|timer| ring.from == "timer" && timer.id == ring.of)
                .ok_or("Only a timer starts again")?;
            timer.reset();
            timer.start(now);
            let said = format!("{} runs again", timer.title());
            pad.ringing.remove(at);
            Ok(said)
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn date(pad: &mut Pad, message: &Value) -> Said {
    let id = id(message)?;
    let found = pad.dates.iter().position(|date| date.id == id);
    match message["act"].as_str().unwrap_or_default() {
        "pad.date.save" => {
            let name = words(message, "name", NAME)?;
            let day = maybe(message, "day", 0..=100_000)?;
            if found.is_none() && (name.as_deref().is_none_or(str::is_empty) || day.is_none()) {
                return Err("Give the date a name and a day".to_owned());
            }
            let date = slot(&mut pad.dates, found, || Until {
                id: id.clone(),
                ..Until::default()
            })?;
            if let Some(name) = name {
                date.name = name;
            }
            date.day = day.unwrap_or(date.day);
            Ok(format!("{} is saved", date.name))
        }
        "pad.date.remove" => {
            let gone = pad.dates.remove(found.ok_or("That date is gone")?);
            Ok(format!("{} is removed", gone.name))
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn note(pad: &mut Pad, message: &Value, today: i64) -> Said {
    let id = id(message)?;
    let found = pad.notes.iter().position(|note| note.id == id);
    let act = message["act"].as_str().unwrap_or_default();
    if act == "pad.note.save" {
        let name = words(message, "name", NAME)?;
        let body = words(message, "text", PAGE)?;
        let note = slot(&mut pad.notes, found, || Note {
            id: id.clone(),
            checklist: message["checklist"] == true,
            day: today,
            ..Note::default()
        })?;
        note.turn(today);
        if let Some(name) = name {
            note.name = name;
        }
        if let Some(body) = body {
            note.text = body;
        }
        if let Some(daily) = message["daily"].as_bool() {
            note.daily = daily;
            note.day = today;
        }
        return Ok("Saved on the PC".to_owned());
    }
    let at = found.ok_or("That note is gone")?;
    if act == "pad.note.remove" {
        let gone = pad.notes.remove(at);
        if let Some(link) = gone.strata {
            pad.gone_notes.push(link.id);
        }
        return Ok(format!("“{}” is deleted", gone.name));
    }
    let note = &mut pad.notes[at];
    note.turn(today);
    if act == "pad.note.untick" {
        note.items.iter_mut().for_each(|item| item.done = false);
        return Ok("Everything is unticked".to_owned());
    }
    let item = text(message, "item")?;
    let line = words(message, "text", LINE)?;
    if act == "pad.note.item.add" {
        if note.items.len() >= MANY {
            return Err(format!("A list holds {MANY} items"));
        }
        let line = line
            .filter(|line| !line.trim().is_empty())
            .ok_or("Write the item first")?;
        note.items.push(Item {
            id: item.to_owned(),
            text: line.trim().to_owned(),
            done: false,
        });
        return Ok("Added".to_owned());
    }
    let at = note
        .items
        .iter()
        .position(|known| known.id == item)
        .ok_or("That item is gone")?;
    match act {
        "pad.note.item.set" => {
            if let Some(line) = line {
                note.items[at].text = line;
            }
            if let Some(done) = message["done"].as_bool() {
                note.items[at].done = done;
            }
            Ok("Saved on the PC".to_owned())
        }
        "pad.note.item.move" => {
            let by = number(message, "by", -1..=1)? as isize;
            let to = at
                .checked_add_signed(by)
                .filter(|to| *to < note.items.len())
                .ok_or("It cannot move further")?;
            note.items.swap(at, to);
            Ok("Moved".to_owned())
        }
        "pad.note.item.remove" => {
            note.items.remove(at);
            Ok("Removed".to_owned())
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn water(pad: &mut Pad, message: &Value, now: i64, today: i64) -> Said {
    let water = &mut pad.water;
    match message["act"].as_str().unwrap_or_default() {
        "pad.water.drink" => {
            let amount = match maybe(message, "amount", -5_000..=5_000)? {
                Some(amount) => amount,
                None => water.glass,
            };
            added(&mut water.drunk, today, amount);
            water.drank = now;
            Ok(format!(
                "{} of {} ml today",
                water.drunk.get(&today).copied().unwrap_or_default(),
                water.goal
            ))
        }
        "pad.water.set" => {
            water.goal = maybe(message, "goal", 100..=20_000)?.unwrap_or(water.goal);
            water.glass = maybe(message, "glass", 10..=5_000)?.unwrap_or(water.glass);
            water.remind = maybe(message, "remind", 0..=720)?.unwrap_or(water.remind);
            water.sound = message["sound"].as_bool().unwrap_or(water.sound);
            pad.chosen.insert("water".to_owned());
            Ok("Saved on the PC".to_owned())
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn count(pad: &mut Pad, message: &Value, today: i64) -> Said {
    let id = text(message, "id")?.to_owned();
    if !pad.counts.contains_key(&id) && pad.counts.len() >= MANY {
        return Err(format!("There are already {MANY} counters"));
    }
    let count = pad.counts.entry(id).or_default();
    match message["act"].as_str().unwrap_or_default() {
        "pad.count" => {
            count.n = count.on(today) + number(message, "by", -1_000_000..=1_000_000)?;
            count.day = today;
        }
        "pad.count.reset" => {
            count.n = 0;
            count.day = today;
        }
        "pad.count.set" => {
            let daily = message["daily"].as_bool().ok_or("Say daily or not")?;
            count.n = count.on(today);
            count.day = today;
            count.daily = daily;
        }
        _ => return Err("Update Slate on the PC to do this".to_owned()),
    }
    Ok(format!("The count is {}", count.n))
}

fn habit(pad: &mut Pad, message: &Value, today: i64) -> Said {
    let id = id(message)?;
    let found = pad.habits.iter().position(|habit| habit.id == id);
    match message["act"].as_str().unwrap_or_default() {
        "pad.habit.save" => {
            let name = words(message, "name", NAME)?.map(|name| name.trim().to_owned());
            if name.as_deref() == Some("") || found.is_none() && name.is_none() {
                return Err("Give the habit a name".to_owned());
            }
            let per_week = maybe(message, "perWeek", 1..=7)?;
            let habit = slot(&mut pad.habits, found, || Habit {
                id: id.clone(),
                ..Habit::default()
            })?;
            if let Some(name) = name {
                habit.name = name;
            }
            habit.per_week = per_week.unwrap_or(habit.per_week);
            Ok(format!("“{}” is saved", habit.name))
        }
        "pad.habit.check" => {
            let habit = &mut pad.habits[found.ok_or("That habit is gone")?];
            let day = maybe(message, "day", today - 1..=today)?.unwrap_or(today);
            let done = message["done"]
                .as_bool()
                .unwrap_or_else(|| !habit.days.contains(&day));
            if done {
                habit.days.insert(day);
            } else {
                habit.days.remove(&day);
            }
            habit.days.retain(|&known| known > today - 400);
            Ok(format!(
                "“{}” is {}",
                habit.name,
                if done { "done" } else { "not done" }
            ))
        }
        "pad.habit.remove" => {
            let gone = pad.habits.remove(found.ok_or("That habit is gone")?);
            if let Some(link) = gone.strata {
                pad.gone_habits.push(link.id);
            }
            Ok(format!("“{}” is deleted", gone.name))
        }
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

fn prayer(pad: &mut Pad, message: &Value) -> Said {
    let pick = |key: &str, allowed: &[&str]| -> Result<Option<String>, String> {
        match message[key].as_str() {
            Some(chosen) if allowed.contains(&chosen) => Ok(Some(chosen.to_owned())),
            Some(chosen) => Err(format!("{chosen} is not a choice for {key}")),
            None => Ok(None),
        }
    };
    let place = words(message, "place", LINE)?.map(|place| place.trim().to_owned());
    if place
        .as_deref()
        .is_some_and(|place| !place.is_empty() && prayer::place_of(place).is_none())
    {
        return Err("A place looks like 30.04, 31.24, Home".to_owned());
    }
    let methods = METHODS.map(|method| method.0);
    let settings = &mut pad.prayer;
    if let Some(method) = pick("method", &methods)? {
        settings.method = method;
    }
    if let Some(asr) = pick("asr", &["standard", "hanafi"])? {
        settings.asr = asr;
    }
    if let Some(high) = pick("high", &["angle", "midnight"])? {
        settings.high = high;
    }
    if let Some(notice) = pick("notice", &["off", "quiet", "sound"])? {
        settings.notice = notice;
    }
    if let Some(place) = place {
        settings.place = place;
    }
    pad.chosen.insert("prayer".to_owned());
    Ok("Saved on the PC".to_owned())
}

fn key(pad: &mut Pad, message: &Value) -> Said {
    let action = &message["action"];
    if !action.is_object() {
        return Err("Say which key".to_owned());
    }
    let on = message["on"].as_bool().ok_or("Say on or off")?;
    pad.on.retain(|known| known != action);
    if on {
        if pad.on.len() >= MANY {
            return Err(format!("{MANY} keys are already on"));
        }
        pad.on.push(action.clone());
    }
    Ok(if on { "On" } else { "Off" }.to_owned())
}

fn merge<T>(known: &mut Vec<T>, offered: &Value, id: impl Fn(&T) -> &str) -> Result<usize, String>
where
    T: DeserializeOwned,
{
    if offered.is_null() {
        return Ok(0);
    }
    let mut taken = 0;
    for item in read::<Vec<T>>(offered)? {
        if !known.iter().any(|old| id(old) == id(&item)) {
            known.push(item);
            taken += 1;
        }
    }
    Ok(taken)
}

pub fn adopt(pad: &mut Pad, message: &Value, now: i64, zone: Zone) -> Said {
    let tools = &message["tools"];
    let shift = now - message["now"].as_i64().ok_or("pad.adopt needs now")?;
    let moved = |at: i64| if at > 0 { at + shift } else { 0 };
    let today = zone.day(now);
    let mut timers = Vec::<Countdown>::new();
    merge(&mut timers, &tools["timers"], |timer| &timer.id)?;
    for mut timer in timers {
        if pad.timers.iter().any(|old| old.id == timer.id) {
            continue;
        }
        timer.ends_at = moved(timer.ends_at);
        if timer.running() && timer.ends_at <= now - LATE {
            timer.reset();
        }
        if let Some(run) = message["runs"].get(&timer.id) {
            timer.run = read(run)?;
        }
        pad.timers.push(timer);
    }
    let mut alarms = Vec::<Alarm>::new();
    merge(&mut alarms, &tools["alarms"], |alarm| &alarm.id)?;
    for mut alarm in alarms {
        if pad.alarms.iter().any(|old| old.id == alarm.id) {
            continue;
        }
        if alarm.at > 0 {
            alarm.at = alarm.after(now, zone);
        }
        pad.alarms.push(alarm);
    }
    merge::<Until>(&mut pad.dates, &tools["dates"], |date| &date.id)?;
    merge::<Note>(&mut pad.notes, &tools["notes"], |note| &note.id)?;
    if !tools["pomodoro"].is_null() && pad.pomodoro == Default::default() {
        pad.pomodoro = read(&tools["pomodoro"])?;
        pad.pomodoro.ends_at = moved(pad.pomodoro.ends_at);
        if pad.pomodoro.running() && pad.pomodoro.ends_at <= now - LATE {
            pad.pomodoro.reset();
        }
    }
    if !tools["stopwatch"].is_null() && pad.stopwatch == Default::default() {
        pad.stopwatch = read(&tools["stopwatch"])?;
        pad.stopwatch.since = moved(pad.stopwatch.since);
    }
    let desk = &tools["desk"];
    for (key, days) in [("water", &mut pad.water.drunk), ("focus", &mut pad.focus)] {
        if desk[key].is_null() {
            continue;
        }
        for (day, amount) in read::<std::collections::BTreeMap<i64, i64>>(&desk[key])? {
            let kept = days.entry(day).or_default();
            *kept = amount.max(*kept);
        }
    }
    if let Some(counts) = desk["counts"].as_object() {
        for (id, count) in counts {
            if !pad.counts.contains_key(id) {
                pad.counts.insert(id.clone(), read(count)?);
            }
        }
    }
    if let Some(watches) = desk["meetings"].as_object() {
        for (id, watch) in watches {
            if pad.meetings.contains_key(id) {
                continue;
            }
            let mut meeting: Meeting = read(watch)?;
            meeting.since = moved(meeting.since);
            meeting.minutes = 25;
            pad.meetings.insert(id.clone(), meeting);
        }
    }
    if let Some(meetings) = message["meetings"].as_object() {
        for (id, chosen) in meetings {
            let meeting = pad.meetings.entry(id.clone()).or_default();
            meeting.minutes = number(chosen, "minutes", 1..=1_440)?;
            meeting.name = words(chosen, "name", NAME)?.unwrap_or_default();
        }
    }
    if let Some(daily) = message["counters"].as_object() {
        for (id, daily) in daily {
            let count = pad.counts.entry(id.clone()).or_insert_with(|| Count {
                day: today,
                ..Count::default()
            });
            count.daily = daily.as_bool().ok_or("pad.adopt needs counters")?;
        }
    }
    if let Some(on) = tools["on"].as_array() {
        for action in on {
            if !pad.on.contains(action) {
                pad.on.push(action.clone());
            }
        }
    }
    if let Some(water) = message["water"].as_object()
        && !pad.chosen.contains("water")
    {
        let mut settings = Map::from_iter(water.clone());
        settings.insert("act".to_owned(), "pad.water.set".into());
        self::water(pad, &Value::Object(settings), now, today)?;
    }
    if let Some(prayer) = message["prayer"].as_object()
        && !pad.chosen.contains("prayer")
    {
        let mut settings = prayer.clone();
        if settings
            .get("place")
            .and_then(Value::as_str)
            .is_some_and(|place| prayer::place_of(place).is_none())
        {
            settings.remove("place");
        }
        self::prayer(pad, &Value::Object(settings))?;
    }
    if let Some(goal) = maybe(message, "focusGoal", 0..=1_440)?
        && pad.chosen.insert("focus".to_owned())
    {
        pad.focus_goal = goal;
    }
    Ok("The PC keeps the timers, alarms and notes now".to_owned())
}

pub fn apply(pad: &mut Pad, message: &Value, now: i64, zone: Zone) -> Said {
    let today = zone.day(now);
    let act = message["act"].as_str().unwrap_or_default();
    match act.split('.').nth(1).unwrap_or_default() {
        "timer" => timer(pad, message, now),
        "pomodoro" => pomodoro(pad, message, now),
        "stopwatch" => stopwatch(pad, message, now),
        "meeting" => meeting(pad, message, now),
        "alarm" => alarm(pad, message, now, zone),
        "ring" => ring(pad, message, now),
        "date" => date(pad, message),
        "note" => note(pad, message, today),
        "water" => water(pad, message, now, today),
        "count" => count(pad, message, today),
        "focus" => {
            pad.focus_goal = number(message, "goal", 0..=1_440)?;
            pad.chosen.insert("focus".to_owned());
            Ok("Saved on the PC".to_owned())
        }
        "habit" => habit(pad, message, today),
        "prayer" => prayer(pad, message),
        "key" => key(pad, message),
        "adopt" => adopt(pad, message, now, zone),
        _ => Err("Update Slate on the PC to do this".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TUESDAY: i64 = 1_797_930_000_000;

    fn act(pad: &mut Pad, message: Value) -> Said {
        apply(pad, &message, TUESDAY, Zone::Fixed(0))
    }

    #[test]
    fn a_timer_is_made_by_starting_it_and_rings_can_be_snoozed_or_repeated() {
        let mut pad = Pad::default();
        assert_eq!(
            act(
                &mut pad,
                json!({"act": "pad.timer.start", "id": "t", "millis": 60_000, "name": "Tea"})
            ),
            Ok("Tea runs, 1 min left".to_owned())
        );
        assert!(act(&mut pad, json!({"act": "pad.timer.pause", "id": "other"})).is_err());
        assert!(
            act(
                &mut pad,
                json!({"act": "pad.timer.start", "id": "t", "millis": 0})
            )
            .is_err()
        );
        pad.ringing.push(Ring {
            id: "r".to_owned(),
            from: "timer".to_owned(),
            of: "t".to_owned(),
            title: "Tea".to_owned(),
            ..Ring::default()
        });
        pad.timers[0].reset();
        assert_eq!(
            act(&mut pad, json!({"act": "pad.ring.again", "id": "r"})),
            Ok("Tea runs again".to_owned())
        );
        assert!(pad.ringing.is_empty() && pad.timers[0].running());
        assert_eq!(
            act(&mut pad, json!({"act": "pad.ring.stop", "id": "r"})),
            Ok("It has already stopped".to_owned())
        );
        pad.ringing.push(Ring {
            id: "a".to_owned(),
            from: "alarm".to_owned(),
            title: "Alarm".to_owned(),
            ..Ring::default()
        });
        assert!(act(&mut pad, json!({"act": "pad.ring.again", "id": "a"})).is_err());
        act(&mut pad, json!({"act": "pad.ring.snooze", "id": "a"})).unwrap();
        assert_eq!(pad.snoozed[0].at, TUESDAY + 10 * MINUTE);
    }

    #[test]
    fn switching_off_or_deleting_takes_the_ring_and_the_snooze_along() {
        let mut pad = Pad::default();
        act(
            &mut pad,
            json!({"act": "pad.alarm.save", "id": "a", "hour": 7}),
        )
        .unwrap();
        act(
            &mut pad,
            json!({"act": "pad.timer.start", "id": "t", "millis": 60_000}),
        )
        .unwrap();
        let ring = |from: &str, of: &str| Ring {
            from: from.to_owned(),
            of: of.to_owned(),
            ..Ring::default()
        };
        pad.snoozed = vec![ring("alarm", "a"), ring("timer", "t")];
        act(
            &mut pad,
            json!({"act": "pad.alarm.on", "id": "a", "on": false}),
        )
        .unwrap();
        assert_eq!(pad.snoozed, [ring("timer", "t")]);
        act(&mut pad, json!({"act": "pad.timer.remove", "id": "t"})).unwrap();
        assert!(pad.snoozed.is_empty());
        pad.ringing = vec![ring("alarm", "a")];
        act(&mut pad, json!({"act": "pad.alarm.remove", "id": "a"})).unwrap();
        assert!(pad.ringing.is_empty());
    }

    #[test]
    fn what_a_device_kept_is_taken_once_with_its_clock_corrected() {
        let device = TUESDAY - 3_600_000;
        let message = json!({
            "act": "pad.adopt",
            "now": device,
            "tools": {
                "timers": [{"id": "t", "name": "Tea", "millis": 600000, "endsAt": device + 60000}],
                "alarms": [{"id": "a", "hour": 7, "days": ["MONDAY"], "at": 5}],
                "notes": [{"id": "n", "name": "List", "checklist": true, "items": [{"id": "i", "text": "Milk", "done": true}]}],
                "pomodoro": {"work": 50, "phase": "BREAK", "round": 2},
                "stopwatch": {"before": 1000, "laps": [500]},
                "desk": {"water": {"20809": 500}, "focus": {"20809": 25}, "counts": {"c": {"n": 3, "day": 20809}}, "meetings": {"m": {"before": 9}}},
                "rules": [{"program": "x"}],
                "on": [{"type": "hotkey", "keys": "a"}]
            },
            "water": {"goal": 3000, "glass": 330, "remind": 60, "sound": true},
            "prayer": {"method": "egypt", "asr": "hanafi", "notice": "sound", "place": "30.04, 31.24, Home"},
            "focusGoal": 120,
            "counters": {"c": false},
            "meetings": {"m": {"minutes": 45, "name": "Standup"}}
        });
        let mut pad = Pad::default();
        act(&mut pad, message.clone()).unwrap();
        assert_eq!(pad.timers[0].ends_at, TUESDAY + 60_000);
        assert_eq!(pad.alarms[0].time(), "07:00");
        assert!(pad.alarms[0].at > TUESDAY);
        assert!(pad.notes[0].items[0].done);
        assert_eq!((pad.pomodoro.work, pad.pomodoro.round), (50, 2));
        assert_eq!(pad.stopwatch.laps, [500]);
        assert_eq!((pad.water.goal, pad.water.glass), (3000, 330));
        assert_eq!(pad.water.drunk.values().sum::<i64>(), 500);
        assert_eq!(pad.prayer.method, "egypt");
        assert_eq!(pad.focus_goal, 120);
        assert!(!pad.counts["c"].daily);
        assert_eq!(
            (pad.meetings["m"].minutes, pad.meetings["m"].before),
            (45, 9)
        );
        assert_eq!(pad.on.len(), 1);
        pad.water.goal = 1500;
        let before = pad.clone();
        act(&mut pad, message).unwrap();
        assert_eq!(pad, before);
    }

    #[test]
    fn notes_and_lists_change_one_thing_at_a_time() {
        let mut pad = Pad::default();
        act(
            &mut pad,
            json!({"act": "pad.note.save", "id": "n", "name": "Shop", "checklist": true}),
        )
        .unwrap();
        act(
            &mut pad,
            json!({"act": "pad.note.item.add", "id": "n", "item": "1", "text": " Milk "}),
        )
        .unwrap();
        act(
            &mut pad,
            json!({"act": "pad.note.item.add", "id": "n", "item": "2", "text": "Bread"}),
        )
        .unwrap();
        act(
            &mut pad,
            json!({"act": "pad.note.item.move", "id": "n", "item": "2", "by": -1}),
        )
        .unwrap();
        act(
            &mut pad,
            json!({"act": "pad.note.item.set", "id": "n", "item": "1", "done": true}),
        )
        .unwrap();
        assert_eq!(
            pad.notes[0]
                .items
                .iter()
                .map(|item| (item.text.as_str(), item.done))
                .collect::<Vec<_>>(),
            [("Bread", false), ("Milk", true)]
        );
        assert!(
            act(
                &mut pad,
                json!({"act": "pad.note.item.add", "id": "n", "item": "3", "text": "  "})
            )
            .is_err()
        );
        assert!(
            act(
                &mut pad,
                json!({"act": "pad.note.item.set", "id": "gone", "item": "1"})
            )
            .is_err()
        );
        assert!(
            act(
                &mut pad,
                json!({"act": "pad.note.save", "id": "n", "text": "x".repeat(10_001)})
            )
            .is_err()
        );
    }

    #[test]
    fn settings_that_make_no_sense_are_refused() {
        let mut pad = Pad::default();
        for message in [
            json!({"act": "pad.water.set", "goal": 5}),
            json!({"act": "pad.prayer.set", "method": "mine"}),
            json!({"act": "pad.prayer.set", "place": "Cairo"}),
            json!({"act": "pad.alarm.save", "hour": 24}),
            json!({"act": "pad.habit.save", "name": "  "}),
            json!({"act": "pad.count", "id": "c"}),
        ] {
            assert!(act(&mut pad, message.clone()).is_err(), "{message}");
        }
        assert_eq!(pad.water.goal, 2000);
    }
}
