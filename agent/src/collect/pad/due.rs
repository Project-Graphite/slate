use super::clock::{MINUTE, Zone};
use super::prayer::{self, Place};
use super::state::{LATE, Pad, Phase, Ring, added};

const MISSED_KEPT: usize = 20;
const MORNING: i64 = 8 * 60;
const NIGHT: i64 = 22 * 60;

#[derive(Clone, Copy)]
pub struct Allowed {
    pub timers: bool,
    pub habits: bool,
    pub prayer: bool,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Kind {
    Ringing,
    Notice,
    Missed,
}

pub struct News {
    pub kind: Kind,
    pub ring: Ring,
}

pub struct When<'a> {
    pub zone: Zone,
    pub place: Option<&'a Place>,
    pub allowed: Allowed,
}

fn ring(from: &str, of: &str, at: i64, title: impl Into<String>, text: impl Into<String>) -> Ring {
    Ring {
        id: format!("{from} {of} {at}"),
        from: from.to_owned(),
        of: of.to_owned(),
        title: title.into(),
        text: text.into(),
        at,
        ..Ring::default()
    }
}

fn missed(pad: &mut Pad, news: &mut Vec<News>, mut ring: Ring, due: i64, zone: Zone) {
    ring.text = format!("Missed at {}", zone.time(due));
    ring.run.clear();
    ring.then = serde_json::Value::Null;
    pad.missed.push(ring.clone());
    let extra = pad.missed.len().saturating_sub(MISSED_KEPT);
    pad.missed.drain(..extra);
    news.push(News {
        kind: Kind::Missed,
        ring,
    });
}

fn start(pad: &mut Pad, news: &mut Vec<News>, ring: Ring, due: i64, now: i64, zone: Zone) {
    if now - due >= LATE {
        return missed(pad, news, ring, due, zone);
    }
    pad.ringing
        .retain(|old| old.from != ring.from || old.of != ring.of);
    pad.ringing.push(ring.clone());
    news.push(News {
        kind: Kind::Ringing,
        ring,
    });
}

fn counted(pad: &mut Pad, news: &mut Vec<News>, now: i64, zone: Zone) {
    for index in 0..pad.timers.len() {
        let timer = &mut pad.timers[index];
        if !timer.running() || timer.ends_at > now {
            continue;
        }
        let due = timer.ends_at;
        let mut made = ring("timer", &timer.id, now, timer.title(), "Time is up");
        made.sound = timer.sound;
        made.then = timer.then.clone();
        made.run = timer.run.clone();
        timer.reset();
        start(pad, news, made, due, now, zone);
    }
    let mut ended = None;
    while pad.pomodoro.running() && pad.pomodoro.ends_at <= now {
        let due = pad.pomodoro.ends_at;
        if pad.pomodoro.phase == Phase::Work && now - due < LATE {
            let minutes = pad.pomodoro.length() / MINUTE;
            added(&mut pad.focus, zone.day(due), minutes);
        }
        pad.pomodoro.next(due);
        ended = Some(due);
    }
    if let Some(due) = ended {
        let text = if pad.pomodoro.running() {
            format!("{} now", pad.pomodoro.phase.title())
        } else {
            "All rounds are done".to_owned()
        };
        let mut made = ring("pomodoro", "", now, "Pomodoro", text);
        made.sound = true;
        start(pad, news, made, due, now, zone);
    }
    for index in 0..pad.alarms.len() {
        let alarm = &mut pad.alarms[index];
        if alarm.at > now && zone.minute(alarm.at) != alarm.hour * 60 + alarm.minute {
            alarm.at = alarm.after(now, zone);
        }
        if alarm.at == 0 || alarm.at > now {
            continue;
        }
        let due = alarm.at;
        let title = if alarm.name.is_empty() {
            "Alarm"
        } else {
            &alarm.name
        };
        let mut made = ring("alarm", &alarm.id, now, title, alarm.time());
        made.sound = true;
        made.insists = true;
        alarm.at = if alarm.days.is_empty() {
            0
        } else {
            alarm.after(now, zone)
        };
        start(pad, news, made, due, now, zone);
    }
    let (due, later): (Vec<_>, Vec<_>) = pad.snoozed.drain(..).partition(|ring| ring.at <= now);
    pad.snoozed = later;
    for mut made in due {
        let at = made.at;
        made.at = now;
        start(pad, news, made, at, now, zone);
    }
    let (old, fresh): (Vec<_>, Vec<_>) = pad
        .ringing
        .drain(..)
        .partition(|ring| now - ring.at >= LATE);
    pad.ringing = fresh;
    for made in old.into_iter().filter(|ring| ring.from != "pomodoro") {
        let at = made.at;
        missed(pad, news, made, at, zone);
    }
}

