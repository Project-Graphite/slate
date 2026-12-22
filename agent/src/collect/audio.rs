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

pub fn process_path(id: u32) -> Option<String> {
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

pub fn act(message: &Value) -> std::result::Result<Value, String> {
    prepare();
    let (flow, side) = if message["side"] == "input" {
        (eCapture, "Microphone")
    } else {
        (eRender, "Sound")
    };
    let failed = |error: windows::core::Error| error.message();
    let app = message["app"].as_str();
    match message["act"].as_str().unwrap_or_default() {
        "audio.volume" => {
            let level = scalar(message["value"].as_f64().ok_or("volume needs a value")?);
            match app {
                Some(app) => each_session(app, |volume| unsafe {
                    volume.SetMasterVolume(level, std::ptr::null())
                }),
                None => endpoint(flow).and_then(|endpoint| unsafe {
                    endpoint.SetMasterVolumeLevelScalar(level, std::ptr::null())
                }),
            }
            .map(|()| Value::Null)
            .map_err(failed)
        }
        "audio.mute" => {
            let muted = Cell::new(None);
            match app {
                Some(app) => each_session(app, |volume| unsafe {
                    let next = match muted.get() {
                        Some(next) => next,
                        None => !volume.GetMute()?.as_bool(),
                    };
                    volume.SetMute(next, std::ptr::null())?;
                    muted.set(Some(volume.GetMute()?.as_bool()));
                    Ok(())
                }),
                None => endpoint(flow).and_then(|endpoint| unsafe {
                    endpoint.SetMute(!endpoint.GetMute()?.as_bool(), std::ptr::null())?;
                    muted.set(Some(endpoint.GetMute()?.as_bool()));
                    Ok(())
                }),
            }
            .map_err(failed)?;
            let name = app.unwrap_or(side);
            match muted.get() {
                Some(true) => Ok(format!("{name} is muted").into()),
                Some(false) => Ok(format!("{name} is on").into()),
                None => Err(format!("{name} makes no sound now")),
            }
        }
        "audio.device" => {
            let id = message["id"].as_str().ok_or("a device is needed")?;
            let name = devices(flow)
                .map_err(failed)?
                .iter()
                .find(|device| device["id"] == id)
                .map(|device| device["name"].clone())
                .ok_or("That device is gone")?;
            set_default(id).map_err(failed)?;
            let now = default_device(flow).and_then(|device| unsafe { device.GetId() });
            if now.is_ok_and(|now| take(now) == id) {
                Ok(name)
            } else {
                Err("Windows kept the old device".to_owned())
            }
        }
        other => Err(format!("unknown audio action {other}")),
    }
}

fn belongs(session: &str, app: &str) -> bool {
    session.eq_ignore_ascii_case(app)
        || session
            .to_ascii_lowercase()
            .ends_with(&format!(" {}", app.to_ascii_lowercase()))
}

pub fn nudge(app: &str, step: i64) -> std::result::Result<String, String> {
    prepare();
    let failed = |error: windows::core::Error| error.message();
    let device = default_device(eRender).map_err(failed)?;
    let mut now = None;
    for session in sessions(&device).map_err(failed)? {
        if belongs(&session.name, app) {
            let level = unsafe {
                let old = percent(session.volume.GetMasterVolume().map_err(failed)?);
                session
                    .volume
                    .SetMasterVolume(
                        scalar(now.unwrap_or((i64::from(old) + step) as f64)),
                        std::ptr::null(),
                    )
                    .map_err(failed)?;
                percent(session.volume.GetMasterVolume().map_err(failed)?)
            };
            now = Some(f64::from(level));
        }
    }
    now.map(|level| format!("{app} volume is {level}%"))
        .ok_or_else(|| format!("{app} makes no sound now"))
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
    fn a_player_is_matched_to_its_sound() {
        assert!(belongs("Spotify", "Spotify") && belongs("Google Chrome", "Chrome"));
        assert!(!belongs("Chromecast", "Chrome"));
    }

    #[test]
    fn the_mixer_can_be_read() {
        prepare();
        let state = state().unwrap();
        assert!(state["apps"].is_array());
        assert!(state["output"]["volume"].as_u64().unwrap() <= 100);
    }
}
