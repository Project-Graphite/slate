use crate::collect::policy::Policy;
use crate::collect::processes::guarded_path;
use crate::collect::soundevents::{self, FollowedSession, FollowedVolume, SoundEvents};
use crate::collect::studio::devices::mute_outputs;
use crate::collect::studio::store::Store;
use crate::hub::Hub;
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, EDataFlow, ERole,
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, eCapture, eCommunications, eConsole, eMultimedia,
    eRender,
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
const PLUMBING: [&str; 2] = [r"\SteelSeriesSonar.exe", r"\audiodg.exe"];
const SETTLING: Duration = Duration::from_millis(150);
const LISTENING: Duration = Duration::from_secs(30);
const RECENT: Duration = Duration::from_secs(600);

static SOLO: Mutex<Option<Solo>> = Mutex::new(None);
static HEARD: Mutex<BTreeMap<String, Instant>> = Mutex::new(BTreeMap::new());
static SHOWN: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
static STUDIO: OnceLock<Arc<Store>> = OnceLock::new();

struct Solo {
    app: String,
    before: Vec<(String, bool)>,
}

#[repr(C)]
struct PolicyVtbl {
    base: IUnknown_Vtbl,
    unused: [usize; 10],
    set_default: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
}

pub struct AppSession {
    pub name: String,
    pub instance: String,
    path: String,
    process: u32,
    active: bool,
    pub volume: ISimpleAudioVolume,
    meter: Option<IAudioMeterInformation>,
}

struct Meters {
    output: IAudioMeterInformation,
    input: Option<IAudioMeterInformation>,
    apps: Vec<(String, IAudioMeterInformation, FollowedSession)>,
    _events: SoundEvents,
}

struct Side {
    id: String,
    volume: FollowedVolume,
    devices: Vec<Value>,
}

struct Mixer {
    policy: Option<Policy>,
    output: Option<Side>,
    input: Option<Side>,
    apps: Vec<(AppSession, FollowedSession)>,
    _events: SoundEvents,
}

pub fn prepare() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

pub fn remembers_in(store: Arc<Store>) {
    let _ = STUDIO.set(store);
}

impl AppSession {
    pub fn level(&self) -> Result<u32> {
        let now = percent(unsafe { self.volume.GetMasterVolume() }?);
        Ok(STUDIO.get().map_or(now, |store| {
            store.read(|kept| kept.usual(&self.instance, now))
        }))
    }
}

fn recent<'a>(
    heard: &mut BTreeMap<String, Instant>,
    playing: impl Iterator<Item = &'a str>,
    now: Instant,
) {
    heard.extend(playing.map(|name| (name.to_owned(), now)));
    heard.retain(|_, last| now.duration_since(*last) < RECENT);
}

fn leads(active: bool, instance: &str, shown: Option<&String>) -> (bool, bool) {
    (!active, shown.is_none_or(|shown| shown != instance))
}

pub fn run(hub: Arc<Hub>) -> ! {
    prepare();
    soundevents::tell(hub.clone());
    loop {
        while !hub.watched("audio") {
            if hub.watched("pc")
                && !hub.off("audio")
                && let Ok(sessions) = all_sessions()
            {
                let playing = sessions.iter().filter(|session| session.active);
                recent(
                    &mut HEARD.lock().unwrap(),
                    playing.map(|session| session.name.as_str()),
                    Instant::now(),
                );
            }
            hub.wait_for("audio", LISTENING, |watched| watched);
        }
        let round = soundevents::round();
        if let Err(error) = follow(&hub, round) {
            crate::log::write(&format!("audio: {}", error.message()));
            hub.rest("audio", Duration::from_secs(1));
        }
        sleep(SETTLING);
    }
}

fn follow(hub: &Hub, round: u32) -> Result<()> {
    let mixer = Mixer::open()?;
    while hub.watched("audio") && soundevents::round() == round {
        let interval = hub.wait_watched("audio");
        hub.publish("audio", &mixer.state()?);
        sleep(interval.min(Duration::from_millis(500)));
        hub.rest("audio", Duration::from_secs(3));
    }
    Ok(())
}

