use super::audio::{endpoints, enumerator};
use super::listener::{base, listener};
use crate::hub::Hub;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
use windows::Win32::Foundation::{PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Vtbl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, AudioSessionDisconnectReason, AudioSessionState, DEVICE_STATE,
    EDataFlow, ERole, IAudioSessionControl, IAudioSessionEvents, IAudioSessionEvents_Vtbl,
    IAudioSessionManager2, IAudioSessionNotification, IAudioSessionNotification_Vtbl,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Vtbl, eRender,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::{BOOL, GUID, HRESULT, PCWSTR, Result};

static HUB: OnceLock<Arc<Hub>> = OnceLock::new();
static ROUND: AtomicU32 = AtomicU32::new(0);
static STATES: AtomicU32 = AtomicU32::new(0);

static DEVICES: &IMMNotificationClient_Vtbl = &IMMNotificationClient_Vtbl {
    base__: base::<IMMNotificationClient>(),
    OnDeviceStateChanged: device_state,
    OnDeviceAdded: device,
    OnDeviceRemoved: device,
    OnDefaultDeviceChanged: default_device,
    OnPropertyValueChanged: property,
};

static STARTED: &IAudioSessionNotification_Vtbl = &IAudioSessionNotification_Vtbl {
    base__: base::<IAudioSessionNotification>(),
    OnSessionCreated: created,
};

static LEVEL: &IAudioEndpointVolumeCallback_Vtbl = &IAudioEndpointVolumeCallback_Vtbl {
    base__: base::<IAudioEndpointVolumeCallback>(),
    OnNotify: level,
};

static SESSION: &IAudioSessionEvents_Vtbl = &IAudioSessionEvents_Vtbl {
    base__: base::<IAudioSessionEvents>(),
    OnDisplayNameChanged: words,
    OnIconPathChanged: words,
    OnSimpleVolumeChanged: volume,
    OnChannelVolumeChanged: channels,
    OnGroupingParamChanged: grouping,
    OnStateChanged: state,
    OnSessionDisconnected: gone,
};

pub fn tell(hub: Arc<Hub>) {
    let _ = HUB.set(hub);
}

pub fn round() -> u32 {
    ROUND.load(Relaxed)
}

pub fn states() -> u32 {
    STATES.load(Relaxed)
}

fn moved() -> HRESULT {
    if let Some(hub) = HUB.get() {
        hub.poke("audio");
    }
    S_OK
}

fn renewed() -> HRESULT {
    ROUND.fetch_add(1, Relaxed);
    moved()
}

unsafe extern "system" fn device_state(_: *mut c_void, _: PCWSTR, _: DEVICE_STATE) -> HRESULT {
    renewed()
}

unsafe extern "system" fn device(_: *mut c_void, _: PCWSTR) -> HRESULT {
    renewed()
}

unsafe extern "system" fn default_device(
    _: *mut c_void,
    _: EDataFlow,
    _: ERole,
    _: PCWSTR,
) -> HRESULT {
    renewed()
}

unsafe extern "system" fn property(_: *mut c_void, _: PCWSTR, key: PROPERTYKEY) -> HRESULT {
    let name = DEVPKEY_Device_FriendlyName;
    if (key.fmtid, key.pid) == (name.fmtid, name.pid) {
        renewed()
    } else {
        S_OK
    }
}

unsafe extern "system" fn created(_: *mut c_void, _: *mut c_void) -> HRESULT {
    renewed()
}

unsafe extern "system" fn level(_: *mut c_void, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> HRESULT {
    moved()
}

unsafe extern "system" fn words(_: *mut c_void, _: PCWSTR, _: *const GUID) -> HRESULT {
    S_OK
}

unsafe extern "system" fn volume(_: *mut c_void, _: f32, _: BOOL, _: *const GUID) -> HRESULT {
    moved()
}

unsafe extern "system" fn channels(
    _: *mut c_void,
    _: u32,
    _: *const f32,
    _: u32,
    _: *const GUID,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn grouping(_: *mut c_void, _: *const GUID, _: *const GUID) -> HRESULT {
    S_OK
}

unsafe extern "system" fn state(_: *mut c_void, _: AudioSessionState) -> HRESULT {
    STATES.fetch_add(1, Relaxed);
    moved()
}

unsafe extern "system" fn gone(_: *mut c_void, _: AudioSessionDisconnectReason) -> HRESULT {
    renewed()
}

pub struct SoundEvents {
    devices: IMMDeviceEnumerator,
    managers: Vec<IAudioSessionManager2>,
}

impl SoundEvents {
    pub fn open() -> Result<Self> {
        let devices = enumerator()?;
        unsafe {
            devices
                .RegisterEndpointNotificationCallback(&listener::<IMMNotificationClient>(&DEVICES))
        }?;
        let mut events = Self {
            devices,
            managers: Vec::new(),
        };
        for device in endpoints(eRender)? {
            let manager: IAudioSessionManager2 = unsafe { device.Activate(CLSCTX_ALL, None) }?;
            unsafe {
                manager
                    .RegisterSessionNotification(&listener::<IAudioSessionNotification>(&STARTED))
            }?;
            events.managers.push(manager);
        }
        Ok(events)
    }

    pub fn managers(&self) -> &[IAudioSessionManager2] {
        &self.managers
    }
}

impl Drop for SoundEvents {
    fn drop(&mut self) {
        unsafe {
            for manager in &self.managers {
                let _ = manager.UnregisterSessionNotification(
                    &listener::<IAudioSessionNotification>(&STARTED),
                );
            }
            let _ = self
                .devices
                .UnregisterEndpointNotificationCallback(&listener::<IMMNotificationClient>(
                    &DEVICES,
                ));
        }
    }
}

pub struct FollowedSession(IAudioSessionControl);

impl FollowedSession {
    pub fn follow(session: IAudioSessionControl) -> Result<Self> {
        unsafe {
            session.RegisterAudioSessionNotification(&listener::<IAudioSessionEvents>(&SESSION))
        }?;
        Ok(Self(session))
    }

    pub fn state(&self) -> Result<AudioSessionState> {
        unsafe { self.0.GetState() }
    }
}

impl Drop for FollowedSession {
    fn drop(&mut self) {
        let _ = unsafe {
            self.0
                .UnregisterAudioSessionNotification(&listener::<IAudioSessionEvents>(&SESSION))
        };
    }
}

pub struct FollowedVolume(IAudioEndpointVolume);

impl FollowedVolume {
    pub fn follow(volume: IAudioEndpointVolume) -> Result<Self> {
        unsafe {
            volume.RegisterControlChangeNotify(&listener::<IAudioEndpointVolumeCallback>(&LEVEL))
        }?;
        Ok(Self(volume))
    }

    pub fn read(&self) -> Result<(f32, bool)> {
        unsafe {
            Ok((
                self.0.GetMasterVolumeLevelScalar()?,
                self.0.GetMute()?.as_bool(),
            ))
        }
    }
}

impl Drop for FollowedVolume {
    fn drop(&mut self) {
        let _ = unsafe {
            self.0
                .UnregisterControlChangeNotify(&listener::<IAudioEndpointVolumeCallback>(&LEVEL))
        };
    }
}
