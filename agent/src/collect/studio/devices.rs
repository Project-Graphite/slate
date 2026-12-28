use super::key;
use super::obs::Obs;
use super::store::{Chosen, Duck, Kept, Level, Lowered, Profile, Store};
use crate::collect::audio::{self, percent, scalar, take};
use crate::config::Config;
use crate::hub::Hub;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_EnumeratorName, DEVPKEY_Device_FriendlyName,
};
use windows::Win32::Foundation::{DEVPROPKEY, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, EDataFlow, ERole, IAudioSessionControl2, IAudioSessionManager2,
    IMMDevice, eCapture, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, STGM_READ};
use windows::core::{Interface, Result as Windows};

const HEARD: f32 = 0.035;
const QUIET: Duration = Duration::from_millis(1_500);
const CLOSED_PACE: Duration = Duration::from_secs(2);
const LEASE: Duration = Duration::from_secs(3);
const SPOKEN: Duration = Duration::from_secs(45);
const LONGEST_HOLD: Duration = Duration::from_secs(60);
const CENTRE: u32 = 50;
const DRIFT: u32 = 3;
const MADE_BY_SOFTWARE: [&str; 2] = ["ROOT", "SWD"];

static BALANCES: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());

pub struct Endpoint {
    pub id: String,
    pub name: String,
    pub input: bool,
    software: bool,
    volume: IAudioEndpointVolume,
    meter: IAudioMeterInformation,
}

impl Endpoint {
    fn new(device: &IMMDevice, input: bool) -> Windows<Self> {
        unsafe {
            let about = device.OpenPropertyStore(STGM_READ)?;
            let read = |key: DEVPROPKEY| {
                about
                    .GetValue(&PROPERTYKEY {
                        fmtid: key.fmtid,
                        pid: key.pid,
                    })
                    .map(|value| value.to_string())
            };
            Ok(Self {
                id: take(device.GetId()?),
                name: read(DEVPKEY_Device_FriendlyName)?,
                input,
                software: MADE_BY_SOFTWARE.contains(&read(DEVPKEY_Device_EnumeratorName)?.as_str()),
                volume: device.Activate(CLSCTX_ALL, None)?,
                meter: device.Activate(CLSCTX_ALL, None)?,
            })
        }
    }

    fn level(&self) -> Windows<u32> {
        unsafe { self.volume.GetMasterVolumeLevelScalar().map(percent) }
    }

    fn muted(&self) -> Windows<bool> {
        unsafe { self.volume.GetMute().map(|muted| muted.as_bool()) }
    }

    fn set_level(&self, value: f64) -> Windows<()> {
        unsafe {
            self.volume
                .SetMasterVolumeLevelScalar(scalar(value), std::ptr::null())
        }
    }

    fn set_muted(&self, muted: bool) -> Result<(), String> {
        unsafe { self.volume.SetMute(muted, std::ptr::null()) }.map_err(failed)?;
        if self.muted().map_err(failed)? == muted {
            Ok(())
        } else {
            Err(format!("Windows left {} as it was", self.name))
        }
    }

    fn peak(&self) -> f32 {
        unsafe { self.meter.GetPeakValue() }.unwrap_or_default()
    }

    fn channels(&self) -> Windows<Option<(f32, f32)>> {
        unsafe {
            if self.volume.GetChannelCount()? < 2 {
                return Ok(None);
            }
            Ok(Some((
                self.volume.GetChannelVolumeLevelScalar(0)?,
                self.volume.GetChannelVolumeLevelScalar(1)?,
            )))
        }
    }

    fn lean(&self, position: f64) -> Result<(), String> {
        if self.channels().map_err(failed)?.is_none() {
            return Err(format!(
                "{} does not support left and right balance",
                self.name
            ));
        }
        let loudest = scalar(f64::from(self.level().map_err(failed)?));
        let (left, right) = sides(position);
        unsafe {
            self.volume
                .SetChannelVolumeLevelScalar(0, loudest * left, std::ptr::null())
                .and_then(|()| {
                    self.volume
                        .SetChannelVolumeLevelScalar(1, loudest * right, std::ptr::null())
                })
        }
        .map_err(failed)
    }
}

