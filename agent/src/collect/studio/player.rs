use super::spectrum::format;
use crate::collect::audio;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient, eRender,
};
use windows::Win32::Media::MediaFoundation::{
    IMFSourceReader, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE,
    MF_MT_SUBTYPE, MF_PD_DURATION, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
    MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION, MFAudioFormat_Float,
    MFCreateMediaType, MFCreateSourceReaderFromURL, MFMediaType_Audio, MFSTARTUP_FULL, MFStartup,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::core::{HSTRING, PCWSTR, Result};

const STREAM: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const OPENING: Duration = Duration::from_secs(10);
const TURN: Duration = Duration::from_millis(20);
const STUCK: Duration = Duration::from_secs(2);
const HUSH: Duration = Duration::from_millis(500);

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

#[derive(Clone)]
pub struct Playing {
    pub since: u64,
    pub length: Option<u64>,
    stop: Arc<AtomicBool>,
    volume: Arc<AtomicU32>,
    level: f32,
    in_call: bool,
}

type Told = dyn Fn(&dyn Fn() -> bool) + Send + Sync;

pub struct Player {
    playing: Arc<Mutex<HashMap<String, Playing>>>,
    sounding: Arc<Told>,
}

pub struct Wanted {
    pub id: String,
    pub source: String,
    pub output: String,
    pub call: Option<String>,
    pub volume: u32,
    pub level: f32,
}

pub struct Source {
    reader: IMFSourceReader,
    pub rate: u32,
    pub channels: u16,
    pub length: Option<u64>,
}

impl Source {
    pub fn open(source: &str) -> Result<Self> {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(source), None)?;
            let wanted = MFCreateMediaType()?;
            wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            wanted.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
            reader.SetCurrentMediaType(STREAM, None, &wanted)?;
            let decoded = reader.GetCurrentMediaType(STREAM)?;
            let length = reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .ok()
                .and_then(|length| u64::try_from(&length).ok())
                .map(|ticks| ticks / 10_000);
            Ok(Self {
                rate: decoded.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?,
                channels: decoded.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as u16,
                length,
                reader,
            })
        }
    }

    pub fn read(&self) -> Result<Option<Vec<f32>>> {
        unsafe {
            let mut flags = 0;
            let mut sample = None;
            self.reader
                .ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            let Some(sample) = sample else {
                return Ok((flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 == 0).then(Vec::new));
            };
            let buffer = sample.ConvertToContiguousBuffer()?;
            let mut data = std::ptr::null_mut();
            let mut length = 0;
            buffer.Lock(&mut data, None, Some(&mut length))?;
            let samples =
                std::slice::from_raw_parts(data.cast::<f32>(), length as usize / 4).to_vec();
            buffer.Unlock()?;
            Ok(Some(samples))
        }
    }
}

struct Speaker {
    follows: Option<String>,
    checked: Instant,
    client: IAudioClient,
    render: IAudioRenderClient,
    room: u32,
    channels: u16,
}

impl Speaker {
    fn open(output: &str, source: &Source) -> Result<Self> {
        unsafe {
            let device = if output.is_empty() {
                audio::default_device(eRender)?
            } else {
                audio::enumerator()?.GetDevice(PCWSTR(HSTRING::from(output).as_ptr()))?
            };
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                5_000_000,
                0,
                &format(source.rate, source.channels),
                None,
            )?;
            client.Start()?;
            Ok(Self {
                follows: output
                    .is_empty()
                    .then(|| device.GetId().map(audio::take))
                    .transpose()?,
                checked: Instant::now(),
                room: client.GetBufferSize()?,
                render: client.GetService()?,
                client,
                channels: source.channels,
            })
        }
    }

    fn left_behind(&mut self) -> bool {
        let Some(device) = &self.follows else {
            return false;
        };
        if self.checked.elapsed() < Duration::from_secs(1) {
            return false;
        }
        self.checked = Instant::now();
        audio::current(eRender).is_ok_and(|now| now != *device)
    }

    fn free(&self) -> Result<u32> {
        Ok(self.room - unsafe { self.client.GetCurrentPadding() }?)
    }

    fn sounds(&self) -> bool {
        self.free().is_ok_and(|free| free < self.room)
    }

    fn write(&self, mut samples: &[f32], playing: &Playing) -> Result<()> {
        let channels = usize::from(self.channels);
        let mut waited = Duration::ZERO;
        while !samples.is_empty() && !playing.over() {
            let frames = self.free()?.min((samples.len() / channels) as u32);
            if frames == 0 {
                if waited > STUCK {
                    return Err(E_FAIL.into());
                }
                waited += TURN;
                std::thread::sleep(TURN);
                continue;
            }
            let count = frames as usize * channels;
            let gain = playing.level * gain(playing.volume.load(Ordering::Relaxed));
            unsafe {
                let room = std::slice::from_raw_parts_mut(
                    self.render.GetBuffer(frames)?.cast::<f32>(),
                    count,
                );
                room.iter_mut()
                    .zip(samples)
                    .for_each(|(out, sample)| *out = sample * gain);
                self.render.ReleaseBuffer(frames, 0)?;
            }
            samples = &samples[count..];
        }
        Ok(())
    }
}

