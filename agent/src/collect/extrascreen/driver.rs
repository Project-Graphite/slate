use crate::collect::sensors::helper::{elevate, program_files};
use crate::collect::startup;
use crate::wait::until;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DICD_GENERATE_ID, DIF_REGISTERDEVICE, DIF_REMOVE, DIGCF_PRESENT, DiUninstallDriverW,
    GUID_DEVCLASS_DISPLAY, HDEVINFO, SETUP_DI_GET_CLASS_DEVS_FLAGS, SP_DEVINFO_DATA,
    SPDRP_HARDWAREID, SetupDiCallClassInstaller, SetupDiCreateDeviceInfoList,
    SetupDiCreateDeviceInfoW, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW, SetupDiGetDeviceRegistryPropertyW,
    SetupDiSetDeviceRegistryPropertyW, UpdateDriverForPlugAndPlayDevicesW,
};
use windows::Win32::Foundation::ERROR_SUCCESS_REBOOT_REQUIRED;
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, REG_SZ, RegDeleteKeyW, RegSetKeyValueW,
};
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, w};

const HARDWARE: &str = r"Root\MttVDD";
const MAKER: PCWSTR = w!(r"SOFTWARE\MikeTheTech");
const SETTINGS: PCWSTR = w!(r"SOFTWARE\MikeTheTech\VirtualDisplayDriver");
const SETUP: &str = "MttVDD.inf";
const FILES: [(&str, &[u8]); 5] = [
    (
        SETUP,
        include_bytes!("../../../assets/vdd/MttVDD.inf").as_slice(),
    ),
    (
        "MttVDD.cat",
        include_bytes!("../../../assets/vdd/MttVDD.cat"),
    ),
    (
        "MttVDD.dll",
        include_bytes!("../../../assets/vdd/MttVDD.dll"),
    ),
    (
        "vdd_settings.xml",
        include_bytes!("../../../assets/vdd/vdd_settings.xml"),
    ),
    ("LICENSE", include_bytes!("../../../assets/vdd/LICENSE")),
];

struct Devices(HDEVINFO);

impl Devices {
    fn known(which: SETUP_DI_GET_CLASS_DEVS_FLAGS) -> windows::core::Result<Self> {
        unsafe { SetupDiGetClassDevsW(Some(&GUID_DEVCLASS_DISPLAY), None, None, which) }.map(Self)
    }

    fn virtual_ones(&self) -> Vec<SP_DEVINFO_DATA> {
        (0..)
            .map_while(|index| {
                let mut device = blank();
                unsafe { SetupDiEnumDeviceInfo(self.0, index, &mut device) }
                    .ok()
                    .map(|()| device)
            })
            .filter(|device| {
                let mut id = [0; 512];
                unsafe {
                    SetupDiGetDeviceRegistryPropertyW(
                        self.0,
                        device,
                        SPDRP_HARDWAREID,
                        None,
                        Some(&mut id),
                        None,
                    )
                }
                .is_ok()
                    && startup::text(&id).eq_ignore_ascii_case(HARDWARE)
            })
            .collect()
    }
}