fn sides(position: f64) -> (f32, f32) {
    let lean = (position.clamp(0., 100.) - 50.) / 50.;
    ((1. - lean.max(0.)) as f32, (1. + lean.min(0.)) as f32)
}

fn position(left: f32, right: f32) -> u32 {
    let loudest = left.max(right);
    if loudest <= 0. {
        return CENTRE;
    }
    (50. + 50. * (right - left) / loudest).round() as u32
}

fn leaning(
    channels: Option<(f32, f32)>,
    id: &str,
    balances: &mut BTreeMap<String, u32>,
) -> Option<u32> {
    let (left, right) = channels?;
    let now = position(left, right);
    let known = balances.entry(id.to_owned()).or_insert(now);
    if left.max(right) > 0. && now.abs_diff(*known) > DRIFT {
        *known = now;
    }
    Some(*known)
}

fn failed(error: windows::core::Error) -> String {
    error.message()
}

pub fn endpoints(flow: EDataFlow) -> Windows<Vec<Endpoint>> {
    audio::endpoints(flow)?
        .iter()
        .map(|device| Endpoint::new(device, flow == eCapture))
        .collect()
}

fn all() -> Result<Vec<Endpoint>, String> {
    let mut found = endpoints(eRender).map_err(failed)?;
    found.extend(endpoints(eCapture).map_err(failed)?);
    Ok(found)
}

pub fn default_id(flow: EDataFlow, role: ERole) -> Option<String> {
    unsafe {
        let device = audio::enumerator()
            .ok()?
            .GetDefaultAudioEndpoint(flow, role)
            .ok()?;
        Some(take(device.GetId().ok()?))
    }
}

fn found(id: &str) -> Result<Endpoint, String> {
    let wanted = if id.is_empty() {
        default_id(eCapture, eConsole).ok_or("There is no microphone")?
    } else {
        id.to_owned()
    };
    all()?
        .into_iter()
        .find(|endpoint| endpoint.id == wanted)
        .ok_or_else(|| "That device is no longer available".to_owned())
}

fn is_heard(name: &str, software: bool, microphones: &[String]) -> bool {
    !(software && microphones.iter().any(|microphone| microphone == name))
}

fn heard() -> Result<Vec<Endpoint>, String> {
    let microphones = endpoints(eCapture)
        .map_err(failed)?
        .into_iter()
        .map(|microphone| microphone.name)
        .collect::<Vec<_>>();
    let mut outputs = endpoints(eRender).map_err(failed)?;
    outputs.retain(|output| is_heard(&output.name, output.software, &microphones));
    Ok(outputs)
}

pub fn mute_outputs(store: &Store, wanted: Option<bool>) -> Result<bool, String> {
    let usual = found(&default_id(eRender, eConsole).ok_or("There is no speaker")?)?;
    let muted = match wanted {
        Some(muted) => muted,
        None => !usual.muted().map_err(failed)?,
    };
    if muted {
        silence(store, &heard()?)?;
    } else {
        usual.set_muted(false)?;
        let silenced = store.read(|kept| kept.silenced.clone());
        for output in endpoints(eRender).map_err(failed)? {
            if silenced.contains(&output.id) {
                output.set_muted(false)?;
                store.update(|kept| {
                    kept.silenced.remove(&output.id);
                })?;
            }
        }
    }
    Ok(muted)
}

fn silence(store: &Store, devices: &[Endpoint]) -> Result<(), String> {
    if devices.is_empty() {
        return Err("There is no device to mute".to_owned());
    }
    let mut refused = Vec::new();
    let mut silenced = Vec::new();
    for device in devices {
        let was = device.muted();
        match device.set_muted(true) {
            Ok(()) if was.is_ok_and(|was| !was) => {
                silenced.push(device.id.clone());
            }
            Ok(()) => {}
            Err(_) => refused.push(device.name.clone()),
        }
    }
    store.update(|kept| kept.silenced.extend(silenced))?;
    if refused.is_empty() {
        Ok(())
    } else {
        Err(format!("Not muted: {}", refused.join(", ")))
    }
}

