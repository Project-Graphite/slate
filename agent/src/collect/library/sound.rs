use crate::actions::Actions;
use crate::collect::audio;
use crate::config::Config;
use crate::mods::Health;
use crate::registry::{Pipe, Registry};
use crate::services::{Account, Ask, Field, Service};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, EDataFlow,
    IAudioCaptureClient, IAudioClient, IAudioRenderClient, IMMDevice, WAVE_FORMAT_PCM,
    WAVEFORMATEX, eRender,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::HSTRING;

const RATE: u32 = 48_000;
const CHECK: Duration = Duration::from_secs(1);
const QUIET_LIMIT: Duration = Duration::from_secs(10);
const PLAYING_AHEAD: u32 = RATE / 25;

static HUSHED: Mutex<Vec<String>> = Mutex::new(Vec::new());

const fn bytes_of(milliseconds: u32, channels: u16) -> usize {
    (RATE / 1000 * milliseconds) as usize * channels as usize * 2
}

pub static SERVICE: Service = Service {
    id: "tabletsound",
    name: "Device sound",
    about: "Hear this PC on a device, or use a device as a microphone",
    group: "Media",
    help: "Windows has no virtual microphone of its own. To use a device as a microphone, install a virtual audio cable, choose its input here, then choose its output as the microphone in your apps.",
    page: "",
    many: false,
    fields: &[
        Field {
            key: "listen",
            title: "Let devices hear this PC",
            ask: Ask::Switch,
            needed: false,
        },
        Field {
            key: "from",
            title: "Sound a device hears",
            ask: Ask::Pick(sources),
            needed: false,
        },
        Field {
            key: "into",
            title: "Play a device microphone into",
            ask: Ask::Pick(targets),
            needed: false,
        },
    ],
    topics: &[],
    check,
};

fn outputs() -> Vec<(String, String)> {
    audio::prepare();
    audio::devices(eRender)
        .unwrap_or_default()
        .iter()
        .filter_map(|device| {
            Some((
                device["id"].as_str()?.to_owned(),
                device["name"].as_str()?.to_owned(),
            ))
        })
        .collect()
}

fn sources() -> Vec<(String, String)> {
    let mut choices = vec![(String::new(), "Whatever Windows plays to".to_owned())];
    choices.extend(outputs());
    choices
}

fn targets() -> Vec<(String, String)> {
    let mut choices = vec![(String::new(), "Nothing, the microphone is off".to_owned())];
    choices.extend(outputs());
    choices
}

fn check(account: &Account) -> Result<String, String> {
    let into = account.text("into");
    let microphone = match outputs().into_iter().find(|(id, _)| id == into) {
        Some((_, name)) => format!("the microphone plays into {name}"),
        None if into.is_empty() => "the microphone is off".to_owned(),
        None => return Err("The device for the microphone is not connected".to_owned()),
    };
    let listening = if account.on("listen") {
        "Devices may hear this PC"
    } else {
        "Devices may not hear this PC"
    };
    Ok(format!("{listening} and {microphone}"))
}

pub fn health(actions: &Actions) -> Health {
    let config = actions.config();
    if may_listen(config) || !chosen(config, "into").is_empty() {
        Health::Ready("Set up".to_owned())
    } else {
        Health::Setup("Neither direction is switched on".to_owned())
    }
}

fn may_listen(config: &Config) -> bool {
    config.allows("tabletsound")
        && config
            .account(SERVICE.id)
            .is_some_and(|account| account.on("listen"))
}

fn chosen(config: &Config, key: &str) -> String {
    config
        .account(SERVICE.id)
        .map_or_else(String::new, |account| account.text(key).to_owned())
}

pub fn answer(pipe: &mut dyn Pipe, said: Result<&str, &str>) -> bool {
    let line = match said {
        Ok(say) => json!({"ok": true, "say": say, "rate": RATE}),
        Err(say) => json!({"ok": false, "say": say}),
    };
    pipe.send(format!("{line}\n").as_bytes()).is_ok()
}

fn device(id: &str) -> windows::core::Result<IMMDevice> {
    found(id, eRender)
}