fn prayers(after: i64, pad: &Pad, when: &When) -> Option<(i64, Ring)> {
    let settings = &pad.prayer;
    let place = when
        .place
        .filter(|_| when.allowed.prayer && settings.notice != "off")?;
    let today = when.zone.day(after);
    (-1..=1)
        .flat_map(|ahead| {
            let times = prayer::times(
                today + ahead,
                place,
                &settings.method,
                settings.asr == "hanafi",
                settings.high == "midnight",
            );
            times.at.into_iter().enumerate()
        })
        .filter(|&(index, at)| index != prayer::SUNRISE && at > after)
        .min_by_key(|&(_, at)| at)
        .map(|(index, at)| {
            let name = prayer::NAMES[index];
            let mut made = ring(
                "prayer",
                name,
                at,
                name,
                format!("{name}, {}", when.zone.time(at)),
            );
            made.sound = settings.notice == "sound";
            (at, made)
        })
}

fn meetings(after: i64, pad: &Pad, when: &When) -> Option<(i64, Ring)> {
    pad.meetings
        .iter()
        .filter(|_| when.allowed.timers)
        .filter_map(|(id, meeting)| meeting.ends().map(|at| (at, id, meeting)))
        .filter(|&(at, ..)| at > after)
        .min_by_key(|&(at, ..)| at)
        .map(|(at, id, meeting)| {
            let title = if meeting.name.is_empty() {
                "Meeting"
            } else {
                &meeting.name
            };
            let mut made = ring("meeting", id, at, title, "The meeting time is up");
            made.sound = true;
            (at, made)
        })
}

fn water(after: i64, pad: &Pad, when: &When) -> Option<(i64, Ring)> {
    let water = &pad.water;
    if !when.allowed.habits || water.remind == 0 {
        return None;
    }
    let zone = when.zone;
    let every = water.remind * MINUTE;
    let morning = |day| zone.instant(day, MORNING);
    let wanted = (water.drank.max(morning(zone.day(after))) + every).max(after + 1);
    let day = zone.day(wanted);
    let enough = water.drunk.get(&day).copied().unwrap_or_default() >= water.goal;
    let at = if enough || zone.minute(wanted) >= NIGHT {
        morning(day + 1) + every
    } else {
        wanted
    };
    let mut made = ring("water", "", at, "Water", "Time to drink water");
    made.sound = water.sound;
    Some((at, made))
}

fn reminder(pad: &Pad, now: i64, when: &When) -> Option<(i64, Ring)> {
    let after = pad.rang.max(now - LATE);
    [
        prayers(after, pad, when),
        meetings(after, pad, when),
        water(after, pad, when),
    ]
    .into_iter()
    .flatten()
    .min_by_key(|(at, _)| *at)
}

pub fn due(pad: &mut Pad, now: i64, when: &When) -> Vec<News> {
    let mut news = Vec::new();
    if when.allowed.timers {
        counted(pad, &mut news, now, when.zone);
    }
    if pad.rang > now + LATE {
        pad.rang = now;
    }
    while let Some((at, ring)) = reminder(pad, now, when).filter(|(at, _)| *at <= now) {
        pad.rang = at;
        if ring.from == "water" {
            pad.water.drank = now;
        }
        news.push(News {
            kind: Kind::Notice,
            ring,
        });
    }
    news
}

pub fn alarms_at(pad: &Pad) -> Option<i64> {
    pad.alarms
        .iter()
        .map(|alarm| alarm.at)
        .chain(
            pad.snoozed
                .iter()
                .filter(|ring| ring.from == "alarm")
                .map(|ring| ring.at),
        )
        .filter(|&at| at > 0)
        .min()
}

