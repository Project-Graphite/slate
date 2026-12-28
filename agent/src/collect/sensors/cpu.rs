use super::helper;
use crate::services::{Account, Ask, Field, Service};
use serde::Serialize;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ureq::Agent;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Memory::{
    FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
    VirtualQuery,
};
use windows::core::w;

const PORT: &str = "8085";
const AGAIN: Duration = Duration::from_secs(120);
const PACKAGE: [&str; 5] = [
    "CPU Package",
    "Core (Tctl/Tdie)",
    "Tctl/Tdie",
    "Core (Tdie)",
    "Core (Tctl)",
];

pub static LIBRE_HARDWARE_MONITOR: Service = Service {
    id: "librehardwaremonitor",
    name: "LibreHardwareMonitor",
    about: "CPU temperature and fan speeds from its web server",
    group: "Hardware",
    help: "In LibreHardwareMonitor, select Options > Remote web server > Run. Enter the port here only if it differs from 8085.",
    page: "https://github.com/LibreHardwareMonitor/LibreHardwareMonitor",
    many: false,
    fields: &[Field {
        key: "port",
        title: "Port",
        ask: Ask::Text(PORT),
        needed: true,
    }],
    topics: &["sensors"],
    check,
};

#[derive(Clone, Default, PartialEq, Debug, Serialize)]
pub struct Fan {
    pub name: String,
    pub rpm: u32,
}

#[derive(Clone, Default, PartialEq, Debug, Serialize)]
pub struct Cpu {
    pub temp: Option<u32>,
    pub hottest: Option<u32>,
    pub watts: Option<u32>,
    pub fans: Vec<Fan>,
    pub from: Vec<&'static str>,
    pub note: Option<String>,
}

impl Cpu {
    fn add(&mut self, from: &'static str, other: Self) {
        if other.temp.is_none() && other.watts.is_none() && other.fans.is_empty() {
            return;
        }
        let gives_more = (self.temp.is_none() && other.temp.is_some())
            || (self.watts.is_none() && other.watts.is_some())
            || (self.fans.is_empty() && !other.fans.is_empty());
        if gives_more {
            self.from.push(from);
        }
        self.temp = self.temp.or(other.temp);
        self.hottest = self.hottest.or(other.hottest);
        self.watts = self.watts.or(other.watts);
        if self.fans.is_empty() {
            self.fans = other.fans;
        }
    }
}

#[derive(Default)]
struct Sources {
    read: Option<(Instant, Cpu)>,
    web_refused: Option<Instant>,
    web: Option<Agent>,
}

pub fn read(config: Option<&Arc<crate::config::Config>>) -> Cpu {
    static SOURCES: Mutex<Option<Sources>> = Mutex::new(None);
    let mut sources = SOURCES.lock().unwrap();
    let sources = sources.get_or_insert_default();
    if let Some((at, cpu)) = &sources.read
        && at.elapsed() < Duration::from_millis(900)
    {
        return cpu.clone();
    }
    let mut cpu = Cpu::default();
    match helper::read() {
        Some(Ok(reading)) => cpu.add("Slate", helped(&reading)),
        Some(Err(why)) => cpu.note = Some(why),
        None => {}
    }
    if sources.web_refused.is_none_or(|at| at.elapsed() > AGAIN) {
        let port = config
            .and_then(|config| config.account(LIBRE_HARDWARE_MONITOR.id))
            .map_or_else(
                || PORT.to_owned(),
                |account| account.text("port").to_owned(),
            );
        match web(sources.web.get_or_insert_with(agent), &port) {
            Ok(found) => {
                sources.web_refused = None;
                cpu.add("LibreHardwareMonitor", found);
            }
            Err(_) => sources.web_refused = Some(Instant::now()),
        }
    }
    if let Some(found) = afterburner() {
        cpu.add("MSI Afterburner", found);
    }
    if cpu.temp.is_some() {
        cpu.note = None;
    } else if cpu.note.is_none() {
        cpu.note = Some("Switch on CPU temperature in Slate on the PC, under Mods".to_owned());
    }
    sources.read = Some((Instant::now(), cpu.clone()));
    cpu
}

