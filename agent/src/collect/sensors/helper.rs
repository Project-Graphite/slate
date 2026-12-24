use super::chip::Chip;
use crate::actions::CREATE_NO_WINDOW;
use crate::collect::extrascreen::driver as screen;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_PIPE_CONNECTED, GENERIC_READ, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_SHARE_MODE, OPEN_EXISTING,
    PIPE_ACCESS_OUTBOUND, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_ANY, RegGetValueW};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    SHGetKnownFolderPath, ShellExecuteExW,
};
use windows::core::{HSTRING, PWSTR, w};

const PROTOCOL: u64 = 1;
const IDLE: Duration = Duration::from_secs(20);
const NOT_ADMINISTRATOR: i32 = 2;
const NO_DRIVER: i32 = 3;
pub const DRIVER_PAGE: &str = "https://pawnio.eu";

pub fn run(arguments: &[String]) -> Option<i32> {
    let [mode, user] = arguments else {
        return None;
    };
    let act: fn(&str) -> Result<i32, String> = match mode.as_str() {
        "--sensor-helper" => serve_readings,
        "--sensor-install" => install,
        "--sensor-remove" => remove,
        "--screen-install" => |_| screen::install(),
        "--screen-remove" => |_| screen::remove(),
        "--uninstall-as-admin" => uninstall_as_admin,
        _ => return None,
    };
    let user_is_a_sid = user.starts_with("S-1-")
        && user[1..]
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'-');
    Some(if user_is_a_sid {
        act(user).unwrap_or(1)
    } else {
        1
    })
}

pub fn program_files() -> Result<PathBuf, String> {
    unsafe {
        let found = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None)
            .map_err(|error| error.message())?;
        let path = found.to_string().map_err(|error| error.to_string());
        CoTaskMemFree(Some(found.0.cast()));
        path.map(PathBuf::from)
    }
}

fn copy_of_slate(user: &str) -> Result<PathBuf, String> {
    Ok(program_files()?
        .join(r"Slate\sensors")
        .join(user)
        .join("SlateSensors.exe"))
}

fn task(user: &str) -> String {
    format!("Slate sensors {user}")
}

fn pipe_name(user: &str) -> String {
    format!(r"\\.\pipe\Slate-sensors-{user}")
}

pub fn user() -> Result<String, String> {
    let failed = |error: windows::core::Error| error.message();
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(failed)?;
        let mut buffer = [0u64; 32];
        let mut length = 0;
        let asked = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        asked.map_err(failed)?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text)
            .map_err(failed)?;
        let sid = text.to_string().map_err(|error| error.to_string());
        LocalFree(Some(HLOCAL(text.0.cast())));
        sid
    }
}

pub fn installed() -> bool {
    user()
        .and_then(|user| copy_of_slate(&user))
        .is_ok_and(|copy| copy.exists())
}

pub fn driver() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SYSTEM\CurrentControlSet\Services\PawnIO"),
            w!("ImagePath"),
            RRF_RT_ANY,
            None,
            None,
            None,
        )
    }
    .is_ok()
}

fn system(tool: &str) -> Command {
    let mut folder = [0; 260];
    let length = unsafe { GetSystemDirectoryW(Some(&mut folder)) } as usize;
    let mut command =
        Command::new(PathBuf::from(String::from_utf16_lossy(&folder[..length])).join(tool));
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

fn schtasks(arguments: &[&str]) -> Result<(), String> {
    let done = system("schtasks.exe")
        .args(arguments)
        .output()
        .map_err(|error| format!("The Windows task tool did not start: {error}"))?;
    done.status.success().then_some(()).ok_or_else(|| {
        String::from_utf8_lossy(&done.stderr)
            .trim()
            .trim_start_matches("ERROR: ")
            .to_owned()
    })
}

fn definition(user: &str, program: &str) -> String {
    let escaped = program.replace('&', "&amp;").replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.4" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Reads the CPU temperature for Slate while a device shows it</Description></RegistrationInfo>
  <Principals><Principal id="user"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
  </Settings>
  <Actions Context="user"><Exec><Command>{escaped}</Command><Arguments>--sensor-helper {user}</Arguments></Exec></Actions>
</Task>
"#
    )
}

