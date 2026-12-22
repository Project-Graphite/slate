use crate::config::Config;
use crate::services::{Account, Ask, Field, Service};
use crate::wait::until;
use serde_json::{Value, json};
use std::time::Duration;
use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW,
    OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_ENUM_PROCESS_INFO, SC_HANDLE,
    SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_STATE_ALL, SERVICE_STATUS, SERVICE_STOP,
    SERVICE_STOPPED, SERVICE_WIN32, StartServiceW,
};
use windows::core::{HSTRING, PCWSTR};

const PATIENCE: Duration = Duration::from_secs(20);
const NEEDS_ADMIN: &str =
    "Windows needs an administrator for this. Run Slate as administrator to control this service";

pub static SERVICE: Service = Service {
    id: "winservice",
    name: "Windows service",
    about: "Start, stop and restart a service from the tablet",
    group: "Routines",
    help: "Most services need an administrator. Slate says so when Windows refuses.",
    page: "",
    many: true,
    fields: &[
        Field {
            key: "service",
            title: "Service",
            ask: Ask::Pick(installed),
            needed: true,
        },
        Field {
            key: "name",
            title: "Name to show",
            ask: Ask::Text("Database"),
            needed: false,
        },
    ],
    topics: &["jobs"],
    check: |account| {
        let name = account.text("service");
        state_of(name).map(|state| format!("{name} is {state}"))
    },
};

struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

fn why(error: windows::core::Error) -> String {
    if error.code() == ERROR_ACCESS_DENIED.to_hresult() {
        NEEDS_ADMIN.to_owned()
    } else {
        error.message()
    }
}

fn manager(access: u32) -> Result<Handle, String> {
    unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), access) }
        .map(Handle)
        .map_err(why)
}

fn open(name: &str, access: u32) -> Result<Handle, String> {
    let manager = manager(SC_MANAGER_CONNECT)?;
    unsafe { OpenServiceW(manager.0, &HSTRING::from(name), access) }
        .map(Handle)
        .map_err(why)
}

fn state_of(name: &str) -> Result<&'static str, String> {
    let service = open(name, SERVICE_QUERY_STATUS)?;
    let mut status = SERVICE_STATUS::default();
    unsafe { QueryServiceStatus(service.0, &mut status) }.map_err(why)?;
    Ok(match status.dwCurrentState {
        SERVICE_RUNNING => "running",
        SERVICE_STOPPED => "stopped",
        _ => "changing",
    })
}

fn installed() -> Vec<(String, String)> {
    let Ok(manager) = manager(SC_MANAGER_ENUMERATE_SERVICE) else {
        return Vec::new();
    };
    let mut buffer = vec![0u64; 32 * 1024];
    let mut found = Vec::new();
    let mut resume = 0;
    loop {
        let (mut needed, mut count) = (0, 0);
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), buffer.len() * 8)
        };
        let done = unsafe {
            EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                Some(bytes),
                &mut needed,
                &mut count,
                Some(&mut resume),
                PCWSTR::null(),
            )
        };
        let services = unsafe {
            std::slice::from_raw_parts(
                buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                count as usize,
            )
        };
        found.extend(services.iter().filter_map(|service| unsafe {
            let id = service.lpServiceName.to_string().ok()?;
            let shown = service.lpDisplayName.to_string().ok()?;
            Some((id, shown))
        }));
        if done.is_ok() || count == 0 {
            break;
        }
    }
    found.sort_by_key(|(_, name)| name.to_lowercase());
    found
}

fn shown(account: &Account) -> &str {
    match account.text("name") {
        "" => account.text("service"),
        name => name,
    }
}

fn set(account: &Account, run: bool) -> Result<String, String> {
    let (service, name) = (account.text("service"), shown(account));
    let wanted = if run { "running" } else { "stopped" };
    if state_of(service)? == wanted {
        return Ok(format!("{name} is already {wanted}"));
    }
    let handle = open(service, if run { SERVICE_START } else { SERVICE_STOP })?;
    if run {
        unsafe { StartServiceW(handle.0, None) }.map_err(why)?;
    } else {
        let mut status = SERVICE_STATUS::default();
        unsafe { ControlService(handle.0, SERVICE_CONTROL_STOP, &mut status) }.map_err(why)?;
    }
    until(PATIENCE, || state_of(service) == Ok(wanted))
        .then(|| format!("{name} is {wanted}"))
        .ok_or_else(|| format!("{name} did not become {wanted}"))
}

pub fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let wanted = message["id"].as_str().or_else(|| message["name"].as_str());
    let account = config
        .accounts(SERVICE.id)
        .into_iter()
        .find(|account| Some(account.id.as_str()) == wanted || Some(shown(account)) == wanted)
        .ok_or("That service is no longer set up on the PC")?;
    match message["act"].as_str().unwrap_or_default() {
        "winservice.start" => set(&account, true),
        "winservice.stop" => set(&account, false),
        "winservice.restart" => set(&account, false).and_then(|_| set(&account, true)),
        "winservice.toggle" => set(&account, state_of(account.text("service"))? != "running"),
        other => Err(format!("unknown service action {other}")),
    }
    .map(Value::from)
}

pub fn states(config: &Config) -> Vec<Value> {
    config
        .accounts(SERVICE.id)
        .iter()
        .map(|account| {
            json!({
                "id": account.id,
                "name": shown(account),
                "state": state_of(account.text("service")).unwrap_or("missing"),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads this PC's services"]
    fn show_the_services() {
        let services = installed();
        println!("{} services", services.len());
        println!("{:?}", state_of("Winmgmt"));
    }
}
