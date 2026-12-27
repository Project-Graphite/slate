use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, KEY_READ, REG_ROUTINE_FLAGS, RegCloseKey, RegEnumKeyExW, RegEnumValueW, RegGetValueW,
    RegOpenKeyExW,
};
use windows::core::{HSTRING, PWSTR};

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_values_are_read_as_numbers_and_text() {
        assert_eq!(number(&[1, 2, 0, 0]), 513);
        assert_eq!(text(&[b'a', 0, b'b', 0, 0, 0]), "ab");
    }
}
