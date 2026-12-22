use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use windows::Win32::System::SystemInformation::GetLocalTime;

static FILE: OnceLock<Mutex<File>> = OnceLock::new();
const LIMIT: u64 = 512 * 1024;

pub fn open(folder: &Path) {
    let path = folder.join("slate.log");
    if fs::metadata(&path).is_ok_and(|file| file.len() > LIMIT) {
        let _ = fs::rename(&path, folder.join("slate.old.log"));
    }
    if let Ok(file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = FILE.set(Mutex::new(file));
    }
}

pub fn write(text: &str) {
    let now = unsafe { GetLocalTime() };
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {text}\n",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    );
    if cfg!(debug_assertions) {
        eprint!("{line}");
    }
    if let Some(file) = FILE.get() {
        let _ = file.lock().unwrap().write_all(line.as_bytes());
    }
}