pub fn next(pad: &Pad, now: i64, when: &When) -> i64 {
    let counted = pad
        .timers
        .iter()
        .map(|timer| timer.ends_at)
        .chain([pad.pomodoro.ends_at])
        .chain(alarms_at(pad))
        .chain(pad.snoozed.iter().map(|ring| ring.at))
        .chain(pad.ringing.iter().map(|ring| ring.at + LATE))
        .filter(|&at| at > 0 && when.allowed.timers);
    counted
        .chain(reminder(pad, now, when).map(|(at, _)| at))
        .chain([when.zone.instant(when.zone.day(now) + 1, 0)])
        .min()
        .unwrap_or(now + LATE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::pad::state::{Alarm, Countdown, Pomodoro, Water, Weekday};
    use crate::collect::people::when::day_of;

    const TUESDAY: i64 = 1_797_930_000_000;

    fn when() -> When<'static> {
        When {
            zone: Zone::Fixed(0),
            place: None,
            allowed: Allowed {
                timers: true,
                habits: true,
                prayer: true,
            },
        }
    }

    fn titles(news: &[News]) -> Vec<(&str, Kind)> {
        news.iter()
            .map(|news| (news.ring.title.as_str(), news.kind))
            .collect()
    }

    #[test]
    fn what_is_due_rings_and_moves_on() {
        let timer = |id: &str, name: &str, ends_at| Countdown {
            id: id.to_owned(),
            name: name.to_owned(),
            millis: 60_000,
            ends_at,
            ..Countdown::default()
        };
        let alarm = |id: &str, days: Vec<Weekday>| Alarm {
            id: id.to_owned(),
            hour: 9,
            days: days.into_iter().collect(),
            at: TUESDAY,
            ..Alarm::default()
        };
        let every = vec![
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
        ];
        let mut pad = Pad {
            timers: vec![
                timer("t", "Tea", TUESDAY),
                timer("u", "", TUESDAY + 25 * MINUTE),
            ],
            alarms: vec![alarm("once", Vec::new()), alarm("daily", every)],
            ..Pad::default()
        };
        let news = due(&mut pad, TUESDAY, &when());
        assert_eq!(
            titles(&news),
            [
                ("Tea", Kind::Ringing),
                ("Alarm", Kind::Ringing),
                ("Alarm", Kind::Ringing)
            ]
        );
        assert!(!pad.timers[0].running() && pad.timers[1].running());
        assert_eq!(pad.alarms[0].at, 0);
        assert_eq!(pad.alarms[1].at, TUESDAY + 24 * 60 * MINUTE);
        assert_eq!(next(&pad, TUESDAY, &when()), TUESDAY + LATE);
        assert!(due(&mut pad, TUESDAY, &when()).is_empty());
        let silenced = due(&mut pad, TUESDAY + LATE, &when());
        assert!(silenced.iter().all(|news| news.kind == Kind::Missed));
        assert!(pad.ringing.is_empty());
    }

    #[test]
    fn an_alarm_from_hours_ago_is_missed_not_rung() {
        let mut pad = Pad {
            alarms: vec![Alarm {
                id: "a".to_owned(),
                hour: 7,
                at: TUESDAY - 120 * MINUTE,
                ..Alarm::default()
            }],
            ..Pad::default()
        };
        let news = due(&mut pad, TUESDAY, &when());
        assert_eq!(titles(&news), [("Alarm", Kind::Missed)]);
        assert_eq!(news[0].ring.text, "Missed at 07:00");
        assert!(pad.ringing.is_empty());
        assert_eq!(pad.missed.len(), 1);
    }

    #[test]
    fn a_finished_focus_is_kept_and_the_break_is_said() {
        let mut pad = Pad {
            pomodoro: Pomodoro {
                sequence: "10, 2".to_owned(),
                ..Pomodoro::default()
            },
            ..Pad::default()
        };
        pad.pomodoro.start(TUESDAY);
        let news = due(&mut pad, TUESDAY + 10 * MINUTE, &when());
        assert_eq!(news[0].ring.text, "Short break now");
        assert_eq!(pad.focus.values().sum::<i64>(), 10);
        assert_eq!(pad.pomodoro.phase, Phase::Break);
    }

    #[test]
    fn focus_slept_through_is_not_counted() {
        let mut pad = Pad::default();
        pad.pomodoro.start(TUESDAY);
        due(&mut pad, TUESDAY + 8 * 60 * MINUTE, &when());
        assert!(pad.focus.is_empty());
    }

    #[test]
    fn a_notice_from_a_clock_that_was_far_ahead_does_not_silence_the_next_ones() {
        let mut pad = Pad {
            water: Water {
                remind: 60,
                ..Water::default()
            },
            rang: TUESDAY + 400 * 24 * 60 * MINUTE,
            ..Pad::default()
        };
        let news = due(&mut pad, TUESDAY + 60 * MINUTE, &when());
        assert!(news.is_empty());
        let news = due(&mut pad, TUESDAY + 61 * MINUTE, &when());
        assert_eq!(titles(&news), [("Water", Kind::Notice)]);
    }

    #[test]
    fn an_alarm_keeps_its_time_of_day_in_another_time_zone() {
        let mut pad = Pad {
            alarms: vec![Alarm {
                id: "a".to_owned(),
                hour: 11,
                at: TUESDAY + 120 * MINUTE,
                ..Alarm::default()
            }],
            ..Pad::default()
        };
        let mut moved = when();
        moved.zone = Zone::Fixed(60);
        assert!(due(&mut pad, TUESDAY, &moved).is_empty());
        assert_eq!(pad.alarms[0].at, TUESDAY + 60 * MINUTE);
    }

    #[test]
    fn water_reminds_during_the_day_and_stops_at_the_goal() {
        let mut pad = Pad {
            water: Water {
                remind: 60,
                ..Water::default()
            },
            ..Pad::default()
        };
        let ten = TUESDAY + 60 * MINUTE;
        let news = due(&mut pad, ten, &when());
        assert_eq!(titles(&news), [("Water", Kind::Notice)]);
        assert_eq!(pad.water.drank, ten);
        pad.water.drunk.insert(day_of("2026-12-22").unwrap(), 9_000);
        assert!(due(&mut pad, ten + 120 * MINUTE, &when()).is_empty());
    }

    #[test]
    fn a_switched_off_feature_rings_nothing() {
        let mut pad = Pad {
            timers: vec![Countdown {
                ends_at: TUESDAY,
                ..Countdown::default()
            }],
            water: Water {
                remind: 60,
                ..Water::default()
            },
            ..Pad::default()
        };
        let mut off = when();
        off.allowed = Allowed {
            timers: false,
            habits: false,
            prayer: false,
        };
        assert!(due(&mut pad, TUESDAY + 90 * MINUTE, &off).is_empty());
    }
}
