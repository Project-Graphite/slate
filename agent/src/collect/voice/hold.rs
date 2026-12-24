use super::ears::{Ears, RATE, Said};
use super::phrases::Understood;
use super::{Ready, change, hear, hush, ready, reply, tell};
use crate::apps;
use crate::collect::audio;
use crate::collect::library::sound::{Capture, found};
use crate::config::Config;
use crate::hub::Hub;
use crate::keys;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{E_FAIL, LPARAM, WPARAM};
use windows::Win32::Media::Audio::eCapture;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY,
};
use windows::core::Error;

const TICK: Duration = Duration::from_millis(10);
const TAPPED: Duration = Duration::from_millis(300);
const PAUSE: Duration = Duration::from_millis(300);
const FINISHED: Duration = Duration::from_millis(900);
const SILENT: Duration = Duration::from_millis(1_500);
const UNUSED: Duration = Duration::from_secs(6);
const LONGEST: Duration = Duration::from_secs(30);
const SURE: f32 = 0.7;
const QUIETEST: f32 = 0.004;
const DEAD: f32 = 0.0001;
const LAST_WORD: Duration = Duration::from_millis(100);
const FAINTEST: f32 = 0.001;
const UNBROKEN: usize = RATE as usize * 10 * 2;
pub const PADDING: usize = RATE as usize / 5 * 2;
pub const MARGIN: usize = RATE as usize / 10 * 2;

pub enum Ask {
    Start(Option<String>),
    Called(String, Vec<u8>),
    Stop { tap: bool },
    Drop,
}

#[derive(Clone, Default)]
pub struct Near {
    pub pages: Value,
    hears: bool,
}

static ASKS: Mutex<Option<Sender<Ask>>> = Mutex::new(None);
static NEAR: Mutex<Option<HashMap<String, Near>>> = Mutex::new(None);
static KEYS: AtomicU32 = AtomicU32::new(0);
static TROUBLE: Mutex<Option<String>> = Mutex::new(None);

pub fn ask(what: Ask) {
    if let Some(asks) = ASKS.lock().unwrap().as_ref() {
        let _ = asks.send(what);
    }
}

pub fn near(device: String, message: &Value) {
    NEAR.lock().unwrap().get_or_insert_default().insert(
        device,
        Near {
            pages: message["pages"].clone(),
            hears: message["hears"] == true,
        },
    );
}

pub fn microphones() -> Vec<Value> {
    audio::prepare();
    audio::devices(eCapture)
        .inspect_err(|error| crate::log::write(&format!("voice: {}", error.message())))
        .unwrap_or_default()
}

pub fn trouble() -> Option<String> {
    TROUBLE.lock().unwrap().clone()
}

pub fn choose(config: &Config, combo: &str) -> Result<(), String> {
    if !combo.is_empty() {
        keys::shortcut(combo)?;
    }
    change(config, |kept| combo.clone_into(&mut kept.keys))?;
    renew();
    Ok(())
}

pub fn renew() {
    let thread = KEYS.load(Ordering::Relaxed);
    if thread != 0
        && let Err(error) = unsafe { PostThreadMessageW(thread, WM_APP, WPARAM(0), LPARAM(0)) }
    {
        crate::log::write(&format!("voice: the shortcut stays as it was: {error}"));
    }
}

pub fn watch_keys(config: &Config) {
    let mut message = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut message, None, WM_APP, WM_APP, PM_NOREMOVE);
        KEYS.store(GetCurrentThreadId(), Ordering::Relaxed);
    }
    loop {
        let combo = config.read(|settings| settings.voice.keys.clone());
        let wanted = (config.allows("voice") && !combo.is_empty())
            .then(|| keys::shortcut(&combo))
            .transpose();
        let taken = wanted.and_then(|wanted| {
            let Some((with, key)) = wanted else {
                return Ok(None);
            };
            unsafe { RegisterHotKey(None, 1, with | MOD_NOREPEAT, key.0.into()) }
                .map(|()| Some(key))
                .map_err(|_| "Another program uses this shortcut. Choose another one".to_owned())
        });
        let key = match taken {
            Ok(key) => {
                *TROUBLE.lock().unwrap() = None;
                key
            }
            Err(why) => {
                *TROUBLE.lock().unwrap() = Some(why);
                None
            }
        };
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            match (message.message, key) {
                (WM_APP, _) => break,
                (WM_HOTKEY, Some(key)) => {
                    let pressed = Instant::now();
                    ask(Ask::Start(None));
                    while unsafe { GetAsyncKeyState(key.0.into()) } < 0 {
                        thread::sleep(TICK);
                    }
                    ask(Ask::Stop {
                        tap: pressed.elapsed() < TAPPED,
                    });
                }
                _ => {}
            }
        }
        if key.is_some() {
            let _ = unsafe { UnregisterHotKey(None, 1) };
        }
    }
}

