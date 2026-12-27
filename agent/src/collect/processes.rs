use super::pdh::{FIRST_SAMPLE, STALE};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;
use windows::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS, SystemProcessInformation,
};
use windows::Win32::Foundation::{STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING};
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows::core::{HSTRING, PWSTR};

static ROOM: AtomicUsize = AtomicUsize::new(128 * 1024);
const PROCESS_PATH: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(88);

const SHOWN: usize = 40;
const BUSY_ON_DISK: usize = 8;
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
struct Asked {
    id: usize,
    path: UNICODE_STRING,
}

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
        if self.at.is_none_or(|at| at.elapsed() > STALE) {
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
        Some(
            shown(groups.into_iter().collect())
                .into_iter()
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

fn shown(mut groups: Vec<(String, Group)>) -> Vec<(String, Group)> {
    let weight = |group: &Group| group.cpu * 40. + group.memory as f64 / 104_857_600.;
    groups.sort_by(|(_, a), (_, b)| weight(b).total_cmp(&weight(a)));
    let mut rest = groups.split_off(groups.len().min(SHOWN));
    rest.retain(|(_, group)| group.io >= 1_000.);
    rest.sort_by(|(_, a), (_, b)| b.io.total_cmp(&a.io));
    groups.extend(rest.into_iter().take(BUSY_ON_DISK));
    groups
}

fn query(buffer: &mut Vec<u64>) -> Option<()> {
    if buffer.is_empty() {
        *buffer = vec![0; ROOM.load(Relaxed)];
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
            *buffer = vec![0; needed as usize / 8 + 8 * 1024];
            ROOM.store(buffer.len(), Relaxed);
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

pub fn guarded_path(id: u32) -> Option<String> {
    let mut letters = [0; 1024];
    let mut asked = Asked {
        id: id as usize,
        path: UNICODE_STRING {
            Length: 0,
            MaximumLength: size_of_val(&letters) as u16,
            Buffer: PWSTR(letters.as_mut_ptr()),
        },
    };
    unsafe {
        NtQuerySystemInformation(
            PROCESS_PATH,
            (&raw mut asked).cast(),
            size_of::<Asked>() as u32,
            std::ptr::null_mut(),
        )
    }
    .ok()
    .ok()?;
    let path = String::from_utf16_lossy(&letters[..usize::from(asked.path.Length) / 2]);
    ('A'..='Z').find_map(|drive| {
        let drive = format!("{drive}:");
        let mut device = [0; 512];
        let length = unsafe { QueryDosDeviceW(&HSTRING::from(&drive), Some(&mut device)) } as usize;
        let device = String::from_utf16_lossy(&device[..length]);
        on_drive(&path, &drive, device.split('\0').next()?)
    })
}

fn on_drive(path: &str, drive: &str, device: &str) -> Option<String> {
    let rest = path.strip_prefix(device)?;
    (!device.is_empty() && rest.starts_with('\\')).then(|| format!("{drive}{rest}"))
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
    fn a_program_that_guards_itself_is_still_found_on_its_drive() {
        let device = r"\Device\HarddiskVolume3";
        assert_eq!(
            on_drive(r"\Device\HarddiskVolume3\Fan\fan.exe", "C:", device),
            Some(r"C:\Fan\fan.exe".to_owned())
        );
        assert_eq!(
            on_drive(r"\Device\HarddiskVolume31\fan.exe", "C:", device),
            None
        );
        assert_eq!(on_drive("", "A:", ""), None);
        let own = std::env::current_exe().unwrap();
        assert_eq!(
            guarded_path(std::process::id()).unwrap().to_lowercase(),
            own.display().to_string().to_lowercase()
        );
    }

    #[test]
    fn a_light_program_that_is_busy_on_the_disk_is_still_listed() {
        let group = |memory: i64, io: f64| Group {
            memory,
            cpu: 0.,
            heaviest: (0, 0, 0),
            count: 1,
            io,
        };
        let mut groups = (0..SHOWN as i64)
            .map(|at| (format!("heavy{at}.exe"), group((at + 1) << 30, 0.)))
            .collect::<Vec<_>>();
        groups.push(("quiet.exe".to_owned(), group(1, 0.)));
        groups.push(("copy.exe".to_owned(), group(1, 5_000_000.)));
        let names = shown(groups);
        assert_eq!(names.len(), SHOWN + 1);
        assert_eq!(names[SHOWN].0, "copy.exe");
    }

    #[test]
    fn a_list_left_for_a_while_is_sampled_again() {
        let mut list = List::default();
        list.read().unwrap();
        list.at = Instant::now().checked_sub(STALE * 6);
        let started = Instant::now();
        list.read().unwrap();
        assert!(started.elapsed() >= FIRST_SAMPLE);
    }
}
