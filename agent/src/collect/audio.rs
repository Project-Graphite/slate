use crate::hub::Hub;
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::time::Duration;
use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, DEVICE_STATE_ACTIVE, EDataFlow, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    eCapture, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{
    GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, Result,
};

const POLICY_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const POLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
const SYSTEM_SOUNDS: &str = "System sounds";

#[repr(C)]
struct PolicyVtbl {
    base: IUnknown_Vtbl,
    unused: [usize; 10],
    set_default: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
}

struct AppSession {
    name: String,
    path: String,
    volume: ISimpleAudioVolume,
    meter: Option<IAudioMeterInformation>,
}

pub fn prepare() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

pub fn run(hub: &Hub) -> ! {
    prepare();
    hub.collect("audio", Duration::from_millis(400), || match state() {
        Ok(state) => Some(state),
        Err(error) => {
            crate::log::write(&format!("audio: {}", error.message()));
            None
        }
    })
}

pub fn run_peaks(hub: &Hub) -> ! {
    prepare();
    loop {
        let interval = hub.wait_watched("peaks");
        let Ok((output, apps)) = meters() else {
            hub.rest("peaks", Duration::from_secs(2));
            continue;
        };
        for _ in 0..25 {
            if !hub.watched("peaks") {
                break;
            }
            let peak = |meter: &IAudioMeterInformation| {
                (unsafe { meter.GetPeakValue() }.unwrap_or_default() * 100.).round() as u32
            };
            let mut levels = BTreeMap::<&str, u32>::new();
            for (name, meter) in &apps {
                let level = levels.entry(name).or_default();
                *level = peak(meter).max(*level);
            }
            hub.publish("peaks", &json!({"output": peak(&output), "apps": levels}));
            hub.rest("peaks", interval.max(Duration::from_millis(66)));
        }
    }
}

fn meters() -> Result<(
    IAudioMeterInformation,
    Vec<(String, IAudioMeterInformation)>,
)> {
    let device = default_device(eRender)?;
    let output = unsafe { device.Activate(CLSCTX_ALL, None)? };
    Ok((
        output,
        sessions(&device)?
            .into_iter()
            .filter_map(|session| Some((session.name, session.meter?)))
            .collect(),
    ))
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn default_device(flow: EDataFlow) -> Result<IMMDevice> {
    unsafe { enumerator()?.GetDefaultAudioEndpoint(flow, eConsole) }
}

fn endpoint(flow: EDataFlow) -> Result<IAudioEndpointVolume> {
    unsafe { default_device(flow)?.Activate(CLSCTX_ALL, None) }
}

fn take(text: PWSTR) -> String {
    unsafe {
        let result = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        result
    }
}

fn devices(flow: EDataFlow) -> Result<Vec<Value>> {
    unsafe {
        let list = enumerator()?.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        let key = PROPERTYKEY {
            fmtid: DEVPKEY_Device_FriendlyName.fmtid,
            pid: DEVPKEY_Device_FriendlyName.pid,
        };
        (0..list.GetCount()?)
            .map(|index| {
                let device = list.Item(index)?;
                let name = device.OpenPropertyStore(STGM_READ)?.GetValue(&key)?;
                Ok(json!({"id": take(device.GetId()?), "name": name.to_string()}))
            })
            .collect()
    }
}

fn side(flow: EDataFlow) -> Option<Value> {
    let device = default_device(flow).ok()?;
    let volume: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;
    unsafe {
        Some(json!({
            "id": take(device.GetId().ok()?),
            "volume": percent(volume.GetMasterVolumeLevelScalar().ok()?),
            "muted": volume.GetMute().ok()?.as_bool(),
            "devices": devices(flow).ok()?,
        }))
    }
}

fn percent(level: f32) -> u32 {
    (level * 100.).round() as u32
}

fn scalar(value: f64) -> f32 {
    (value.clamp(0., 100.) / 100.) as f32
}

fn sessions(device: &IMMDevice) -> Result<Vec<AppSession>> {
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        let mut found = Vec::new();
        for index in 0..list.GetCount()? {
            let session = list.GetSession(index)?;
            if session.GetState()? == AudioSessionStateExpired {
                continue;
            }
            let control: IAudioSessionControl2 = session.cast()?;
            let (name, path) = if control.IsSystemSoundsSession() == HRESULT(0) {
                (SYSTEM_SOUNDS.to_owned(), String::new())
            } else {
                match process_path(control.GetProcessId().unwrap_or_default()) {
                    Some(path) => (crate::apps::title(&path), path),
                    None => continue,
                }
            };
            found.push(AppSession {
                name,
                path,
                volume: session.cast()?,
                meter: session.cast().ok(),
            });
        }
        Ok(found)
    }
}

