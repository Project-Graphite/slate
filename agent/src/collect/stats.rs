use super::pdh::{FIRST_SAMPLE, STALE};
use super::sensors::{cards::Cards, cpu};
use crate::config::Config;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW,
    GetDriveTypeW, GetLogicalDrives, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_LONG, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
    PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{
    GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{HSTRING, w};

const DRIVE_FIXED: u32 = 3;
const HARDWARE_INTERFACE: u8 = 1;

struct Clock {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Clock {
    fn open() -> Option<Self> {
        let mut clock = Self {
            query: PDH_HQUERY::default(),
            counter: PDH_HCOUNTER::default(),
        };
        unsafe {
            (PdhOpenQueryW(None, 0, &mut clock.query) == 0
                && PdhAddEnglishCounterW(
                    clock.query,
                    w!(r"\Processor Information(_Total)\Actual Frequency"),
                    0,
                    &mut clock.counter,
                ) == 0)
                .then_some(clock)
        }
    }

    fn read(&self) -> Option<u32> {
        let mut value = PDH_FMT_COUNTERVALUE::default();
        unsafe {
            (PdhCollectQueryData(self.query) == 0
                && PdhGetFormattedCounterValue(self.counter, PDH_FMT_LONG, None, &mut value) == 0)
                .then_some(value.Anonymous.longValue as u32)
                .filter(|mhz| *mhz > 0)
        }
    }
}

pub struct Meter {
    cards: Cards,
    config: Option<Arc<Config>>,
    clock: Option<Clock>,
    cpu: Option<(u64, u64)>,
    at: Option<Instant>,
    net: Option<(Instant, Traffic)>,
    disks: HashMap<String, DISK_PERFORMANCE>,
}

impl Meter {
    pub fn new(config: Option<Arc<Config>>) -> Self {
        Self {
            cards: Cards::first(),
            config,
            clock: Clock::open(),
            cpu: None,
            at: None,
            net: None,
            disks: HashMap::new(),
        }
    }

    pub fn read(&mut self) -> Value {
        if self.at.is_none_or(|at| at.elapsed() > STALE) {
            self.processor();
            self.disks();
            self.network();
            self.clock.as_ref().and_then(Clock::read);
            std::thread::sleep(FIRST_SAMPLE);
        }
        self.at = Some(Instant::now());
        let memory = unsafe {
            let mut memory = MEMORYSTATUSEX {
                dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            GlobalMemoryStatusEx(&mut memory).ok().map(|()| memory)
        };
        let (down, up) = self.network();
        let gpus = self.cards.read();
        let heat = cpu::read(self.config.as_ref());
        json!({
            "cpu": self.processor(),
            "cpuMhz": self.clock.as_ref().and_then(Clock::read),
            "used": memory.map(|memory| gigabytes(memory.ullTotalPhys - memory.ullAvailPhys)),
            "total": memory.map(|memory| gigabytes(memory.ullTotalPhys)),
            "cpuTemp": heat.temp,
            "cpuWatts": heat.watts,
            "fan": heat.fans.iter().map(|fan| fan.rpm).max(),
            "gpu": gpus.first(),
            "down": down,
            "up": up,
            "disks": self.disks(),
            "uptime": unsafe { GetTickCount64() } / 60_000,
        })
    }

    fn processor(&mut self) -> Option<f64> {
        let (mut idle, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        let now = (ticks(idle), ticks(kernel) + ticks(user));
        let before = self.cpu.replace(now)?;
        let total = now.1.checked_sub(before.1).filter(|total| *total > 0)?;
        let busy = total.saturating_sub(now.0 - before.0);
        Some(tenth(busy as f64 * 100. / total as f64))
    }

    fn disks(&mut self) -> Vec<Value> {
        fixed_drives()
            .filter_map(|name| {
                let now = activity(&name)?;
                let before = self.disks.insert(name.clone(), now)?;
                let time = (now.QueryTime - before.QueryTime) as f64;
                let rate = |now: i64, before: i64| {
                    ((now - before) as f64 / (time / 1e7)) as u64 / 1_000 * 1_000
                };
                (time > 1e6).then(|| {
                    let idle = (now.IdleTime - before.IdleTime) as f64 / time;
                    json!({
                        "name": name,
                        "read": rate(now.BytesRead, before.BytesRead),
                        "write": rate(now.BytesWritten, before.BytesWritten),
                        "busy": tenth(((1. - idle) * 100.).clamp(0., 100.)),
                    })
                })
            })
            .collect()
    }

    fn network(&mut self) -> (Option<u64>, Option<u64>) {
        let Some(octets) = traffic() else {
            return (None, None);
        };
        let now = Instant::now();
        let since = self
            .net
            .as_ref()
            .map(|(at, before)| ((now - *at).as_secs_f64(), moved(before, &octets)));
        self.net = Some((now, octets));
        let Some((seconds, (received, sent))) = since.filter(|(seconds, _)| *seconds > 0.1) else {
            return (None, None);
        };
        let rate = |octets: u64| Some((octets as f64 / seconds) as u64 / 1_000 * 1_000);
        (rate(received), rate(sent))
    }
}

type Traffic = HashMap<u64, (u64, u64)>;

fn moved(before: &Traffic, now: &Traffic) -> (u64, u64) {
    now.iter()
        .filter_map(|(adapter, octets)| Some((octets, before.get(adapter)?)))
        .fold((0, 0), |sum, (now, before)| {
            (
                sum.0 + now.0.saturating_sub(before.0),
                sum.1 + now.1.saturating_sub(before.1),
            )
        })
}

fn traffic() -> Option<Traffic> {
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        GetIfTable2(&mut table).ok().ok()?;
        let rows =
            std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let total = rows
            .iter()
            .filter(|row| {
                row.OperStatus == IfOperStatusUp
                    && row.Type != IF_TYPE_SOFTWARE_LOOPBACK
                    && row.InterfaceAndOperStatusFlags._bitfield & HARDWARE_INTERFACE != 0
            })
            .map(|row| (row.InterfaceLuid.Value, (row.InOctets, row.OutOctets)))
            .collect();
        FreeMibTable(table.cast());
        Some(total)
    }
}

pub fn present_drives() -> impl Iterator<Item = String> {
    let present = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(move |index| present & (1 << index) != 0)
        .map(|index| format!("{}:", char::from(b'A' + index)))
}

pub fn fixed_drives() -> impl Iterator<Item = String> {
    present_drives()
        .filter(|name| unsafe { GetDriveTypeW(&HSTRING::from(format!("{name}\\"))) == DRIVE_FIXED })
}

fn activity(drive: &str) -> Option<DISK_PERFORMANCE> {
    unsafe {
        let volume = CreateFileW(
            &HSTRING::from(format!(r"\\.\{drive}")),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let mut counters = DISK_PERFORMANCE::default();
        let asked = DeviceIoControl(
            volume,
            IOCTL_DISK_PERFORMANCE,
            None,
            0,
            Some((&raw mut counters).cast()),
            size_of::<DISK_PERFORMANCE>() as u32,
            Some(&mut 0),
            None,
        );
        let _ = CloseHandle(volume);
        asked.ok().map(|()| counters)
    }
}

pub fn drives() -> Value {
    fixed_drives()
        .filter_map(|name| {
            let root = HSTRING::from(format!("{name}\\"));
            let (mut free, mut total) = (0, 0);
            unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)) }.ok()?;
            Some(json!({"name": name, "used": gigabytes(total - free).round(), "total": gigabytes(total).round()}))
        })
        .collect()
}

pub fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

pub fn gigabytes(bytes: u64) -> f64 {
    tenth(bytes as f64 / 1_073_741_824.)
}

pub fn tenth(value: f64) -> f64 {
    (value * 10.).round() / 10.
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::GetCurrentProcess;
    use windows::Win32::System::WindowsProgramming::QueryProcessCycleTime;

    #[test]
    fn this_pc_reports_sensible_numbers() {
        let mut meter = Meter::new(None);
        meter.read();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let stats = meter.read();
        assert!((0. ..=100.).contains(&stats["cpu"].as_f64().unwrap()));
        assert!(stats["used"].as_f64().unwrap() < stats["total"].as_f64().unwrap());
        assert!(stats["down"].is_u64());
        let disks = stats["disks"].as_array().unwrap();
        assert!(!disks.is_empty());
        assert!(
            disks
                .iter()
                .all(|disk| (0. ..=100.).contains(&disk["busy"].as_f64().unwrap()))
        );
        assert!(!drives().as_array().unwrap().is_empty());
    }

    #[test]
    fn an_adapter_that_comes_or_goes_moves_nothing() {
        let before = Traffic::from([(1, (100, 10)), (2, (5_000_000, 900))]);
        let now = Traffic::from([(1, (160, 15)), (3, (7_000_000, 800))]);
        assert_eq!(moved(&before, &now), (60, 5));
    }

    #[test]
    #[ignore = "times a tick on this PC"]
    fn show_what_a_tick_costs() {
        let mut meter = Meter::new(None);
        meter.read();
        std::thread::sleep(std::time::Duration::from_secs(1));
        meter.read();
        let mut ticks = (0..30)
            .map(|_| {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let (mut before, mut after) = (0, 0);
                let started = Instant::now();
                unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut before) }.unwrap();
                meter.read();
                unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut after) }.unwrap();
                (started.elapsed(), after - before)
            })
            .collect::<Vec<_>>();
        ticks.sort_by_key(|tick| tick.0);
        println!("median time {:?}", ticks[15].0);
        ticks.sort_by_key(|tick| tick.1);
        println!("median cycles {}", ticks[15].1);
    }
}
