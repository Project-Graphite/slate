use super::abilities::on_battery_power;
use super::amd::Amd;
use super::nvidia::Nvidia;
use crate::collect::pdh::Query;
use crate::collect::stats::{gigabytes, tenth};
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_PRESENT, GUID_DEVCLASS_DISPLAY, HDEVINFO, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDevicePropertyW,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_BusNumber, DEVPKEY_Device_PowerData, DEVPROPTYPE,
};
use windows::Win32::Foundation::DEVPROPKEY;

pub const NVIDIA: u32 = 0x10de;
pub const AMD: u32 = 0x1002;
const IDLE_READS: u32 = 10;
const REST: Duration = Duration::from_secs(30);
const RELIST: Duration = Duration::from_secs(60);
static NVML: Mutex<Option<Nvidia>> = Mutex::new(None);
static ADL: Mutex<Option<Amd>> = Mutex::new(None);

#[derive(Clone, Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub name: String,
    pub integrated: bool,
    pub asleep: bool,
    pub load: Option<u32>,
    pub temp: Option<u32>,
    pub watts: Option<u32>,
    pub limit: Option<u32>,
    pub fan: Option<u32>,
    pub fans: Vec<u32>,
    pub rpm: Option<u32>,
    pub mhz: Option<u32>,
    pub mhz_max: Option<u32>,
    pub memory_mhz: Option<u32>,
    pub memory_mhz_max: Option<u32>,
    pub used: Option<f64>,
    pub total: Option<f64>,
    pub encoder: Option<u32>,
    pub decoder: Option<u32>,
    pub encoding: Option<u32>,
    pub fps: Option<u32>,
}

struct Adapter {
    handle: u32,
    luid: String,
    name: String,
    vendor: u32,
    bus: u32,
    integrated: bool,
    dedicated: u64,
    shared: u64,
}

impl Drop for Adapter {
    fn drop(&mut self) {
        close(self.handle);
    }
}

fn close(adapter: u32) {
    let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: adapter }) };
}

#[derive(Default)]
struct Calm {
    reads: u32,
    until: Option<Instant>,
}

#[derive(Default)]
pub struct Cards {
    first_only: bool,
    listed: Option<Instant>,
    adapters: Vec<Adapter>,
    counters: Option<Query>,
    calm: HashMap<u32, Calm>,
}

impl Cards {
    pub fn first() -> Self {
        Self {
            first_only: true,
            ..Default::default()
        }
    }

    fn relist(&mut self) {
        if self.listed.is_some_and(|at| at.elapsed() < RELIST) {
            return;
        }
        self.listed = Some(Instant::now());
        let found = adapters();
        if !found
            .iter()
            .map(|adapter| &adapter.luid)
            .eq(self.adapters.iter().map(|adapter| &adapter.luid))
        {
            self.adapters = found;
            *NVML.lock().unwrap() = None;
            *ADL.lock().unwrap() = None;
        }
    }

    pub fn read(&mut self) -> Vec<Card> {
        self.relist();
        let shown = if self.first_only { 1 } else { usize::MAX };
        let laptop = self.adapters.len() > 1 && on_battery_power();
        let states = if laptop || !self.first_only {
            power_states()
        } else {
            HashMap::new()
        };
        let others = self
            .adapters
            .iter()
            .take(shown)
            .any(|adapter| adapter.vendor != NVIDIA);
        if others && self.counters.is_none() {
            self.counters = Query::open(&[
                r"\GPU Engine(*)\Utilization Percentage",
                r"\GPU Adapter Memory(*)\Dedicated Usage",
                r"\GPU Adapter Memory(*)\Shared Usage",
            ]);
        }
        let (loads, dedicated, shared) = self
            .counters
            .as_mut()
            .filter(|_| others)
            .and_then(|query| {
                query.collect().then(|| {
                    (
                        busiest(&query.values(0)),
                        per_adapter(&query.values(1)),
                        per_adapter(&query.values(2)),
                    )
                })
            })
            .unwrap_or_default();
        let mut cards = Vec::new();
        for adapter in self.adapters.iter().take(shown) {
            let mut card = Card {
                name: adapter.name.clone(),
                integrated: adapter.integrated,
                ..Default::default()
            };
            let calm = self.calm.entry(adapter.bus).or_default();
            if states.get(&adapter.bus).is_some_and(|state| *state > 1)
                || calm.until.is_some_and(|until| until > Instant::now())
            {
                card.asleep = true;
                card.load = Some(0);
                cards.push(card);
                continue;
            }
            if adapter.vendor == NVIDIA {
                let mut session = NVML.lock().unwrap();
                *session = session.take().or_else(Nvidia::open);
                if let Some(nvidia) = &*session {
                    nvidia.fill(adapter.bus, &mut card);
                }
            } else {
                card.load = loads
                    .get(&adapter.luid)
                    .map(|load| load.min(100.).round() as u32)
                    .or(Some(0));
                let of = |map: &HashMap<String, f64>| map.get(&adapter.luid).copied();
                let (used, total) = if adapter.integrated {
                    (
                        of(&shared).map(|shared| shared + of(&dedicated).unwrap_or(0.)),
                        adapter.shared + adapter.dedicated,
                    )
                } else {
                    (of(&dedicated), adapter.dedicated)
                };
                card.used = used.map(|bytes| gigabytes(bytes as u64));
                card.total = (total > 0).then(|| tenth(total as f64 / 1_073_741_824.));
                windows_fills(adapter.handle, &mut card);
                if adapter.vendor == AMD {
                    let mut session = ADL.lock().unwrap();
                    *session = session.take().or_else(Amd::open);
                    if let Some(amd) = &*session {
                        amd.fill(adapter.bus, &mut card);
                    }
                }
            }
            if laptop && !adapter.integrated {
                calm.reads = if card.load == Some(0) {
                    calm.reads + 1
                } else {
                    0
                };
                if calm.reads >= IDLE_READS {
                    calm.reads = 0;
                    calm.until = Some(Instant::now() + REST);
                }
            }
            cards.push(card);
        }
        cards
    }
}