fn install(asked_by: &str) -> Result<i32, String> {
    if user()? != asked_by {
        return Ok(NOT_ADMINISTRATOR);
    }
    if !driver() {
        return Ok(NO_DRIVER);
    }
    let copy = copy_of_slate(asked_by)?;
    let folder = copy.parent().ok_or("no folder")?;
    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    if copy.exists() {
        let _ = schtasks(&["/end", "/tn", &task(asked_by)]);
        delete(&copy)?;
    }
    fs::copy(
        std::env::current_exe().map_err(|error| error.to_string())?,
        &copy,
    )
    .map_err(|error| error.to_string())?;
    let xml = folder.join("task.xml");
    let letters = std::iter::once(0xfeff)
        .chain(definition(asked_by, &copy.to_string_lossy()).encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    fs::write(&xml, letters).map_err(|error| error.to_string())?;
    let made = schtasks(&[
        "/create",
        "/tn",
        &task(asked_by),
        "/xml",
        &xml.to_string_lossy(),
        "/f",
    ]);
    fs::remove_file(&xml).map_err(|error| error.to_string())?;
    made.map(|()| 0)
}

fn delete(file: &PathBuf) -> Result<(), String> {
    let mut last = Ok(());
    for _ in 0..20 {
        last = fs::remove_file(file);
        if last.is_ok() || !file.exists() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    last.map_err(|error| error.to_string())
}

fn remove(asked_by: &str) -> Result<i32, String> {
    let copy = copy_of_slate(asked_by)?;
    let name = task(asked_by);
    if schtasks(&["/query", "/tn", &name]).is_ok() {
        let _ = schtasks(&["/end", "/tn", &name]);
        schtasks(&["/delete", "/tn", &name, "/f"])?;
    }
    if copy.exists() {
        delete(&copy)?;
    }
    for folder in copy.ancestors().skip(1).take(3) {
        if fs::remove_dir(folder).is_err() {
            break;
        }
    }
    Ok(0)
}

fn uninstall_as_admin(asked_by: &str) -> Result<i32, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let removed = remove(asked_by).and(screen::remove());
    system("netsh.exe")
        .args(["advfirewall", "firewall", "delete", "rule", "name=all"])
        .raw_arg(format!("program=\"{}\"", program.display()))
        .status()
        .map_err(|error| error.to_string())?;
    removed
}

pub fn uninstall() {
    if let Err(error) = elevate("--uninstall-as-admin") {
        crate::log::write(&format!("uninstall: {error}"));
    }
}

pub fn elevate(mode: &str) -> Result<u32, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let program = HSTRING::from(program.as_os_str());
    let arguments = HSTRING::from(format!("{mode} {}", user()?));
    let mut asked = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: windows::core::PCWSTR(program.as_ptr()),
        lpParameters: windows::core::PCWSTR(arguments.as_ptr()),
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut asked).map_err(|error| {
            if error.code() == ERROR_CANCELLED.to_hresult() {
                "Windows was not allowed to, so nothing changed".to_owned()
            } else {
                error.message()
            }
        })?;
        WaitForSingleObject(asked.hProcess, INFINITE);
        let mut code = 1;
        let ended = GetExitCodeProcess(asked.hProcess, &mut code);
        let _ = CloseHandle(asked.hProcess);
        ended.map_err(|error| error.message())?;
        Ok(code)
    }
}

pub fn switch(on: bool) -> Result<String, String> {
    if !on {
        return match elevate("--sensor-remove")? {
            0 if !installed() => Ok("CPU temperature is off and the helper is removed".to_owned()),
            _ => Err("Windows did not remove the helper".to_owned()),
        };
    }
    if !driver() {
        return Err(format!(
            "Install the PawnIO driver from {DRIVER_PAGE} first"
        ));
    }
    match elevate("--sensor-install")? as i32 {
        0 => {}
        NOT_ADMINISTRATOR => {
            return Err("This only works when your own account is an administrator".to_owned());
        }
        NO_DRIVER => {
            return Err(format!(
                "Install the PawnIO driver from {DRIVER_PAGE} first"
            ));
        }
        _ => return Err("Windows did not set up the helper".to_owned()),
    }
    start()?;
    let mut reading = None;
    crate::wait::until(Duration::from_secs(8), || {
        reading = ask(&user().unwrap_or_default());
        reading.is_some()
    });
    let reading = reading.ok_or("The helper is installed but did not answer")?;
    match (reading["temp"].as_u64(), reading["error"].as_str()) {
        (Some(temp), _) => Ok(format!("CPU temperature is on: {temp} °C")),
        (None, Some(error)) => Err(error.to_owned()),
        (None, None) => Err("The helper answered without a temperature".to_owned()),
    }
}

fn start() -> Result<(), String> {
    schtasks(&["/run", "/tn", &task(&user()?)])
}

pub fn read() -> Option<Result<Value, String>> {
    static STARTED: Mutex<Option<Instant>> = Mutex::new(None);
    if !installed() {
        return None;
    }
    let user = match user() {
        Ok(user) => user,
        Err(error) => return Some(Err(error)),
    };
    if let Some(reading) = ask(&user) {
        return Some(match reading["error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None if reading["v"] == PROTOCOL => Ok(reading),
            None => Err("Switch CPU temperature off and on again in Slate on the PC".to_owned()),
        });
    }
    let mut started = STARTED.lock().unwrap();
    if started.is_none_or(|at| at.elapsed() > Duration::from_secs(5)) {
        *started = Some(Instant::now());
        if let Err(error) = start() {
            return Some(Err(format!("The sensor helper did not start: {error}")));
        }
    }
    Some(Err("The sensor helper is starting".to_owned()))
}

