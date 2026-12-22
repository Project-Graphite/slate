use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{PWSTR, Result, w};

pub fn read() -> Option<String> {
    let mut found = std::ptr::null_mut();
    unsafe {
        CredReadW(w!("Slate/Strata"), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let blob = std::slice::from_raw_parts(
            (*found).CredentialBlob,
            (*found).CredentialBlobSize as usize,
        )
        .to_vec();
        CredFree(found.cast());
        String::from_utf8(blob).ok()
    }
}

pub fn write(token: &str) -> Result<()> {
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(w!("Slate/Strata").0.cast_mut()),
        CredentialBlobSize: token.len() as u32,
        CredentialBlob: token.as_ptr().cast_mut(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&credential, 0) }
}

pub fn delete() -> Result<()> {
    unsafe { CredDeleteW(w!("Slate/Strata"), CRED_TYPE_GENERIC, None) }
}
