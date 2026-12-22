use serde::Serialize;
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_IMEASURE, LOCALE_SISO3166CTRYNAME,
    LOCALE_SSHORTTIME, U_ZERO_ERROR, ucal_getTimeZoneIDForWindowsID,
};
use windows::Win32::System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, GetDynamicTimeZoneInformation};
use windows::core::{PCSTR, PCWSTR};

#[derive(Serialize)]
pub struct Region {
    zone: Option<String>,
    country: String,
    hours: &'static str,
    week: &'static str,
    measure: &'static str,
}

pub fn read() -> Region {
    let country = info(LOCALE_SISO3166CTRYNAME);
    Region::of(
        zone(&country),
        country,
        &info(LOCALE_SSHORTTIME),
        &info(LOCALE_IFIRSTDAYOFWEEK),
        &info(LOCALE_IMEASURE),
    )
}

impl Region {
    fn of(zone: Option<String>, country: String, time: &str, first: &str, measure: &str) -> Region {
        Region {
            zone,
            country,
            hours: if time.contains('H') { "h23" } else { "h12" },
            week: ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
                [first.parse::<usize>().unwrap_or(0) % 7],
            measure: if measure == "1" { "ussystem" } else { "metric" },
        }
    }
}

fn info(what: u32) -> String {
    let mut text = [0u16; 85];
    let length = unsafe { GetLocaleInfoEx(PCWSTR::null(), what, Some(&mut text)) };
    String::from_utf16_lossy(&text[..(length.max(1) - 1) as usize])
}

fn zone(country: &str) -> Option<String> {
    let mut windows = DYNAMIC_TIME_ZONE_INFORMATION::default();
    unsafe { GetDynamicTimeZoneInformation(&mut windows) };
    let region = format!("{country}\0");
    let mut id = [0u16; 128];
    let mut status = U_ZERO_ERROR;
    let length = unsafe {
        ucal_getTimeZoneIDForWindowsID(
            windows.TimeZoneKeyName.as_ptr(),
            -1,
            PCSTR(region.as_ptr()),
            id.as_mut_ptr(),
            id.len() as i32,
            &mut status,
        )
    };
    (status.0 <= 0 && length > 0).then(|| String::from_utf16_lossy(&id[..length as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_windows_says_becomes_what_the_device_reads() {
        let british = Region::of(None, "GB".into(), "HH:mm", "0", "0");
        assert_eq!(
            (british.hours, british.week, british.measure),
            ("h23", "mon", "metric")
        );
        let american = Region::of(None, "US".into(), "h:mm tt", "6", "1");
        assert_eq!(
            (american.hours, american.week, american.measure),
            ("h12", "sun", "ussystem")
        );
    }

    #[test]
    fn this_pc_has_a_zone_and_a_country() {
        let here = read();
        assert!(
            here.zone
                .is_some_and(|zone| zone.contains('/') || zone == "Etc/UTC")
        );
        assert_eq!(here.country.len(), 2);
    }
}