fn helped(reading: &Value) -> Cpu {
    let number = |key: &str, most: u64| {
        reading[key]
            .as_u64()
            .filter(|value| (1..=most).contains(value))
            .map(|value| value as u32)
    };
    Cpu {
        temp: number("temp", 150),
        hottest: number("hottest", 150),
        watts: number("watts", 2_000),
        ..Default::default()
    }
}

fn agent() -> Agent {
    Agent::config_builder()
        .timeout_connect(Some(Duration::from_millis(300)))
        .timeout_global(Some(Duration::from_secs(2)))
        .user_agent("Slate")
        .build()
        .into()
}

fn web(agent: &Agent, port: &str) -> Result<Cpu, String> {
    let port = port
        .trim()
        .parse::<u16>()
        .map_err(|_| "Enter a numeric port".to_owned())?;
    let tree = agent
        .get(format!("http://127.0.0.1:{port}/data.json"))
        .call()
        .and_then(|mut reply| reply.body_mut().read_json::<Value>())
        .map_err(|_| {
            format!("No response on port {port}. Start the LibreHardwareMonitor web server")
        })?;
    Ok(tree_readings(&tree))
}

fn check(account: &Account) -> Result<String, String> {
    let found = web(&agent(), account.text("port"))?;
    found
        .temp
        .map(|temp| format!("The CPU is at {temp} °C"))
        .ok_or_else(|| {
            "CPU temperature unavailable. Run LibreHardwareMonitor as administrator".to_owned()
        })
}

struct Sensor<'a> {
    on_cpu: bool,
    name: &'a str,
    value: f64,
    unit: &'a str,
}

fn walk<'a>(node: &'a Value, on_cpu: bool, found: &mut Vec<Sensor<'a>>) {
    let says = |key: &str| node[key].as_str().unwrap_or_default();
    let on_cpu = on_cpu
        || says("HardwareId").starts_with("/intelcpu")
        || says("HardwareId").starts_with("/amdcpu")
        || says("ImageURL").ends_with("/cpu.png");
    if let Some((value, unit)) = says("Value").split_once(' ')
        && let Ok(value) = value.replace(',', ".").parse::<f64>()
    {
        let (value, unit) = match unit {
            "°F" => ((value - 32.) / 1.8, "°C"),
            unit => (value, unit),
        };
        found.push(Sensor {
            on_cpu,
            name: says("Text"),
            value,
            unit,
        });
    }
    for child in node["Children"].as_array().into_iter().flatten() {
        walk(child, on_cpu, found);
    }
}

fn tree_readings(tree: &Value) -> Cpu {
    let mut sensors = Vec::new();
    walk(tree, false, &mut sensors);
    let of = |unit: &'static str| {
        sensors
            .iter()
            .filter(move |sensor| sensor.unit == unit && sensor.value > 0.)
    };
    let named = |unit: &'static str, names: &[&str]| {
        names.iter().find_map(|name| {
            of(unit)
                .find(|sensor| sensor.on_cpu && sensor.name == *name)
                .map(|sensor| sensor.value.round() as u32)
        })
    };
    let cores = of("°C")
        .filter(|sensor| {
            sensor.on_cpu
                && sensor.name.starts_with("CPU Core #")
                && !sensor.name.contains("Distance")
        })
        .map(|sensor| sensor.value.round() as u32)
        .max();
    let hottest = named("°C", &["Core Max", "CCDs Max (Tdie)"]).or(cores);
    Cpu {
        temp: named("°C", &PACKAGE).or(hottest),
        hottest,
        watts: named("W", &["CPU Package", "Package"]),
        fans: of("RPM")
            .map(|sensor| Fan {
                name: sensor.name.to_owned(),
                rpm: sensor.value.round() as u32,
            })
            .collect(),
        ..Default::default()
    }
}

