use super::stats;
use crate::icons;
use crate::mods::{Mod, PC};
use crate::registry::Registry;
use crate::server::now_ms;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::thread;
use std::time::Duration;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CM_Request_Device_EjectW, CR_SUCCESS,
    PNP_VETO_TYPE,
};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROPTYPE};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetVolumeInformationW, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_GET_DEVICE_NUMBER, IOCTL_STORAGE_GET_HOTPLUG_INFO,
    STORAGE_DEVICE_NUMBER, STORAGE_HOTPLUG_INFO,
};
use windows::core::HSTRING;

const LOOK: Duration = Duration::from_secs(2);
const TRIES: u32 = 3;
const PAUSE: Duration = Duration::from_millis(500);

static MOD: Mod = Mod::new(
    PC,
    "plugged",
    "Plugged-in drives",
    "Shows a USB drive you just plugged in, and ejects it",
    icons::EJECT,
    &["plugged"],
    &["plugged"],
);

pub fn register(registry: &mut Registry) {
    registry.integration(&MOD);
    registry.topic("plugged", |hub| {
        let mut shelf = Shelf::default();
        hub.collect("plugged", LOOK, move || {
            Some(shelf.look(stats::present_drives(), named, now_ms()))
        })
    });
    registry.family("plugged", &["plugged"], |message| {
        match message["act"].as_str().unwrap_or_default() {
            "plugged.eject" => {
                let drive = message["drive"].as_str().ok_or("a drive is needed")?;
                eject(drive).map(Value::from)
            }
            other => Err(format!("unknown drive action {other}")),
        }
    });
}

#[derive(Default)]
struct Shelf {
    known: Option<BTreeMap<String, Option<(String, u64)>>>,
}

impl Shelf {
    fn look(
        &mut self,
        present: impl Iterator<Item = String>,
        named: impl Fn(&str) -> Option<String>,
        now: u64,
    ) -> Value {
        let before = self.known.take();
        let known = present
            .map(|drive| {
                let plugged = match &before {
                    Some(before) => before
                        .get(&drive)
                        .cloned()
                        .unwrap_or_else(|| Some((named(&drive)?, now))),
                    None => None,
                };
                (drive, plugged)
            })
            .collect::<BTreeMap<_, _>>();
        let news = known
            .iter()
            .filter_map(|(drive, plugged)| {
                let (name, at) = plugged.as_ref()?;
                Some(json!({"id": drive, "name": name, "at": at}))
            })
            .collect();
        self.known = Some(known);
        news
    }
}

struct Device(HANDLE);

impl Drop for Device {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Device {
    fn open(path: &str) -> Option<Self> {
        unsafe {
            CreateFileW(
                &HSTRING::from(path),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        }
        .ok()
        .map(Self)
    }

    fn ask<T: Default>(&self, control: u32) -> Option<T> {
        let mut answer = T::default();
        unsafe {
            DeviceIoControl(
                self.0,
                control,
                None,
                0,
                Some((&raw mut answer).cast()),
                size_of::<T>() as u32,
                Some(&mut 0),
                None,
            )
        }
        .ok()
        .map(|()| answer)
    }

    fn number(&self) -> Option<(u32, u32)> {
        self.ask::<STORAGE_DEVICE_NUMBER>(IOCTL_STORAGE_GET_DEVICE_NUMBER)
            .map(|found| (found.DeviceType, found.DeviceNumber))
    }
}

fn volume(drive: &str) -> Option<Device> {
    Device::open(&format!(r"\\.\{drive}"))
}

fn named(drive: &str) -> Option<String> {
    volume(drive)?
        .ask::<STORAGE_HOTPLUG_INFO>(IOCTL_STORAGE_GET_HOTPLUG_INFO)
        .filter(|about| about.DeviceHotplug)?;
    let mut label = [0; 64];
    let read = unsafe {
        GetVolumeInformationW(
            &HSTRING::from(format!("{drive}\\")),
            Some(&mut label),
            None,
            None,
            None,
            None,
        )
    };
    Some(
        read.ok()
            .map(|()| text(&label))
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| "USB drive".to_owned()),
    )
}

fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(wide.split(|letter| *letter == 0).next().unwrap_or_default())
}