fn engine_of(instance: &str) -> Option<(&str, &str)> {
    let from = instance.find("luid_")? + 5;
    let end = instance.find("_phys_")?;
    Some((instance.get(from..end)?, &instance[end..]))
}

fn busiest(engines: &[(String, f64)]) -> HashMap<String, f64> {
    let mut sums = HashMap::<(&str, &str), f64>::new();
    for (name, load) in engines {
        if let Some(engine) = engine_of(name) {
            *sums.entry(engine).or_default() += load;
        }
    }
    let mut most = HashMap::<String, f64>::new();
    for ((luid, _), load) in sums {
        let kept = most.entry(luid.to_ascii_uppercase()).or_default();
        *kept = kept.max(load);
    }
    most
}

fn per_adapter(values: &[(String, f64)]) -> HashMap<String, f64> {
    let mut sums = HashMap::new();
    for (name, bytes) in values {
        if let Some((luid, _)) = engine_of(name) {
            *sums.entry(luid.to_ascii_uppercase()).or_default() += bytes;
        }
    }
    sums
}

struct Named(D3DKMT_ADAPTERREGISTRYINFO);

fn ask<T>(adapter: u32, kind: KMTQUERYADAPTERINFOTYPE, mut about: T) -> Option<T> {
    let mut query = D3DKMT_QUERYADAPTERINFO {
        hAdapter: adapter,
        Type: kind,
        pPrivateDriverData: (&raw mut about).cast::<c_void>(),
        PrivateDriverDataSize: size_of::<T>() as u32,
    };
    unsafe { D3DKMTQueryAdapterInfo(&mut query) }
        .is_ok()
        .then_some(about)
}

fn windows_fills(adapter: u32, card: &mut Card) {
    let megahertz = |hertz: u64| (hertz > 0).then_some((hertz / 1_000_000) as u32);
    if let Some(data) = ask(
        adapter,
        KMTQAITYPE_ADAPTERPERFDATA,
        D3DKMT_ADAPTER_PERFDATA::default(),
    ) {
        card.temp = (1..2_000)
            .contains(&data.Temperature)
            .then(|| (data.Temperature + 5) / 10);
        card.rpm = Some(data.FanRPM).filter(|rpm| *rpm > 0);
        card.memory_mhz = megahertz(data.MemoryFrequency);
        card.memory_mhz_max = megahertz(data.MaxMemoryFrequency);
    }
    if let Some(node) = ask(
        adapter,
        KMTQAITYPE_NODEPERFDATA,
        D3DKMT_NODE_PERFDATA::default(),
    ) {
        card.mhz = megahertz(node.Frequency);
        card.mhz_max = megahertz(node.MaxFrequency);
    }
}

fn integrated(vendor: u32, name: &str, dedicated: u64, hybrid: bool) -> bool {
    hybrid
        || dedicated < 1 << 30
        || (vendor == AMD && name.ends_with("Graphics") && !name.contains(" RX "))
}

fn short(name: &str) -> String {
    name.replace("NVIDIA ", "")
        .replace("GeForce ", "")
        .replace("(R)", "")
        .replace("(TM)", "")
}

