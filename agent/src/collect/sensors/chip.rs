use serde_json::{Value, json};
use std::arch::x86_64::__cpuid;
use std::time::Instant;
use windows::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::SystemInformation::GROUP_AFFINITY;
use windows::Win32::System::Threading::{
    CreateMutexW, GetActiveProcessorCount, GetActiveProcessorGroupCount, GetCurrentThread,
    ReleaseMutex, SetThreadGroupAffinity, WaitForSingleObject,
};
use windows::core::w;

const LOAD: u32 = 41394 << 16 | 0x821 << 2;
const EXECUTE: u32 = 41394 << 16 | 0x841 << 2;
const INTEL_MODULE: &[u8] = include_bytes!("../../../assets/pawnio/IntelMSR.bin");
const AMD_MODULE: &[u8] = include_bytes!("../../../assets/pawnio/AMDFamily17.bin");

struct Driver(HANDLE);

impl Driver {
    fn load(module: &[u8]) -> Result<Self, String> {
        unsafe {
            let handle = CreateFileW(
                w!(r"\\?\GLOBALROOT\Device\PawnIO"),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
            .map_err(|error| format!("The PawnIO driver did not open: {}", error.message()))?;
            let driver = Self(handle);
            DeviceIoControl(
                handle,
                LOAD,
                Some(module.as_ptr().cast()),
                module.len() as u32,
                None,
                0,
                None,
                None,
            )
            .map_err(|error| {
                format!(
                    "The PawnIO driver refused the sensor module: {}",
                    error.message()
                )
            })?;
            Ok(driver)
        }
    }

    fn call(&self, function: &str, argument: u32) -> Option<u64> {
        let mut input = [0u8; 40];
        input[..function.len()].copy_from_slice(function.as_bytes());
        input[32..].copy_from_slice(&u64::from(argument).to_le_bytes());
        let mut output = 0u64;
        let mut length = 0;
        unsafe {
            DeviceIoControl(
                self.0,
                EXECUTE,
                Some(input.as_ptr().cast()),
                input.len() as u32,
                Some((&raw mut output).cast()),
                size_of::<u64>() as u32,
                Some(&mut length),
                None,
            )
        }
        .ok()?;
        (length == 8).then_some(output)
    }

    fn msr(&self, register: u32) -> Option<u64> {
        self.call("ioctl_read_msr", register)
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

enum Maker {
    Intel {
        target: u32,
    },
    Amd {
        offset: f64,
        dies: Option<(u32, u32)>,
        bus: HANDLE,
    },
}

pub struct Chip {
    driver: Driver,
    maker: Maker,
    energy: Option<(u32, Instant)>,
    cores: Option<u32>,
    cores_age: u8,
}

fn maker() -> [u8; 12] {
    let leaf = __cpuid(0);
    let mut name = [0; 12];
    for (at, part) in [leaf.ebx, leaf.edx, leaf.ecx].into_iter().enumerate() {
        name[at * 4..at * 4 + 4].copy_from_slice(&part.to_le_bytes());
    }
    name
}

fn processor_name() -> String {
    let bytes = (0x8000_0002..=0x8000_0004)
        .flat_map(|leaf| {
            let part = __cpuid(leaf);
            [part.eax, part.ebx, part.ecx, part.edx]
        })
        .flat_map(u32::to_le_bytes)
        .collect::<Vec<_>>();
    String::from_utf8_lossy(&bytes)
        .trim_matches(['\0', ' '])
        .to_owned()
}

fn family_and_model(signature: u32) -> (u32, u32) {
    let base = (signature >> 8) & 0xf;
    (
        base + if base == 0xf {
            (signature >> 20) & 0xff
        } else {
            0
        },
        ((signature >> 4) & 0xf) | ((signature >> 12) & 0xf0),
    )
}

impl Chip {
    pub fn open() -> Result<Self, String> {
        match &maker() {
            b"GenuineIntel" => {
                let driver = Driver::load(INTEL_MODULE)?;
                let target = driver
                    .msr(0x1a2)
                    .map(tj_max)
                    .filter(|target| *target > 0)
                    .ok_or("This processor does not report its temperature limit")?;
                Ok(Self {
                    driver,
                    maker: Maker::Intel { target },
                    energy: None,
                    cores: None,
                    cores_age: 0,
                })
            }
            b"AuthenticAMD" => {
                let driver = Driver::load(AMD_MODULE)?;
                let (family, model) = family_and_model(__cpuid(1).eax);
                Ok(Self {
                    driver,
                    maker: Maker::Amd {
                        offset: tctl_offset(&processor_name()),
                        dies: die_registers(family, model),
                        bus: unsafe { CreateMutexW(None, false, w!(r"Global\Access_PCI")) }
                            .map_err(|error| error.message())?,
                    },
                    energy: None,
                    cores: None,
                    cores_age: 0,
                })
            }
            _ => Err("Slate cannot read this processor’s sensors".to_owned()),
        }
    }

    pub fn read(&mut self) -> Value {
        let (temp, hottest, units, counter) = match &self.maker {
            Maker::Intel { target } => {
                if self.cores_age == 0 {
                    self.cores = self.hottest_core(*target);
                }
                self.cores_age = (self.cores_age + 1) % 5;
                (
                    self.driver
                        .msr(0x1b1)
                        .and_then(|status| below(*target, status)),
                    self.cores,
                    0x606,
                    0x611,
                )
            }
            Maker::Amd { offset, dies, bus } => {
                let (temp, hottest) = self.amd(*offset, *dies, *bus);
                (temp, hottest, 0xc001_0299, 0xc001_029b)
            }
        };
        let mut watts = None;
        if let (Some(units), Some(energy)) = (self.driver.msr(units), self.driver.msr(counter)) {
            let now = Instant::now();
            if let Some((before, at)) = self.energy.replace((energy as u32, now)) {
                watts = power(before, energy as u32, units, (now - at).as_secs_f64());
            }
        }
        json!({"temp": temp, "hottest": hottest, "watts": watts})
    }

    fn hottest_core(&self, target: u32) -> Option<u32> {
        let mut hottest = None;
        unsafe {
            for group in 0..GetActiveProcessorGroupCount() {
                for core in 0..GetActiveProcessorCount(group) {
                    let pinned = GROUP_AFFINITY {
                        Mask: 1 << core,
                        Group: group,
                        ..Default::default()
                    };
                    if SetThreadGroupAffinity(GetCurrentThread(), &pinned, None).as_bool() {
                        let found = self
                            .driver
                            .msr(0x19c)
                            .filter(|status| status & 0x8000_0000 != 0)
                            .and_then(|status| below(target, status));
                        hottest = hottest.max(found);
                    }
                }
            }
        }
        hottest
    }

    fn amd(
        &self,
        offset: f64,
        dies: Option<(u32, u32)>,
        bus: HANDLE,
    ) -> (Option<u32>, Option<u32>) {
        let held = unsafe { WaitForSingleObject(bus, 100) };
        if held != WAIT_OBJECT_0 && held != WAIT_ABANDONED {
            return (None, None);
        }
        let smn = |address| {
            self.driver
                .call("ioctl_read_smn", address)
                .map(|value| value as u32)
        };
        let temp = smn(0x0005_9800).map(|raw| (control_temperature(raw) + offset).round() as u32);
        let hottest = dies.and_then(|(base, count)| {
            (0..count)
                .filter_map(|die| die_temperature(smn(base + die * 4)?))
                .max()
        });
        let _ = unsafe { ReleaseMutex(bus) };
        (temp, hottest)
    }
}

fn tj_max(target: u64) -> u32 {
    ((target >> 16) & 0xff) as u32
}

fn below(limit: u32, status: u64) -> Option<u32> {
    limit.checked_sub(((status >> 16) & 0x7f) as u32)
}

fn power(before: u32, after: u32, units: u64, seconds: f64) -> Option<u32> {
    let joules = f64::from(after.wrapping_sub(before)) / f64::from(1u32 << ((units >> 8) & 0x1f));
    (seconds > 0.1).then(|| (joules / seconds).round() as u32)
}

fn control_temperature(raw: u32) -> f64 {
    let degrees = f64::from(raw >> 21) * 0.125;
    if raw & 0x8_0000 != 0 || raw & 0x3_0000 == 0x3_0000 {
        degrees - 49.
    } else {
        degrees
    }
}

fn tctl_offset(name: &str) -> f64 {
    let has = |models: &[&str]| models.iter().any(|model| name.contains(model));
    if has(&["1600X", "1700X", "1800X"]) {
        -20.
    } else if has(&["2700X"]) {
        -10.
    } else if has(&["Threadripper 19", "Threadripper 29"]) {
        -27.
    } else {
        0.
    }
}

fn die_registers(family: u32, model: u32) -> Option<(u32, u32)> {
    match (family, model) {
        (0x1a, 0..=0x2f) => Some((0x0005_99f0, 16)),
        (0x19 | 0x1a, 0x61 | 0x44) => Some((0x0005_9b08, 8)),
        (0x17, 0x31 | 0x71) | (0x19, 0x21) => Some((0x0005_9954, 8)),
        _ => None,
    }
}

fn die_temperature(raw: u32) -> Option<u32> {
    let degrees = f64::from(raw & 0xfff) * 0.125 - 305.;
    (raw & 0xfff != 0 && degrees > 0. && degrees < 125.).then(|| degrees.round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_intel_temperature_is_the_limit_less_the_readout() {
        assert_eq!(tj_max(0x0069_0000), 105);
        assert_eq!(below(105, 0x883f_0000), Some(105 - 63));
        assert_eq!(below(100, 0x0000_0000), Some(100));
        assert_eq!(below(20, 0x007f_0000), None);
    }

    #[test]
    fn package_power_survives_the_counter_wrapping() {
        assert_eq!(power(u32::MAX - 16_383, 16_384, 14 << 8, 2.), Some(1));
        assert_eq!(power(0, 65 << 14, 14 << 8, 1.), Some(65));
        assert_eq!(power(0, 1, 14 << 8, 0.), None);
    }

    #[test]
    fn amd_temperatures_apply_the_range_bit_and_the_model_offset() {
        assert_eq!(control_temperature(480 << 21), 60.);
        assert_eq!(control_temperature(872 << 21 | 0x8_0000), 60.);
        assert_eq!(control_temperature(872 << 21 | 0x3_0000), 60.);
        assert_eq!(tctl_offset("AMD Ryzen 7 2700X Eight-Core Processor"), -10.);
        assert_eq!(tctl_offset("AMD Ryzen 9 7950X 16-Core Processor"), 0.);
        assert_eq!(die_temperature(2_920), Some(60));
        assert_eq!(die_temperature(0), None);
        assert_eq!(family_and_model(0x00a2_0f10), (0x19, 0x21));
        assert_eq!(die_registers(0x19, 0x21), Some((0x0005_9954, 8)));
        assert_eq!(die_registers(0x17, 0x01), None);
    }
}