fn described(flow: EDataFlow) -> Windows<Vec<Value>> {
    let usual = default_id(flow, eConsole);
    let calls = default_id(flow, eCommunications);
    let mut balances = BALANCES.lock().unwrap();
    endpoints(flow)?
        .iter()
        .map(|device| {
            Ok(json!({
                "id": device.id,
                "name": device.name,
                "volume": device.level()?,
                "muted": device.muted()?,
                "balance": leaning(device.channels()?, &device.id, &mut balances),
                "default": usual.as_ref() == Some(&device.id),
                "calls": calls.as_ref() == Some(&device.id),
            }))
        })
        .collect()
}

fn recording() -> Windows<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for device in audio::endpoints(eCapture)? {
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for index in 0..sessions.GetCount()? {
                let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
                if session.GetState()? == AudioSessionStateActive
                    && session.IsSystemSoundsSession() != S_OK
                    && let Some(path) =
                        audio::process_path(session.GetProcessId().unwrap_or_default())
                {
                    names.insert(crate::apps::title(&path));
                }
            }
        }
    }
    Ok(names)
}

struct Hold {
    device: String,
    was_muted: bool,
    began: Instant,
    until: Instant,
}

pub struct Devices {
    pub store: Arc<Store>,
    obs: Arc<Obs>,
    hold: Arc<Mutex<Option<Hold>>>,
}

fn at(profiles: &[Profile], name: &str) -> Option<usize> {
    crate::collect::named(profiles.iter().map(|profile| profile.name.as_str()), name)
}

impl Devices {
    pub fn new(store: Arc<Store>, obs: Arc<Obs>) -> Self {
        Self {
            store,
            obs,
            hold: Arc::default(),
        }
    }

    pub fn state(&self) -> Windows<Value> {
        let (profiles, duck, silenced) = self.store.read(|kept| {
            (
                kept.profiles
                    .iter()
                    .map(|profile| profile.name.clone())
                    .collect::<Vec<_>>(),
                kept.duck.clone(),
                kept.silenced.len(),
            )
        });
        Ok(json!({
            "outputs": described(eRender)?,
            "inputs": described(eCapture)?,
            "silenced": silenced,
            "profiles": profiles,
            "duck": duck,
        }))
    }

    pub fn run(&self, hub: &Hub) -> ! {
        audio::prepare();
        hub.collect("devices", Duration::from_millis(700), || {
            self.state()
                .inspect_err(|error| crate::log::write(&format!("devices: {}", error.message())))
                .ok()
        })
    }

    pub fn run_peaks(hub: &Hub) -> ! {
        audio::prepare();
        loop {
            hub.wait_watched("devicepeaks");
            let Ok(devices) = all() else {
                hub.rest("devicepeaks", Duration::from_secs(2));
                continue;
            };
            for _ in 0..30 {
                if !hub.watched("devicepeaks") {
                    break;
                }
                let levels = devices
                    .iter()
                    .map(|device| (device.id.clone(), percent(device.peak()).into()))
                    .collect::<Map<_, _>>();
                hub.publish("devicepeaks", &levels.into());
                hub.rest("devicepeaks", Duration::from_millis(100));
            }
        }
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        audio::prepare();
        let action = message["act"].as_str().unwrap_or_default();
        let id = message["id"].as_str().unwrap_or_default();
        let number = || {
            message["value"]
                .as_f64()
                .ok_or_else(|| format!("{action} needs a value"))
        };
        let name = || {
            message["name"]
                .as_str()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .ok_or("Give the profile a name")
        };
        match action {
            "device.keys" => self.keys(),
            "device.volume" => {
                let device = found(id)?;
                let level = number()?;
                device.set_level(level).map_err(failed)?;
                let balance = BALANCES.lock().unwrap().get(&device.id).copied();
                if let Some(balance) = balance.filter(|balance| *balance != CENTRE && level > 0.) {
                    device.lean(balance.into())?;
                }
                Ok(Value::Null)
            }
            "device.balance.volume" => {
                let device = found(id)?;
                let balance = number()?.clamp(0., 100.);
                device.lean(balance)?;
                BALANCES
                    .lock()
                    .unwrap()
                    .insert(device.id, balance.round() as u32);
                Ok(Value::Null)
            }
            "device.mute" => {
                let device = found(id)?;
                let muted = match message["value"].as_bool() {
                    Some(muted) => muted,
                    None => !device.muted().map_err(failed)?,
                };
                device.set_muted(muted)?;
                self.store.update(|kept| {
                    kept.silenced.remove(&device.id);
                })?;
                Ok(format!("{} is {}", device.name, if muted { "muted" } else { "on" }).into())
            }
            "device.default" => {
                let device = found(id)?;
                let calls = message["calls"] == true;
                let roles: &[ERole] = if calls {
                    &[eCommunications]
                } else {
                    &[eConsole, eMultimedia]
                };
                audio::set_default(&device.id, roles).map_err(failed)?;
                let flow = if device.input { eCapture } else { eRender };
                if default_id(flow, roles[0]).as_ref() != Some(&device.id) {
                    return Err("Windows could not switch audio devices".to_owned());
                }
                Ok(format!(
                    "{} is now the {}{}",
                    device.name,
                    if calls { "device for calls" } else { "default" },
                    if device.input { " microphone" } else { "" },
                )
                .into())
            }
            "device.panic" => {
                self.drop_hold();
                silence(&self.store, &all()?)?;
                Ok("Every speaker and microphone is muted".into())
            }
            "device.dark" => self.dark(),
            "device.restore" => self.restore(),
            "device.talk" => self.talk(id, message["held"] == true),
            "device.profile" => self.apply(name()?),
            "device.profile-save" => self.save(name()?),
            "device.profile-delete" => {
                let name = name()?;
                let mut found = false;
                self.store.update(|kept| {
                    if let Some(at) = at(&kept.profiles, name) {
                        kept.profiles.remove(at);
                        found = true;
                    }
                })?;
                if !found {
                    return Err(format!("There is no profile called {name}"));
                }
                Ok(format!("{name} is deleted").into())
            }
            "device.duck" => self.duck(message),
            "device.hush" => {
                self.store
                    .hush((message["on"] == true).then(|| Instant::now() + SPOKEN));
                Ok(Value::Null)
            }
            other => Err(format!("unknown device action {other}")),
        }
    }

