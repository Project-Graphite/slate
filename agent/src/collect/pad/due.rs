use super::clock::{MINUTE, Zone};
use super::prayer::{self, Place};
use super::state::{LATE, Pad, Ring};

const MISSED_KEPT: usize = 20;

#[derive(Clone, Copy)]
pub struct Allowed {
    pub timers: bool,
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
    let minutes = pad.pomodoro.length() / MINUTE;
    while pad.pomodoro.ends_at > 0 && pad.pomodoro.ends_at <= now {
        let due = pad.pomodoro.ends_at;
        pad.pomodoro.next(due);
        ended = Some(due);
    }
    if let Some(due) = ended {
        let text = if pad.pomodoro.running() {
            format!("{} now", pad.pomodoro.phase.title())
        } else if pad.pomodoro.breaks == Some(false) {
            format!("Your {minutes} minutes are over")
        } else {
            "All rounds are done".to_owned()
        };
        let mut made = ring("pomodoro", "", now, "Focus", text);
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

fn prayers(now: i64, pad: &Pad, when: &When) -> Option<(i64, Ring)> {
    let after = pad.rang.max(now - LATE);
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

pub fn due(pad: &mut Pad, now: i64, when: &When) -> Vec<News> {
    let mut news = Vec::new();
    if when.allowed.timers {
        counted(pad, &mut news, now, when.zone);
    }
    if pad.rang > now + LATE {
        pad.rang = now;
    }
    while let Some((at, ring)) = prayers(now, pad, when).filter(|(at, _)| *at <= now) {
        pad.rang = at;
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
        .chain(prayers(now, pad, when).map(|(at, _)| at))
        .chain([when.zone.instant(when.zone.day(now) + 1, 0)])
        .min()
        .unwrap_or(now + LATE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::pad::state::{Alarm, Countdown, Phase, Pomodoro, Praying, Weekday};

    const TUESDAY: i64 = 1_797_930_000_000;

    fn when() -> When<'static> {
        When {
            zone: Zone::Fixed(0),
            place: None,
            allowed: Allowed {
                timers: true,
                prayer: true,
            },
        }
    }

    fn cairo() -> Place {
        prayer::place_of("30.04, 31.24, Cairo").unwrap()
    }

    fn told() -> Praying {
        Praying {
            notice: "quiet".to_owned(),
            ..Praying::default()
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
    fn a_finished_focus_says_the_break() {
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
        assert_eq!(pad.pomodoro.phase, Phase::Break);
    }

    #[test]
    fn a_focus_without_breaks_says_how_long_it_was_and_an_open_one_never_rings() {
        let mut pad = Pad::default();
        pad.pomodoro.breaks = Some(false);
        pad.pomodoro.work = 90;
        pad.pomodoro.start(TUESDAY);
        let news = due(&mut pad, TUESDAY + 90 * MINUTE, &when());
        assert_eq!(news[0].ring.text, "Your 90 minutes are over");
        assert!(pad.pomodoro.idle());
        pad.ringing.clear();
        pad.pomodoro.work = 0;
        pad.pomodoro.start(TUESDAY);
        assert!(due(&mut pad, TUESDAY + 600 * MINUTE, &when()).is_empty());
        assert!(pad.pomodoro.running());
    }

    #[test]
    fn a_notice_from_a_clock_that_was_far_ahead_does_not_silence_the_next_ones() {
        let mut pad = Pad {
            prayer: told(),
            rang: TUESDAY + 400 * 24 * 60 * MINUTE,
            ..Pad::default()
        };
        let cairo = cairo();
        let there = When {
            place: Some(&cairo),
            ..when()
        };
        let news = due(&mut pad, TUESDAY, &there);
        assert!(news.is_empty());
        let news = due(&mut pad, TUESDAY + 60 * MINUTE, &there);
        assert_eq!(titles(&news), [("Dhuhr", Kind::Notice)]);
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
    fn a_switched_off_feature_rings_nothing() {
        let mut pad = Pad {
            timers: vec![Countdown {
                ends_at: TUESDAY,
                ..Countdown::default()
            }],
            prayer: told(),
            ..Pad::default()
        };
        let cairo = cairo();
        let off = When {
            place: Some(&cairo),
            allowed: Allowed {
                timers: false,
                prayer: false,
            },
            ..when()
        };
        assert!(due(&mut pad, TUESDAY + 60 * MINUTE, &off).is_empty());
    }
}