#[derive(Default)]
pub struct Sound {
    steady: bool,
    all: Vec<u8>,
    floor: Option<f32>,
    level: f32,
    most: f32,
    spoke: bool,
    tried: bool,
    quiet: Duration,
    speech: Option<(usize, usize)>,
}

fn loudness(sound: &[u8]) -> f32 {
    let samples = sound.as_chunks::<2>().0;
    let sum = samples
        .iter()
        .map(|sample| (f32::from(i16::from_le_bytes(*sample)) / 32_768.0).powi(2))
        .sum::<f32>();
    (sum / samples.len().max(1) as f32).sqrt()
}

impl Sound {
    pub fn steady() -> Self {
        Self {
            steady: true,
            ..Self::default()
        }
    }

    pub fn add(&mut self, fresh: &[u8]) {
        for part in fresh.chunks(RATE as usize / 50 * 2) {
            self.all.extend_from_slice(part);
            let level = loudness(part);
            if level >= DEAD {
                self.floor = Some(self.floor.map_or(level, |floor| {
                    floor
                        + (level - floor)
                            * match self.steady {
                                false if level < floor => 1.0,
                                true if level < floor => 0.003,
                                true if level < floor * 3.0 => 0.05,
                                _ => 0.002,
                            }
                }));
            }
            let quietest = if self.steady { FAINTEST } else { QUIETEST };
            let floor = self.floor.unwrap_or_default();
            self.level = level;
            self.most = self.most.max(level);
            if level > (floor * 3.0).max(quietest) {
                (self.spoke, self.tried, self.quiet) = (true, false, Duration::ZERO);
                let end = self.all.len();
                let start = self.speech.map_or(end - part.len(), |(start, _)| start);
                self.speech = Some((start, end));
            } else {
                self.quiet +=
                    Duration::from_micros(part.len() as u64 * 1_000_000 / u64::from(RATE * 2));
            }
        }
    }

    pub fn paused(&mut self) -> bool {
        let paused = self.spoke && !self.tried && self.quiet >= PAUSE;
        self.tried |= paused;
        paused
    }

    pub fn spoken(&self) -> &[u8] {
        self.speech.map_or(&self.all, |(start, end)| {
            &self.all[start.saturating_sub(MARGIN)..(end + MARGIN).min(self.all.len())]
        })
    }

    pub fn heard(&self, ears: &Ears) -> Option<Said> {
        let silence = [0; PADDING];
        ears.hear(&[&silence, self.spoken(), &silence].concat())
            .inspect_err(|error| crate::log::write(&format!("voice: {}", error.message())))
            .unwrap_or_default()
            .into_iter()
            .max_by(|one, other| one.sure.total_cmp(&other.sure))
    }

    pub fn forget(&mut self) {
        if !self.spoke {
            self.all.drain(..self.all.len().saturating_sub(MARGIN));
        } else if self.all.len() > UNBROKEN {
            self.restart();
        }
    }

    pub fn restart(&mut self) {
        self.all.clear();
        self.speech = None;
        (self.spoke, self.tried, self.quiet) = (false, false, Duration::ZERO);
    }
}

pub fn certain(ready: &Ready, said: &Said) -> bool {
    said.sure >= SURE
        && !said.text.is_empty()
        && (reply(&said.text).is_some()
            || match ready.understand(std::slice::from_ref(&said.text)) {
                Understood::Sure(heard) => !heard.slots.contains_key("text"),
                Understood::Unsure(_) => false,
            })
}

pub struct Turn<'a> {
    hub: &'a Hub,
    config: &'a Config,
    device: Option<String>,
    pub near: Near,
}

impl<'a> Turn<'a> {
    pub fn with(hub: &'a Hub, config: &'a Config, device: Option<String>) -> Self {
        let near = device.as_ref().and_then(|device| {
            let known = NEAR.lock().unwrap();
            known.as_ref()?.get(device).cloned()
        });
        Self {
            hub,
            config,
            device,
            near: near.unwrap_or_default(),
        }
    }

