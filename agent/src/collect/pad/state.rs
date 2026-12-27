use super::clock::{MINUTE, Zone, monday_first};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const LATE: i64 = 10 * MINUTE;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    pub act: String,
    pub with: serde_json::Map<String, Value>,
    pub wait: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Countdown {
    pub id: String,
    pub name: String,
    pub millis: i64,
    pub ends_at: i64,
    pub left: i64,
    pub sound: bool,
    pub then: Value,
    pub run: Vec<Run>,
}

impl Default for Countdown {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            millis: 25 * MINUTE,
            ends_at: 0,
            left: 0,
            sound: true,
            then: Value::Null,
            run: Vec::new(),
        }
    }
}

impl Countdown {
    pub fn running(&self) -> bool {
        self.ends_at > 0
    }

    pub fn remaining(&self, now: i64) -> i64 {
        if self.running() {
            (self.ends_at - now).max(0)
        } else if self.left > 0 {
            self.left
        } else {
            self.millis
        }
    }

    pub fn start(&mut self, now: i64) {
        self.ends_at = now + self.remaining(now);
        self.left = 0;
    }

    pub fn pause(&mut self, now: i64) {
        if self.running() {
            self.left = self.remaining(now);
            self.ends_at = 0;
        }
    }

    pub fn reset(&mut self) {
        self.ends_at = 0;
        self.left = 0;
    }

    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            "Timer"
        } else {
            &self.name
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Phase {
    #[default]
    Work,
    Break,
    Rest,
}

impl Phase {
    pub fn title(self) -> &'static str {
        match self {
            Self::Work => "Focus",
            Self::Break => "Short break",
            Self::Rest => "Long break",
        }
    }
}