    fn keys(&self) -> Result<Value, String> {
        let profiles = self.store.read(|kept| {
            kept.profiles
                .iter()
                .map(|profile| key("device.profile", json!({"name": profile.name})))
                .collect::<Vec<_>>()
        });
        let devices = all()?.into_iter().flat_map(|device| {
            let with = json!({"id": device.id, "name": device.name});
            [
                key("device.mute", with.clone()),
                key("device.default", with),
            ]
        });
        Ok(profiles.into_iter().chain(devices).collect())
    }

    fn dark(&self) -> Result<Value, String> {
        self.drop_hold();
        let microphones = silence(&self.store, &endpoints(eCapture).map_err(failed)?);
        let camera = self.obs.stop_camera();
        match (microphones, camera) {
            (Ok(()), Ok(camera)) => Ok(format!("Microphones muted. {camera}").into()),
            (Ok(()), Err(why)) => Err(format!("Microphones muted. Camera not turned off: {why}")),
            (Err(why), Ok(camera)) => Err(format!("{why}. {camera}")),
            (Err(why), Err(camera)) => Err(format!("{why}. Camera not turned off: {camera}")),
        }
    }

    fn restore(&self) -> Result<Value, String> {
        let wanted = self.store.read(|kept| kept.silenced.clone());
        if wanted.is_empty() {
            return Err("No devices left for Slate to unmute".to_owned());
        }
        let mut opened = 0;
        for device in all()? {
            if wanted.contains(&device.id) {
                device.set_muted(false)?;
                self.store.update(|kept| {
                    kept.silenced.remove(&device.id);
                })?;
                opened += 1;
            }
        }
        self.store.update(|kept| kept.silenced.clear())?;
        match opened {
            0 => Err("Those devices are no longer available".to_owned()),
            1 => Ok("1 device is on again".into()),
            more => Ok(format!("{more} devices are on again").into()),
        }
    }

    pub fn let_go(&self) {
        if let Some(hold) = self.hold.lock().unwrap().take()
            && let Err(why) = release(&hold)
        {
            crate::log::write(&format!("talk: {why}"));
        }
    }

    fn drop_hold(&self) {
        self.hold.lock().unwrap().take();
    }