    fn tell(&self, mut message: Value) {
        message["t"] = "voice".into();
        if let Some(device) = &self.device {
            tell(self.hub, Some(device), &message);
        }
    }

    pub fn act(&self, ready: &Ready, said: &Said) {
        hush(self.config, false);
        let texts = std::slice::from_ref(&said.text);
        self.tell(
            match hear(self.hub, ready, self.device.as_deref(), texts, false) {
                Ok(answer) => json!({"answer": answer}),
                Err(why) => json!({"failed": why}),
            },
        );
    }

    fn listen(
        &self,
        ears: &mut Ears,
        asks: &Receiver<Ask>,
        called: Option<Vec<u8>>,
    ) -> windows::core::Result<()> {
        let began = Instant::now();
        thread::spawn(|| {
            if let Err(error) = apps::list() {
                crate::log::write(&format!("voice: {}", error.message()));
            }
        });
        let chosen = self.config.read(|settings| settings.voice.mic.clone());
        let open = |id: &str| Capture::open(&found(id, eCapture)?, RATE, 1, 0);
        let mic = open(&chosen).or_else(|error| {
            if chosen.is_empty() {
                Err(error)
            } else {
                open("")
            }
        })?;
        self.follow(ears, asks, began, called, move || mic.read())
    }

    fn follow(
        &self,
        ears: &mut Ears,
        asks: &Receiver<Ask>,
        began: Instant,
        called: Option<Vec<u8>>,
        read: impl Fn() -> windows::core::Result<Vec<u8>>,
    ) -> windows::core::Result<()> {
        hush(self.config, true);
        let ready = ready(self.config, &self.near.pages);
        ears.learn("", ready.says.concat(), &ready.lists)?;
        let mut sound = Sound::default();
        let (mut stays, mut did, mut again) = (called.is_some(), false, false);
        if let Some(rest) = called.filter(|rest| !rest.is_empty()) {
            sound.add(&rest);
            if let Some(said) = sound.heard(ears).filter(|said| certain(&ready, said)) {
                self.act(&ready, &said);
                return Ok(());
            }
            sound = Sound::default();
        }
        let mut told = Instant::now();
        while began.elapsed() < LONGEST {
            sound.add(&read()?);
            match asks.try_recv() {
                Ok(Ask::Stop { tap: true }) => stays = true,
                Ok(Ask::Stop { .. }) => break,
                Ok(Ask::Start(_)) if stays => break,
                Ok(Ask::Drop) => {
                    hush(self.config, false);
                    return Ok(());
                }
                _ => {}
            }
            if sound.paused()
                && let Some(said) = sound.heard(ears).filter(|said| certain(&ready, said))
            {
                self.act(&ready, &said);
                (did, again) = (true, false);
                sound.restart();
                if stays {
                    break;
                }
                hush(self.config, true);
            }
            if sound.most < DEAD && began.elapsed() >= SILENT {
                return Err(Error::new(E_FAIL, "the microphone gives no sound"));
            }
            if did && sound.spoke && !again {
                again = true;
                self.tell(json!({"hold": true}));
            }
            let over = if sound.spoke {
                sound.quiet >= FINISHED
            } else {
                began.elapsed() >= UNUSED
            };
            if stays && (over || began.elapsed() >= UNUSED * 2) {
                break;
            }
            if told.elapsed() >= TICK * 8 {
                told = Instant::now();
                self.tell(json!({"level": sound.level}));
            }
            thread::sleep(TICK);
        }
        let ended = Instant::now();
        sound.add(&read()?);
        while sound.spoke && sound.quiet < LAST_WORD && ended.elapsed() < LAST_WORD * 2 {
            thread::sleep(TICK);
            sound.add(&read()?);
        }
        drop(read);
        let said = sound.heard(ears);
        match said {
            Some(said) if certain(&ready, &said) => self.act(&ready, &said),
            _ if again => self.tell(json!({"hold": false})),
            _ if did => {}
            _ if self.near.hears => self.tell(json!({"yours": true})),
            Some(said) if said.sure >= SURE / 2.0 => self.act(&ready, &said),
            _ => self.tell(json!({"failed": "Nothing was heard"})),
        }
        hush(self.config, false);
        Ok(())
    }
}

