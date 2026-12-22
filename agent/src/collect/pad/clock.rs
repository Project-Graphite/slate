use crate::collect::people::when::{DAY, civil, days, weekday};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

pub const MINUTE: i64 = 60_000;
pub const DAY_MS: i64 = DAY * 1_000;

#[derive(Clone, Copy)]
pub enum Zone {
    Local,
    #[cfg(test)]
    Fixed(i64),
}

impl Zone {
    fn offset(self, at: i64) -> i64 {
        match self {
            Self::Local => local_offset(at),
            #[cfg(test)]
            Self::Fixed(minutes) => minutes * MINUTE,
        }
    }

    pub fn day(self, at: i64) -> i64 {
        (at + self.offset(at)).div_euclid(DAY_MS)
    }

    pub fn minute(self, at: i64) -> i64 {
        (at + self.offset(at)).rem_euclid(DAY_MS) / MINUTE
    }

    pub fn instant(self, day: i64, minute: i64) -> i64 {
        let wall = day * DAY_MS + minute * MINUTE;
        wall - self.offset(wall - self.offset(wall))
    }

    pub fn time(self, at: i64) -> String {
        let minute = self.minute(at);
        format!("{:02}:{:02}", minute / 60, minute % 60)
    }
}

pub fn monday_first(day: i64) -> u8 {
    weekday(day) as u8
}

fn local_offset(at: i64) -> i64 {
    let second = at.div_euclid(1_000);
    let (year, month, day) = civil(second.div_euclid(DAY));
    let within = second.rem_euclid(DAY);
    let utc = SYSTEMTIME {
        wYear: year as u16,
        wMonth: month as u16,
        wDay: day as u16,
        wHour: (within / 3600) as u16,
        wMinute: (within / 60 % 60) as u16,
        wSecond: (within % 60) as u16,
        ..Default::default()
    };
    let mut local = SYSTEMTIME::default();
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &utc, &mut local) }.is_err() {
        return 0;
    }
    let seen = days(local.wYear.into(), local.wMonth.into(), local.wDay.into()) * DAY
        + i64::from(local.wHour) * 3600
        + i64::from(local.wMinute) * 60
        + i64::from(local.wSecond);
    (seen - second) * 1_000
}
