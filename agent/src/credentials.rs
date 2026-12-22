use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{PCWSTR, PWSTR, Result, w};

pub const STRATA: PCWSTR = w!("Slate/Strata");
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