fn adapters() -> Vec<Adapter> {
    let mut listed = [D3DKMT_ADAPTERINFO::default(); 16];
    let mut all = D3DKMT_ENUMADAPTERS2 {
        NumAdapters: listed.len() as u32,
        pAdapters: listed.as_mut_ptr(),
    };
    if unsafe { D3DKMTEnumAdapters2(&mut all) }.is_err() {
        return Vec::new();
    }
    let mut found = Vec::<Adapter>::new();
    for listed in &listed[..all.NumAdapters as usize] {
        let handle = listed.hAdapter;
        let adapter = (|| {
            let kind = ask(
                handle,
                KMTQAITYPE_ADAPTERTYPE,
                D3DKMT_ADAPTERTYPE::default(),
            )?;
            let bits = unsafe { kind.Anonymous.Value };
            let ids = ask(
                handle,
                KMTQAITYPE_PHYSICALADAPTERDEVICEIDS,
                D3DKMT_QUERY_DEVICE_IDS::default(),
            )?;
            let vendor = ids.DeviceIds.VendorID;
            let renders_in_hardware = bits & 1 != 0 && bits & (1 << 2 | 1 << 6) == 0;
            if !renders_in_hardware || vendor == 0x1414 {
                return None;
            }
            let size = ask(
                handle,
                KMTQAITYPE_GETSEGMENTSIZE,
                D3DKMT_SEGMENTSIZEINFO::default(),
            )?;
            let address = ask(
                handle,
                KMTQAITYPE_ADAPTERADDRESS,
                D3DKMT_ADAPTERADDRESS::default(),
            )?;
            let registry = ask(handle, KMTQAITYPE_ADAPTERREGISTRYINFO, unsafe {
                std::mem::zeroed::<Named>()
            })?;
            let name = short(&String::from_utf16_lossy(&registry.0.AdapterString));
            let name = name.trim_end_matches('\0').trim().to_owned();
            Some(Adapter {
                handle,
                luid: format!(
                    "0X{:08X}_0X{:08X}",
                    listed.AdapterLuid.HighPart, listed.AdapterLuid.LowPart
                ),
                integrated: integrated(
                    vendor,
                    &name,
                    size.DedicatedVideoMemorySize,
                    bits & (1 << 5) != 0,
                ),
                name,
                vendor,
                bus: address.BusNumber,
                dedicated: size.DedicatedVideoMemorySize,
                shared: size.SharedSystemMemorySize,
            })
        })();
        match adapter {
            Some(adapter) if found.iter().all(|known| known.bus != adapter.bus) => {
                found.push(adapter)
            }
            Some(_) => {}
            None => close(handle),
        }
    }
    found.sort_by_key(|adapter| (adapter.integrated, std::cmp::Reverse(adapter.dedicated)));
    found
}

fn property<const SIZE: usize>(
    set: HDEVINFO,
    device: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<[u8; SIZE]> {
    let mut kind = DEVPROPTYPE::default();
    let mut buffer = [0; SIZE];
    unsafe {
        SetupDiGetDevicePropertyW(set, device, key, &mut kind, Some(&mut buffer), None, 0).ok()?;
    }
    Some(buffer)
}

fn power_states() -> HashMap<u32, u32> {
    let mut states = HashMap::new();
    let Ok(set) =
        (unsafe { SetupDiGetClassDevsW(Some(&GUID_DEVCLASS_DISPLAY), None, None, DIGCF_PRESENT) })
    else {
        return states;
    };
    for index in 0.. {
        let mut device = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        if unsafe { SetupDiEnumDeviceInfo(set, index, &mut device) }.is_err() {
            break;
        }
        if let (Some(bus), Some(power)) = (
            property::<4>(set, &device, &DEVPKEY_Device_BusNumber),
            property::<56>(set, &device, &DEVPKEY_Device_PowerData),
        ) && let Some(state) = power[4..].first_chunk()
        {
            states.insert(u32::from_le_bytes(bus), u32::from_le_bytes(*state));
        }
    }
    let _ = unsafe { SetupDiDestroyDeviceInfoList(set) };
    states
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_as_busy_as_its_busiest_engine() {
        let at = |process: u32, engine: u32| {
            format!("pid_{process}_luid_0x00000000_0x0000d4a1_phys_0_eng_{engine}_engtype_3D")
        };
        let loads = busiest(&[(at(1, 0), 20.), (at(2, 0), 15.), (at(1, 1), 30.)]);
        assert_eq!(loads["0X00000000_0X0000D4A1"], 35.);
    }

    #[test]
    fn built_in_graphics_are_told_from_cards() {
        assert!(integrated(0x8086, "Intel Graphics", 128 << 20, false));
        assert!(integrated(AMD, "AMD Radeon Graphics", 2 << 30, false));
        assert!(!integrated(AMD, "AMD Radeon RX 7800 XT", 16 << 30, false));
        assert!(!integrated(
            0x8086,
            "Intel Arc A770 Graphics",
            16 << 30,
            false
        ));
    }

    #[test]
    #[ignore = "reads the graphics cards of this PC"]
    fn show_the_cards_of_this_pc() {
        let mut cards = Cards::default();
        cards.read();
        std::thread::sleep(Duration::from_millis(500));
        println!("{:#?}", cards.read());
    }
}
