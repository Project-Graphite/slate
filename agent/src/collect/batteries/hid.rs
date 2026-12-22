use super::{DeviceList, Handle, text};
use std::time::{Duration, Instant};
use windows::Win32::Devices::DeviceAndDriverInstallation::{DIGCF_DEVICEINTERFACE, DIGCF_PRESENT};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetAttributes,
    HidD_GetHidGuid, HidD_GetPreparsedData, HidD_GetProductString, HidP_GetCaps,
    PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::HSTRING;

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub path: String,
    pub vendor: u16,
    pub product: u16,
    pub page: u16,
    pub usage: u16,
    pub input: usize,
    pub output: usize,
    pub feature: usize,
}

pub fn devices() -> Vec<Info> {
    paths()
        .into_iter()
        .filter_map(|path| {
            let device = open(&path, 0, FILE_FLAGS_AND_ATTRIBUTES(0))?;
            let mut about = HIDD_ATTRIBUTES {
                Size: size_of::<HIDD_ATTRIBUTES>() as u32,
                ..Default::default()
            };
            if !unsafe { HidD_GetAttributes(device.0, &mut about) } {
                return None;
            }
            let shape = capabilities(&device)?;
            Some(Info {
                path,
                vendor: about.VendorID,
                product: about.ProductID,
                page: shape.UsagePage,
                usage: shape.Usage,
                input: shape.InputReportByteLength.into(),
                output: shape.OutputReportByteLength.into(),
                feature: shape.FeatureReportByteLength.into(),
            })
        })
        .collect()
}

fn paths() -> Vec<String> {
    let class = unsafe { HidD_GetHidGuid() };
    let Some(set) = DeviceList::new(Some(&class), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) else {
        return Vec::new();
    };
    super::interfaces(&set, &class)
}

pub fn open(path: &str, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Option<Handle> {
    unsafe {
        CreateFileW(
            &HSTRING::from(path),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
        .ok()
        .map(Handle)
    }
}

fn capabilities(device: &Handle) -> Option<HIDP_CAPS> {
    unsafe {
        let mut data = PHIDP_PREPARSED_DATA::default();
        if !HidD_GetPreparsedData(device.0, &mut data) {
            return None;
        }
        let mut found = HIDP_CAPS::default();
        let status = HidP_GetCaps(data, &mut found);
        HidD_FreePreparsedData(data);
        (status == HIDP_STATUS_SUCCESS).then_some(found)
    }
}

pub fn product_name(device: &Handle) -> Option<String> {
    let mut buffer = [0u8; 252];
    unsafe {
        HidD_GetProductString(device.0, buffer.as_mut_ptr().cast(), buffer.len() as u32)
            .then(|| text(&buffer))
            .filter(|name| !name.is_empty())
    }
}

pub struct Line {
    device: Handle,
    input: usize,
    output: usize,
}

impl Line {
    pub fn open(info: &Info) -> Option<Self> {
        Some(Self {
            device: open(
                &info.path,
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_FLAG_OVERLAPPED,
            )?,
            input: info.input,
            output: info.output,
        })
    }

    pub fn name(&self) -> Option<String> {
        product_name(&self.device)
    }

    pub fn write(&self, message: &[u8]) -> Option<()> {
        let mut report = message.to_vec();
        report.resize(self.output.max(message.len()), 0);
        transfer(&self.device, &mut report, true, 400).map(|_| ())
    }

    pub fn ask<T>(
        &self,
        question: &[u8],
        patience: Duration,
        mut answer: impl FnMut(&[u8]) -> Option<T>,
    ) -> Option<T> {
        self.write(question)?;
        let until = Instant::now() + patience;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            let mut report = vec![0; self.input];
            let length = transfer(&self.device, &mut report, false, left.as_millis() as u32)?;
            if let Some(found) = answer(&report[..length]) {
                return Some(found);
            }
        }
    }
}

pub fn input_report(info: &Info) -> Option<Vec<u8>> {
    let device = open(&info.path, GENERIC_READ.0, FILE_FLAG_OVERLAPPED)?;
    let mut report = vec![0; info.input];
    let length = transfer(&device, &mut report, false, 200)?;
    report.truncate(length);
    Some(report)
}

fn transfer(device: &Handle, buffer: &mut [u8], write: bool, patience: u32) -> Option<usize> {
    unsafe {
        let event = Handle(CreateEventW(None, true, false, None).ok()?);
        let mut state = OVERLAPPED {
            hEvent: event.0,
            ..Default::default()
        };
        let started = if write {
            WriteFile(device.0, Some(buffer), None, Some(&mut state))
        } else {
            ReadFile(device.0, Some(buffer), None, Some(&mut state))
        };
        if let Err(error) = started
            && error.code() != ERROR_IO_PENDING.to_hresult()
        {
            return None;
        }
        let finished = WaitForSingleObject(event.0, patience) == WAIT_OBJECT_0;
        if !finished {
            let _ = CancelIoEx(device.0, Some(&state));
        }
        let mut length = 0;
        let completed = GetOverlappedResult(device.0, &state, &mut length, true).is_ok();
        (finished && completed).then_some(length as usize)
    }
}
