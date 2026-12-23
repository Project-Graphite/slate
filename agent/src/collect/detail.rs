use super::pdh::{Query, STALE};
use super::startup::{number, registry, text};
use super::stats::{fixed_drives, gigabytes, tenth};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use windows::Foundation::DateTime;
use windows::Networking::Connectivity::{
    ConnectionProfile, DataUsageGranularity, NetworkInformation, NetworkUsageStates, TriStates,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetExtendedTcpTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, MIB_IF_TABLE2,
    MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    IOCTL_STORAGE_QUERY_PROPERTY, NVMeDataTypeLogPage, PropertyStandardQuery, ProtocolTypeNvme,
    STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_ID, STORAGE_PROTOCOL_DATA_DESCRIPTOR,
    STORAGE_PROTOCOL_SPECIFIC_DATA, STORAGE_TEMPERATURE_DATA_DESCRIPTOR, StorageDeviceProperty,
    StorageDeviceProtocolSpecificProperty, StorageDeviceTemperatureProperty, VOLUME_DISK_EXTENTS,
};
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{
    GetLocalTime, GetSystemTimeAsFileTime, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::core::{GUID, HSTRING};

const HARDWARE_INTERFACE: u8 = 1;
const ESTABLISHED: u32 = 5;
const USAGE_EVERY: std::time::Duration = std::time::Duration::from_secs(30);
const HEALTH_LOG: u32 = 2;
const HEALTH_LOG_BYTES: usize = 512;
const DRIVES: u32 = 16;
const DISK_EXTENTS: u32 = 0x0056_0000;

#[derive(Default)]
pub struct Cores {
    query: Option<Query>,
}

impl Cores {
    pub fn read(&mut self) -> Option<Value> {
        if self.query.is_none() {
            self.query = Query::open(&[
                r"\Processor Information(*)\% Processor Time",
                r"\Processor Information(*)\% Processor Performance",
                r"\Processor Information(*)\Processor Frequency",
            ]);
        }
        let query = self.query.as_mut()?;
        if !query.collect() {
            return None;
        }
        let performance = query.values(1).into_iter().collect::<HashMap<_, _>>();
        let base = query.values(2).into_iter().collect::<HashMap<_, _>>();
        let mut cores = query
            .values(0)
            .into_iter()
            .filter_map(|(name, load)| {
                let (group, core) = name.split_once(',')?;
                let order = (group.parse::<u32>().ok()?, core.parse::<u32>().ok()?);
                let clock = base.get(&name)? * performance.get(&name)? / 100.;
                Some((order, load, clock))
            })
            .collect::<Vec<_>>();
        cores.sort_by_key(|core| core.0);
        Some(json!({
            "base": base.values().fold(0f64, |top, mhz| top.max(*mhz)) as u32,
            "cores": cores
                .iter()
                .map(|(_, load, clock)| json!({"load": load.min(100.).round() as u32, "mhz": (clock / 10.).round() as u32 * 10}))
                .collect::<Vec<_>>(),
        }))
    }
}

pub fn memory() -> Option<Value> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let mut performance = PERFORMANCE_INFORMATION::default();
    unsafe {
        GlobalMemoryStatusEx(&mut status).ok()?;
        GetPerformanceInfo(
            &mut performance,
            size_of::<PERFORMANCE_INFORMATION>() as u32,
        )
        .ok()?;
    }
    let pages = |count: usize| gigabytes(count as u64 * performance.PageSize as u64);
    Some(json!({
        "used": gigabytes(status.ullTotalPhys - status.ullAvailPhys),
        "total": gigabytes(status.ullTotalPhys),
        "committed": pages(performance.CommitTotal),
        "limit": pages(performance.CommitLimit),
        "peak": pages(performance.CommitPeak),
        "cached": pages(performance.SystemCache),
        "paged": pages(performance.KernelPaged),
        "nonpaged": pages(performance.KernelNonpaged),
    }))
}

#[derive(Default)]
pub struct Adapters {
    before: HashMap<u64, (Instant, u64, u64)>,
    usage: Option<(Instant, Usage)>,
}