fn disks() -> Vec<String> {
    let mut length = 0;
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(
            &mut length,
            &GUID_DEVINTERFACE_DISK,
            None,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ) != CR_SUCCESS
        {
            return Vec::new();
        }
        let mut list = vec![0; length as usize];
        if CM_Get_Device_Interface_ListW(
            &GUID_DEVINTERFACE_DISK,
            None,
            &mut list,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ) != CR_SUCCESS
        {
            return Vec::new();
        }
        list.split(|letter| *letter == 0)
            .filter(|path| !path.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

fn holder(drive: &str) -> Option<u32> {
    let number = volume(drive)?.number()?;
    let path = disks()
        .into_iter()
        .find(|path| Device::open(path).and_then(|disk| disk.number()) == Some(number))?;
    let mut id = [0u16; 256];
    let mut size = size_of_val(&id) as u32;
    let (mut disk, mut holder) = (0, 0);
    unsafe {
        (CM_Get_Device_Interface_PropertyW(
            &HSTRING::from(path),
            &DEVPKEY_Device_InstanceId,
            &mut DEVPROPTYPE::default(),
            Some(id.as_mut_ptr().cast()),
            &mut size,
            0,
        ) == CR_SUCCESS
            && CM_Locate_DevNodeW(
                &mut disk,
                &HSTRING::from(text(&id)),
                CM_LOCATE_DEVNODE_NORMAL,
            ) == CR_SUCCESS
            && CM_Get_Parent(&mut holder, disk, 0) == CR_SUCCESS)
            .then_some(holder)
    }
}

fn eject(drive: &str) -> Result<String, String> {
    if !stats::present_drives().any(|present| present == drive) {
        return Err(format!("{drive} is no longer plugged in"));
    }
    let name = named(drive).ok_or_else(|| format!("{drive} cannot be unplugged"))?;
    let holder = holder(drive).ok_or_else(|| format!("Windows did not find {name}"))?;
    for left in (0..TRIES).rev() {
        let mut veto = PNP_VETO_TYPE::default();
        let mut by = [0; 256];
        let done = unsafe { CM_Request_Device_EjectW(holder, Some(&mut veto), Some(&mut by), 0) };
        if done == CR_SUCCESS && veto == PNP_VETO_TYPE::default() {
            return Ok(format!("{name} can be unplugged"));
        }
        if left > 0 {
            thread::sleep(PAUSE);
        }
    }
    Err(format!(
        "{name} is in use. Close any apps using it and try ejecting again"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(drives: &str) -> impl Iterator<Item = String> + '_ {
        drives.chars().map(|letter| format!("{letter}:"))
    }

    fn usb(drive: &str) -> Option<String> {
        (drive != "C:" && drive != "V:").then(|| format!("Stick {drive}"))
    }

    #[test]
    fn only_a_drive_that_came_while_slate_looked_was_just_plugged_in() {
        let mut shelf = Shelf::default();
        assert_eq!(shelf.look(letters("CE"), usb, 1), json!([]));
        let stick = json!([{"id": "F:", "name": "Stick F:", "at": 2}]);
        assert_eq!(shelf.look(letters("CEF"), usb, 2), stick);
        assert_eq!(shelf.look(letters("CEF"), usb, 3), stick);
        assert_eq!(shelf.look(letters("CE"), usb, 4), json!([]));
        assert_eq!(shelf.look(letters("CEF"), usb, 5)[0]["at"], 5);
    }

    #[test]
    fn a_drive_that_cannot_be_unplugged_is_left_out() {
        let mut shelf = Shelf::default();
        shelf.look(letters("C"), usb, 1);
        assert_eq!(shelf.look(letters("CV"), usb, 2), json!([]));
    }

    #[test]
    fn a_disk_inside_the_pc_is_never_ejected() {
        let inside = stats::fixed_drives().find(|drive| named(drive).is_none());
        if let Some(drive) = inside {
            assert!(eject(&drive).unwrap_err().ends_with("cannot be unplugged"));
        }
        assert!(eject("1:").unwrap_err().contains("no longer"));
    }

    #[test]
    #[ignore = "reads the drives of this PC and ejects nothing"]
    fn show_which_drives_lead_to_a_device() {
        for drive in stats::present_drives() {
            println!(
                "{drive} can be unplugged: {}, device found: {}",
                named(&drive).is_some(),
                holder(&drive).is_some()
            );
        }
    }
}
