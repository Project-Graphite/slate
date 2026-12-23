use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredEnumerateW,
    CredFree, CredReadW, CredWriteW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

pub const STRATA: &str = "Slate/Strata";
pub const DISCORD: PCWSTR = w!("Slate/Discord");

pub fn read(entry: PCWSTR) -> Option<String> {
    let mut found = std::ptr::null_mut();
    unsafe {
        CredReadW(entry, CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let blob = std::slice::from_raw_parts(
            (*found).CredentialBlob,
            (*found).CredentialBlobSize as usize,
        )
        .to_vec();
        CredFree(found.cast());
        String::from_utf8(blob).ok()
    }
}

pub fn write(entry: PCWSTR, secret: &str) -> Result<()> {
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(entry.0.cast_mut()),
        CredentialBlobSize: secret.len() as u32,
        CredentialBlob: secret.as_ptr().cast_mut(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&credential, 0) }
}

pub fn delete(entry: PCWSTR) -> Result<()> {
    unsafe { CredDeleteW(entry, CRED_TYPE_GENERIC, None) }
}

pub fn read_named(entry: &str) -> Option<String> {
    read(PCWSTR(HSTRING::from(entry).as_ptr()))
}

pub fn write_named(entry: &str, secret: &str) -> Result<()> {
    write(PCWSTR(HSTRING::from(entry).as_ptr()), secret)
}

pub fn delete_named(entry: &str) -> Result<()> {
    delete(PCWSTR(HSTRING::from(entry).as_ptr()))
}

fn named(prefix: &str) -> Vec<String> {
    let filter = HSTRING::from(format!("{prefix}*"));
    let (mut count, mut found) = (0, std::ptr::null_mut());
    unsafe {
        if CredEnumerateW(&filter, None, &mut count, &mut found).is_err() {
            return Vec::new();
        }
        let names = std::slice::from_raw_parts(found, count as usize)
            .iter()
            .filter_map(|credential| (**credential).TargetName.to_string().ok())
            .collect();
        CredFree(found.cast());
        names
    }
}

pub fn forget(prefix: &str) -> Result<()> {
    named(prefix)
        .iter()
        .try_for_each(|entry| delete_named(entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "writes to this PC's Credential Manager, which can lose a change when tests run together"]
    fn forgetting_takes_every_entry_under_the_prefix_and_no_other() {
        let ours = format!("SlateTest-{}/", std::process::id());
        let other = format!("SlateTestOther-{}", std::process::id());
        for entry in [
            format!("{ours}one"),
            format!("{ours}two/token"),
            other.clone(),
        ] {
            write_named(&entry, "made-up").unwrap();
        }
        forget(&ours).unwrap();
        assert_eq!(read_named(&format!("{ours}one")), None);
        assert_eq!(read_named(&format!("{ours}two/token")), None);
        assert_eq!(read_named(&other).as_deref(), Some("made-up"));
        delete_named(&other).unwrap();
        forget(&ours).unwrap();
    }
}
