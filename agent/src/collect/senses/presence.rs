use crate::config;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const LINGER: u64 = 20_000;
const BREAK: u64 = 180_000;
const SAVED: u64 = 300_000;
const KEPT: usize = 60;

#[derive(Debug, Default)]
pub struct Presence {
    seen: Option<u64>,
    sat: Option<u64>,
    began: Option<u64>,
    away: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    pub here: Option<bool>,
    pub gone: u64,
    pub seated: u64,
}

impl Presence {
    pub fn step(&mut self, now: u64, camera: Option<bool>, used: u64) -> Found {
        self.began.get_or_insert(now);
        if camera == Some(true) {
            self.seen = Some(now);
        }
        let last = self.seen.map_or(used, |seen| seen.max(used));
        let gone = now.saturating_sub(last);
        let here = if gone < LINGER {
            Some(true)
        } else {
            (camera.is_some() || self.away).then_some(false)
        };
        self.away = here == Some(false);
        if gone >= BREAK {
            self.sat = None;
        } else if here == Some(true) {
            self.sat.get_or_insert(now);
        }
        Found {
            here,
            gone: gone.min(now.saturating_sub(self.began.unwrap_or(now))) / 1_000,
            seated: self.sat.map_or(0, |sat| now.saturating_sub(sat) / 1_000),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub seconds: u64,
    pub stands: u32,
}

#[derive(Debug, Default)]
pub struct Desk {
    since: Option<(u32, u64)>,
    pub days: BTreeMap<u32, Day>,
}

impl Desk {
    pub fn open(path: &Path) -> Self {
        let days = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                crate::log::write(&format!("The desk time is unreadable: {error}"));
                BTreeMap::new()
            }),
            Err(_) => BTreeMap::new(),
        };
        Self { since: None, days }
    }

    pub fn sit(&mut self, day: u32, now: u64) {
        self.since.get_or_insert((day, now));
    }

    fn bank(&mut self, now: u64) {
        if let Some((day, since)) = self.since {
            self.days.entry(day).or_default().seconds += now.saturating_sub(since) / 1_000;
        }
    }

    fn save(&mut self, path: &Path) -> Result<(), String> {
        while self.days.len() > KEPT {
            self.days.pop_first();
        }
        config::write(
            path,
            &serde_json::to_vec(&self.days).map_err(|error| error.to_string())?,
        )
        .map_err(|error| format!("The desk time was not saved: {error}"))
    }

    pub fn keep(&mut self, day: u32, now: u64, path: &Path) -> Result<(), String> {
        if self
            .since
            .is_none_or(|(_, since)| now.saturating_sub(since) < SAVED)
        {
            return Ok(());
        }
        self.bank(now);
        self.since = Some((day, now));
        self.save(path)
    }

    pub fn stand(&mut self, now: u64, path: &Path) -> Result<(), String> {
        self.bank(now);
        let Some((day, _)) = self.since.take() else {
            return Ok(());
        };
        self.days.entry(day).or_default().stands += 1;
        self.save(path)
    }

    pub fn counted(&self, now: u64) -> BTreeMap<u32, Day> {
        let mut days = self.days.clone();
        if let Some((day, since)) = self.since {
            days.entry(day).or_default().seconds += now.saturating_sub(since) / 1_000;
        }
        days
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: u64 = 60_000;
    const START: u64 = 100 * MINUTE;

    #[test]
    fn a_face_keeps_you_here_while_the_mouse_rests() {
        let mut presence = Presence::default();
        let mut found = Found::default();
        for minute in 0..30 {
            found = presence.step(START + minute * MINUTE, Some(true), START);
        }
        assert_eq!(found.here, Some(true));
        assert_eq!(found.seated, 29 * 60);
        let left = START + 29 * MINUTE;
        assert_eq!(
            presence.step(left + 10_000, Some(false), START).here,
            Some(true)
        );
        let away = presence.step(left + 2 * MINUTE, Some(false), START);
        assert_eq!((away.here, away.gone), (Some(false), 120));
        assert_eq!(away.seated, 31 * 60);
        assert_eq!(
            presence.step(left + 4 * MINUTE, Some(false), START).seated,
            0
        );
        let back = presence.step(left + 5 * MINUTE, Some(true), START);
        assert_eq!((back.here, back.seated), (Some(true), 0));
    }

    #[test]
    fn without_a_camera_nobody_is_ever_called_away() {
        let mut presence = Presence::default();
        assert_eq!(presence.step(START, None, START - 3_000).here, Some(true));
        let quiet = presence.step(START + 60 * MINUTE, None, START);
        assert_eq!(quiet.here, None);
    }

    #[test]
    fn you_stay_away_while_the_camera_cannot_tell() {
        let mut presence = Presence::default();
        presence.step(START, Some(true), START);
        let left = presence.step(START + 5 * MINUTE, Some(false), START);
        assert_eq!((left.here, left.gone), (Some(false), 300));
        let blind = presence.step(START + 6 * MINUTE, None, START);
        assert_eq!((blind.here, blind.gone), (Some(false), 360));
        let used = START + 7 * MINUTE;
        assert_eq!(presence.step(used, None, used).here, Some(true));
        assert_eq!(presence.step(used + MINUTE, None, used).here, None);
    }

    #[test]
    fn a_touch_newer_than_the_clock_reading_is_no_absence() {
        let mut presence = Presence::default();
        presence.step(START, Some(true), START);
        let found = presence.step(START + 60 * MINUTE, Some(false), START + 60 * MINUTE + 5);
        assert_eq!((found.here, found.gone), (Some(true), 0));
    }

    #[test]
    fn time_before_slate_started_does_not_count_as_away() {
        let mut presence = Presence::default();
        let found = presence.step(START, Some(false), 0);
        assert_eq!((found.here, found.gone), (Some(false), 0));
        assert_eq!(presence.step(START + MINUTE, Some(false), 0).gone, 60);
    }

    #[test]
    fn desk_time_adds_up_by_day_and_is_kept() {
        let folder = std::env::temp_dir().join(format!("slate-desk-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("desk.json");
        let mut desk = Desk::open(&path);
        desk.sit(20_261_223, START);
        desk.sit(20_261_223, START + MINUTE);
        assert_eq!(desk.counted(START + 2 * MINUTE)[&20_261_223].seconds, 120);
        desk.keep(20_261_223, START + 2 * MINUTE, &path).unwrap();
        assert!(Desk::open(&path).days.is_empty());
        desk.keep(20_261_223, START + 6 * MINUTE, &path).unwrap();
        assert_eq!(Desk::open(&path).days[&20_261_223].seconds, 360);
        desk.stand(START + 10 * MINUTE, &path).unwrap();
        desk.stand(START + 11 * MINUTE, &path).unwrap();
        let kept = Desk::open(&path);
        assert_eq!(
            kept.days[&20_261_223],
            Day {
                seconds: 600,
                stands: 1
            }
        );
        fs::remove_dir_all(folder).unwrap();
    }
}