pub fn found(id: &str, flow: EDataFlow) -> windows::core::Result<IMMDevice> {
    if id.is_empty() {
        audio::default_device(flow)
    } else {
        unsafe { audio::enumerator()?.GetDevice(&HSTRING::from(id)) }
    }
}

fn identity(device: &IMMDevice) -> windows::core::Result<String> {
    Ok(audio::take(unsafe { device.GetId()? }))
}

fn client(
    device: &IMMDevice,
    rate: u32,
    channels: u16,
    flags: u32,
) -> windows::core::Result<IAudioClient> {
    let block = channels * 2;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: channels,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * u32::from(block),
        nBlockAlign: block,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            2_000_000,
            0,
            &format,
            None,
        )?;
        Ok(client)
    }
}

pub struct Capture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    id: String,
    block: usize,
}

impl Capture {
    pub fn open(
        device: &IMMDevice,
        rate: u32,
        channels: u16,
        flags: u32,
    ) -> windows::core::Result<Self> {
        let client = client(device, rate, channels, flags)?;
        unsafe {
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self {
                client,
                capture,
                id: identity(device)?,
                block: usize::from(channels) * 2,
            })
        }
    }

    pub fn read(&self) -> windows::core::Result<Vec<u8>> {
        let mut sound = Vec::new();
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let length = frames as usize * self.block;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                    sound.extend_from_slice(std::slice::from_raw_parts(data, length));
                } else {
                    sound.resize(sound.len() + length, 0);
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        Ok(sound)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Err(error) = unsafe { self.client.Stop() } {
            crate::log::write(&format!("listen: {}", error.message()));
        }
    }
}

struct Hushed(String);

impl Hushed {
    fn over(device: &IMMDevice) -> windows::core::Result<Option<Self>> {
        unsafe {
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            if volume.GetMute()?.as_bool() {
                return Ok(None);
            }
            let id = identity(device)?;
            volume.SetMute(true, std::ptr::null())?;
            HUSHED.lock().unwrap().push(id.clone());
            Ok(Some(Self(id)))
        }
    }
}

impl Drop for Hushed {
    fn drop(&mut self) {
        HUSHED.lock().unwrap().retain(|id| *id != self.0);
        unmute(&self.0);
    }
}

fn unmute(id: &str) {
    let done = device(id).and_then(|device| unsafe {
        device
            .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?
            .SetMute(false, std::ptr::null())
    });
    if let Err(error) = done {
        crate::log::write(&format!("the PC could not be unmuted: {}", error.message()));
    }
}

pub fn unhush() {
    audio::prepare();
    for id in std::mem::take(&mut *HUSHED.lock().unwrap()) {
        unmute(&id);
    }
}

fn listen(config: &Config, hello: &Value, pipe: &mut dyn Pipe) {
    if !may_listen(config) {
        answer(
            pipe,
            Err("Turn on Let devices hear this PC in Slate's PC window, under Mods"),
        );
        return;
    }
    audio::prepare();
    let from = chosen(config, "from");
    let opened = device(&from).and_then(|device| {
        let loopback = Capture::open(&device, RATE, 2, AUDCLNT_STREAMFLAGS_LOOPBACK)?;
        Ok((loopback, device))
    });
    let Ok((loopback, device)) = opened else {
        answer(pipe, Err("The PC could not capture its sound"));
        return;
    };
    let hushed = if hello["mute"] == true {
        match Hushed::over(&device) {
            Ok(hushed) => hushed,
            Err(_) => {
                answer(pipe, Err("The PC could not be muted"));
                return;
            }
        }
    } else {
        None
    };
    let say = if hello["mute"] == true {
        "Hearing the PC, which is muted"
    } else {
        "Hearing the PC"
    };
    if answer(pipe, Ok(say))
        && let Err(error) = send_sound(config, &from, &loopback, pipe)
    {
        crate::log::write(&format!("listen: {}", error.message()));
    }
    drop(hushed);
}

