use super::spectrum::format;
use crate::collect::audio;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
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
const FADE: f32 = 30_000.;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

#[derive(Clone)]
pub struct Playing {
    pub radio: bool,
    pub since: u64,
    pub length: Option<u64>,
    stop: Arc<AtomicBool>,
    volume: Arc<AtomicU32>,
    ends: Arc<AtomicU64>,
}

#[derive(Default)]
pub struct Player {
    playing: Arc<Mutex<HashMap<String, Playing>>>,
    ends: Arc<AtomicU64>,
}

pub struct Wanted {
    pub id: String,
    pub source: String,
    pub output: String,
    pub volume: u32,
    pub radio: bool,
}

pub struct Source {
    reader: IMFSourceReader,
    rate: u32,
    channels: u16,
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

    fn read(&self) -> Result<Option<Vec<f32>>> {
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

    fn write(&self, mut samples: &[f32], playing: &Playing) -> Result<()> {
        let channels = usize::from(self.channels);
        while !samples.is_empty() && !playing.over() {
            let frames = self.free()?.min((samples.len() / channels) as u32);
            if frames == 0 {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            let count = frames as usize * channels;
            let gain = gain(playing.volume.load(Ordering::Relaxed))
                * fading(playing.ends.load(Ordering::Relaxed), now_ms());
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

fn fading(ends: u64, now: u64) -> f32 {
    if ends == 0 {
        return 1.;
    }
    (ends.saturating_sub(now) as f32 / FADE).min(1.)
}

impl Playing {
    fn over(&self) -> bool {
        let ends = self.ends.load(Ordering::Relaxed);
        self.stop.load(Ordering::Relaxed) || ends != 0 && now_ms() >= ends
    }
}

fn play(
    wanted: &Wanted,
    playing: &Playing,
    started: &Sender<std::result::Result<Option<u64>, String>>,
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
    let _ = started.send(Ok(source.length));
    while !playing.over() {
        let Some(samples) = source.read()? else {
            while !playing.over() && speaker.free()? < speaker.room {
                std::thread::sleep(Duration::from_millis(20));
            }
            break;
        };
        if speaker.left_behind() || speaker.write(&samples, playing).is_err() {
            std::thread::sleep(Duration::from_millis(500));
            speaker = Speaker::open(&wanted.output, &source)?;
        }
    }
    unsafe { speaker.client.Stop() }
}

impl Player {
    pub fn playing(&self) -> HashMap<String, Playing> {
        self.playing.lock().unwrap().clone()
    }

    pub fn start(&self, wanted: Wanted) -> std::result::Result<(), String> {
        self.stop(|id, playing| id == wanted.id || wanted.radio && playing.radio);
        let playing = Playing {
            radio: wanted.radio,
            since: now_ms(),
            length: None,
            stop: Arc::default(),
            volume: Arc::new(AtomicU32::new(wanted.volume)),
            ends: if wanted.radio {
                self.ends.clone()
            } else {
                Arc::default()
            },
        };
        let id = wanted.id.clone();
        self.playing
            .lock()
            .unwrap()
            .insert(id.clone(), playing.clone());
        let (started, answer) = channel();
        let shared = self.playing.clone();
        std::thread::spawn(move || {
            audio::prepare();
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
        });
        let answered = answer
            .recv_timeout(OPENING)
            .unwrap_or_else(|_| Err("It did not start in time".to_owned()));
        match answered {
            Ok(length) => {
                if let Some(playing) = self.playing.lock().unwrap().get_mut(&id) {
                    playing.length = length;
                    playing.since = now_ms();
                }
                Ok(())
            }
            Err(why) => {
                self.stop(|one, _| one == id);
                Err(why)
            }
        }
    }

    pub fn stop(&self, which: impl Fn(&str, &Playing) -> bool) -> usize {
        let mut all = self.playing.lock().unwrap();
        let before = all.len();
        all.retain(|id, playing| {
            let gone = which(id, playing);
            if gone {
                playing.stop.store(true, Ordering::Relaxed);
            }
            !gone
        });
        before - all.len()
    }

    pub fn ends(&self) -> Option<u64> {
        Some(self.ends.load(Ordering::Relaxed)).filter(|ends| *ends > now_ms())
    }

    pub fn end_at(&self, ends: u64) {
        self.ends.store(ends, Ordering::Relaxed);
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

    #[test]
    fn a_timed_radio_fades_over_its_last_half_minute() {
        assert_eq!(
            [
                fading(0, 5),
                fading(60_000, 0),
                fading(20_000, 5_000),
                fading(1, 5)
            ],
            [1., 1., 0.5, 0.]
        );
    }

    #[test]
    fn half_on_the_slider_is_a_quarter_of_the_signal() {
        assert_eq!(
            (gain(0), gain(50), gain(100), gain(400)),
            (0., 0.25, 1., 1.)
        );
    }
}