pub fn run_peaks(hub: &Hub) -> ! {
    prepare();
    loop {
        hub.wait_watched("peaks");
        let round = soundevents::round();
        let Ok(Meters {
            output,
            input,
            apps,
            _events,
        }) = meters()
        else {
            hub.rest("peaks", Duration::from_secs(2));
            continue;
        };
        let mut heard = None;
        let mut playing = Vec::new();
        while hub.watched("peaks") && soundevents::round() == round {
            let interval = hub.wait_watched("peaks");
            let states = soundevents::states();
            if heard.replace(states) != Some(states) {
                playing = apps
                    .iter()
                    .filter(|(_, _, session)| session.state() == Ok(AudioSessionStateActive))
                    .collect();
            }
            let peak = |meter: &IAudioMeterInformation| {
                (unsafe { meter.GetPeakValue() }.unwrap_or_default() * 100.).round() as u32
            };
            let mut levels = BTreeMap::<&str, u32>::new();
            for (name, meter, _) in &playing {
                let level = levels.entry(name).or_default();
                *level = peak(meter).max(*level);
            }
            hub.publish(
                "peaks",
                &json!({"output": peak(&output), "input": input.as_ref().map(peak), "apps": levels}),
            );
            hub.rest("peaks", interval.max(Duration::from_millis(66)));
        }
        sleep(SETTLING);
    }
}

fn meters() -> Result<Meters> {
    let meter = |flow| unsafe { default_device(flow)?.Activate(CLSCTX_ALL, None) };
    let events = SoundEvents::open()?;
    let mut apps = Vec::new();
    for manager in events.managers() {
        for session in sessions(manager)? {
            if let Some(meter) = session.meter {
                let followed = FollowedSession::follow(session.volume.cast()?)?;
                apps.push((session.name, meter, followed));
            }
        }
    }
    Ok(Meters {
        output: meter(eRender)?,
        input: meter(eCapture).ok(),
        apps,
        _events: events,
    })
}

pub fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

pub fn default_device(flow: EDataFlow) -> Result<IMMDevice> {
    unsafe { enumerator()?.GetDefaultAudioEndpoint(flow, eConsole) }
}

