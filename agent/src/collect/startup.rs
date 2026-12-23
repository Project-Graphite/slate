use serde_json::{Value, json};
use std::os::windows::ffi::OsStrExt;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_BINARY, REG_ROUTINE_FLAGS,
    RRF_RT_ANY, RRF_RT_REG_BINARY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW,
    RegEnumValueW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::core::{HSTRING, PWSTR};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const FOLDER: &str = r"Microsoft\Windows\Start Menu\Programs\Startup";

struct Entry {
    scope: &'static str,
    value: String,
    command: String,
}

fn approval(scope: &str) -> (HKEY, &'static str) {
    match scope {
        "user" => (HKEY_CURRENT_USER, "Run"),
        "folder" => (HKEY_CURRENT_USER, "StartupFolder"),
        "all" => (HKEY_LOCAL_MACHINE, "Run"),
        "all32" => (HKEY_LOCAL_MACHINE, "Run32"),
        _ => (HKEY_LOCAL_MACHINE, "StartupFolder"),
    }
}

pub fn registry(hive: HKEY, key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let mut bytes = vec![0; 4_096];
    let mut size = bytes.len() as u32;
    let read = unsafe {
        RegGetValueW(
            hive,
            &key,
            &name,
            kind,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (read == ERROR_SUCCESS).then(|| {
        bytes.truncate(size as usize);
        bytes
    })
}

pub fn text(bytes: &[u8]) -> String {
    let wide = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|letter| *letter != 0)
        .collect::<Vec<_>>();
    String::from_utf16_lossy(&wide)
}

pub fn number(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .take(4)
        .rev()
        .fold(0, |number, byte| number << 8 | u32::from(*byte))
}

fn open(hive: HKEY, key: &str) -> Option<HKEY> {
    let mut handle = HKEY::default();
    let opened = unsafe { RegOpenKeyExW(hive, &HSTRING::from(key), None, KEY_READ, &mut handle) };
    (opened == ERROR_SUCCESS).then_some(handle)
}

pub fn exists(hive: HKEY, key: &str) -> bool {
    open(hive, key)
        .map(|handle| unsafe { RegCloseKey(handle) })
        .is_some()
}

pub fn keys(hive: HKEY, key: &str) -> Vec<String> {
    let Some(handle) = open(hive, key) else {
        return Vec::new();
    };
    let names = (0..)
        .map_while(|index| {
            let mut name = [0; 512];
            let mut length = name.len() as u32;
            let found = unsafe {
                RegEnumKeyExW(
                    handle,
                    index,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            (found == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&name[..length as usize]))
        })
        .collect();
    let _ = unsafe { RegCloseKey(handle) };
    names
}

pub fn values(hive: HKEY, key: &str) -> Vec<String> {
    let Some(handle) = open(hive, key) else {
        return Vec::new();
    };
    let names = (0..)
        .map_while(|index| {
            let mut name = [0; 512];
            let mut length = name.len() as u32;
            let found = unsafe {
                RegEnumValueW(
                    handle,
                    index,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            (found == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&name[..length as usize]))
        })
        .filter(|name| !name.is_empty())
        .collect();
    let _ = unsafe { RegCloseKey(handle) };
    names
}

fn entries() -> Vec<Entry> {
    let mut entries = Vec::new();
    for (scope, hive, key) in [
        ("user", HKEY_CURRENT_USER, RUN),
        ("all", HKEY_LOCAL_MACHINE, RUN),
        ("all32", HKEY_LOCAL_MACHINE, RUN32),
    ] {
        for value in values(hive, key) {
            let command = registry(hive, key, &value, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ)
                .map(|bytes| text(&bytes))
                .unwrap_or_default();
            entries.push(Entry {
                scope,
                value,
                command,
            });
        }
    }
    for (scope, root) in [("folder", "APPDATA"), ("common", "ProgramData")] {
        let Some(root) = std::env::var_os(root) else {
            continue;
        };
        let folder = std::path::Path::new(&root).join(FOLDER);
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let value = file.file_name().to_string_lossy().into_owned();
            if value.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            entries.push(Entry {
                scope,
                command: String::from_utf16_lossy(
                    &file.path().as_os_str().encode_wide().collect::<Vec<_>>(),
                ),
                value,
            });
        }
    }
    entries
}

fn enabled(approved: Option<&[u8]>) -> bool {
    approved
        .and_then(<[u8]>::first)
        .is_none_or(|flag| flag & 1 == 0)
}

fn is_on(entry: &Entry) -> bool {
    let (hive, list) = approval(entry.scope);
    let approved = registry(
        hive,
        &format!(r"{APPROVED}\{list}"),
        &entry.value,
        RRF_RT_REG_BINARY | RRF_RT_ANY,
    );
    enabled(approved.as_deref())
}

fn program(command: &str) -> Option<&str> {
    match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next(),
        None => command
            .to_ascii_lowercase()
            .find(".exe")
            .map(|at| &command[..at + 4]),
    }
}

fn title(entry: &Entry) -> String {
    match program(&entry.command).filter(|path| std::path::Path::new(path).is_file()) {
        Some(path) => crate::apps::title(path),
        None => entry
            .value
            .strip_suffix(".lnk")
            .unwrap_or(&entry.value)
            .to_owned(),
    }
}

pub fn list() -> Value {
    crate::collect::audio::prepare();
    let mut entries = entries()
        .into_iter()
        .map(|entry| (title(&entry), entry))
        .collect::<Vec<_>>();
    entries.sort_by_key(|(name, _)| name.to_lowercase());
    entries
        .iter()
        .map(|(name, entry)| {
            json!({
                "id": format!("{}:{}", entry.scope, entry.value),
                "name": name,
                "command": entry.command,
                "on": is_on(entry),
                "locked": approval(entry.scope).0 != HKEY_CURRENT_USER,
            })
        })
        .collect()
}

pub fn act(message: &Value) -> Result<String, String> {
    let (id, on) = message["id"]
        .as_str()
        .zip(message["on"].as_bool())
        .ok_or("a startup app is needed")?;
    let entry = entries()
        .into_iter()
        .find(|entry| format!("{}:{}", entry.scope, entry.value) == id)
        .ok_or("That startup app is gone")?;
    crate::collect::audio::prepare();
    let name = title(&entry);
    let (hive, list) = approval(entry.scope);
    if hive != HKEY_CURRENT_USER {
        return Err(format!("{name} is set for every user. Change it on the PC"));
    }
    let mut approved = [0; 12];
    approved[0] = if on { 2 } else { 3 };
    if !on {
        let now = unsafe { GetSystemTimeAsFileTime() };
        approved[4..8].copy_from_slice(&now.dwLowDateTime.to_le_bytes());
        approved[8..].copy_from_slice(&now.dwHighDateTime.to_le_bytes());
    }
    let written = unsafe {
        RegSetKeyValueW(
            hive,
            &HSTRING::from(format!(r"{APPROVED}\{list}")),
            &HSTRING::from(entry.value.as_str()),
            REG_BINARY.0,
            Some(approved.as_ptr().cast()),
            approved.len() as u32,
        )
    };
    if written != ERROR_SUCCESS || is_on(&entry) != on {
        return Err(format!("Windows did not change {name}"));
    }
    Ok(if on {
        format!("{name} starts with Windows")
    } else {
        format!("{name} no longer starts with Windows")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_on_unless_windows_marked_it_off() {
        assert!(enabled(None));
        assert!(enabled(Some(&[2, 0, 0, 0])));
        assert!(enabled(Some(&[6, 0, 0, 0])));
        assert!(!enabled(Some(&[3, 0, 0, 0])));
        assert_eq!(number(&[1, 2, 0, 0]), 513);
        assert_eq!(text(&[b'a', 0, b'b', 0, 0, 0]), "ab");
        assert_eq!(program(r#""C:\A b\c.exe" -x"#), Some(r"C:\A b\c.exe"));
        assert_eq!(program(r"C:\A b\C.EXE /tray"), Some(r"C:\A b\C.EXE"));
    }

    #[test]
    fn an_unknown_entry_is_refused() {
        assert!(act(&json!({"id": "user:slate-test-nothing", "on": false})).is_err());
        assert!(act(&json!({"id": "user:slate-test-nothing"})).is_err());
    }

    #[test]
    #[ignore]
    fn show_the_startup_apps_of_this_pc() {
        println!("{:#}", list());
    }
}