pub fn run(hub: &Hub, config: &Config) {
    let (send, asks) = channel();
    *ASKS.lock().unwrap() = Some(send);
    audio::prepare();
    let mut ears = None;
    let mut alone: Option<String> = None;
    while let Ok(ask) = asks.recv() {
        let left = alone.take();
        let (device, called) = match ask {
            Ask::Start(device) => (device, None),
            Ask::Called(device, rest) => (Some(device), Some(rest)),
            Ask::Stop { tap: true } => {
                alone = left;
                continue;
            }
            Ask::Stop { tap: false } => {
                if let Some(device) = left {
                    tell(hub, Some(&device), &json!({"t": "voice", "yours": true}));
                }
                continue;
            }
            Ask::Drop => {
                hush(config, false);
                continue;
            }
        };
        if !config.allows("voice") {
            continue;
        }
        let turn = Turn::with(hub, config, device.or_else(|| super::nearest(hub)));
        turn.tell(json!({"hold": true}));
        let listened = match &mut ears {
            Some(ears) => Ok(ears),
            None => Ears::new().map(|made| ears.insert(made)),
        }
        .and_then(|ears| {
            turn.listen(ears, &asks, called)
                .map_err(|error| error.message())
        });
        if let Err(why) = listened {
            crate::log::write(&format!("voice: this PC could not listen: {why}"));
            turn.tell(json!({"alone": true}));
            hush(config, turn.near.hears);
            alone = turn.device;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ears::tests::{spoken, voices};
    use super::*;

    fn tone(level: i16, milliseconds: usize) -> Vec<u8> {
        (0..RATE as usize / 1000 * milliseconds)
            .flat_map(|at| if at % 20 < 10 { level } else { -level }.to_le_bytes())
            .collect()
    }

    #[test]
    #[ignore = "opens the microphone of this PC for a moment and keeps nothing"]
    fn show_how_fast_the_pc_listens() {
        audio::prepare();
        let time = |what: &str, began: Instant| {
            println!("{what}: {} ms", began.elapsed().as_millis());
        };
        let began = Instant::now();
        apps::list().unwrap();
        time("the apps, read once", began);
        let began = Instant::now();
        let mut ears = Ears::new().unwrap();
        time("the recogniser", began);
        for turn in ["first", "second", "third"] {
            let began = Instant::now();
            let mic = Capture::open(&audio::default_device(eCapture).unwrap(), RATE, 1, 0).unwrap();
            time(&format!("{turn} time, microphone open"), began);
            let says = super::super::ready::READY.iter().flat_map(|one| one.say);
            let says = says.map(|say| (*say).to_owned()).collect();
            let apps = super::super::listed(&apps::known().unwrap());
            ears.learn("", says, &HashMap::from([("app", apps)]))
                .unwrap();
            time(&format!("{turn} time, commands known"), began);
            let mut sound = Vec::new();
            while sound.is_empty() && began.elapsed() < Duration::from_secs(3) {
                sound = mic.read().unwrap();
                thread::sleep(Duration::from_millis(1));
            }
            time(&format!("{turn} time, first sound"), began);
            thread::sleep(Duration::from_millis(150));
            sound.extend(mic.read().unwrap());
            println!("{} bytes, loudness {:.5}", sound.len(), loudness(&sound));
        }
        let names = audio::devices(eCapture).unwrap();
        for (device, name) in audio::endpoints(eCapture).unwrap().iter().zip(names) {
            for _ in 0..3 {
                let began = Instant::now();
                let mic = Capture::open(device, RATE, 1, 0).unwrap();
                let (mut sound, mut awake) = (Vec::new(), None);
                while began.elapsed() < Duration::from_secs(1) {
                    thread::sleep(TICK);
                    let fresh = mic.read().unwrap();
                    if awake.is_none() && loudness(&fresh) > 0.0001 {
                        awake = Some(began.elapsed().as_millis());
                    }
                    sound.extend(fresh);
                }
                drop(mic);
                println!(
                    "awake after {awake:?} ms, loudness {:.5}, {}",
                    loudness(&sound),
                    name["name"]
                );
                thread::sleep(Duration::from_secs(1));
            }
        }
    }

    fn noise(level: i16, milliseconds: usize) -> Vec<u8> {
        let mut seed = 1_u32;
        (0..RATE as usize / 1000 * milliseconds)
            .flat_map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let sample = (f32::from((seed >> 16) as u16) / 32_768.0 - 1.0) * 1.73;
                ((sample * f32::from(level)) as i16).to_le_bytes()
            })
            .collect()
    }

    #[test]
    #[ignore = "speaks to itself with the voices of this PC, without a sound"]
    fn show_a_held_command_from_start_to_end() {
        audio::prepare();
        let folder = std::env::temp_dir().join("slate-held-command");
        let config = Config::at(folder.clone()).unwrap();
        let hub = Hub::default();
        let turn = Turn {
            hub: &hub,
            config: &config,
            device: None,
            near: Near {
                pages: json!([{"id": "p1", "name": "Home"}, {"id": "p2", "name": "Agents"}]),
                hears: false,
            },
        };
        let mut ears = Ears::new().unwrap();
        for voice in voices() {
            for (said, room, tap, ends) in [
                (vec!["show agents"], 0, false, 0),
                (vec!["show agents"], 500, false, 0),
                (vec!["show agents", "what can i say"], 500, false, 0),
                (vec!["what can i say"], 500, true, 0),
                (vec!["show agents"], 500, false, 1_000),
                (vec!["volume thirty"], 165, false, 0),
                (vec!["open discord"], 500, false, 0),
            ] {
                let mut sound = tone(0, 60);
                let mut last = 0;
                for text in &said {
                    sound.extend(noise(room, 40));
                    let spoken = spoken(&voice, text);
                    let end = spoken
                        .chunks(320)
                        .rposition(|part| loudness(part) > 0.01)
                        .unwrap();
                    last = sound.len() / 32 + end * 10;
                    let around = noise(room, spoken.len() / 32 + 1);
                    let mixed = spoken
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .zip(around.as_chunks::<2>().0);
                    sound.extend(mixed.flat_map(|(one, other)| {
                        i16::from_le_bytes(*one)
                            .saturating_add(i16::from_le_bytes(*other))
                            .to_le_bytes()
                    }));
                    sound.extend(noise(room, 500));
                }
                let mut whole = Sound::default();
                whole.add(&sound);
                let whole = whole.heard(&ears);
                sound.extend(noise(room, 20_000));
                super::super::HEARD.lock().unwrap().clear();
                let (send, asks) = channel();
                let began = Instant::now();
                let start = crate::server::now_ms();
                let let_go = if tap { 100 } else { last + ends };
                let holds = thread::spawn(move || {
                    thread::sleep(Duration::from_millis(let_go as u64));
                    send.send(Ask::Stop { tap }).unwrap();
                    thread::sleep(Duration::from_secs(15));
                });
                let given = std::cell::Cell::new(0);
                turn.follow(&mut ears, &asks, began, None, || {
                    let from = given.replace(began.elapsed().as_millis() as usize * 32);
                    Ok(sound[from..given.get()].to_vec())
                })
                .unwrap();
                let heard = super::super::HEARD.lock().unwrap();
                let heard = heard
                    .iter()
                    .rev()
                    .map(|one| format!("{:?} {:?} at {}", one.text, one.did, one.at - start))
                    .collect::<Vec<_>>();
                println!(
                    "{said:?} room {room} tap {tap}: last sound at {last}, let go at {let_go}, over at {}, heard {heard:?}, all at once {whole:?}",
                    began.elapsed().as_millis()
                );
                drop(holds);
            }
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_microphone_that_wakes_up_late_does_not_make_the_room_sound_like_speech() {
        let mut sound = Sound::default();
        sound.add(&tone(0, 60));
        assert!(sound.most < DEAD);
        sound.add(&tone(400, 500));
        assert!(!sound.spoke && sound.most > DEAD);
        sound.add(&tone(6_000, 300));
        sound.add(&tone(0, 400));
        assert!(sound.spoke && sound.paused());
    }

    #[test]
    fn a_pause_after_speech_is_noticed_once_and_a_steady_noise_is_not_speech() {
        let mut sound = Sound::default();
        sound.add(&tone(200, 500));
        assert!(!sound.spoke && !sound.paused());
        sound.add(&tone(6_000, 400));
        assert!(sound.spoke && !sound.paused());
        sound.add(&tone(200, 200));
        assert!(!sound.paused());
        sound.add(&tone(200, 200));
        assert!(sound.paused() && !sound.paused());
        sound.add(&tone(6_000, 100));
        sound.add(&tone(200, 400));
        assert!(sound.paused());
        sound.restart();
        assert!(sound.all.is_empty() && !sound.spoke);
    }
}
