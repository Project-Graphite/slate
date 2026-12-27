use ptts::checkpoint::{Checkpoint, ResolveOptions};
use ptts::preprocess::Lang;
use ptts::synth::{DeviceKind, Quant, SpeechOptions, Synth};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR,
    WAVERR_STILLPLAYING, waveOutClose, waveOutOpen, waveOutPause, waveOutPrepareHeader,
    waveOutReset, waveOutRestart, waveOutUnprepareHeader, waveOutWrite,
};
use windows::Win32::Media::MMSYSERR_NOERROR;
use windows::core::PSTR;

pub const VOICES: [(&str, &str); 6] = [
    ("Zoey", "Woman, American"),
    ("Harper", "Woman, American"),
    ("Maeve", "Woman, British"),
    ("Pippa", "Woman, British"),
    ("Easton", "Man, American"),
    ("Hugh", "Man, British"),
];
const RATE: u32 = 24_000;
const THREADS: usize = 4;
const AHEAD: usize = 2;
const LOOKS: Duration = Duration::from_millis(10);
const AROUND: u64 = 750;
const LETTER: u64 = 70;

static READER: Mutex<Option<(Synth, Instant)>> = Mutex::new(None);
static TURN: AtomicU64 = AtomicU64::new(0);

type Done = Result<(), String>;

fn read(folder: &Path) -> ptts::Result<Synth> {
    let options = ResolveOptions {
        quant: Quant::Q80,
        weights: None,
    };
    let found = Checkpoint::resolve(folder, options)?;
    let mut reader = found.builder(Lang::En).device(DeviceKind::Cpu).build()?;
    found.register_voices(&mut reader);
    Ok(reader)
}

fn aloud(
    text: &str,
    voice: &str,
    mut take: impl FnMut(&[f32]) -> Result<bool, String>,
) -> Result<u64, String> {
    let options = SpeechOptions::default().voice(voice);
    let stream = {
        let mut kept = READER.lock().unwrap();
        let (reader, used) = match &mut *kept {
            Some(reader) => reader,
            none => {
                xn::set_num_threads(THREADS);
                let reader = read(&crate::models().join("voice")).map_err(|why| why.to_string())?;
                none.insert((reader, Instant::now()))
            }
        };
        *used = Instant::now();
        let stream = reader.stream_with(text, &options);
        stream.map_err(|why| why.to_string())?
    };
    let mut length = 0;
    for piece in stream {
        let piece = piece.map_err(|why| why.to_string())?;
        length += piece.len() as u64;
        if !take(&piece)? {
            break;
        }
    }
    Ok(length * 1_000 / u64::from(RATE))
}

struct Output {
    device: HWAVEOUT,
    pieces: Vec<(Box<WAVEHDR>, Vec<i16>)>,
}

fn worked(code: u32) -> Done {
    match code {
        MMSYSERR_NOERROR => Ok(()),
        code => Err(format!("Windows did not play it: {code}")),
    }
}

impl Output {
    fn open() -> Result<Self, String> {
        let form = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut device = HWAVEOUT::default();
        worked(unsafe {
            waveOutOpen(
                Some(&mut device),
                WAVE_MAPPER,
                &form,
                None,
                None,
                CALLBACK_NULL,
            )
        })?;
        worked(unsafe { waveOutPause(device) })?;
        Ok(Self {
            device,
            pieces: Vec::new(),
        })
    }

    fn write(&mut self, piece: &[f32]) -> Done {
        let sound = piece
            .iter()
            .map(|one| (one.clamp(-1., 1.) * f32::from(i16::MAX)) as i16)
            .collect::<Vec<_>>();
        let mut piece = (Box::new(WAVEHDR::default()), sound);
        piece.0.lpData = PSTR(piece.1.as_mut_ptr().cast());
        piece.0.dwBufferLength = size_of_val(piece.1.as_slice()) as u32;
        let size = size_of::<WAVEHDR>() as u32;
        worked(unsafe { waveOutPrepareHeader(self.device, piece.0.as_mut(), size) })?;
        let written = worked(unsafe { waveOutWrite(self.device, piece.0.as_mut(), size) });
        self.pieces.push(piece);
        written?;
        if self.pieces.len() == AHEAD {
            self.start()?;
        }
        Ok(())
    }

    fn start(&self) -> Done {
        worked(unsafe { waveOutRestart(self.device) })
    }

    fn plays(&mut self) -> bool {
        let last = self.pieces.last_mut();
        last.is_some_and(|piece| {
            let size = size_of::<WAVEHDR>() as u32;
            let state = unsafe { waveOutUnprepareHeader(self.device, piece.0.as_mut(), size) };
            state == WAVERR_STILLPLAYING
        })
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.device);
            for piece in &mut self.pieces {
                let size = size_of::<WAVEHDR>() as u32;
                waveOutUnprepareHeader(self.device, piece.0.as_mut(), size);
            }
            waveOutClose(self.device);
        }
    }
}

fn play(text: &str, voice: &str, turn: u64) -> Done {
    let mine = || TURN.load(Ordering::Relaxed) == turn;
    let mut output = Output::open()?;
    aloud(text, voice, |piece| {
        if mine() {
            output.write(piece)?;
        }
        Ok(mine())
    })?;
    output.start()?;
    while mine() && output.plays() {
        thread::sleep(LOOKS);
    }
    Ok(())
}

pub fn prepare(voice: &str) {
    if let Err(why) = aloud("Ready.", voice, |_| Ok(true)) {
        eprintln!("the voice did not start: {why}");
    }
}

pub fn say(text: &str, voice: &str) -> u64 {
    let turn = TURN.fetch_add(1, Ordering::Relaxed) + 1;
    let (said, voice) = (text.to_owned(), voice.to_owned());
    thread::spawn(move || {
        if let Err(why) = play(&said, &voice, turn) {
            eprintln!("the answer was not read aloud: {why}");
        }
    });
    lasts(text)
}

fn lasts(text: &str) -> u64 {
    AROUND + LETTER * text.chars().count() as u64
}

pub fn hush() {
    TURN.fetch_add(1, Ordering::Relaxed);
}

pub fn rest(after: Duration) {
    let mut kept = READER.lock().unwrap();
    if kept
        .as_ref()
        .is_some_and(|(_, used)| used.elapsed() >= after)
    {
        *kept = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    #[ignore = "makes the sound of an answer with each voice in SLATE_MODELS, without playing it"]
    fn show_how_fast_an_answer_is_said() {
        let models = PathBuf::from(std::env::var("SLATE_MODELS").unwrap());
        xn::set_num_threads(THREADS);
        *READER.lock().unwrap() = Some((read(&models.join("voice")).unwrap(), Instant::now()));
        for (voice, about) in VOICES {
            prepare(voice);
            for text in [
                "The graphics card is at 61 degrees.",
                "Nothing is planned.",
                "Which one do you mean: Spotify, Discord or Steam?",
                "Which timer do you mean: 15 minutes or 45 minutes?",
                "This sends a message to Sam: I will be ten minutes late. Shall I do it?",
            ] {
                let start = Instant::now();
                let mut first = None;
                let length = aloud(text, voice, |_| {
                    first.get_or_insert_with(|| start.elapsed().as_millis());
                    Ok(true)
                });
                println!(
                    "{voice} ({about}): begins after {} ms, whole after {} ms, {} ms long, thought {}",
                    first.unwrap(),
                    start.elapsed().as_millis(),
                    length.unwrap(),
                    lasts(text)
                );
            }
        }
    }
}