    fn talk(&self, id: &str, held: bool) -> Result<Value, String> {
        let mut hold = self.hold.lock().unwrap();
        if !held {
            if let Some(hold) = hold.take() {
                release(&hold)?;
            }
            return Ok(Value::Null);
        }
        let device = found(id)?;
        if let Some(hold) = hold.as_mut()
            && hold.device == device.id
        {
            hold.until = Instant::now() + LEASE;
            return Ok(Value::Null);
        }
        if let Some(other) = hold.take() {
            release(&other)?;
        }
        let was_muted = device.muted().map_err(failed)?;
        device.set_muted(false)?;
        let began = Instant::now();
        *hold = Some(Hold {
            device: device.id,
            was_muted,
            began,
            until: began + LEASE,
        });
        let shared = self.hold.clone();
        std::thread::spawn(move || {
            audio::prepare();
            loop {
                std::thread::sleep(Duration::from_millis(200));
                let mut hold = shared.lock().unwrap();
                let Some(current) = hold.as_ref().filter(|hold| hold.began == began) else {
                    return;
                };
                if lapsed(current.began, current.until, Instant::now()) {
                    if let Err(why) = release(current) {
                        crate::log::write(&why);
                    }
                    *hold = None;
                    return;
                }
            }
        });
        Ok(Value::Null)
    }

    fn capture(&self, name: &str) -> Result<Profile, String> {
        let devices = all()?
            .iter()
            .map(|device| {
                Ok(Level {
                    id: device.id.clone(),
                    name: device.name.clone(),
                    volume: device.level()?,
                    muted: device.muted()?,
                })
            })
            .collect::<Windows<Vec<_>>>()
            .map_err(failed)?;
        let defaults = [eRender, eCapture]
            .into_iter()
            .flat_map(|flow| [eConsole, eCommunications].map(|role| (flow, role)))
            .filter_map(|(flow, role)| {
                let id = default_id(flow, role)?;
                let name = devices.iter().find(|device| device.id == id)?.name.clone();
                Some(Chosen {
                    role: role.0,
                    id,
                    name,
                })
            })
            .collect();
        let mut apps = BTreeMap::new();
        for session in audio::all_sessions().map_err(failed)? {
            let volume = session.level().map_err(failed)?;
            let muted = unsafe { session.volume.GetMute() }.map_err(failed)?;
            apps.entry(session.name.clone()).or_insert(Level {
                id: String::new(),
                name: session.name,
                volume,
                muted: muted.as_bool(),
            });
        }
        Ok(Profile {
            name: name.to_owned(),
            devices,
            defaults,
            apps: apps.into_values().collect(),
        })
    }

    fn save(&self, name: &str) -> Result<Value, String> {
        let profile = self.capture(name)?;
        self.store.update(|kept| match at(&kept.profiles, name) {
            Some(at) => kept.profiles[at] = profile,
            None => kept.profiles.push(profile),
        })?;
        Ok(format!("{name} is saved").into())
    }

    fn apply(&self, name: &str) -> Result<Value, String> {
        let profile = self
            .store
            .read(|kept| at(&kept.profiles, name).map(|at| kept.profiles[at].clone()))
            .ok_or_else(|| format!("There is no profile called {name}"))?;
        let devices = all()?;
        let mut missed = Vec::new();
        for wanted in &profile.devices {
            match devices.iter().find(|device| device.id == wanted.id) {
                Some(device) => {
                    if device.set_level(wanted.volume.into()).is_err()
                        || device.set_muted(wanted.muted).is_err()
                    {
                        missed.push(format!("{} refused", wanted.name));
                    }
                }
                None => missed.push(format!("{} is not connected", wanted.name)),
            }
        }
        for chosen in &profile.defaults {
            let role = ERole(chosen.role);
            let roles: &[ERole] = if role == eConsole {
                &[eConsole, eMultimedia]
            } else {
                &[eCommunications]
            };
            if devices.iter().any(|device| device.id == chosen.id)
                && audio::set_default(&chosen.id, roles).is_err()
            {
                missed.push(format!("{} could not be the default", chosen.name));
            }
        }
        let running = audio::all_sessions()
            .map_err(failed)?
            .into_iter()
            .map(|session| session.name)
            .collect::<BTreeSet<_>>();
        for app in &profile.apps {
            if !running.contains(&app.name) {
                missed.push(format!("{} is not running", app.name));
                continue;
            }
            let set = audio::each_session(&app.name, |volume| unsafe {
                volume.SetMasterVolume(scalar(app.volume.into()), std::ptr::null())?;
                volume.SetMute(app.muted, std::ptr::null())
            });
            if set.is_err() {
                missed.push(format!("{} refused", app.name));
            }
        }
        missed.sort();
        missed.dedup();
        if missed.is_empty() {
            Ok(format!("{name} is applied").into())
        } else {
            Err(format!("{name} is applied, except: {}", missed.join(", ")))
        }
    }

