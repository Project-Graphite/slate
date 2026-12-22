use crate::collect::{monitors, spotify};
use crate::hub::Hub;
use crate::local::{BEACON, LATTICE};
use crate::server::computer_name;
use serde_json::json;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_PRESENT, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiGetClassDevsW,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::core::GUID;

const CAMERAS: GUID = GUID::from_u128(0xca3e7ab9_b4c3_4ae6_8251_579ef933890f);

static LOCKED: Mutex<bool> = Mutex::new(false);

pub fn publish(hub: &Hub, locked: Option<bool>) {
    let abilities = list();
    let mut kept = LOCKED.lock().unwrap();
    *kept = locked.unwrap_or(*kept);
    hub.publish(
        "pc",
        &json!({"name": computer_name(), "locked": *kept, "abilities": abilities}),
    );
}

fn list() -> Vec<&'static str> {
    static DIMS: OnceLock<bool> = OnceLock::new();
    [
        ("sonar", under("ProgramData", r"SteelSeries\GG\apps\sonar")),
        (
            "nvidia",
            under("ProgramFiles", r"NVIDIA Corporation\NVIDIA app"),
        ),
        ("spotify", stagehand()),
        (
            "discord",
            ["discord", "discordptb", "discordcanary"]
                .iter()
                .any(|folder| under("APPDATA", folder)),
        ),
        (
            "docker",
            under("ProgramFiles", r"Docker\Docker\Docker Desktop.exe"),
        ),
        ("battery", on_battery_power()),
        ("brightness", *DIMS.get_or_init(monitors::any_dims)),
        ("lattice", LATTICE.running()),
        ("beacon", BEACON.running()),
        ("webcam", present(&CAMERAS)),
    ]
    .into_iter()
    .filter_map(|(name, there)| there.then_some(name))
    .collect()
}

fn under(folder: &str, path: &str) -> bool {
    std::env::var_os(folder).is_some_and(|folder| PathBuf::from(folder).join(path).exists())
}

fn stagehand() -> bool {
    spotify::STAGEHAND
        .trim_start_matches("http://")
        .to_socket_addrs()
        .into_iter()
        .flatten()
        .any(|address| TcpStream::connect_timeout(&address, Duration::from_millis(200)).is_ok())
}

pub fn on_battery_power() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.BatteryFlag & 128 == 0
}

fn present(class: &GUID) -> bool {
    let mut device = SP_DEVINFO_DATA {
        cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
        ..Default::default()
    };
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(Some(class), None, None, DIGCF_PRESENT) else {
            return false;
        };
        let found = SetupDiEnumDeviceInfo(set, 0, &mut device).is_ok();
        let _ = SetupDiDestroyDeviceInfoList(set);
        found
    }
}