fn endpoint(flow: EDataFlow, id: Option<&str>) -> Result<IAudioEndpointVolume> {
    let device = match id {
        Some(id) => unsafe { enumerator()?.GetDevice(&HSTRING::from(id))? },
        None => default_device(flow)?,
    };
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

pub fn take(text: PWSTR) -> String {
    unsafe {
        let result = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        result
    }
}

pub fn endpoints(flow: EDataFlow) -> Result<Vec<IMMDevice>> {
    unsafe {
        let list = enumerator()?.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        (0..list.GetCount()?)
            .map(|index| list.Item(index))
            .collect()
    }
}

pub fn devices(flow: EDataFlow) -> Result<Vec<Value>> {
    let key = PROPERTYKEY {
        fmtid: DEVPKEY_Device_FriendlyName.fmtid,
        pid: DEVPKEY_Device_FriendlyName.pid,
    };
    endpoints(flow)?
        .into_iter()
        .map(|device| unsafe {
            let name = device.OpenPropertyStore(STGM_READ)?.GetValue(&key)?;
            Ok(json!({"id": take(device.GetId()?), "name": name.to_string()}))
        })
        .collect()
}

impl Side {
    fn open(flow: EDataFlow) -> Option<Self> {
        let device = default_device(flow).ok()?;
        Some(Self {
            id: take(unsafe { device.GetId() }.ok()?),
            volume: FollowedVolume::follow(unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?)
                .ok()?,
            devices: devices(flow).ok()?,
        })
    }

    fn state(&self) -> Result<Value> {
        let (level, muted) = self.volume.read()?;
        Ok(json!({
            "id": self.id,
            "volume": percent(level),
            "muted": muted,
            "devices": self.devices,
        }))
    }
}

pub fn percent(level: f32) -> u32 {
    (level * 100.).round() as u32
}

pub fn scalar(value: f64) -> f32 {
    (value.clamp(0., 100.) / 100.) as f32
}

fn sessions(manager: &IAudioSessionManager2) -> Result<Vec<AppSession>> {
    unsafe {
        let list = manager.GetSessionEnumerator()?;
        let mut found = Vec::new();
        for index in 0..list.GetCount()? {
            let session = list.GetSession(index)?;
            let state = session.GetState()?;
            if state == AudioSessionStateExpired {
                continue;
            }
            let control: IAudioSessionControl2 = session.cast()?;
            let process = control.GetProcessId().unwrap_or_default();
            let (name, path) = if control.IsSystemSoundsSession() == HRESULT(0) {
                (SYSTEM_SOUNDS.to_owned(), String::new())
            } else {
                match process_path(process) {
                    Some(path) if PLUMBING.iter().any(|engine| path.ends_with(engine)) => continue,
                    Some(path) => (crate::apps::title(&path), path),
                    None => continue,
                }
            };
            found.push(AppSession {
                name,
                instance: take(control.GetSessionInstanceIdentifier()?),
                path,
                process,
                active: state == AudioSessionStateActive,
                volume: session.cast()?,
                meter: session.cast().ok(),
            });
        }
        Ok(found)
    }
}

pub fn sounding() -> Result<Vec<IMMDevice>> {
    let mut found = Vec::new();
    for device in endpoints(eRender)? {
        let manager = unsafe { device.Activate(CLSCTX_ALL, None) }?;
        if sessions(&manager)?.iter().any(|session| session.active) {
            found.push(device);
        }
    }
    Ok(found)
}

pub fn all_sessions() -> Result<Vec<AppSession>> {
    let mut found = Vec::new();
    for device in endpoints(eRender)? {
        found.extend(sessions(&unsafe { device.Activate(CLSCTX_ALL, None) }?)?);
    }
    let shown = SHOWN.lock().unwrap();
    found.sort_by_key(|session| leads(session.active, &session.instance, shown.get(&session.name)));
    Ok(found)
}

pub fn process_path(id: u32) -> Option<String> {
    open_path(id).or_else(|| guarded_path(id))
}

fn open_path(id: u32) -> Option<String> {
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

impl Mixer {
    fn open() -> Result<Self> {
        let events = SoundEvents::open()?;
        let mut apps = Vec::new();
        for manager in events.managers() {
            for session in sessions(manager)? {
                crate::apps::remember_program(&session.name, &session.path);
                let followed = FollowedSession::follow(session.volume.cast()?)?;
                apps.push((session, followed));
            }
        }
        Ok(Self {
            policy: Policy::new().ok(),
            output: Side::open(eRender),
            input: Side::open(eCapture),
            apps,
            _events: events,
        })
    }

    fn state(&self) -> Result<Value> {
        let mut sessions = Vec::new();
        for (session, followed) in &self.apps {
            let state = followed.state()?;
            if state != AudioSessionStateExpired {
                sessions.push((session, state == AudioSessionStateActive));
            }
        }
        let mut shown = SHOWN.lock().unwrap();
        sessions.sort_by_key(|(session, active)| {
            leads(*active, &session.instance, shown.get(&session.name))
        });
        let mut heard = HEARD.lock().unwrap();
        recent(
            &mut heard,
            sessions
                .iter()
                .filter(|(_, active)| *active)
                .map(|(session, _)| session.name.as_str()),
            Instant::now(),
        );
        let mut apps = BTreeMap::<&str, Value>::new();
        for (session, active) in sessions {
            if apps.contains_key(session.name.as_str()) {
                continue;
            }
            shown.insert(session.name.clone(), session.instance.clone());
            let moves = !session.path.is_empty();
            let policy = self.policy.as_ref().filter(|_| moves);
            apps.insert(
                &session.name,
                json!({
                    "name": session.name,
                    "volume": session.level()?,
                    "muted": unsafe { session.volume.GetMute() }?.as_bool(),
                    "icon": moves,
                    "active": active,
                    "recent": heard.contains_key(&session.name),
                    "moves": policy.is_some(),
                    "output": policy.and_then(|policy| policy.output(session.process)),
                }),
            );
        }
        Ok(json!({
            "output": self.output.as_ref().map(Side::state).transpose()?,
            "input": self.input.as_ref().map(Side::state).transpose()?,
            "apps": apps.into_values().collect::<Vec<_>>(),
            "solo": SOLO.lock().unwrap().as_ref().map(|solo| solo.app.clone()),
        }))
    }
}

pub fn act(message: &Value) -> std::result::Result<Value, String> {
    prepare();
    let (flow, side) = if message["side"] == "input" {
        (eCapture, "Microphone")
    } else {
        (eRender, "Sound")
    };
    let app = message["app"].as_str();
    let id = message["id"].as_str();
    match message["act"].as_str().unwrap_or_default() {
        "audio.volume" => {
            let level = scalar(message["value"].as_f64().ok_or("volume needs a value")?);
            match app {
                Some(app) => set_app(app, level),
                None => endpoint(flow, id)
                    .and_then(|endpoint| unsafe {
                        endpoint.SetMasterVolumeLevelScalar(level, std::ptr::null())
                    })
                    .map_err(failed),
            }
            .map(|()| Value::Null)
        }
        "audio.step" => {
            let by = message["by"].as_f64().ok_or("a step is needed")?;
            step(app, flow, side, by)
        }
        "audio.mute" => {
            let muted = Cell::new(None);
            match app {
                Some(app) => each_session(app, |volume| unsafe {
                    let next = match muted.get() {
                        Some(next) => next,
                        None => message["on"]
                            .as_bool()
                            .unwrap_or(!volume.GetMute()?.as_bool()),
                    };
                    volume.SetMute(next, std::ptr::null())?;
                    muted.set(Some(volume.GetMute()?.as_bool()));
                    Ok(())
                }),
                None if flow == eRender && id.is_none() => {
                    let store = STUDIO.get().ok_or("Slate is still starting")?;
                    muted.set(Some(mute_outputs(store, message["on"].as_bool())?));
                    Ok(())
                }
                None => endpoint(flow, id).and_then(|endpoint| unsafe {
                    let next = message["on"]
                        .as_bool()
                        .unwrap_or(!endpoint.GetMute()?.as_bool());
                    endpoint.SetMute(next, std::ptr::null())?;
                    muted.set(Some(endpoint.GetMute()?.as_bool()));
                    Ok(())
                }),
            }
            .map_err(failed)?;
            let name = app.unwrap_or(side);
            match muted.get() {
                Some(true) => Ok(format!("{name} is muted").into()),
                Some(false) => Ok(format!("{name} is unmuted").into()),
                None => Err(format!("No audio from {name} right now")),
            }
        }
        "audio.apps" => Ok(all_sessions()
            .map_err(failed)?
            .into_iter()
            .map(|session| session.name)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()),
        "audio.solo" => solo(app.ok_or("an app is needed")?),
        "audio.route" => move_app(
            app.ok_or("an app is needed")?,
            message["id"].as_str().ok_or("a device is needed")?,
        ),
        "audio.device" => choose(flow, message["id"].as_str().ok_or("a device is needed")?),
        "audio.swap" => {
            let list = devices(flow).map_err(failed)?;
            if list.len() < 2 {
                return Err("No other audio device is available".to_owned());
            }
            let now = current(flow).map_err(failed)?;
            let next = list
                .iter()
                .position(|device| device["id"] == now.as_str())
                .map_or(0, |at| (at + 1) % list.len());
            choose(flow, list[next]["id"].as_str().unwrap_or_default())
        }
        other => Err(format!("unknown audio action {other}")),
    }
}

fn failed(error: windows::core::Error) -> String {
    error.message()
}

fn set_app(app: &str, level: f32) -> std::result::Result<(), String> {
    if let Some(store) = STUDIO.get() {
        store.moved(app)?;
    }
    each_session(app, |volume| unsafe {
        volume.SetMasterVolume(level, std::ptr::null())
    })
    .map_err(failed)
}

pub fn current(flow: EDataFlow) -> Result<String> {
    Ok(take(unsafe { default_device(flow)?.GetId()? }))
}

fn choose(flow: EDataFlow, id: &str) -> std::result::Result<Value, String> {
    let name = devices(flow)
        .map_err(failed)?
        .iter()
        .find(|device| device["id"] == id)
        .and_then(|device| device["name"].as_str())
        .map(str::to_owned)
        .ok_or("That device is no longer available")?;
    set_default(id, &[eConsole, eMultimedia, eCommunications]).map_err(failed)?;
    if current(flow).is_ok_and(|now| now == id) {
        Ok(format!(
            "{} is {name}",
            if flow == eCapture {
                "Microphone"
            } else {
                "Output"
            }
        )
        .into())
    } else {
        Err("Windows could not switch audio devices".to_owned())
    }
}

fn step(
    app: Option<&str>,
    flow: EDataFlow,
    side: &str,
    by: f64,
) -> std::result::Result<Value, String> {
    let name = app.unwrap_or(side);
    let read = || -> Result<Option<u32>> {
        match app {
            Some(app) => all_sessions()?
                .iter()
                .find(|session| session.name == app)
                .map(AppSession::level)
                .transpose(),
            None => Ok(Some(percent(unsafe {
                endpoint(flow, None)?.GetMasterVolumeLevelScalar()?
            }))),
        }
    };
    let gone = || format!("No audio from {name} right now");
    let before = read().map_err(failed)?.ok_or_else(gone)?;
    let level = scalar(f64::from(before) + by);
    match app {
        Some(app) => set_app(app, level),
        None => endpoint(flow, None)
            .and_then(|endpoint| unsafe {
                endpoint.SetMasterVolumeLevelScalar(level, std::ptr::null())
            })
            .map_err(failed),
    }?;
    let now = read().map_err(failed)?.ok_or_else(gone)?;
    if now.abs_diff(percent(level)) > 1 {
        return Err(format!("Windows left {name} at {now}%"));
    }
    Ok(format!("{name} is at {now}%").into())
}

fn solo(app: &str) -> std::result::Result<Value, String> {
    let mut solo = SOLO.lock().unwrap();
    let before = solo.take();
    if let Some(solo) = &before {
        for (name, muted) in &solo.before {
            set_muted(name, *muted).map_err(failed)?;
        }
    }
    if before.is_some_and(|before| before.app == app) {
        return Ok("Restored previous mute settings".into());
    }
    let mut apps = BTreeMap::new();
    for session in all_sessions().map_err(failed)? {
        let muted = unsafe { session.volume.GetMute() }.map_err(failed)?;
        apps.entry(session.name).or_insert(muted.as_bool());
    }
    if !apps.contains_key(app) {
        return Err(format!("No audio from {app} right now"));
    }
    let mut changed = Vec::new();
    for (name, was) in apps {
        let wanted = name != app;
        if was != wanted {
            set_muted(&name, wanted).map_err(failed)?;
            changed.push((name, was));
        }
    }
    *solo = Some(Solo {
        app: app.to_owned(),
        before: changed,
    });
    Ok(format!("Only {app} is audible").into())
}

fn set_muted(app: &str, muted: bool) -> Result<()> {
    each_session(app, |volume| unsafe {
        volume.SetMute(muted, std::ptr::null())
    })
}

fn move_app(app: &str, device: &str) -> std::result::Result<Value, String> {
    let name = if device.is_empty() {
        None
    } else {
        Some(
            devices(eRender)
                .map_err(failed)?
                .iter()
                .find(|known| known["id"] == device)
                .and_then(|known| known["name"].as_str())
                .map(str::to_owned)
                .ok_or("That device is no longer available")?,
        )
    };
    let processes = all_sessions()
        .map_err(failed)?
        .into_iter()
        .filter(|session| session.name == app && !session.path.is_empty())
        .map(|session| session.process)
        .collect::<BTreeSet<_>>();
    if processes.is_empty() {
        return Err(format!("No audio from {app} right now"));
    }
    let policy = Policy::new().map_err(failed)?;
    for process in processes {
        policy.set_output(process, device).map_err(failed)?;
        if policy.output(process).as_deref() != Some(device).filter(|device| !device.is_empty()) {
            return Err(format!(
                "Windows could not switch the audio output for {app}"
            ));
        }
    }
    Ok(match name {
        Some(name) => format!("{app} is set to {name}"),
        None => format!("{app} follows the default output"),
    }
    .into())
}

fn belongs(session: &str, app: &str) -> bool {
    session.eq_ignore_ascii_case(app)
        || session
            .to_ascii_lowercase()
            .ends_with(&format!(" {}", app.to_ascii_lowercase()))
}

pub fn nudge(app: &str, step: i64) -> std::result::Result<String, String> {
    prepare();
    let mut now = None;
    for session in all_sessions().map_err(failed)? {
        if belongs(&session.name, app) {
            let level = unsafe {
                let old = session.level().map_err(failed)?;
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
        .ok_or_else(|| format!("No audio from {app} right now"))
}

pub fn each_session(app: &str, change: impl Fn(&ISimpleAudioVolume) -> Result<()>) -> Result<()> {
    for session in all_sessions()? {
        if session.name == app {
            change(&session.volume)?;
        }
    }
    Ok(())
}

pub fn set_default(id: &str, roles: &[ERole]) -> Result<()> {
    let id = HSTRING::from(id);
    unsafe {
        let client: IUnknown = CoCreateInstance(&POLICY_CLIENT, None, CLSCTX_ALL)?;
        let mut raw: *mut c_void = std::ptr::null_mut();
        client.query(&POLICY, &mut raw).ok()?;
        let policy = IUnknown::from_raw(raw);
        let table = *raw.cast::<*const PolicyVtbl>();
        for role in roles {
            ((*table).set_default)(policy.as_raw(), PCWSTR(id.as_ptr()), role.0).ok()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn show_the_mixer() {
        prepare();
        println!("{:#}", Mixer::open().unwrap().state().unwrap());
    }

    #[test]
    fn a_player_is_matched_to_its_sound() {
        assert!(belongs("Spotify", "Spotify") && belongs("Google Chrome", "Chrome"));
        assert!(!belongs("Chromecast", "Chrome"));
    }

    #[test]
    fn an_app_stays_recent_for_ten_minutes_after_its_last_sound() {
        let began = Instant::now();
        let mut heard = BTreeMap::new();
        recent(&mut heard, ["Player", "Game"].into_iter(), began);
        recent(&mut heard, ["Game"].into_iter(), began + RECENT / 2);
        assert_eq!(heard.len(), 2);
        recent(&mut heard, std::iter::empty(), began + RECENT);
        assert_eq!(heard.keys().collect::<Vec<_>>(), ["Game"]);
    }

    #[test]
    fn an_app_with_two_sounds_keeps_showing_the_one_it_showed() {
        let shown = "second".to_owned();
        let first = |one: bool, two: bool| {
            let mut sessions = [("first", one), ("second", two)];
            sessions.sort_by_key(|(instance, active)| leads(*active, instance, Some(&shown)));
            sessions[0].0
        };
        assert_eq!(first(false, true), "second");
        assert_eq!(first(false, false), "second");
        assert_eq!(first(true, true), "second");
        assert_eq!(first(true, false), "first");
    }

    #[test]
    fn a_volume_goes_to_the_device_it_names_and_to_no_other() {
        prepare();
        assert!(endpoint(eRender, Some("no such device")).is_err());
    }

    #[test]
    fn the_mixer_can_be_read() {
        prepare();
        let state = Mixer::open().unwrap().state().unwrap();
        assert!(state["apps"].is_array());
        assert!(state["output"]["volume"].as_u64().unwrap() <= 100);
    }
}