fn shared_readings(memory: &[u8]) -> Option<Cpu> {
    let word = |at: usize| Some(u32::from_le_bytes(*memory.get(at..)?.first_chunk()?));
    if word(0)? != u32::from_be_bytes(*b"MAHM") || word(4)? >> 16 != 2 {
        return None;
    }
    let (header, count, size) = (word(8)? as usize, word(12)?, word(16)? as usize);
    if count > 1024 || !(1324..=65_536).contains(&size) {
        return None;
    }
    let mut cpu = Cpu::default();
    for entry in 0..count as usize {
        let data = header + entry * size + 1300;
        let value = f32::from_bits(word(data)?);
        let degrees_or_watts = (value > 0. && value < 2_000.).then(|| value.round() as u32);
        match word(data + 20)? {
            0x80 => cpu.temp = cpu.temp.max(degrees_or_watts),
            0x100 if word(data + 16)? == u32::MAX => cpu.watts = degrees_or_watts,
            _ => {}
        }
    }
    Some(cpu)
}

fn afterburner() -> Option<Cpu> {
    unsafe {
        let mapping = OpenFileMappingW(FILE_MAP_READ.0, false, w!("MAHMSharedMemory")).ok()?;
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        let _ = CloseHandle(mapping);
        if view.Value.is_null() {
            return None;
        }
        let mut about = MEMORY_BASIC_INFORMATION::default();
        let found = (VirtualQuery(Some(view.Value), &mut about, size_of_val(&about)) != 0)
            .then(|| std::slice::from_raw_parts(view.Value.cast::<u8>(), about.RegionSize))
            .and_then(shared_readings);
        let _ = UnmapViewOfFile(view);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_web_tree_gives_package_hottest_core_power_and_fans() {
        let leaf = |name: &str, value: &str| json!({"Text": name, "Value": value, "Children": []});
        let tree = json!({"Text": "Sensor", "Value": "", "Children": [
            {"Text": "Board", "Children": [leaf("Fan #2", "1180 RPM"), leaf("Fan #3", "0 RPM"), leaf("Temperature #1", "90,0 °C")]},
            {"Text": "Processor", "HardwareId": "/intelcpu/0", "Children": [
                leaf("CPU Core #1", "51,0 °C"),
                leaf("CPU Core #2", "63,0 °C"),
                leaf("CPU Core #1 Distance to TjMax", "99,0 °C"),
                leaf("CPU Package", "58,4 °C"),
                leaf("CPU Package", "42,7 W"),
            ]},
        ]});
        assert_eq!(
            tree_readings(&tree),
            Cpu {
                temp: Some(58),
                hottest: Some(63),
                watts: Some(43),
                fans: vec![Fan {
                    name: "Fan #2".to_owned(),
                    rpm: 1180
                }],
                ..Default::default()
            }
        );
    }

    #[test]
    fn afterburner_memory_is_read_only_in_the_layout_it_knows() {
        let mut memory = vec![0u8; 32 + 2 * 1324];
        let mut put =
            |at: usize, value: u32| memory[at..at + 4].copy_from_slice(&value.to_le_bytes());
        for (at, value) in [
            (0, u32::from_be_bytes(*b"MAHM")),
            (4, 2 << 16),
            (8, 32),
            (12, 2),
            (16, 1324),
        ] {
            put(at, value);
        }
        put(32 + 1300, 61.4f32.to_bits());
        put(32 + 1320, 0x80);
        put(32 + 1324 + 1300, 77f32.to_bits());
        put(32 + 1324 + 1316, u32::MAX);
        put(32 + 1324 + 1320, 0x100);
        let found = shared_readings(&memory).unwrap();
        assert_eq!((found.temp, found.watts), (Some(61), Some(77)));
        memory[6] = 3;
        assert_eq!(shared_readings(&memory), None);
    }

    #[test]
    fn a_later_source_only_fills_what_is_missing() {
        let mut cpu = Cpu::default();
        cpu.add("Slate", helped(&json!({"temp": 55, "watts": 900_000})));
        cpu.add(
            "MSI Afterburner",
            Cpu {
                temp: Some(99),
                watts: Some(30),
                ..Default::default()
            },
        );
        assert_eq!((cpu.temp, cpu.watts), (Some(55), Some(30)));
        assert_eq!(cpu.from, ["Slate", "MSI Afterburner"]);
    }
}
