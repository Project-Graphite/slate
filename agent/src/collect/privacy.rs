use crate::collect::audio::{self, process_path};
use crate::collect::listener::{base, listener};
use crate::collect::openwindows;
use crate::collect::processes::{self, Running};
use crate::hub::Hub;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, EDataFlow, IAudioSessionControl2,
    IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole,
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
        Ok(json!({
            "mic": self.named(programs(&active(&microphones, eCapture)?)),
            "camera": camera.then(|| self.named(programs(&streaming_now()))),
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

pub fn active(devices: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Vec<u32>> {
    let mut processes = Vec::new();
    unsafe {
        let devices = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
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
                    processes.push(process);
                }
            }
        }
    }
    Ok(processes)
}

pub fn programs(processes: &[u32]) -> Vec<String> {
    let embedded = |path: &String| path.to_ascii_lowercase().ends_with(WEB_VIEW);
    let mut paths = processes
        .iter()
        .filter_map(|id| Some((*id, process_path(*id)?)))
        .collect::<Vec<_>>();
    if paths.iter().any(|(_, path)| embedded(path)) {
        let running = processes::snapshot();
        for (id, path) in paths.iter_mut().filter(|(_, path)| embedded(path)) {
            if let Some(owner) = host(*id, &running).and_then(process_path) {
                *path = owner;
            }
        }
    }
    paths.into_iter().map(|(_, path)| path).collect()
}

fn host(id: u32, running: &[Running]) -> Option<u32> {
    let mut at = running.iter().find(|process| process.id == id)?;
    while at.name.eq_ignore_ascii_case(WEB_VIEW) {
        at = running
            .iter()
            .find(|process| process.id == at.parent && process.born <= at.born)?;
    }
    Some(at.id)
}

pub fn streaming_now() -> Vec<u32> {
    STREAMING.lock().unwrap().clone()
}

const WEB_VIEW: &str = "msedgewebview2.exe";
static STREAMING: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static WATCHERS: AtomicUsize = AtomicUsize::new(0);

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

pub struct Camera(IMFSensorActivityMonitor);

impl Camera {
    pub fn watch() -> Result<Self> {
        if WATCHERS.load(Ordering::SeqCst) == 0 {
            STREAMING.lock().unwrap().clear();
        }
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
            let callback: IMFSensorActivitiesReportCallback = listener(&LISTENER);
            MFCreateSensorActivityMonitor(&callback)
                .and_then(|monitor| monitor.Start().map(|()| Self(monitor)))
                .inspect(|_| {
                    WATCHERS.fetch_add(1, Ordering::SeqCst);
                })
                .inspect_err(|_| {
                    let _ = MFShutdown();
                })
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        WATCHERS.fetch_sub(1, Ordering::SeqCst);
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
    fn an_embedded_page_belongs_to_the_app_that_shows_it() {
        let process = |id, parent, born, name: &str| Running {
            id,
            parent,
            born,
            name: name.to_owned(),
            threads: 1,
            handles: 1,
        };
        let running = [
            process(10, 1, 5, "ms-teams.exe"),
            process(20, 10, 6, "msedgewebview2.exe"),
            process(30, 20, 7, "msedgewebview2.exe"),
            process(40, 90, 7, "msedgewebview2.exe"),
            process(50, 60, 8, "msedgewebview2.exe"),
            process(60, 1, 9, "started-later.exe"),
        ];
        assert_eq!(host(30, &running), Some(10));
        assert_eq!(host(10, &running), Some(10));
        assert_eq!(host(40, &running), None);
        assert_eq!(host(50, &running), None);
    }

    #[test]
    #[ignore = "reads this PC's microphones and cameras"]
    fn show_who_listens_and_watches() {
        audio::prepare();
        let camera = Camera::watch().unwrap();
        std::thread::sleep(Duration::from_secs(2));
        println!("{:#}", Privacy::default().state(true).unwrap());
        println!("{:?}", streaming_now());
        drop(camera);
    }
}