impl Adapters {
    pub fn read(&mut self) -> Option<Value> {
        super::audio::prepare();
        if self
            .usage
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= USAGE_EVERY)
        {
            let totals = usage().unwrap_or_else(|error| {
                crate::log::write(&format!("network use: {}", error.message()));
                Default::default()
            });
            self.usage = Some((Instant::now(), totals));
        }
        let (_, totals) = self.usage.as_ref()?;
        let mut adapters = Vec::new();
        unsafe {
            let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            GetIfTable2(&mut table).ok().ok()?;
            let rows =
                std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            for row in rows.iter().filter(|row| {
                row.Type != IF_TYPE_SOFTWARE_LOOPBACK
                    && row.InterfaceAndOperStatusFlags._bitfield & HARDWARE_INTERFACE != 0
            }) {
                let up = row.OperStatus == IfOperStatusUp;
                let today = totals.get(&row.InterfaceGuid);
                if !up && today.is_none_or(|(down, sent)| down + sent == 0) {
                    continue;
                }
                let now = Instant::now();
                let before = self
                    .before
                    .insert(row.InterfaceLuid.Value, (now, row.InOctets, row.OutOctets))
                    .filter(|before| now - before.0 < STALE);
                let rate = |now_octets: u64, pick: fn(&(Instant, u64, u64)) -> u64| {
                    before.as_ref().map(|before| {
                        let seconds = (now - before.0).as_secs_f64().max(0.1);
                        (now_octets.saturating_sub(pick(before)) as f64 / seconds) as u64 / 1_000
                            * 1_000
                    })
                };
                adapters.push(json!({
                    "name": String::from_utf16_lossy(&row.Alias).trim_end_matches('\0'),
                    "device": String::from_utf16_lossy(&row.Description).trim_end_matches('\0'),
                    "up": up,
                    "link": if up { row.ReceiveLinkSpeed / 1_000_000 } else { 0 },
                    "down": rate(row.InOctets, |before| before.1),
                    "sent": rate(row.OutOctets, |before| before.2),
                    "todayDown": today.map(|today| today.0),
                    "todayUp": today.map(|today| today.1),
                }));
            }
            FreeMibTable(table.cast());
        }
        Some(json!({"adapters": adapters, "apps": connections()}))
    }
}

type Usage = HashMap<GUID, (u64, u64)>;

fn usage() -> windows::core::Result<Usage> {
    let (clock, now) = unsafe {
        (
            GetLocalTime(),
            super::stats::ticks(GetSystemTimeAsFileTime()) as i64,
        )
    };
    let since =
        i64::from(clock.wHour) * 3_600 + i64::from(clock.wMinute) * 60 + i64::from(clock.wSecond);
    let start = DateTime {
        UniversalTime: now - since * 10_000_000,
    };
    let end = DateTime { UniversalTime: now };
    let states = NetworkUsageStates {
        Roaming: TriStates::DoNotCare,
        Shared: TriStates::DoNotCare,
    };
    let mut totals = HashMap::new();
    let profiles: Vec<ConnectionProfile> = NetworkInformation::GetConnectionProfiles()?
        .into_iter()
        .collect();
    for profile in profiles {
        let Ok(adapter) = profile.NetworkAdapter() else {
            continue;
        };
        let total: &mut (u64, u64) = totals.entry(adapter.NetworkAdapterId()?).or_default();
        for used in profile
            .GetNetworkUsageAsync(start, end, DataUsageGranularity::Total, states)?
            .join()?
        {
            total.0 += used.BytesReceived()?;
            total.1 += used.BytesSent()?;
        }
    }
    Ok(totals)
}

fn connections() -> Vec<Value> {
    let names = super::processes::names();
    let mut programs = HashMap::<&String, u32>::new();
    for (family, row, state, owner, remote) in [
        (AF_INET.0, size_of::<MIB_TCPROW_OWNER_PID>(), 0, 20, 12..16),
        (
            AF_INET6.0,
            size_of::<MIB_TCP6ROW_OWNER_PID>(),
            48,
            52,
            24..40,
        ),
    ] {
        let mut size = 0;
        let ask = |out: Option<*mut std::ffi::c_void>, size: &mut u32| unsafe {
            GetExtendedTcpTable(out, size, false, family.into(), TCP_TABLE_OWNER_PID_ALL, 0)
        };
        ask(None, &mut size);
        let mut buffer = vec![0u32; size as usize / 4 + 64];
        size = (buffer.len() * 4) as u32;
        if ask(Some(buffer.as_mut_ptr().cast()), &mut size) != 0 {
            continue;
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), buffer.len() * 4) };
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        for index in 0..word(0) as usize {
            let at = 4 + index * row;
            let address = &bytes[at + remote.start..at + remote.end];
            let loopback = if address.len() == 4 {
                address[0] == 127
            } else {
                address == std::net::Ipv6Addr::LOCALHOST.octets()
            };
            if word(at + state) == ESTABLISHED
                && !loopback
                && let Some(name) = names.get(&word(at + owner))
            {
                *programs.entry(name).or_default() += 1;
            }
        }
    }
    let mut programs = programs.into_iter().collect::<Vec<_>>();
    programs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    programs
        .into_iter()
        .take(12)
        .map(|(name, count)| json!({"name": name, "count": count}))
        .collect()
}