    fn duck(&self, message: &Value) -> Result<Value, String> {
        self.store.update(|kept| change(&mut kept.duck, message))?;
        let duck = self.store.read(|kept| kept.duck.clone());
        Ok(if duck.on {
            format!("App volume drops to {}% while you talk", duck.percent)
        } else {
            "Ducking is off".to_owned()
        }
        .into())
    }

    pub fn run_ducking(&self, config: &Config) -> ! {
        audio::prepare();
        let mut heard = None::<Instant>;
        let mut closed_only = false;
        let mut looked = Instant::now();
        loop {
            if self.store.read(|kept| kept.lowered.is_empty()) {
                config.wait_allowed("outputs");
            }
            self.store.wait_for_work();
            let on = config.allows("outputs") && self.store.read(|kept| kept.duck.on);
            if on
                && endpoints(eCapture).is_ok_and(|microphones| {
                    microphones.iter().any(|microphone| {
                        microphone.muted().is_ok_and(|muted| !muted) && microphone.peak() > HEARD
                    })
                })
            {
                heard = Some(Instant::now());
            }
            let hushed = self.store.read(Kept::hushes);
            let talking = hushed || on && heard.is_some_and(|heard| heard.elapsed() < QUIET);
            if talking || !closed_only || looked.elapsed() >= CLOSED_PACE {
                looked = Instant::now();
                match self.follow(talking) {
                    Ok(waiting) => closed_only = waiting,
                    Err(why) => crate::log::write(&format!("ducking: {why}")),
                }
            }
            std::thread::sleep(if on || hushed {
                Duration::from_millis(200)
            } else {
                CLOSED_PACE
            });
        }
    }