fn process_path(id: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let mut buffer = [0; 1024];
        let mut length = buffer.len() as u32;
        let asked = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        asked.ok()?;
        Some(String::from_utf16_lossy(&buffer[..length as usize]))
    }
}

fn state() -> Result<Value> {
    let mut apps = BTreeMap::<String, Value>::new();
    if let Ok(device) = default_device(eRender) {
        for session in sessions(&device)? {
            let (volume, muted) = unsafe {
                (
                    percent(session.volume.GetMasterVolume()?),
                    session.volume.GetMute()?.as_bool(),
                )
            };
            crate::apps::remember_program(&session.name, &session.path);
            apps.entry(session.name.clone()).or_insert_with(|| {
                json!({"name": session.name, "volume": volume, "muted": muted, "icon": !session.path.is_empty()})
            });
        }
    }
    Ok(json!({
        "output": side(eRender),
        "input": side(eCapture),
        "apps": apps.into_values().collect::<Vec<_>>(),
    }))
}

pub fn act(message: &Value) -> std::result::Result<(), String> {
    prepare();
    let flow = if message["side"] == "input" {
        eCapture
    } else {
        eRender
    };
    let done = match message["act"].as_str().unwrap_or_default() {
        "audio.volume" => {
            let level = scalar(message["value"].as_f64().ok_or("volume needs a value")?);
            match message["app"].as_str() {
                Some(app) => each_session(app, |volume| unsafe {
                    volume.SetMasterVolume(level, std::ptr::null())
                }),
                None => endpoint(flow).and_then(|endpoint| unsafe {
                    endpoint.SetMasterVolumeLevelScalar(level, std::ptr::null())
                }),
            }
        }
        "audio.mute" => match message["app"].as_str() {
            Some(app) => {
                let muted = Cell::new(None);
                each_session(app, |volume| unsafe {
                    let next = match muted.get() {
                        Some(next) => next,
                        None => !volume.GetMute()?.as_bool(),
                    };
                    muted.set(Some(next));
                    volume.SetMute(next, std::ptr::null())
                })
            }
            None => endpoint(flow).and_then(|endpoint| unsafe {
                endpoint.SetMute(!endpoint.GetMute()?.as_bool(), std::ptr::null())
            }),
        },
        "audio.device" => {
            let id = message["id"].as_str().ok_or("a device is needed")?;
            let known = devices(flow).map_err(|error| error.message())?;
            if !known.iter().any(|device| device["id"] == id) {
                return Err("That device is gone".to_owned());
            }
            set_default(id)
        }
        other => return Err(format!("unknown audio action {other}")),
    };
    done.map_err(|error| error.message())
}

fn each_session(app: &str, change: impl Fn(&ISimpleAudioVolume) -> Result<()>) -> Result<()> {
    for session in sessions(&default_device(eRender)?)? {
        if session.name == app {
            change(&session.volume)?;
        }
    }
    Ok(())
}

fn set_default(id: &str) -> Result<()> {
    let id = HSTRING::from(id);
    unsafe {
        let client: IUnknown = CoCreateInstance(&POLICY_CLIENT, None, CLSCTX_ALL)?;
        let mut raw: *mut c_void = std::ptr::null_mut();
        client.query(&POLICY, &mut raw).ok()?;
        let policy = IUnknown::from_raw(raw);
        let table = *raw.cast::<*const PolicyVtbl>();
        for role in [eConsole, eMultimedia, eCommunications] {
            ((*table).set_default)(policy.as_raw(), PCWSTR(id.as_ptr()), role.0).ok()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mixer_can_be_read() {
        prepare();
        let state = state().unwrap();
        assert!(state["apps"].is_array());
        assert!(state["output"]["volume"].as_u64().unwrap() <= 100);
    }
}
