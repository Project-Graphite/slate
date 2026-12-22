use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HMODULE};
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
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_LONG, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
    PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{
    GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{HSTRING, PCSTR, s, w};

const DRIVE_FIXED: u32 = 3;
const HARDWARE_INTERFACE: u8 = 1;

pub type Device = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct Rates {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

pub struct Gpu {
    pub library: HMODULE,
    pub device: Device,
    pub name: String,
}

impl Gpu {
    pub fn open() -> Option<Self> {
        unsafe {
            let library =
                LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let init: extern "C" fn() -> c_int =
                std::mem::transmute(GetProcAddress(library, s!("nvmlInit_v2"))?);
            let find: extern "C" fn(c_uint, *mut Device) -> c_int = std::mem::transmute(
                GetProcAddress(library, s!("nvmlDeviceGetHandleByIndex_v2"))?,
            );
            let describe: extern "C" fn(Device, *mut c_char, c_uint) -> c_int =
                std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetName"))?);
            let mut device = std::ptr::null_mut();
            let mut name = [0 as c_char; 96];
            if init() != 0
                || find(0, &mut device) != 0
                || describe(device, name.as_mut_ptr(), name.len() as c_uint) != 0
            {
                return None;
            }
            Some(Self {
                library,
                device,
                name: CStr::from_ptr(name.as_ptr())
                    .to_string_lossy()
                    .replace("NVIDIA ", "")
                    .replace("GeForce ", ""),
            })
        }
    }

    pub fn ask<T: Default>(&self, name: PCSTR) -> Option<T> {
        unsafe {
            let ask: extern "C" fn(Device, *mut T) -> c_int =
                std::mem::transmute(GetProcAddress(self.library, name)?);
            let mut value = T::default();
            (ask(self.device, &mut value) == 0).then_some(value)
        }
    }

    fn temperature(&self) -> Option<c_uint> {
        unsafe {
            let ask: extern "C" fn(Device, c_int, *mut c_uint) -> c_int = std::mem::transmute(
                GetProcAddress(self.library, s!("nvmlDeviceGetTemperature"))?,
            );
            let mut value = 0;
            (ask(self.device, 0, &mut value) == 0).then_some(value)
        }
    }

    fn clock(&self) -> Option<c_uint> {
        unsafe {
            let ask: extern "C" fn(Device, c_int, *mut c_uint) -> c_int =
                std::mem::transmute(GetProcAddress(self.library, s!("nvmlDeviceGetClockInfo"))?);
            let mut value = 0;
            (ask(self.device, 0, &mut value) == 0).then_some(value)
        }
    }

    fn read(&self) -> Value {
        let memory = self.ask::<Memory>(s!("nvmlDeviceGetMemoryInfo"));
        json!({
            "name": self.name,
            "load": self.ask::<Rates>(s!("nvmlDeviceGetUtilizationRates")).map(|rates| rates.gpu),
            "temp": self.temperature(),
            "mhz": self.clock(),
            "watts": self.ask::<c_uint>(s!("nvmlDeviceGetPowerUsage")).map(|power| power / 1_000),
            "fan": self.ask::<c_uint>(s!("nvmlDeviceGetFanSpeed")),
            "used": memory.as_ref().map(|memory| gigabytes(memory.used)),
            "total": memory.as_ref().map(|memory| gigabytes(memory.total)),
        })
    }
}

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
    gpu: Option<Gpu>,
    clock: Option<Clock>,
    cpu: Option<(u64, u64)>,
    net: Option<(Instant, u64, u64)>,
    disks: HashMap<String, DISK_PERFORMANCE>,
}

impl Meter {
    pub fn new() -> Self {
        Self {
            gpu: Gpu::open(),
            clock: Clock::open(),
            cpu: None,
            net: None,
            disks: HashMap::new(),
        }
    }

    pub fn read(&mut self) -> Value {
        let memory = unsafe {
            let mut memory = MEMORYSTATUSEX {
                dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            GlobalMemoryStatusEx(&mut memory).ok().map(|()| memory)
        };
        let (down, up) = self.network();
        json!({
            "cpu": self.processor(),
            "cpuMhz": self.clock.as_ref().and_then(Clock::read),
            "used": memory.map(|memory| gigabytes(memory.ullTotalPhys - memory.ullAvailPhys)),
            "total": memory.map(|memory| gigabytes(memory.ullTotalPhys)),
            "gpu": self.gpu.as_ref().map(Gpu::read),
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
        let Some((received, sent)) = traffic() else {
            return (None, None);
        };
        let now = Instant::now();
        let Some((at, was_received, was_sent)) = self.net.replace((now, received, sent)) else {
            return (None, None);
        };
        let seconds = (now - at).as_secs_f64();
        let rate = |now: u64, before: u64| {
            (seconds > 0.1)
                .then(|| (now.saturating_sub(before) as f64 / seconds) as u64 / 1_000 * 1_000)
        };
        (rate(received, was_received), rate(sent, was_sent))
    }
}

fn traffic() -> Option<(u64, u64)> {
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
            .fold((0, 0), |sum, row| {
                (sum.0 + row.InOctets, sum.1 + row.OutOctets)
            });
        FreeMibTable(table.cast());
        Some(total)
    }
}

pub fn fixed_drives() -> impl Iterator<Item = String> {
    let present = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(move |index| present & (1 << index) != 0)
        .map(|index| format!("{}:", char::from(b'A' + index)))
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

    #[test]
    fn this_pc_reports_sensible_numbers() {
        let mut meter = Meter::new();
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
}
