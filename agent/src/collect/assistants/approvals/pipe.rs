use crate::config;
use crate::wait::until;
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PeekNamedPipe,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

const ENDPOINT: &str = "hooks-endpoint";
const PIPE_BUSY: i32 = 231;
const LINE_LIMIT: u64 = 8 * 1024 * 1024;

fn only_this_user() -> windows::core::Result<PSECURITY_DESCRIPTOR> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let mut size = 0;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut size);
        let mut user = vec![0_u64; size.div_ceil(8) as usize];
        let read = GetTokenInformation(
            token,
            TokenUser,
            Some(user.as_mut_ptr().cast()),
            size,
            &mut size,
        );
        CloseHandle(token)?;
        read?;
        let mut sid = PWSTR::null();
        ConvertSidToStringSidW((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut sid)?;
        let rule = HSTRING::from(format!("D:P(A;;GA;;;{})", sid.display()));
        LocalFree(Some(HLOCAL(sid.0.cast())));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &rule,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
        Ok(descriptor)
    }
}

fn instance(name: &str, first: bool) -> io::Result<File> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: only_this_user()?.0,
        bInheritHandle: false.into(),
    };
    let open = if first {
        PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        PIPE_ACCESS_DUPLEX
    };
    unsafe {
        let handle = CreateNamedPipeW(
            &HSTRING::from(name),
            open,
            PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            65_536,
            65_536,
            0,
            Some(&attributes),
        );
        let made = io::Error::last_os_error();
        LocalFree(Some(HLOCAL(attributes.lpSecurityDescriptor)));
        if handle.is_invalid() {
            return Err(made);
        }
        Ok(File::from_raw_handle(handle.0))
    }
}

fn random() -> String {
    let mut bytes = [0; 16];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes)
        .expect("Windows gives random bytes");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn line(reader: &mut BufReader<File>) -> io::Result<String> {
    let mut line = String::new();
    reader.take(LINE_LIMIT).read_line(&mut line)?;
    Ok(line.trim_end().to_owned())
}

pub struct Caller(BufReader<File>);

impl Caller {
    pub fn there(&self) -> bool {
        let handle = HANDLE(self.0.get_ref().as_raw_handle());
        unsafe { PeekNamedPipe(handle, None, 0, None, None, None) }.is_ok()
    }
}

pub type Answer =
    dyn Fn(&str, &Value, &Caller, &mut dyn FnMut(Option<&Value>) -> bool) + Send + Sync;

pub fn serve(folder: &Path, answer: Arc<Answer>) -> io::Result<()> {
    let name = format!(r"\\.\pipe\slate-hooks-{}", random());
    let token = random();
    let mut next = instance(&name, true)?;
    config::write(
        &folder.join(ENDPOINT),
        format!("{name}\n{token}\n").as_bytes(),
    )?;
    loop {
        let _ = unsafe { ConnectNamedPipe(HANDLE(next.as_raw_handle()), None) };
        if !folder.join(ENDPOINT).exists() {
            return Ok(());
        }
        let mut reader = BufReader::new(std::mem::replace(&mut next, instance(&name, false)?));
        let (token, answer) = (token.clone(), answer.clone());
        std::thread::spawn(move || {
            if writeln!(reader.get_mut(), "{token}").is_err() {
                return;
            }
            let Ok(Ok(request)) =
                line(&mut reader).map(|line| serde_json::from_str::<Value>(&line))
            else {
                return;
            };
            let caller = Caller(reader);
            let Ok(mut out) = caller.0.get_ref().try_clone() else {
                return;
            };
            answer(
                request["agent"].as_str().unwrap_or_default(),
                &request["input"],
                &caller,
                &mut |reply| writeln!(out, "{}", json!({"out": reply})).is_ok(),
            );
        });
    }
}

pub fn close(folder: &Path) -> io::Result<()> {
    let endpoint = folder.join(ENDPOINT);
    let known = match fs::read_to_string(&endpoint) {
        Ok(known) => known,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    fs::remove_file(endpoint)?;
    let Some(name) = known.lines().next() else {
        return Ok(());
    };
    match OpenOptions::new().read(true).write(true).open(name) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub fn ask(folder: &Path, agent: &str, input: &Value) -> Option<Value> {
    let endpoint = fs::read_to_string(folder.join(ENDPOINT)).ok()?;
    let mut lines = endpoint.lines();
    let (name, token) = (lines.next()?, lines.next()?);
    let mut opened = None;
    until(Duration::from_secs(2), || {
        opened = Some(OpenOptions::new().read(true).write(true).open(name));
        !matches!(&opened, Some(Err(error)) if error.raw_os_error() == Some(PIPE_BUSY))
    });
    let mut pipe = BufReader::new(opened?.ok()?);
    if line(&mut pipe).ok()? != token {
        return None;
    }
    writeln!(
        pipe.get_mut(),
        "{}",
        json!({"agent": agent, "input": input})
    )
    .ok()?;
    let reply = serde_json::from_str::<Value>(&line(&mut pipe).ok()?).ok()?;
    Some(reply["out"].clone()).filter(|out| !out.is_null())
}