fn send_sound(
    config: &Config,
    from: &str,
    loopback: &Capture,
    pipe: &mut dyn Pipe,
) -> windows::core::Result<()> {
    let mut sent = Instant::now();
    let mut checked = Instant::now();
    loop {
        let mut sound = loopback.read()?;
        if sound.is_empty() && sent.elapsed() > CHECK {
            sound.resize(bytes_of(10, 2), 0);
        }
        if !sound.is_empty() {
            if pipe.send(&sound).is_err() {
                return Ok(());
            }
            sent = Instant::now();
        }
        if checked.elapsed() > CHECK {
            if !pipe.alive()
                || !may_listen(config)
                || chosen(config, "from") != from
                || identity(&device(from)?)? != loopback.id
            {
                return Ok(());
            }
            checked = Instant::now();
        }
        thread::sleep(Duration::from_millis(10));
    }
}

struct Waiting {
    sound: VecDeque<u8>,
    kept: usize,
}

impl Waiting {
    fn keeping(milliseconds: u64) -> Self {
        Self {
            sound: VecDeque::new(),
            kept: bytes_of(milliseconds.clamp(30, 300) as u32, 1),
        }
    }

    fn add(&mut self, sound: Vec<u8>) {
        self.sound.extend(sound);
        if self.sound.len() > self.kept * 5 / 2 {
            let excess = (self.sound.len() - self.kept) & !1;
            self.sound.drain(..excess);
        }
    }

    fn take(&mut self, frames: usize) -> Vec<u8> {
        let length = (frames * 2).min(self.sound.len() & !1);
        self.sound.drain(..length).collect()
    }
}

struct Speaker {
    client: IAudioClient,
    render: IAudioRenderClient,
}

impl Speaker {
    fn open(id: &str) -> windows::core::Result<Self> {
        let client = client(&device(id)?, RATE, 1, 0)?;
        unsafe {
            let render = client.GetService()?;
            client.Start()?;
            Ok(Self { client, render })
        }
    }

    fn play(&self, waiting: &mut Waiting) -> windows::core::Result<()> {
        unsafe {
            let room = PLAYING_AHEAD.saturating_sub(self.client.GetCurrentPadding()?);
            let sound = waiting.take(room as usize);
            if !sound.is_empty() {
                let frames = (sound.len() / 2) as u32;
                let data = self.render.GetBuffer(frames)?;
                std::ptr::copy_nonoverlapping(sound.as_ptr(), data, sound.len());
                self.render.ReleaseBuffer(frames, 0)?;
            }
        }
        Ok(())
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        if let Err(error) = unsafe { self.client.Stop() } {
            crate::log::write(&format!("device microphone: {}", error.message()));
        }
    }
}

fn microphone(
    config: &Config,
    speaking: &Mutex<(u64, Option<Value>)>,
    hello: &Value,
    pipe: &mut dyn Pipe,
) {
    let into = chosen(config, "into");
    if into.is_empty() {
        answer(
            pipe,
            Err("Choose where the microphone plays in Slate's PC window, under Mods"),
        );
        return;
    }
    let turn = {
        let mut speaking = speaking.lock().unwrap();
        let free = speaking
            .1
            .as_ref()
            .is_none_or(|owner| *owner == hello["device"]);
        free.then(|| {
            *speaking = (speaking.0 + 1, Some(hello["device"].clone()));
            speaking.0
        })
    };
    let Some(turn) = turn else {
        answer(pipe, Err("Another device is already the microphone"));
        return;
    };
    audio::prepare();
    match Speaker::open(&into) {
        Ok(speaker) => {
            if answer(pipe, Ok("This device is the microphone"))
                && let Err(error) = play_voice(
                    config,
                    &into,
                    &speaker,
                    Waiting::keeping(hello["delay"].as_u64().unwrap_or(60)),
                    pipe,
                    || speaking.lock().unwrap().0 != turn,
                )
            {
                crate::log::write(&format!("device microphone: {}", error.message()));
            }
        }
        Err(_) => {
            answer(pipe, Err("The device for the microphone is not connected"));
        }
    }
    let mut speaking = speaking.lock().unwrap();
    if speaking.0 == turn {
        speaking.1 = None;
    }
}