    fn follow(&self, talking: bool) -> Result<bool, String> {
        let (duck, before) = self
            .store
            .read(|kept| (kept.duck.clone(), kept.lowered.clone()));
        if !talking && before.is_empty() {
            return Ok(false);
        }
        let sessions = audio::all_sessions().map_err(failed)?;
        let now = sessions
            .iter()
            .map(|session| {
                let volume = unsafe { session.volume.GetMasterVolume() }.map_err(failed)?;
                Ok((
                    session.instance.clone(),
                    session.name.clone(),
                    percent(volume),
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let talkers = if talking {
            recording().map_err(failed)?
        } else {
            BTreeSet::new()
        };
        let (after, changes) = if talking {
            lower(&before, &now, &duck, &talkers)
        } else {
            let closed = before
                .iter()
                .filter(|one| now.iter().all(|(_, name, _)| *name != one.name))
                .cloned()
                .collect();
            (closed, raise(&before, &now))
        };
        if talking && after != before {
            self.store.update(|kept| kept.lowered = after.clone())?;
        }
        for (instance, volume) in changes {
            for session in sessions
                .iter()
                .filter(|session| session.instance == instance)
            {
                unsafe {
                    session
                        .volume
                        .SetMasterVolume(scalar(volume.into()), std::ptr::null())
                }
                .map_err(failed)?;
            }
        }
        let closed_only = !talking && !after.is_empty();
        if !talking && after != before {
            self.store.update(|kept| kept.lowered = after)?;
        }
        Ok(closed_only)
    }
}

fn release(hold: &Hold) -> Result<(), String> {
    found(&hold.device)?.set_muted(hold.was_muted)
}

fn lapsed(began: Instant, until: Instant, now: Instant) -> bool {
    now >= until || now - began >= LONGEST_HOLD
}

fn change(duck: &mut Duck, message: &Value) {
    if ["on", "percent", "app", "every"]
        .iter()
        .all(|key| message[*key].is_null())
    {
        duck.on = !duck.on;
    }
    if let Some(on) = message["on"].as_bool() {
        duck.on = on;
    }
    if let Some(percent) = message["percent"].as_u64() {
        duck.percent = percent.min(100) as u32;
    }
    if let Some(app) = message["app"].as_str() {
        match duck.apps.iter().position(|known| known == app) {
            Some(at) => {
                duck.apps.remove(at);
            }
            None => duck.apps.push(app.to_owned()),
        }
    }
    if message["every"] == true {
        duck.apps.clear();
    }
}

type Changes = Vec<(String, u32)>;

fn lower(
    before: &[Lowered],
    now: &[(String, String, u32)],
    duck: &Duck,
    talkers: &BTreeSet<String>,
) -> (Vec<Lowered>, Changes) {
    let mut after = before.to_vec();
    let mut changes = Changes::new();
    for (instance, name, volume) in now {
        if let Some(back) = after
            .iter_mut()
            .find(|one| returned(one, name, *volume, now))
        {
            back.instance = instance.clone();
            continue;
        }
        let wanted = duck.apps.is_empty() || duck.apps.contains(name);
        if !wanted || talkers.contains(name) || after.iter().any(|one| one.instance == *instance) {
            continue;
        }
        let lowered = (volume * duck.percent + 50) / 100;
        if lowered < *volume {
            after.push(Lowered {
                instance: instance.clone(),
                name: name.clone(),
                before: *volume,
                after: lowered,
            });
            changes.push((instance.clone(), lowered));
        }
    }
    (after, changes)
}

fn returned(one: &Lowered, name: &str, volume: u32, now: &[(String, String, u32)]) -> bool {
    one.name == name
        && one.after.abs_diff(volume) <= 1
        && now.iter().all(|(live, ..)| *live != one.instance)
}

fn raise(lowered: &[Lowered], now: &[(String, String, u32)]) -> Changes {
    now.iter()
        .filter_map(|(instance, name, volume)| {
            lowered
                .iter()
                .find(|one| {
                    one.instance == *instance && one.after.abs_diff(*volume) <= 1
                        || returned(one, name, *volume, now)
                })
                .map(|one| (instance.clone(), one.before))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(name: &str, volume: u32) -> (String, String, u32) {
        (format!("id-{name}"), name.to_owned(), volume)
    }

    #[test]
    fn muting_the_pc_reaches_every_output_but_one_that_is_a_microphone_for_others() {
        let microphones = ["Sonar - Microphone", "Headset (Hands-Free)"].map(str::to_owned);
        assert!(!is_heard("Sonar - Microphone", true, &microphones));
        assert!(is_heard("Sonar - Media", true, &microphones));
        assert!(is_heard("Headset (Hands-Free)", false, &microphones));
        assert!(is_heard("Speakers", false, &microphones));
    }

    #[test]
    fn a_profile_is_deleted_by_its_name_in_any_case_and_only_if_it_is_there() {
        let folder = std::env::temp_dir().join(format!("slate-profile-{}", std::process::id()));
        let config = Arc::new(Config::at(folder.clone()).unwrap());
        let devices = Devices::new(
            Arc::new(Store::open(config.folder())),
            Arc::new(Obs::new(config.clone())),
        );
        devices
            .store
            .update(|kept| {
                kept.profiles.push(Profile {
                    name: "Gaming".to_owned(),
                    ..Profile::default()
                });
                kept.silenced.insert("desk".to_owned());
            })
            .unwrap();
        assert!(Store::open(config.folder()).read(|kept| kept.silenced.contains("desk")));
        let delete = json!({"act": "device.profile-delete", "name": "gaming"});
        assert_eq!(devices.act(&delete).unwrap(), "gaming is deleted");
        assert_eq!(
            devices.act(&delete).unwrap_err(),
            "There is no profile called gaming"
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn ducking_lowers_the_others_once_and_puts_back_only_what_nobody_touched() {
        let duck = Duck {
            on: true,
            percent: 30,
            apps: Vec::new(),
        };
        let talkers = BTreeSet::from(["Call".to_owned()]);
        let now = [
            session("Call", 80),
            session("Player", 50),
            session("Game", 100),
            session("Silent", 0),
        ];
        let (lowered, changes) = lower(&[], &now, &duck, &talkers);
        assert_eq!(changes, [("id-Player".into(), 15), ("id-Game".into(), 30)]);
        let now = [session("Player", 15), session("Game", 70)];
        assert!(lower(&lowered, &now, &duck, &talkers).1.is_empty());
        assert_eq!(raise(&lowered, &now), [("id-Player".into(), 50)]);
    }

    #[test]
    fn the_balance_stays_while_the_volume_moves() {
        let mut kept = BTreeMap::new();
        let mut read = |left, right| leaning(Some((left, right)), "desk", &mut kept);
        assert_eq!(read(0.3, 0.6), Some(75));
        assert_eq!(read(0.155, 0.3), Some(75));
        assert_eq!(read(0., 0.), Some(75));
        assert_eq!(read(0.6, 0.6), Some(50));
        assert_eq!(read(0., 0.), Some(50));
        assert_eq!(leaning(None, "desk", &mut kept), None);
    }

    #[test]
    fn a_lowered_app_that_someone_moved_never_jumps_back() {
        let mut kept = Kept {
            lowered: lower(
                &[],
                &[session("Game", 80), session("Player", 80)],
                &Duck::default(),
                &BTreeSet::new(),
            )
            .0,
            ..Kept::default()
        };
        kept.moved("Game");
        for volume in [20, 24, 25, 60] {
            assert_eq!(kept.usual("id-Game", volume), volume);
        }
        assert!(raise(&kept.lowered, &[session("Game", 24)]).is_empty());
        assert_eq!(kept.usual("id-Player", 24), 80);
    }

    #[test]
    fn a_lowered_app_still_reads_as_loud_as_it_was_until_someone_moves_it() {
        let kept = Kept {
            lowered: lower(
                &[],
                &[session("Game", 100)],
                &Duck::default(),
                &BTreeSet::new(),
            )
            .0,
            ..Kept::default()
        };
        assert_eq!(kept.usual("id-Game", 100), 100);
        assert_eq!(kept.usual("id-Game", 30), 100);
        assert_eq!(kept.usual("id-Game", 60), 60);
        assert_eq!(kept.usual("id-Player", 30), 30);
    }

    #[test]
    fn an_app_that_closed_while_lowered_gets_its_volume_when_it_is_back() {
        let duck = Duck {
            on: true,
            percent: 30,
            apps: Vec::new(),
        };
        let talkers = BTreeSet::new();
        let (lowered, _) = lower(&[], &[session("Game", 100)], &duck, &talkers);
        let back = [("new".to_owned(), "Game".to_owned(), 30)];
        assert_eq!(raise(&lowered, &back), [("new".into(), 100)]);
        let (still, changes) = lower(&lowered, &back, &duck, &talkers);
        assert!(changes.is_empty());
        assert_eq!(raise(&still, &back), [("new".into(), 100)]);
    }

    #[test]
    fn only_chosen_apps_are_lowered_and_choosing_again_takes_one_out() {
        let mut duck = Duck::default();
        change(
            &mut duck,
            &json!({"on": true, "app": "Game", "percent": 250}),
        );
        assert_eq!((duck.on, duck.percent), (true, 100));
        duck.percent = 50;
        let now = [session("Player", 40), session("Game", 40)];
        assert_eq!(
            lower(&[], &now, &duck, &BTreeSet::new()).1,
            [("id-Game".into(), 20)]
        );
        change(&mut duck, &json!({"app": "Game"}));
        assert!(duck.apps.is_empty());
    }

    #[test]
    fn balance_quietens_one_side_and_is_read_back() {
        assert_eq!(sides(50.), (1., 1.));
        assert_eq!(sides(100.), (0., 1.));
        assert_eq!(sides(25.), (1., 0.5));
        assert_eq!(position(0.8, 0.4), 25);
        assert_eq!(position(0.4, 0.8), 75);
        assert_eq!(position(0., 0.), 50);
    }

    #[test]
    fn a_hold_ends_when_the_tablet_goes_quiet_or_after_a_minute() {
        let began = Instant::now();
        assert!(!lapsed(
            began,
            began + LEASE,
            began + Duration::from_secs(1)
        ));
        assert!(lapsed(began, began + LEASE, began + LEASE));
        let late = began + LONGEST_HOLD;
        assert!(lapsed(began, late + LEASE, late));
    }

    #[test]
    fn the_devices_can_be_read() {
        audio::prepare();
        for device in described(eRender).unwrap() {
            assert!(device["volume"].as_u64().unwrap() <= 100);
        }
    }
}
