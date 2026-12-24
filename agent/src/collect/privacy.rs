use crate::collect::audio::{self, process_path};
use crate::collect::listener::{base, listener};
use crate::collect::openwindows;
use crate::hub::Hub;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole,
};
use windows::Win32::Media::MediaFoundation::{
    IMFSensorActivitiesReport, IMFSensorActivitiesReportCallback,
    IMFSensorActivitiesReportCallback_Vtbl, IMFSensorActivityMonitor, MF_VERSION,
    MFCreateSensorActivityMonitor, MFSTARTUP_LITE, MFShutdown, MFStartup,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{HRESULT, Interface, Result};

#[derive(Default)]
pub struct Privacy {
    programs: Mutex<HashMap<String, String>>,
}

impl Privacy {
    pub fn run(&self, hub: &Hub) -> ! {
        audio::prepare();
        loop {
            hub.wait_watched("privacy");
            let camera = Camera::watch()
                .inspect_err(|error| {
                    crate::log::write(&format!("camera watch: {}", error.message()));
                })
                .ok();
            while hub.watched("privacy") {
                let interval = hub.wait_watched("privacy");
                match self.state(camera.is_some()) {
                    Ok(state) => hub.publish("privacy", &state),
                    Err(error) => crate::log::write(&format!("privacy: {}", error.message())),
                }
                hub.rest("privacy", interval.max(Duration::from_secs(1)));
            }
        }
    }

    fn state(&self, camera: bool) -> Result<Value> {
        let microphones: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
        let muted = unsafe { microphones.GetDefaultAudioEndpoint(eCapture, eConsole) }
            .ok()
            .map(|device| unsafe {
                device
                    .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?
                    .GetMute()
            })
            .transpose()?
            .map(|muted| muted.as_bool());
        let recording = recording(&microphones)?;
        let streaming = STREAMING
            .lock()
            .unwrap()
            .iter()
            .filter_map(|id| process_path(*id))
            .collect::<Vec<_>>();
        Ok(json!({
            "mic": self.named(recording),
            "camera": camera.then(|| self.named(streaming)),
            "muted": muted,
        }))
    }

    fn named(&self, paths: Vec<String>) -> Vec<String> {
        let mut names = paths
            .into_iter()
            .map(|path| {
                let name = crate::apps::title(&path);
                crate::apps::remember_program(&name, &path);
                self.programs.lock().unwrap().insert(name.clone(), path);
                name
            })
            .collect::<Vec<_>>();
        names.sort();
        names.dedup();
        names
    }

    pub fn act(&self, message: &Value) -> std::result::Result<Value, String> {
        match message["act"].as_str().unwrap_or_default() {
            "privacy.show" => {
                let app = message["app"].as_str().ok_or("privacy.show needs app")?;
                let path = self
                    .programs
                    .lock()
                    .unwrap()
                    .get(app)
                    .cloned()
                    .ok_or_else(|| {
                        format!("{app} has not used the microphone or camera since Slate started")
                    })?;
                openwindows::front(&path).map(Value::from)
            }
            other => Err(format!("unknown privacy action {other}")),
        }
    }
}

pub fn recording(microphones: &IMMDeviceEnumerator) -> Result<Vec<String>> {
    let mut paths = Vec::new();
    unsafe {
        let devices = microphones.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for device in 0..devices.GetCount()? {
            let manager: IAudioSessionManager2 =
                devices.Item(device)?.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for index in 0..sessions.GetCount()? {
                let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
                let process = session.GetProcessId().unwrap_or_default();
                if session.GetState()? == AudioSessionStateActive
                    && session.IsSystemSoundsSession() != S_OK
                    && process != std::process::id()
                {
                    paths.extend(process_path(process));
                }
            }
        }
    }
    Ok(paths)
}

static STREAMING: Mutex<Vec<u32>> = Mutex::new(Vec::new());

static LISTENER: &IMFSensorActivitiesReportCallback_Vtbl =
    &IMFSensorActivitiesReportCallback_Vtbl {
        base__: base::<IMFSensorActivitiesReportCallback>(),
        OnActivitiesReport: reported,
    };

unsafe extern "system" fn reported(_: *mut c_void, report: *mut c_void) -> HRESULT {
    match unsafe { IMFSensorActivitiesReport::from_raw_borrowed(&report) }.map(streaming) {
        Some(Ok(processes)) => *STREAMING.lock().unwrap() = processes,
        Some(Err(error)) => return error.code(),
        None => {}
    }
    S_OK
}

fn streaming(report: &IMFSensorActivitiesReport) -> Result<Vec<u32>> {
    let mut processes = Vec::new();
    unsafe {
        for camera in 0..report.GetCount()? {
            let camera = report.GetActivityReport(camera)?;
            for index in 0..camera.GetProcessCount()? {
                let process = camera.GetProcessActivity(index)?;
                if process.GetStreamingState()?.as_bool() {
                    processes.push(process.GetProcessId()?);
                }
            }
        }
    }
    Ok(processes)
}

struct Camera(IMFSensorActivityMonitor);

impl Camera {
    fn watch() -> Result<Self> {
        STREAMING.lock().unwrap().clear();
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            let callback: IMFSensorActivitiesReportCallback = listener(&LISTENER);
            MFCreateSensorActivityMonitor(&callback)
                .and_then(|monitor| monitor.Start().map(|()| Self(monitor)))
                .inspect_err(|_| {
                    let _ = MFShutdown();
                })
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Stop();
            let _ = MFShutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_app_is_named_once_and_only_a_seen_app_can_be_shown() {
        audio::prepare();
        let privacy = Privacy::default();
        let paths = [
            r"C:\Nowhere\b.exe",
            r"C:\Nowhere\a.exe",
            r"C:\Nowhere\b.exe",
        ];
        assert_eq!(privacy.named(paths.map(str::to_owned).to_vec()), ["A", "B"]);
        assert!(
            privacy
                .act(&json!({"act": "privacy.show", "app": "C"}))
                .is_err()
        );
    }

    #[test]
    #[ignore = "reads this PC's microphones and cameras"]
    fn show_who_listens_and_watches() {
        audio::prepare();
        let camera = Camera::watch().unwrap();
        std::thread::sleep(Duration::from_secs(2));
        println!("{:#}", Privacy::default().state(true).unwrap());
        println!("{:?}", STREAMING.lock().unwrap());
        drop(camera);
    }
}