fn ask(user: &str) -> Option<Value> {
    ask_pipe(&pipe_name(user))
}

fn ask_pipe(name: &str) -> Option<Value> {
    let mut pipe = unsafe {
        let handle = CreateFileW(
            &HSTRING::from(name),
            GENERIC_READ.0,
            FILE_SHARE_MODE(0),
            None,
            OPEN_EXISTING,
            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
            None,
        )
        .ok()?;
        File::from_raw_handle(handle.0)
    };
    let mut said = Vec::new();
    let _ = (&mut pipe).take(4096).read_to_end(&mut said);
    serde_json::from_slice(&said).ok()
}

fn rule(user: &str) -> String {
    format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GR;;;{user})")
}

fn instance(name: &str, rule: &str, first: bool) -> Result<File, String> {
    let rule = HSTRING::from(rule);
    unsafe {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &rule,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
        .map_err(|error| error.message())?;
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let handle = CreateNamedPipeW(
            &HSTRING::from(name),
            PIPE_ACCESS_OUTBOUND
                | if first {
                    FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    Default::default()
                },
            PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            4096,
            0,
            0,
            Some(&security),
        );
        LocalFree(Some(HLOCAL(descriptor.0)));
        if handle.is_invalid() {
            return Err(windows::core::Error::from_thread().message());
        }
        Ok(File::from(OwnedHandle::from_raw_handle(handle.0)))
    }
}

fn serve(
    name: &str,
    rule: &str,
    mut reading: impl FnMut() -> Value,
    mut served: impl FnMut() -> bool,
) -> Result<(), String> {
    let mut pipe = instance(name, rule, true)?;
    loop {
        let connected = unsafe {
            ConnectNamedPipe(
                HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&pipe)),
                None,
            )
        };
        if let Err(error) = connected
            && error.code() != ERROR_PIPE_CONNECTED.to_hresult()
        {
            pipe = instance(name, rule, false)?;
            continue;
        }
        let mut said = reading();
        said["v"] = PROTOCOL.into();
        let next = instance(name, rule, false)?;
        let _ = pipe.write_all(said.to_string().as_bytes());
        pipe = next;
        if !served() {
            return Ok(());
        }
    }
}

fn serve_readings(user: &str) -> Result<i32, String> {
    let asked = Arc::new(Mutex::new(Instant::now()));
    let watched = asked.clone();
    thread::spawn(move || {
        while watched.lock().unwrap().elapsed() < IDLE {
            thread::sleep(Duration::from_secs(1));
        }
        std::process::exit(0);
    });
    let mut chip = Chip::open();
    serve(
        &pipe_name(user),
        &rule(user),
        || match &mut chip {
            Ok(chip) => chip.read(),
            Err(error) => json!({"error": error}),
        },
        || {
            *asked.lock().unwrap() = Instant::now();
            true
        },
    )
    .map(|()| 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_client_gets_one_reading_and_the_protocol_version() {
        let user = user().unwrap();
        let name = format!(r"\\.\pipe\Slate-sensors-test-{}", std::process::id());
        let served = name.clone();
        let owner = format!("D:P(A;;GA;;;{user})");
        let helper = thread::spawn(move || {
            let mut count = 0;
            let mut left = 2;
            serve(
                &served,
                &owner,
                || {
                    count += 1;
                    json!({"temp": 40 + count})
                },
                || {
                    left -= 1;
                    left > 0
                },
            )
        });
        let mut heard = Vec::new();
        crate::wait::until(Duration::from_secs(5), || {
            heard.extend(ask_pipe(&name));
            heard.len() == 2
        });
        assert_eq!(
            heard,
            [json!({"temp": 41, "v": 1}), json!({"temp": 42, "v": 1})]
        );
        helper.join().unwrap().unwrap();
    }

    #[test]
    fn only_a_user_sid_is_accepted_and_nothing_else_is_taken() {
        let run = |words: [&str; 2]| run(&words.map(str::to_owned));
        assert_eq!(run(["--bind", "127.0.0.1"]), None);
        assert_eq!(run(["--sensor-install", r"S-1-5\..\x"]), Some(1));
    }

    #[test]
    fn the_task_runs_only_the_protected_copy_with_no_trigger() {
        let task = definition("S-1-5-21-1", r"C:\Program Files\A&B\SlateSensors.exe");
        assert!(task.contains(r"<Command>C:\Program Files\A&amp;B\SlateSensors.exe</Command>"));
        assert!(task.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(!task.contains("<Triggers>"));
    }
}