fn device(path: &str) -> Option<HANDLE> {
    unsafe {
        CreateFileW(
            &HSTRING::from(path),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()
    }
}

#[repr(C)]
struct ProtocolQuery {
    property: STORAGE_PROPERTY_ID,
    query: i32,
    protocol: STORAGE_PROTOCOL_SPECIFIC_DATA,
    log: [u8; HEALTH_LOG_BYTES],
}

fn ask(handle: HANDLE, control: u32, input: &[u8], out: &mut [u64]) -> bool {
    unsafe {
        DeviceIoControl(
            handle,
            control,
            (!input.is_empty()).then(|| input.as_ptr().cast()),
            input.len() as u32,
            Some(out.as_mut_ptr().cast()),
            size_of_val(out) as u32,
            Some(&mut 0),
            None,
        )
        .is_ok()
    }
}

fn property(handle: HANDLE, id: STORAGE_PROPERTY_ID, out: &mut [u64]) -> bool {
    let mut query = [0; 12];
    query[..4].copy_from_slice(&id.0.to_le_bytes());
    query[4..8].copy_from_slice(&PropertyStandardQuery.0.to_le_bytes());
    ask(handle, IOCTL_STORAGE_QUERY_PROPERTY, &query, out)
}

fn nvme_health(handle: HANDLE) -> Option<[u8; HEALTH_LOG_BYTES]> {
    let query = ProtocolQuery {
        property: StorageDeviceProtocolSpecificProperty,
        query: PropertyStandardQuery.0,
        protocol: STORAGE_PROTOCOL_SPECIFIC_DATA {
            ProtocolType: ProtocolTypeNvme,
            DataType: NVMeDataTypeLogPage.0 as u32,
            ProtocolDataRequestValue: HEALTH_LOG,
            ProtocolDataOffset: size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>() as u32,
            ProtocolDataLength: HEALTH_LOG_BYTES as u32,
            ..Default::default()
        },
        log: [0; HEALTH_LOG_BYTES],
    };
    let input = unsafe {
        std::slice::from_raw_parts((&raw const query).cast::<u8>(), size_of::<ProtocolQuery>())
    };
    let mut out = [0u64; 80];
    if !ask(handle, IOCTL_STORAGE_QUERY_PROPERTY, input, &mut out) {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(out.as_ptr().cast::<u8>(), size_of_val(&out)) };
    let start = std::mem::offset_of!(STORAGE_PROTOCOL_DATA_DESCRIPTOR, ProtocolSpecificData)
        + size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>();
    bytes.get(start..start + HEALTH_LOG_BYTES)?.try_into().ok()
}

fn health_log(log: &[u8; HEALTH_LOG_BYTES]) -> Value {
    let wide = |at: usize| u128::from_le_bytes(log[at..at + 16].try_into().unwrap());
    let kelvin = u16::from_le_bytes([log[1], log[2]]);
    let warning = log[0];
    let problem = if warning & 0b0000_0100 != 0 {
        Some("The drive reports that it is failing")
    } else if warning & 0b0000_1000 != 0 {
        Some("The drive is read only")
    } else if warning & 0b0000_0001 != 0 {
        Some("Spare space is nearly used up")
    } else if warning & 0b0000_0010 != 0 {
        Some("The drive is too hot")
    } else if warning != 0 {
        Some("The drive raised a warning")
    } else {
        None
    };
    json!({
        "temp": (kelvin > 0).then(|| i32::from(kelvin) - 273),
        "spare": log[3],
        "wear": log[5],
        "written": tenth(wide(48) as f64 * 512_000. / 1e12),
        "hours": wide(128) as u64,
        "healthy": problem.is_none(),
        "problem": problem,
    })
}

fn name_at(bytes: &[u8], offset: u32) -> String {
    bytes
        .get(offset as usize..)
        .filter(|_| offset > 0)
        .map(|rest| {
            String::from_utf8_lossy(&rest[..rest.iter().position(|byte| *byte == 0).unwrap_or(0)])
                .trim()
                .to_owned()
        })
        .unwrap_or_default()
}

fn letters() -> HashMap<u32, Vec<String>> {
    let mut letters = HashMap::<u32, Vec<String>>::new();
    for drive in fixed_drives() {
        let Some(volume) = device(&format!(r"\\.\{drive}")) else {
            continue;
        };
        let mut out = [0u64; 32];
        if ask(volume, DISK_EXTENTS, &[], &mut out) {
            let extents = unsafe { &*out.as_ptr().cast::<VOLUME_DISK_EXTENTS>() };
            letters
                .entry(extents.Extents[0].DiskNumber)
                .or_default()
                .push(drive);
        }
        let _ = unsafe { CloseHandle(volume) };
    }
    letters
}

pub fn health() -> Value {
    let mut letters = letters();
    let disks = (0..DRIVES)
        .filter_map(|index| {
            let handle = device(&format!(r"\\.\PhysicalDrive{index}"))?;
            let mut out = [0u64; 128];
            let mut disk =
                json!({"index": index, "letters": letters.remove(&index).unwrap_or_default()});
            if property(handle, StorageDeviceProperty, &mut out) {
                let about = unsafe { &*out.as_ptr().cast::<STORAGE_DEVICE_DESCRIPTOR>() };
                let bytes = unsafe {
                    std::slice::from_raw_parts(out.as_ptr().cast::<u8>(), size_of_val(&out))
                };
                disk["name"] = format!(
                    "{} {}",
                    name_at(bytes, about.VendorIdOffset),
                    name_at(bytes, about.ProductIdOffset)
                )
                .trim()
                .into();
            }
            let mut out = [0u64; 64];
            if property(handle, StorageDeviceTemperatureProperty, &mut out) {
                let heat = unsafe { &*out.as_ptr().cast::<STORAGE_TEMPERATURE_DATA_DESCRIPTOR>() };
                if heat.InfoCount > 0 {
                    disk["temp"] = heat.TemperatureInfo[0].Temperature.into();
                }
            }
            if let Some(log) = nvme_health(handle) {
                for (key, value) in health_log(&log).as_object().into_iter().flatten() {
                    if !value.is_null() {
                        disk[key.as_str()] = value.clone();
                    }
                }
            }
            let _ = unsafe { CloseHandle(handle) };
            Some(disk)
        })
        .collect::<Vec<_>>();
    json!({"disks": disks})
}

pub fn machine() -> Value {
    let running = unsafe { GetTickCount64() } / 1_000;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    const WINDOWS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let version = |name: &str| {
        registry(HKEY_LOCAL_MACHINE, WINDOWS, name, RRF_RT_REG_SZ).map(|bytes| text(&bytes))
    };
    let present = |key: &str| {
        registry(
            HKEY_LOCAL_MACHINE,
            key,
            "",
            windows::Win32::System::Registry::RRF_RT_ANY,
        )
        .is_some()
            || super::startup::exists(HKEY_LOCAL_MACHINE, key)
    };
    let build = version("CurrentBuildNumber").unwrap_or_default();
    let product = version("ProductName").unwrap_or_else(|| "Windows".to_owned());
    let product = if build.parse::<u32>().is_ok_and(|build| build >= 22_000) {
        product.replace("Windows 10", "Windows 11")
    } else {
        product
    };
    let restart = [
        (
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
            "Windows Update",
        ),
        (
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
            "Windows servicing",
        ),
    ]
    .into_iter()
    .find(|(key, _)| present(key))
    .map(|(_, reason)| reason);
    json!({
        "booted": (now - running) / 60 * 60,
        "installed": registry(HKEY_LOCAL_MACHINE, WINDOWS, "InstallDate", RRF_RT_REG_DWORD).map(|bytes| number(&bytes)),
        "windows": format!("{product} {}", version("DisplayVersion").unwrap_or_default()).trim(),
        "build": build,
        "restart": restart,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_health_log_says_how_the_drive_is() {
        let mut log = [0; HEALTH_LOG_BYTES];
        log[1..3].copy_from_slice(&315u16.to_le_bytes());
        log[3] = 100;
        log[5] = 4;
        log[48..64].copy_from_slice(&2_000_000u128.to_le_bytes());
        log[128..144].copy_from_slice(&900u128.to_le_bytes());
        let fine = health_log(&log);
        assert_eq!(fine["temp"], 42);
        assert_eq!(fine["wear"], 4);
        assert_eq!(fine["hours"], 900);
        assert_eq!(fine["written"], 1.0);
        assert_eq!(fine["healthy"], true);
        log[0] = 0b100;
        assert_eq!(
            health_log(&log)["problem"],
            "The drive reports that it is failing"
        );
    }

    #[test]
    #[ignore]
    fn show_the_live_details_of_this_pc() {
        let mut cores = Cores::default();
        println!("{:?}", cores.read());
        println!("{:?}", memory());
        let mut adapters = Adapters::default();
        adapters.read();
        std::thread::sleep(std::time::Duration::from_secs(1));
        println!("{:?}", adapters.read());
        println!("{:?}", usage());
        println!("{}", health());
        println!("{}", machine());
    }
}