fn gain(volume: u32) -> f32 {
    (volume.min(100) as f32 / 100.).powi(2)
}

impl Playing {
    fn over(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

pub struct Started {
    length: Option<u64>,
    pub in_call: bool,
}

fn play(
    wanted: &Wanted,
    playing: &Playing,
    started: &Sender<std::result::Result<Started, String>>,
) -> Result<()> {
    let ready = Source::open(&wanted.source)
        .and_then(|source| Ok((Speaker::open(&wanted.output, &source)?, source)));
    let (mut speaker, source) = match ready {
        Ok(ready) => ready,
        Err(error) => {
            let _ = started.send(Err(error.message()));
            return Ok(());
        }
    };
    let mut call = wanted
        .call
        .as_ref()
        .filter(|call| **call != wanted.output)
        .and_then(|call| Speaker::open(call, &source).ok());
    let _ = started.send(Ok(Started {
        length: source.length,
        in_call: call.is_some() || wanted.call.as_ref() == Some(&wanted.output),
    }));
    while !playing.over() {
        let Some(samples) = source.read()? else {
            while !playing.over()
                && (speaker.sounds() || call.as_ref().is_some_and(Speaker::sounds))
            {
                std::thread::sleep(TURN);
            }
            break;
        };
        if speaker.left_behind() || speaker.write(&samples, playing).is_err() {
            std::thread::sleep(Duration::from_millis(500));
            speaker = Speaker::open(&wanted.output, &source)?;
        }
        if call
            .as_ref()
            .is_some_and(|call| call.write(&samples, playing).is_err())
        {
            call = None;
        }
    }
    unsafe { speaker.client.Stop() }
}

impl Player {
    pub fn new(sounding: impl Fn(&dyn Fn() -> bool) + Send + Sync + 'static) -> Self {
        Self {
            playing: Arc::default(),
            sounding: Arc::new(sounding),
        }
    }

    pub fn playing(&self) -> HashMap<String, Playing> {
        self.playing.lock().unwrap().clone()
    }

    pub fn start(&self, wanted: Wanted) -> std::result::Result<Started, String> {
        self.stop(|id| id == wanted.id);
        let playing = Playing {
            since: now_ms(),
            length: None,
            stop: Arc::default(),
            volume: Arc::new(AtomicU32::new(wanted.volume)),
            level: wanted.level,
            in_call: wanted.call.is_some(),
        };
        let id = wanted.id.clone();
        self.playing
            .lock()
            .unwrap()
            .insert(id.clone(), playing.clone());
        let (started, answer) = channel();
        let shared = self.playing.clone();
        let tell = {
            let (shared, sounding) = (shared.clone(), self.sounding.clone());
            move || sounding(&|| shared.lock().unwrap().values().any(|one| one.in_call))
        };
        std::thread::spawn(move || {
            audio::prepare();
            if wanted.call.is_some() {
                let (done, told) = channel();
                let tell = tell.clone();
                std::thread::spawn(move || {
                    tell();
                    let _ = done.send(());
                });
                let _ = told.recv_timeout(HUSH);
            }
            if let Err(error) = play(&wanted, &playing, &started) {
                crate::log::write(&format!("playback: {}", error.message()));
            }
            let mut all = shared.lock().unwrap();
            if all
                .get(&wanted.id)
                .is_some_and(|now| Arc::ptr_eq(&now.stop, &playing.stop))
            {
                all.remove(&wanted.id);
            }
            drop(all);
            if wanted.call.is_some() {
                tell();
            }
        });
        let answered = answer
            .recv_timeout(OPENING)
            .unwrap_or_else(|_| Err("It did not start in time".to_owned()));
        match answered {
            Ok(started) => {
                if let Some(playing) = self.playing.lock().unwrap().get_mut(&id) {
                    playing.length = started.length;
                    playing.since = now_ms();
                }
                Ok(started)
            }
            Err(why) => {
                self.stop(|one| one == id);
                Err(why)
            }
        }
    }

    pub fn stop(&self, which: impl Fn(&str) -> bool) -> usize {
        let mut all = self.playing.lock().unwrap();
        let before = all.len();
        all.retain(|id, playing| {
            let gone = which(id);
            if gone {
                playing.stop.store(true, Ordering::Relaxed);
            }
            !gone
        });
        before - all.len()
    }

    pub fn volume(&self, id: &str, volume: u32) {
        if let Some(playing) = self.playing.lock().unwrap().get(id) {
            playing.volume.store(volume, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_file_is_decoded_without_playing_it() {
        let file = std::env::temp_dir().join(format!("slate-sound-{}.wav", std::process::id()));
        let samples = 8_000u32;
        let mut wave = Vec::new();
        wave.extend(b"RIFF");
        wave.extend((36 + samples * 2).to_le_bytes());
        wave.extend(b"WAVEfmt ");
        wave.extend([16, 0, 0, 0, 1, 0, 1, 0]);
        wave.extend(8_000u32.to_le_bytes());
        wave.extend(16_000u32.to_le_bytes());
        wave.extend([2, 0, 16, 0]);
        wave.extend(b"data");
        wave.extend((samples * 2).to_le_bytes());
        wave.extend((0..samples).flat_map(|at| ((at % 100) as i16 * 100).to_le_bytes()));
        std::fs::write(&file, wave).unwrap();
        audio::prepare();
        let source = Source::open(file.to_str().unwrap()).unwrap();
        assert_eq!(source.length, Some(1_000));
        let mut decoded = 0;
        while let Some(part) = source.read().unwrap() {
            decoded += part.len() / usize::from(source.channels);
        }
        assert_eq!(decoded, samples as usize);
        assert!(Source::open("C:\\Nowhere\\none.wav").is_err());
        drop(source);
        let _ = std::fs::remove_file(file);
    }

    fn missing(call: Option<&str>) -> Wanted {
        Wanted {
            id: "one".to_owned(),
            source: "C:\\Nowhere\\none.wav".to_owned(),
            output: String::new(),
            call: call.map(str::to_owned),
            volume: 100,
            level: 1.,
        }
    }

    #[test]
    fn the_call_is_told_when_a_sound_starts_and_when_the_last_one_ends() {
        let (told, heard) = channel();
        let player = Player::new(move |now| told.send(now()).unwrap());
        assert!(player.start(missing(Some("cable"))).is_err());
        let next = || heard.recv_timeout(OPENING).unwrap();
        assert_eq!((next(), next()), (true, false));
        assert!(player.start(missing(None)).is_err());
        assert!(heard.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn a_sound_does_not_wait_for_a_slow_call_which_still_ends_up_right() {
        let (answer, slow) = channel();
        let slow = Mutex::new(slow);
        let (told, heard) = channel();
        let player = Player::new(move |now| {
            slow.lock().unwrap().recv_timeout(OPENING).unwrap();
            told.send(now()).unwrap();
        });
        let begun = Instant::now();
        assert!(player.start(missing(Some("cable"))).is_err());
        assert!((HUSH..HUSH * 6).contains(&begun.elapsed()));
        assert!(heard.try_recv().is_err());
        answer.send(()).unwrap();
        answer.send(()).unwrap();
        let next = || heard.recv_timeout(OPENING).unwrap();
        assert_eq!((next(), next()), (false, false));
    }

    #[test]
    fn half_on_the_slider_is_a_quarter_of_the_signal() {
        assert_eq!(
            (gain(0), gain(50), gain(100), gain(400)),
            (0., 0.25, 1., 1.)
        );
    }
}