pub fn steps(sequence: &str) -> Vec<(Phase, i64)> {
    sequence
        .split([',', ';'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .enumerate()
        .map(|(index, part)| step(index, &part.to_lowercase()))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

fn step(index: usize, part: &str) -> Option<(Phase, i64)> {
    let digits = part.find(|c: char| c.is_ascii_digit())?;
    let (before, rest) = part.split_at(digits);
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (number, mut after) = rest.split_at(end);
    let minutes = number
        .parse()
        .ok()
        .filter(|minutes| number.len() <= 3 && (1..=600).contains(minutes))?;
    after = after.trim_start();
    for unit in ["minutes", "min", "m"] {
        if let Some(left) = after.strip_prefix(unit) {
            after = left.trim_start();
            break;
        }
    }
    let phase = |word: &str| match word {
        "focus" | "work" => Some(Phase::Work),
        "break" | "short break" => Some(Phase::Break),
        "long" | "long break" => Some(Phase::Rest),
        _ => None,
    };
    let (before, after) = (before.trim(), after.trim());
    let word = if before.is_empty() { after } else { before };
    if (!before.is_empty() && phase(before).is_none())
        || (!after.is_empty() && phase(after).is_none())
    {
        return None;
    }
    let found = phase(word).unwrap_or(if index % 2 == 1 {
        Phase::Break
    } else {
        Phase::Work
    });
    Some((found, minutes))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Pomodoro {
    pub work: i64,
    pub pause: i64,
    pub rest: i64,
    pub rounds: i64,
    pub phase: Phase,
    pub round: i64,
    pub sequence: String,
    pub step: usize,
    pub ends_at: i64,
    pub since: i64,
    pub left: i64,
    pub breaks: Option<bool>,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self {
            work: 25,
            pause: 5,
            rest: 15,
            rounds: 4,
            phase: Phase::Work,
            round: 1,
            sequence: String::new(),
            step: 0,
            ends_at: 0,
            since: 0,
            left: 0,
            breaks: None,
        }
    }
}

impl Pomodoro {
    pub fn running(&self) -> bool {
        self.ends_at > 0 || self.since > 0
    }

    pub fn idle(&self) -> bool {
        !self.running() && self.left == 0
    }

    pub fn quiet(&self) -> bool {
        self.running() && self.phase == Phase::Work
    }

    pub fn open(&self) -> bool {
        self.length() == 0
    }

    fn plan(&self) -> Vec<(Phase, i64)> {
        if self.breaks == Some(false) {
            return Vec::new();
        }
        steps(&self.sequence)
    }

    pub fn length(&self) -> i64 {
        MINUTE
            * self.plan().get(self.step).map_or(
                match self.phase {
                    Phase::Work => self.work,
                    Phase::Break => self.pause,
                    Phase::Rest => self.rest,
                },
                |step| step.1,
            )
    }

    pub fn remaining(&self, now: i64) -> i64 {
        if self.running() {
            (self.ends_at - now).max(0)
        } else if self.left > 0 {
            self.left
        } else {
            self.length()
        }
    }

    pub fn passed(&self, now: i64) -> i64 {
        if !self.open() {
            self.length() - self.remaining(now)
        } else if self.running() {
            now - self.since
        } else {
            self.left
        }
    }

    pub fn start(&mut self, now: i64) {
        if self.open() {
            self.since = now - self.left;
        } else {
            self.ends_at = now + self.remaining(now);
        }
        self.left = 0;
    }

    pub fn halt(&mut self, now: i64) {
        if self.running() {
            self.left = if self.open() {
                self.passed(now).max(1)
            } else {
                self.remaining(now)
            };
            self.ends_at = 0;
            self.since = 0;
        }
    }

    pub fn reset(&mut self) {
        self.phase = self.plan().first().map_or(Phase::Work, |step| step.0);
        self.round = 1;
        self.step = 0;
        self.ends_at = 0;
        self.since = 0;
        self.left = 0;
    }

    fn enter(&mut self, phase: Phase, from: i64) {
        self.phase = phase;
        self.ends_at = 0;
        self.since = 0;
        self.left = 0;
        self.start(from);
    }

    pub fn next(&mut self, from: i64) {
        let plan = self.plan();
        if !plan.is_empty() {
            let Some(&(phase, _)) = plan.get(self.step + 1) else {
                return self.reset();
            };
            self.step += 1;
            self.round += i64::from(phase == Phase::Work);
            return self.enter(phase, from);
        }
        match self.phase {
            Phase::Work if self.breaks == Some(false) => self.reset(),
            Phase::Work => self.enter(
                if self.round >= self.rounds {
                    Phase::Rest
                } else {
                    Phase::Break
                },
                from,
            ),
            Phase::Break => {
                self.round += 1;
                self.enter(Phase::Work, from);
            }
            Phase::Rest => self.reset(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopwatch {
    pub since: i64,
    pub before: i64,
    pub laps: Vec<i64>,
}

impl Stopwatch {
    pub fn running(&self) -> bool {
        self.since > 0
    }

    pub fn total(&self, now: i64) -> i64 {
        self.before + if self.running() { now - self.since } else { 0 }
    }

    pub fn toggle(&mut self, now: i64) {
        if self.running() {
            self.before = self.total(now);
            self.since = 0;
        } else {
            self.since = now;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alarm {
    pub id: String,
    pub hour: i64,
    pub minute: i64,
    pub days: BTreeSet<Weekday>,
    pub name: String,
    pub at: i64,
}

impl Default for Alarm {
    fn default() -> Self {
        Self {
            id: String::new(),
            hour: 7,
            minute: 0,
            days: BTreeSet::new(),
            name: String::new(),
            at: 0,
        }
    }
}

impl Alarm {
    pub fn after(&self, now: i64, zone: Zone) -> i64 {
        let today = zone.day(now);
        (0..=7)
            .map(|ahead| today + ahead)
            .filter(|&day| {
                self.days.is_empty()
                    || self
                        .days
                        .iter()
                        .any(|&chosen| chosen as u8 == monday_first(day))
            })
            .map(|day| zone.instant(day, self.hour * 60 + self.minute))
            .find(|&at| at > now)
            .unwrap_or_default()
    }

    pub fn time(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Until {
    pub id: String,
    pub name: String,
    pub day: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub id: String,
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub id: String,
    pub name: String,
    pub text: String,
    pub checklist: bool,
    pub items: Vec<Item>,
    pub daily: bool,
    pub day: i64,
}

impl Note {
    pub fn turn(&mut self, today: i64) {
        if self.daily && self.day != today {
            self.items.iter_mut().for_each(|item| item.done = false);
            self.day = today;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Praying {
    pub method: String,
    pub asr: String,
    pub high: String,
    pub notice: String,
    pub place: String,
}

impl Default for Praying {
    fn default() -> Self {
        Self {
            method: "mwl".to_owned(),
            asr: "standard".to_owned(),
            high: "angle".to_owned(),
            notice: "off".to_owned(),
            place: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ring {
    pub id: String,
    pub from: String,
    pub of: String,
    pub title: String,
    pub text: String,
    pub at: i64,
    pub sound: bool,
    pub insists: bool,
    pub then: Value,
    pub run: Vec<Run>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Music {
    pub title: String,
    pub act: String,
    #[serde(default)]
    pub with: serde_json::Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quiet {
    pub discord: bool,
    pub music: Option<Music>,
    pub on: bool,
    pub deafened: bool,
    pub started: Option<String>,
    pub waited: Vec<String>,
    pub why: BTreeMap<String, String>,
}

impl Default for Quiet {
    fn default() -> Self {
        Self {
            discord: true,
            music: None,
            on: false,
            deafened: false,
            started: None,
            waited: Vec::new(),
            why: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Pad {
    pub book: String,
    pub timers: Vec<Countdown>,
    pub pomodoro: Pomodoro,
    pub quiet: Quiet,
    pub stopwatch: Stopwatch,
    pub alarms: Vec<Alarm>,
    pub wake: bool,
    pub dates: Vec<Until>,
    pub notes: Vec<Note>,
    pub prayer: Praying,
    pub chosen: BTreeSet<String>,
    pub on: Vec<Value>,
    pub rang: i64,
    pub ringing: Vec<Ring>,
    pub snoozed: Vec<Ring>,
    pub missed: Vec<Ring>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::people::when::day_of;

    pub const TUESDAY: i64 = 1_797_930_000_000;

    fn at(day: &str, hour: i64, minute: i64) -> i64 {
        Zone::Fixed(0).instant(day_of(day).unwrap(), hour * 60 + minute)
    }

    #[test]
    fn an_alarm_rings_at_the_next_fitting_time() {
        assert_eq!(TUESDAY, at("2026-12-22", 9, 0));
        let alarm = |hour, minute, days: &[Weekday]| {
            Alarm {
                hour,
                minute,
                days: days.iter().copied().collect(),
                ..Alarm::default()
            }
            .after(TUESDAY, Zone::Fixed(0))
        };
        assert_eq!(alarm(7, 0, &[]), at("2026-12-23", 7, 0));
        assert_eq!(alarm(9, 30, &[]), at("2026-12-22", 9, 30));
        assert_eq!(alarm(7, 0, &[Weekday::Friday]), at("2026-12-25", 7, 0));
        assert_eq!(alarm(9, 0, &[Weekday::Tuesday]), at("2026-12-29", 9, 0));
    }

    #[test]
    fn a_timer_keeps_what_is_left_when_paused() {
        let mut timer = Countdown {
            millis: 60_000,
            ..Countdown::default()
        };
        timer.start(1_000);
        timer.pause(21_000);
        assert_eq!(timer.remaining(90_000), 40_000);
        timer.start(90_000);
        assert_eq!(timer.ends_at, 130_000);
        timer.reset();
        assert_eq!(timer.remaining(0), 60_000);
    }

    #[test]
    fn pomodoro_takes_its_own_breaks_and_ends() {
        let mut session = Pomodoro {
            rounds: 2,
            ..Pomodoro::default()
        };
        session.start(1);
        let mut seen = vec![(session.phase, session.round)];
        while session.running() {
            session.next(session.ends_at);
            seen.push((session.phase, session.round));
        }
        assert_eq!(
            seen,
            [
                (Phase::Work, 1),
                (Phase::Break, 1),
                (Phase::Work, 2),
                (Phase::Rest, 2),
                (Phase::Work, 1)
            ]
        );
    }

    #[test]
    fn a_focus_without_breaks_ends_after_its_time_and_one_with_an_open_end_counts_up() {
        let mut session = Pomodoro {
            work: 50,
            sequence: "10, 2".to_owned(),
            breaks: Some(false),
            ..Pomodoro::default()
        };
        session.start(1_000);
        assert!(session.quiet());
        assert_eq!(session.ends_at, 1_000 + 50 * MINUTE);
        assert_eq!(session.passed(1_000 + 20 * MINUTE), 20 * MINUTE);
        session.next(session.ends_at);
        assert!(session.idle());
        session.work = 0;
        session.start(5_000);
        assert!(session.quiet() && session.ends_at == 0);
        session.halt(65_000);
        assert!(!session.quiet() && !session.idle());
        assert_eq!(session.passed(900_000), MINUTE);
        session.start(900_000);
        assert_eq!(session.passed(960_000), 2 * MINUTE);
        session.reset();
        assert!(session.idle());
    }

    #[test]
    fn own_sequences_are_read_or_refused_whole() {
        assert_eq!(
            steps("25 focus, 5 break, 25, 15 long"),
            [
                (Phase::Work, 25),
                (Phase::Break, 5),
                (Phase::Work, 25),
                (Phase::Rest, 15)
            ]
        );
        assert_eq!(steps("Focus 50 min"), [(Phase::Work, 50)]);
        assert!(steps("25, soon").is_empty());
        assert!(steps("25 cats").is_empty());
        assert!(steps("900").is_empty());
    }

    #[test]
    fn the_stopwatch_adds_its_runs() {
        let mut watch = Stopwatch::default();
        watch.toggle(1_000);
        watch.toggle(3_000);
        watch.toggle(10_000);
        assert_eq!(watch.total(10_500), 2_500);
    }

    #[test]
    fn a_daily_checklist_clears_on_a_new_day() {
        let mut note = Note {
            items: vec![Item {
                done: true,
                ..Item::default()
            }],
            daily: true,
            day: 5,
            ..Note::default()
        };
        note.turn(5);
        assert!(note.items[0].done);
        note.turn(6);
        assert!(!note.items[0].done);
    }
}