impl Drop for Devices {
    fn drop(&mut self) {
        let _ = unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

fn blank() -> SP_DEVINFO_DATA {
    SP_DEVINFO_DATA {
        cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
        ..Default::default()
    }
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn folder() -> Result<PathBuf, String> {
    Ok(program_files()?.join(r"Slate\screen"))
}

pub fn installed() -> bool {
    !instances().is_empty()
}

pub fn instances() -> Vec<String> {
    Devices::known(DIGCF_PRESENT).map_or_else(
        |_| Vec::new(),
        |devices| {
            devices
                .virtual_ones()
                .iter()
                .filter_map(|device| {
                    let mut id = [0; 200];
                    unsafe { SetupDiGetDeviceInstanceIdW(devices.0, device, Some(&mut id), None) }
                        .ok()?;
                    let end = id.iter().position(|letter| *letter == 0)?;
                    Some(String::from_utf16_lossy(&id[..end]))
                })
                .collect()
        },
    )
}

pub fn ours() -> bool {
    folder().is_ok_and(|folder| folder.join(SETUP).exists())
}

fn code(done: windows::core::Result<bool>) -> i32 {
    match done {
        Ok(false) => 0,
        Ok(true) => HRESULT::from_win32(ERROR_SUCCESS_REBOOT_REQUIRED.0).0,
        Err(error) => error.code().0,
    }
}

pub fn install() -> Result<i32, String> {
    if installed() {
        return Ok(0);
    }
    let folder = folder()?;
    let done = put_in_place(&folder);
    if done.is_err() {
        remove()?;
    }
    Ok(code(done))
}

fn put_in_place(folder: &PathBuf) -> windows::core::Result<bool> {
    fs::create_dir_all(folder)?;
    for (name, bytes) in FILES {
        fs::write(folder.join(name), bytes)?;
    }
    let path = wide(&format!("{}\0", folder.display()));
    unsafe {
        RegSetKeyValueW(
            HKEY_LOCAL_MACHINE,
            SETTINGS,
            w!("VDDPATH"),
            REG_SZ.0,
            Some(path.as_ptr().cast()),
            path.len() as u32,
        )
        .ok()?;
        let devices = Devices(SetupDiCreateDeviceInfoList(
            Some(&GUID_DEVCLASS_DISPLAY),
            None,
        )?);
        let mut device = blank();
        SetupDiCreateDeviceInfoW(
            devices.0,
            w!("Display"),
            &GUID_DEVCLASS_DISPLAY,
            None,
            None,
            DICD_GENERATE_ID,
            Some(&mut device),
        )?;
        SetupDiSetDeviceRegistryPropertyW(
            devices.0,
            &mut device,
            SPDRP_HARDWAREID,
            Some(&wide(&format!("{HARDWARE}\0\0"))),
        )?;
        SetupDiCallClassInstaller(DIF_REGISTERDEVICE, devices.0, Some(&device))?;
        let mut restart = BOOL::default();
        UpdateDriverForPlugAndPlayDevicesW(
            None,
            &HSTRING::from(HARDWARE),
            &HSTRING::from(folder.join(SETUP).as_os_str()),
            Default::default(),
            Some(&mut restart),
        )?;
        Ok(restart.as_bool())
    }
}

pub fn remove() -> Result<i32, String> {
    if !ours() {
        return Ok(0);
    }
    let folder = folder()?;
    Ok(code(take_away(&folder)))
}

fn take_away(folder: &PathBuf) -> windows::core::Result<bool> {
    let mut restart = BOOL::default();
    unsafe {
        let devices = Devices::known(Default::default())?;
        for device in devices.virtual_ones() {
            SetupDiCallClassInstaller(DIF_REMOVE, devices.0, Some(&device))?;
        }
        DiUninstallDriverW(
            None,
            &HSTRING::from(folder.join(SETUP).as_os_str()),
            Default::default(),
            Some(&mut restart),
        )?;
        RegDeleteKeyW(HKEY_LOCAL_MACHINE, SETTINGS).ok()?;
        let _ = RegDeleteKeyW(HKEY_LOCAL_MACHINE, MAKER);
    }
    fs::remove_dir_all(folder)?;
    if let Some(slate) = folder.parent() {
        let _ = fs::remove_dir(slate);
    }
    Ok(restart.as_bool())
}

pub fn switch(on: bool) -> Result<String, String> {
    let mode = if on {
        "--screen-install"
    } else {
        "--screen-remove"
    };
    let code = HRESULT(elevate(mode)? as i32);
    if code == HRESULT::from_win32(ERROR_SUCCESS_REBOOT_REQUIRED.0) {
        return Ok("Restart the PC to finish".to_owned());
    }
    code.ok().map_err(|error| error.message())?;
    let settled = until(Duration::from_secs(10), || installed() == on);
    match (on, settled) {
        (true, true) => Ok("The screen driver is installed".to_owned()),
        (true, false) => Err("Windows installed the driver, but it did not start".to_owned()),
        (false, true) => Ok("The screen driver is removed".to_owned()),
        (false, false) => Err("Windows did not remove the driver".to_owned()),
    }
}
