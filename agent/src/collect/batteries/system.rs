use super::{Battery, DeviceList, Handle, interfaces};
use windows::Win32::Devices::DeviceAndDriverInstallation::{DIGCF_DEVICEINTERFACE, DIGCF_PRESENT};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::{
    BATTERY_INFORMATION, BATTERY_QUERY_INFORMATION, BATTERY_QUERY_INFORMATION_LEVEL,
    BATTERY_STATUS, BATTERY_WAIT_STATUS, BatteryDeviceName, BatteryInformation,
    GUID_DEVICE_BATTERY, IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_STATUS,
    IOCTL_BATTERY_QUERY_TAG,
};
use windows::core::HSTRING;

const UPS: u32 = 0x2000_0000;
const ON_MAINS: u32 = 1;

struct Cell {
    ups: Option<String>,
    full: u32,
    left: u32,
    mains: bool,
}

fn ask<Question, Answer: Default>(
    device: &Handle,
    code: u32,
    question: &Question,
) -> Option<Answer> {
    let mut answer = Answer::default();
    unsafe {
        DeviceIoControl(
            device.0,
            code,
            Some((question as *const Question).cast()),
            size_of::<Question>() as u32,
            Some((&raw mut answer).cast()),
            size_of::<Answer>() as u32,
            Some(&mut 0),
            None,
        )
    }
    .ok()?;
    Some(answer)
}

fn cell(path: &str) -> Option<Cell> {
    let device = unsafe {
        CreateFileW(
            &HSTRING::from(path),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .ok()
    .map(Handle)?;
    let tag = ask::<u32, u32>(&device, IOCTL_BATTERY_QUERY_TAG, &0).filter(|tag| *tag > 0)?;
    let about = |level: BATTERY_QUERY_INFORMATION_LEVEL| BATTERY_QUERY_INFORMATION {
        BatteryTag: tag,
        InformationLevel: level,
        AtRate: 0,
    };
    let information: BATTERY_INFORMATION = ask(
        &device,
        IOCTL_BATTERY_QUERY_INFORMATION,
        &about(BatteryInformation),
    )?;
    let status: BATTERY_STATUS = ask(
        &device,
        IOCTL_BATTERY_QUERY_STATUS,
        &BATTERY_WAIT_STATUS {
            BatteryTag: tag,
            ..Default::default()
        },
    )?;
    let ups = (information.Capabilities & UPS != 0).then(|| {
        let mut name = [0u16; 128];
        let question = about(BatteryDeviceName);
        let _ = unsafe {
            DeviceIoControl(
                device.0,
                IOCTL_BATTERY_QUERY_INFORMATION,
                Some((&raw const question).cast()),
                size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                Some(name.as_mut_ptr().cast()),
                size_of_val(&name) as u32,
                Some(&mut 0),
                None,
            )
        };
        let name = String::from_utf16_lossy(&name);
        match name.trim_end_matches('\0').trim() {
            "" => "UPS".to_owned(),
            name => name.to_owned(),
        }
    });
    (information.FullChargedCapacity > 0 && status.Capacity != u32::MAX).then_some(Cell {
        ups,
        full: information.FullChargedCapacity,
        left: status.Capacity,
        mains: status.PowerState & ON_MAINS != 0,
    })
}

fn percent(left: u64, full: u64) -> u8 {
    ((left * 100 + full / 2) / full).min(100) as u8
}

fn combined(cells: Vec<Cell>, computer: &str) -> Vec<Battery> {
    let mut found = Vec::new();
    let (mut left, mut full, mut mains) = (0, 0, false);
    for cell in cells {
        match cell.ups {
            Some(name) => found.push(Battery::new(
                name,
                percent(cell.left.into(), cell.full.into()),
                "other",
                Some(cell.mains),
            )),
            None => {
                left += u64::from(cell.left);
                full += u64::from(cell.full);
                mains |= cell.mains;
            }
        }
    }
    if full > 0 {
        found.push(Battery::new(
            computer.to_owned(),
            percent(left, full),
            "laptop",
            Some(mains),
        ));
    }
    found
}

pub fn read() -> Vec<Battery> {
    let Some(set) = DeviceList::new(
        Some(&GUID_DEVICE_BATTERY),
        DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
    ) else {
        return Vec::new();
    };
    combined(
        interfaces(&set, &GUID_DEVICE_BATTERY)
            .iter()
            .filter_map(|path| cell(path))
            .collect(),
        &crate::server::computer_name(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_laptop_with_two_packs_is_one_battery_and_a_ups_is_its_own() {
        let cell = |ups: Option<&str>, left, full| Cell {
            ups: ups.map(str::to_owned),
            full,
            left,
            mains: true,
        };
        let found = combined(
            vec![
                cell(None, 20_000, 40_000),
                cell(Some("Back-UPS"), 90, 100),
                cell(None, 40_000, 40_000),
            ],
            "PC",
        );
        let shown = found
            .iter()
            .map(|battery| (battery.name.as_str(), battery.level, battery.kind))
            .collect::<Vec<_>>();
        assert_eq!(shown, [("Back-UPS", 90, "other"), ("PC", 75, "laptop")]);
    }
}
