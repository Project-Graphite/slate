use super::pdh::Query;
use super::stats::{Device, Gpu, gigabytes};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::{c_int, c_uint};
use windows::Win32::System::LibraryLoader::GetProcAddress;
use windows::core::{PCSTR, s};

const SHOWN: usize = 12;

pub struct Graphics {
    gpu: Option<Gpu>,
    query: Option<Query>,
}

impl Graphics {
    pub fn new() -> Self {
        Self {
            gpu: Gpu::open(),
            query: None,
        }
    }

    pub fn read(&mut self) -> Option<Value> {
        let mut state = self.gpu.as_ref().map_or_else(|| json!({}), card);
        if self.query.is_none() {
            self.query = Query::open(&[
                r"\GPU Process Memory(*)\Local Usage",
                r"\GPU Engine(*)\Utilization Percentage",
            ]);
        }
        let query = self.query.as_mut()?;
        if !query.collect() {
            return None;
        }
        let names = super::processes::names();
        let mut programs = Vec::<(&String, u64, f64)>::new();
        for (id, memory, load) in users(&query.values(0), &query.values(1)) {
            let Some(name) = names.get(&id) else {
                continue;
            };
            match programs.iter_mut().find(|program| program.0 == name) {
                Some(program) => {
                    program.1 += memory;
                    program.2 += load;
                }
                None => programs.push((name, memory, load)),
            }
        }
        programs.sort_by_key(|program| std::cmp::Reverse(program.1));
        state["processes"] = programs
            .into_iter()
            .take(SHOWN)
            .map(|(name, memory, load)| {
                json!({"name": name, "mb": memory / 1_048_576, "load": load.min(100.).round() as u32})
            })
            .collect();
        Some(state)
    }
}

fn users(memory: &[(String, f64)], engines: &[(String, f64)]) -> Vec<(u32, u64, f64)> {
    let process = |name: &str| {
        name.strip_prefix("pid_")?
            .split('_')
            .next()?
            .parse::<u32>()
            .ok()
    };
    let mut users = HashMap::<u32, (u64, HashMap<&str, f64>)>::new();
    for (name, bytes) in memory {
        if let Some(id) = process(name) {
            users.entry(id).or_default().0 += *bytes as u64;
        }
    }
    for (name, load) in engines {
        if let (Some(id), Some((_, engine))) = (process(name), name.split_once("engtype_")) {
            *users.entry(id).or_default().1.entry(engine).or_default() += load;
        }
    }
    let mut users = users
        .into_iter()
        .map(|(id, (memory, engines))| (id, memory, engines.into_values().fold(0., f64::max)))
        .filter(|(_, memory, load)| *memory >= 1_048_576 || *load >= 0.5)
        .collect::<Vec<_>>();
    users.sort_by_key(|user| user.0);
    users
}

fn card(gpu: &Gpu) -> Value {
    let clock = |name: PCSTR, kind: c_int| unsafe {
        let ask: extern "C" fn(Device, c_int, *mut c_uint) -> c_int =
            std::mem::transmute(GetProcAddress(gpu.library, name)?);
        let mut value = 0;
        (ask(gpu.device, kind, &mut value) == 0).then_some(value)
    };
    let sampled = |name: PCSTR| unsafe {
        let ask: extern "C" fn(Device, *mut c_uint, *mut c_uint) -> c_int =
            std::mem::transmute(GetProcAddress(gpu.library, name)?);
        let (mut value, mut period) = (0, 0);
        (ask(gpu.device, &mut value, &mut period) == 0).then_some(value)
    };
    let sessions = || unsafe {
        let ask: extern "C" fn(Device, *mut c_uint, *mut c_uint, *mut c_uint) -> c_int =
            std::mem::transmute(GetProcAddress(
                gpu.library,
                s!("nvmlDeviceGetEncoderStats"),
            )?);
        let (mut count, mut fps, mut latency) = (0, 0, 0);
        (ask(gpu.device, &mut count, &mut fps, &mut latency) == 0).then_some((count, fps))
    };
    let fans = (0..gpu.ask::<c_uint>(s!("nvmlDeviceGetNumFans")).unwrap_or(0))
        .filter_map(|fan| clock(s!("nvmlDeviceGetFanSpeed_v2"), fan as c_int))
        .collect::<Vec<_>>();
    let watts = |name: PCSTR| gpu.ask::<c_uint>(name).map(|milliwatts| milliwatts / 1_000);
    let encoder = sessions();
    json!({
        "name": gpu.name,
        "clock": clock(s!("nvmlDeviceGetClockInfo"), 0),
        "clockMax": clock(s!("nvmlDeviceGetMaxClockInfo"), 0),
        "memoryClock": clock(s!("nvmlDeviceGetClockInfo"), 2),
        "memoryClockMax": clock(s!("nvmlDeviceGetMaxClockInfo"), 2),
        "fans": fans,
        "watts": watts(s!("nvmlDeviceGetPowerUsage")),
        "limit": watts(s!("nvmlDeviceGetEnforcedPowerLimit")),
        "encoder": sampled(s!("nvmlDeviceGetEncoderUtilization")),
        "decoder": sampled(s!("nvmlDeviceGetDecoderUtilization")),
        "encoding": encoder.map(|encoder| encoder.0),
        "fps": encoder.filter(|encoder| encoder.0 > 0).map(|encoder| encoder.1),
        "vram": gpu
            .ask::<[u64; 3]>(s!("nvmlDeviceGetMemoryInfo"))
            .map(|memory| json!({"total": gigabytes(memory[0]), "used": gigabytes(memory[2])})),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_and_memory_are_summed_per_process() {
        let memory = [
            ("pid_7_luid_0_phys_0".to_owned(), 2_097_152.),
            ("pid_9_luid_0_phys_0".to_owned(), 0.),
        ];
        let engines = [
            ("pid_7_luid_0_eng_0_engtype_3D".to_owned(), 10.),
            ("pid_7_luid_0_eng_1_engtype_3D".to_owned(), 5.),
            ("pid_7_luid_0_eng_2_engtype_Copy".to_owned(), 8.),
        ];
        assert_eq!(users(&memory, &engines), [(7, 2_097_152, 15.)]);
    }

    #[test]
    #[ignore]
    fn show_the_live_graphics_of_this_pc() {
        println!("{:?}", Graphics::new().read());
    }
}
