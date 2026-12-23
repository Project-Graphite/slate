use serde_json::Value;
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

const RELIST: Duration = Duration::from_secs(30);
const WHOLE: u64 = 4 * 1024 * 1024;
pub const STEP: u64 = 64 * 1024 * 1024;
const TAIL: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    pub at: u64,
    pub len: u64,
}

pub fn stamp(path: &Path) -> Option<Stamp> {
    let found = fs::metadata(path).ok()?;
    let since = found.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(Stamp {
        at: since.as_millis() as u64,
        len: found.len(),
    })
}

pub fn fresh(path: &Path, now: u64, window: u64) -> Option<Stamp> {
    stamp(path).filter(|stamp| now.saturating_sub(stamp.at) <= window)
}

pub fn entries(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect()
}

pub fn under(folder: &Path, depth: usize) -> Vec<PathBuf> {
    (0..depth).fold(vec![folder.to_owned()], |folders, _| {
        folders.iter().flat_map(|folder| entries(folder)).collect()
    })
}

pub fn name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

pub fn stem(path: &Path) -> &str {
    path.file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

pub fn json(path: &Path) -> Option<Value> {
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(WHOLE).read_to_end(&mut bytes).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn first_line(path: &Path) -> Option<Value> {
    let mut line = String::new();
    BufReader::new(File::open(path).ok()?.take(WHOLE))
        .read_line(&mut line)
        .ok()?;
    serde_json::from_str(&line).ok()
}

struct Followed {
    read: u64,
    state: Box<dyn Any + Send>,
}

#[derive(Default)]
pub struct Cache {
    followed: HashMap<PathBuf, Followed>,
    listed: HashMap<PathBuf, (Instant, Vec<PathBuf>)>,
    used: HashSet<PathBuf>,
    pub spent: u64,
}

impl Cache {
    pub fn listed(
        &mut self,
        root: &Path,
        now: u64,
        window: u64,
        list: impl FnOnce() -> Vec<PathBuf>,
    ) -> Vec<PathBuf> {
        match self.listed.get(root) {
            Some((at, found)) if at.elapsed() < RELIST => found.clone(),
            _ => {
                let mut found = list();
                found.retain(|path| fresh(path, now, window).is_some());
                self.listed
                    .insert(root.to_owned(), (Instant::now(), found.clone()));
                found
            }
        }
    }

    pub fn follow<T: Default + Clone + Send + 'static>(
        &mut self,
        path: &Path,
        line: impl FnMut(&mut T, &str),
    ) -> Option<T> {
        self.follow_within(path, u64::MAX, line)
            .map(|(state, _)| state)
    }

    pub fn catch_up<T: Default + Clone + Send + 'static>(
        &mut self,
        path: &Path,
        line: impl FnMut(&mut T, &str),
    ) -> Option<(T, bool)> {
        self.follow_within(path, STEP.saturating_sub(self.spent).max(TAIL), line)
    }

    pub fn newest<T: Default>(&self, path: &Path, line: impl FnMut(&mut T, &str)) -> Option<T> {
        let start = fs::metadata(path).ok()?.len().saturating_sub(TAIL);
        let mut state = T::default();
        lines_from(path, start, u64::MAX, &mut state, line)?;
        Some(state)
    }

    fn follow_within<T: Default + Clone + Send + 'static>(
        &mut self,
        path: &Path,
        limit: u64,
        line: impl FnMut(&mut T, &str),
    ) -> Option<(T, bool)> {
        let length = fs::metadata(path).ok()?.len();
        self.used.insert(path.to_owned());
        let entry = self
            .followed
            .entry(path.to_owned())
            .or_insert_with(|| Followed {
                read: 0,
                state: Box::new(T::default()),
            });
        if length < entry.read {
            *entry = Followed {
                read: 0,
                state: Box::new(T::default()),
            };
        }
        let state = entry.state.downcast_mut::<T>()?;
        let mut ended = true;
        if length > entry.read {
            let (read, all) = lines_from(path, entry.read, limit, state, line)?;
            entry.read += read;
            self.spent = self.spent.saturating_add(read);
            ended = all;
        }
        Some((state.clone(), ended))
    }

    pub fn forget_unused(&mut self) {
        self.followed.retain(|path, _| self.used.contains(path));
        self.used.clear();
        self.spent = 0;
    }
}

