use super::cards::Card;
use crate::collect::stats::gigabytes;
use std::ffi::{c_int, c_uint, c_void};
use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{PCSTR, s, w};

type Device = *mut c_void;

pub struct Nvidia {
    library: windows::Win32::Foundation::HMODULE,
    devices: Vec<(u32, Device)>,
}

unsafe impl Send for Nvidia {}

impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            if let Some(found) = GetProcAddress(self.library, s!("nvmlShutdown")) {
                let shutdown: extern "C" fn() -> c_int = std::mem::transmute(found);
                shutdown();
            }
            let _ = FreeLibrary(self.library);
        }
    }
}

impl Nvidia {
    pub fn open() -> Option<Self> {
        unsafe {
            let library =
                LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let init: extern "C" fn() -> c_int =
                std::mem::transmute(GetProcAddress(library, s!("nvmlInit_v2"))?);
            let count: extern "C" fn(*mut c_uint) -> c_int =
                std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetCount_v2"))?);
            let find: extern "C" fn(c_uint, *mut Device) -> c_int = std::mem::transmute(
                GetProcAddress(library, s!("nvmlDeviceGetHandleByIndex_v2"))?,
            );
            let place: extern "C" fn(Device, *mut [u32; 17]) -> c_int =
                std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetPciInfo_v3"))?);
            let mut cards = 0;
            if init() != 0 || count(&mut cards) != 0 {
                return None;
            }
            let devices = (0..cards)
                .filter_map(|index| {
                    let mut device = std::ptr::null_mut();
                    let mut pci = [0; 17];
                    (find(index, &mut device) == 0 && place(device, &mut pci) == 0)
                        .then_some((pci[5], device))
                })
                .collect();
            Some(Self { library, devices })
        }
    }

    pub fn fill(&self, bus: u32, card: &mut Card) {
        let Some(&(_, device)) = self.devices.iter().find(|found| found.0 == bus) else {
            return;
        };
        let one = |name: PCSTR| unsafe {
            let ask: extern "C" fn(Device, *mut c_uint) -> c_int =
                std::mem::transmute(GetProcAddress(self.library, name)?);
            let mut value = 0;
            (ask(device, &mut value) == 0).then_some(value)
        };
        let of = |name: PCSTR, kind: c_int| unsafe {
            let ask: extern "C" fn(Device, c_int, *mut c_uint) -> c_int =
                std::mem::transmute(GetProcAddress(self.library, name)?);
            let mut value = 0;
            (ask(device, kind, &mut value) == 0).then_some(value)
        };
        let sampled = |name: PCSTR| unsafe {
            let ask: extern "C" fn(Device, *mut c_uint, *mut c_uint) -> c_int =
                std::mem::transmute(GetProcAddress(self.library, name)?);
            let (mut value, mut period) = (0, 0);
            (ask(device, &mut value, &mut period) == 0).then_some(value)
        };
        let triple = |name: PCSTR| unsafe {
            let ask: extern "C" fn(Device, *mut c_uint, *mut c_uint, *mut c_uint) -> c_int =
                std::mem::transmute(GetProcAddress(self.library, name)?);
            let (mut count, mut fps, mut latency) = (0, 0, 0);
            (ask(device, &mut count, &mut fps, &mut latency) == 0).then_some((count, fps))
        };
        let watts = |name: PCSTR| one(name).map(|milliwatts| milliwatts / 1_000);
        card.load = unsafe {
            GetProcAddress(self.library, s!("nvmlDeviceGetUtilizationRates")).and_then(|found| {
                let ask: extern "C" fn(Device, *mut [c_uint; 2]) -> c_int =
                    std::mem::transmute(found);
                let mut rates = [0; 2];
                (ask(device, &mut rates) == 0).then_some(rates[0])
            })
        };
        card.temp = of(s!("nvmlDeviceGetTemperature"), 0);
        card.watts = watts(s!("nvmlDeviceGetPowerUsage"));
        card.limit = watts(s!("nvmlDeviceGetEnforcedPowerLimit"));
        card.fan = one(s!("nvmlDeviceGetFanSpeed"));
        card.fans = (0..one(s!("nvmlDeviceGetNumFans")).unwrap_or(0))
            .filter_map(|fan| of(s!("nvmlDeviceGetFanSpeed_v2"), fan as c_int))
            .collect();
        card.mhz = of(s!("nvmlDeviceGetClockInfo"), 0);
        card.mhz_max = of(s!("nvmlDeviceGetMaxClockInfo"), 0);
        card.memory_mhz = of(s!("nvmlDeviceGetClockInfo"), 2);
        card.memory_mhz_max = of(s!("nvmlDeviceGetMaxClockInfo"), 2);
        card.encoder = sampled(s!("nvmlDeviceGetEncoderUtilization"));
        card.decoder = sampled(s!("nvmlDeviceGetDecoderUtilization"));
        let encoder = triple(s!("nvmlDeviceGetEncoderStats"));
        card.encoding = encoder.map(|encoder| encoder.0);
        card.fps = encoder
            .filter(|encoder| encoder.0 > 0)
            .map(|encoder| encoder.1);
        let memory = unsafe {
            GetProcAddress(self.library, s!("nvmlDeviceGetMemoryInfo")).and_then(|found| {
                let ask: extern "C" fn(Device, *mut [u64; 3]) -> c_int = std::mem::transmute(found);
                let mut memory = [0; 3];
                (ask(device, &mut memory) == 0).then_some(memory)
            })
        };
        card.total = memory.map(|memory| gigabytes(memory[0]));
        card.used = memory.map(|memory| gigabytes(memory[2]));
    }
}
