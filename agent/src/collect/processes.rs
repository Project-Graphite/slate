use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Instant;
use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
use windows::Win32::Foundation::{
    CloseHandle, FILETIME, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};

const FIRST_SAMPLE: std::time::Duration = std::time::Duration::from_millis(250);
const SHOWN: usize = 40;
const PROTECTED: [&str; 12] = [
    "system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "memory compression",
    "slate.exe",
];

#[repr(C)]
struct Entry {
    next: u32,
    threads: u32,
    working_set_private: i64,
    hard_faults: u32,
    threads_peak: u32,
    cycles: u64,
    created: i64,
    user: i64,
    kernel: i64,
    name: UNICODE_STRING,
    priority: i32,
    id: usize,
    parent: usize,
    handles: u32,
    session: u32,
    key: usize,
    memory: [usize; 2],
    faults: u32,
    sizes: [usize; 9],
    operations: [i64; 3],
    read: i64,
    written: i64,
    other: i64,
}

pub struct Running {
    pub id: u32,
    pub parent: u32,
    pub born: i64,
    pub name: String,
    pub threads: u32,
    pub handles: u32,
}

#[derive(Default)]
pub struct List {
    buffer: Vec<u64>,
    before: HashMap<(usize, i64), (i64, i64)>,
    at: Option<Instant>,
}

struct Group {
    memory: i64,
    cpu: f64,
    heaviest: (i64, usize, i64),
    count: u32,
    io: f64,
}

impl List {
    pub fn read(&mut self) -> Option<Value> {
        if self.at.is_none() {
            self.sample()?;
            std::thread::sleep(FIRST_SAMPLE);
        }
        self.sample()
    }

    fn sample(&mut self) -> Option<Value> {
        query(&mut self.buffer)?;
        let now = Instant::now();
        let seconds = self.at.replace(now).map(|at| (now - at).as_secs_f64());
        let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get()) as f64;
        let mut current = HashMap::with_capacity(self.before.len());
        let mut groups = HashMap::<String, Group>::new();
        for entry in entries(&self.buffer) {
            if entry.id != 0 {
                let name = name(entry);
                let used = entry.user + entry.kernel;
                let moved = entry.read + entry.written;
                let key = (entry.id, entry.created);
                let (cpu, io) = match (self.before.get(&key), seconds) {
                    (Some(before), Some(seconds)) if seconds > 0. => (
                        (used - before.0) as f64 / 100_000. / seconds / cores,
                        (moved - before.1) as f64 / seconds,
                    ),
                    _ => (0., 0.),
                };
                current.insert(key, (used, moved));
                let group = groups.entry(name).or_insert(Group {
                    memory: 0,
                    cpu: 0.,
                    heaviest: (-1, 0, 0),
                    count: 0,
                    io: 0.,
                });
                group.memory += entry.working_set_private;
                group.cpu += cpu;
                group.io += io;
                group.count += 1;
                group.heaviest =
                    group
                        .heaviest
                        .max((entry.working_set_private, entry.id, entry.created));
            }
        }
        self.before = current;
        let mut groups = groups.into_iter().collect::<Vec<_>>();
        let weight = |group: &Group| group.cpu * 40. + group.memory as f64 / 104_857_600.;
        groups.sort_by(|(_, a), (_, b)| weight(b).total_cmp(&weight(a)));
        Some(
            groups
                .into_iter()
                .take(SHOWN)
                .map(|(name, group)| {
                    json!({
                        "cpu": (group.cpu * 10.).round() / 10.,
                        "mb": group.memory / 1_048_576,
                        "count": group.count,
                        "io": group.io as u64 / 1_000 * 1_000,
                        "pid": group.heaviest.1,
                        "born": group.heaviest.2.to_string(),
                        "safe": !is_protected(&name),
                        "name": name,
                    })
                })
                .collect(),
        )
    }
}

fn query(buffer: &mut Vec<u64>) -> Option<()> {
    if buffer.is_empty() {
        buffer.resize(128 * 1024, 0);
    }
    loop {
        let mut needed = 0;
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 8) as u32,
                &mut needed,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH {
            buffer.resize(needed as usize / 8 + 8 * 1024, 0);
            continue;
        }
        return status.is_ok().then_some(());
    }
}

fn entries(buffer: &[u64]) -> impl Iterator<Item = &Entry> {
    let start = buffer.as_ptr().cast::<u8>();
    std::iter::successors(Some(start), |at| {
        let next = unsafe { &*at.cast::<Entry>() }.next;
        (next != 0).then(|| unsafe { at.add(next as usize) })
    })
    .map(|at| unsafe { &*at.cast::<Entry>() })
}

fn name(entry: &Entry) -> String {
    if entry.name.Buffer.is_null() {
        "System".to_owned()
    } else {
        unsafe { entry.name.Buffer.to_string() }.unwrap_or_default()
    }
}

pub fn snapshot() -> Vec<Running> {
    let mut buffer = Vec::new();
    if query(&mut buffer).is_none() {
        return Vec::new();
    }
    entries(&buffer)
        .filter(|entry| entry.id != 0)
        .map(|entry| Running {
            id: entry.id as u32,
            parent: entry.parent as u32,
            born: entry.created,
            name: name(entry),
            threads: entry.threads,
            handles: entry.handles,
        })
        .collect()
}

pub fn names() -> HashMap<u32, String> {
    snapshot()
        .into_iter()
        .map(|process| (process.id, process.name))
        .collect()
}

pub fn is_protected(name: &str) -> bool {
    PROTECTED.contains(&name.to_ascii_lowercase().as_str())
}

pub fn end(id: u32, born: i64, name: &str) -> Result<String, String> {
    if is_protected(name) {
        return Err(format!("Windows needs {name}"));
    }
    unsafe {
        let process = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
            false,
            id,
        )
        .map_err(|error| format!("{name} can't be ended: {}", error.message()))?;
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        let ended = match GetProcessTimes(process, created, exited, kernel, user) {
            Ok(()) if super::stats::ticks(*created) as i64 == born => {
                match TerminateProcess(process, 1) {
                    Ok(()) if WaitForSingleObject(process, 3_000) == WAIT_OBJECT_0 => {
                        Ok(format!("{name} is closed"))
                    }
                    Ok(()) => Err(format!("{name} is still closing")),
                    Err(error) => Err(error.message()),
                }
            }
            _ => Err(format!("{name} already closed")),
        };
        let _ = CloseHandle(process);
        ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_processes_are_listed_with_their_memory() {
        let list = List::default().read().unwrap();
        let list = list.as_array().unwrap();
        assert!(list.len() > 10);
        assert!(list.iter().any(|entry| entry["mb"].as_i64().unwrap() > 10));
    }

    #[test]
    fn system_processes_and_reused_ids_are_refused() {
        assert!(end(4, 0, "System").is_err());
        let mut child = std::process::Command::new("ping.exe")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert!(
            end(child.id(), 1, "PING.EXE")
                .unwrap_err()
                .contains("already closed")
        );
        assert!(child.try_wait().unwrap().is_none());
        child.kill().unwrap();
    }
}
