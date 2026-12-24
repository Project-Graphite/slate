use super::region;
use crate::collect::assistants;
use crate::collect::{monitors, network};
use crate::config::Config;
use crate::hub::Hub;
use crate::local::{BEACON, LATTICE};
use crate::server::computer_name;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_PRESENT, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiGetClassDevsW,
};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, IsPwrHibernateAllowed, SYSTEM_POWER_STATUS,
};
use windows::core::GUID;

const CAMERAS: GUID = GUID::from_u128(0xca3e7ab9_b4c3_4ae6_8251_579ef933890f);

#[derive(Clone, Copy)]
pub struct Pc {
    pub locked: bool,
    pub dark: bool,
    pub asleep: bool,
    pub used: bool,
}

static NOW: Mutex<Pc> = Mutex::new(Pc {
    locked: false,
    dark: false,
    asleep: false,
    used: false,
});

pub fn now() -> Pc {
    *NOW.lock().unwrap()
}

pub fn publish(hub: &Hub, config: &Config, change: impl FnOnce(&mut Pc)) {
    let abilities = list(config);
    let macs = network::macs();
    let mut now = NOW.lock().unwrap();
    change(&mut now);
    hub.publish(
        "pc",
        &json!({
            "name": computer_name(),
            "locked": now.locked,
            "dark": now.dark,
            "asleep": now.asleep,
            "used": now.used,
            "macs": macs,
            "abilities": abilities,
            "region": region::read(),
        }),
    );
}

pub fn list(config: &Config) -> Vec<&'static str> {
    static DIMS: OnceLock<bool> = OnceLock::new();
    [
        ("sonar", under("ProgramData", r"SteelSeries\GG\apps\sonar")),
        (
            "nvidia",
            under("ProgramFiles", r"NVIDIA Corporation\NVIDIA app"),
        ),
        (
            "spotify",
            spotify(&folder("APPDATA"), &folder("LOCALAPPDATA")),
        ),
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
        ("hibernate", hibernates()),
        ("brightness", *DIMS.get_or_init(monitors::any_dims)),
        ("lattice", LATTICE.running(config)),
        ("beacon", BEACON.running(config)),
        (
            "agents",
            (config.allows("agents") || config.allows("quotas")) && assistants::found(),
        ),
        ("webcam", present(&CAMERAS)),
    ]
    .into_iter()
    .filter_map(|(name, there)| there.then_some(name))
    .collect()
}

pub fn under(folder: &str, path: &str) -> bool {
    std::env::var_os(folder).is_some_and(|folder| PathBuf::from(folder).join(path).exists())
}

fn folder(name: &str) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn spotify(roaming: &Path, local: &Path) -> bool {
    roaming.join(r"Spotify\Spotify.exe").is_file()
        || local
            .join(r"Packages\SpotifyAB.SpotifyMusic_zpdnekdrzrea0")
            .is_dir()
}

pub fn hibernates() -> bool {
    unsafe { IsPwrHibernateAllowed() }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotify_is_found_where_its_installer_or_the_store_puts_it() {
        let home = std::env::temp_dir().join(format!("slate-spotify-{}", std::process::id()));
        let (roaming, local) = (home.join("roaming"), home.join("local"));
        std::fs::create_dir_all(roaming.join("Spotify")).unwrap();
        assert!(!spotify(&roaming, &local));
        std::fs::write(roaming.join(r"Spotify\Spotify.exe"), "").unwrap();
        assert!(spotify(&roaming, &local));
        std::fs::remove_dir_all(&roaming).unwrap();
        std::fs::create_dir_all(local.join(r"Packages\SpotifyAB.SpotifyMusic_zpdnekdrzrea0"))
            .unwrap();
        assert!(spotify(&roaming, &local));
        std::fs::remove_dir_all(home).unwrap();
    }
}