fn lines_from<T>(
    path: &Path,
    start: u64,
    limit: u64,
    state: &mut T,
    mut line: impl FnMut(&mut T, &str),
) -> Option<(u64, bool)> {
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut reader = BufReader::new(file);
    let mut bytes = Vec::new();
    let mut read = 0;
    while read < limit {
        bytes.clear();
        let count = reader.read_until(b'\n', &mut bytes).ok()?;
        if count == 0 || bytes.last() != Some(&b'\n') {
            return Some((read, true));
        }
        read += count as u64;
        line(state, &String::from_utf8_lossy(&bytes));
    }
    Some((read, false))
}

pub fn parsed(line: &str) -> Option<Value> {
    serde_json::from_str(line.trim_start_matches('\u{feff}')).ok()
}

pub fn millis(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number.as_f64().map(|number| {
            if number < 100_000_000_000. {
                (number * 1_000.) as u64
            } else {
                number as u64
            }
        }),
        Value::String(text) => iso(text),
        _ => None,
    }
}

fn iso(text: &str) -> Option<u64> {
    let digits = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
    let (hour, minute, second) = (digits(11, 13)?, digits(14, 16)?, digits(17, 19)?);
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    let mut rest = text.get(19..)?;
    let mut fraction = 0;
    if let Some(after) = rest.strip_prefix('.') {
        let count = after.bytes().take_while(u8::is_ascii_digit).count();
        fraction = format!("{:0<3}", &after[..count.min(3)]).parse().ok()?;
        rest = &after[count..];
    }
    let offset = match rest.get(..1) {
        Some(sign @ ("+" | "-")) => {
            let part = |from: usize| rest.get(from..from + 2)?.parse::<i64>().ok();
            let minutes = part(1)? * 60 + part(4).unwrap_or_default();
            if sign == "+" { minutes } else { -minutes }
        }
        _ => 0,
    };
    let seconds = days * 86_400 + hour * 3_600 + (minute - offset) * 60 + second;
    u64::try_from(seconds * 1_000 + fraction).ok()
}

#[cfg(test)]
pub mod made_up {
    use std::fs;
    use std::path::PathBuf;

    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("slate-sessions-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        pub fn write(&self, file: &str, text: &str) -> PathBuf {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::made_up::Folder;
    use super::*;

    #[test]
    fn times_are_read_in_every_shape() {
        let text = |text: &str| millis(&Value::String(text.to_owned()));
        assert_eq!(text("1970-01-02T00:00:00Z"), Some(86_400_000));
        assert_eq!(
            text("2026-12-22T10:00:00.5+02:00"),
            text("2026-12-22T08:00:00.500Z")
        );
        assert_eq!(
            millis(&Value::from(1_800_000_000_u64)),
            Some(1_800_000_000_000)
        );
        assert_eq!(text("yesterday"), None);
    }

    #[test]
    fn only_new_complete_lines_are_read() {
        let folder = Folder::new("follow");
        let path = folder.write("a.jsonl", "one\ntwo\nthr");
        let mut cache = Cache::default();
        let mut read = || {
            cache
                .follow(&path, |seen: &mut Vec<String>, line| {
                    seen.push(line.trim().to_owned());
                })
                .unwrap()
        };
        assert_eq!(read(), ["one", "two"]);
        folder.write("a.jsonl", "one\ntwo\nthree\n");
        assert_eq!(read(), ["one", "two", "three"]);
        folder.write("a.jsonl", "new\n");
        assert_eq!(read(), ["new"]);
    }
}