fn play_voice(
    config: &Config,
    into: &str,
    speaker: &Speaker,
    mut waiting: Waiting,
    pipe: &mut dyn Pipe,
    taken_over: impl Fn() -> bool,
) -> windows::core::Result<()> {
    let mut heard = Instant::now();
    let mut checked = Instant::now();
    loop {
        let Ok(sound) = pipe.take(Duration::from_millis(5)) else {
            return Ok(());
        };
        if !sound.is_empty() {
            heard = Instant::now();
            waiting.add(sound);
        }
        speaker.play(&mut waiting)?;
        if checked.elapsed() > CHECK {
            if !pipe.alive()
                || taken_over()
                || chosen(config, "into") != into
                || heard.elapsed() > QUIET_LIMIT
            {
                return Ok(());
            }
            checked = Instant::now();
        }
    }
}

pub fn register(registry: &mut Registry) {
    registry.service(&SERVICE);
    let config = registry.config.clone();
    registry.stream("listen", move |hello, pipe| listen(&config, hello, pipe));
    let config = registry.config.clone();
    let speaking = Arc::new(Mutex::default());
    registry.stream("microphone", move |hello, pipe| {
        microphone(&config, &speaking, hello, pipe)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[derive(Default)]
    struct Heard(Vec<u8>);

    impl Pipe for Heard {
        fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.0.extend_from_slice(bytes);
            Ok(())
        }

        fn take(&mut self, _: Duration) -> io::Result<Vec<u8>> {
            Err(io::ErrorKind::UnexpectedEof.into())
        }

        fn alive(&self) -> bool {
            true
        }

        fn apart(&self) -> crate::registry::Apart {
            unreachable!("sound is sent from one thread")
        }
    }

    #[test]
    fn nothing_is_captured_or_played_until_the_pc_allows_it() {
        let folder = std::env::temp_dir().join(format!("slate-sound-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        let mut listening = Heard::default();
        listen(&config, &json!({"mute": true}), &mut listening);
        let mut speaking = Heard::default();
        microphone(&config, &Mutex::default(), &Value::Null, &mut speaking);
        for heard in [listening, speaking] {
            let reply: Value = serde_json::from_slice(&heard.0).unwrap();
            assert_eq!(reply["ok"], false);
            assert!(reply["say"].as_str().unwrap().contains("PC window"));
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_device_that_comes_back_takes_its_own_microphone_over() {
        let folder = std::env::temp_dir().join(format!("slate-sound-mic-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        config
            .update(|settings| {
                settings.services.insert(
                    SERVICE.id.to_owned(),
                    vec![crate::services::Entry {
                        id: "mic-test".to_owned(),
                        values: [("into".to_owned(), "no such output".to_owned())].into(),
                    }],
                );
            })
            .unwrap();
        for (device, told) in [("b", "Another device"), ("a", "not connected")] {
            let speaking = Mutex::new((1, Some(json!("a"))));
            let mut heard = Heard::default();
            microphone(&config, &speaking, &json!({"device": device}), &mut heard);
            let reply: Value = serde_json::from_slice(&heard.0).unwrap();
            assert!(reply["say"].as_str().unwrap().contains(told), "{reply}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_late_microphone_drops_its_oldest_sound_in_whole_samples() {
        let mut waiting = Waiting::keeping(60);
        let most = bytes_of(150, 1);
        waiting.add(vec![1; most]);
        assert_eq!(waiting.sound.len(), most);
        waiting.add(vec![2; 3]);
        assert_eq!(waiting.sound.len(), bytes_of(60, 1) + 1);
        assert_eq!(waiting.take(2).len(), 4);
        let rest = waiting.take(most);
        assert_eq!(rest.len() % 2, 0);
        assert_eq!(waiting.sound.len(), 1);
    }

    #[test]
    fn no_device_may_listen_while_tablet_sound_is_off() {
        let folder = std::env::temp_dir().join(format!("slate-sound-off-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        config
            .update(|settings| {
                settings.services.insert(
                    SERVICE.id.to_owned(),
                    vec![crate::services::Entry {
                        id: "off-test".to_owned(),
                        values: [("listen".to_owned(), "yes".to_owned())].into(),
                    }],
                );
            })
            .unwrap();
        assert!(may_listen(&config));
        config
            .update(|settings| settings.switch("tabletsound", false))
            .unwrap();
        assert!(!may_listen(&config));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
