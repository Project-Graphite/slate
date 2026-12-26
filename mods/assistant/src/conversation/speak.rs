use std::sync::Mutex;
use std::thread;
use windows::Media::SpeechSynthesis::SpeechSynthesizer;
use windows::Storage::Streams::DataReader;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::core::{HSTRING, PCWSTR};

const HEADER: usize = 44;

static SAID: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static VOICE: Mutex<Option<SpeechSynthesizer>> = Mutex::new(None);

fn read_aloud(text: &str) -> windows::core::Result<Vec<u8>> {
    let mut voice = VOICE.lock().unwrap();
    let voice = match &mut *voice {
        Some(voice) => voice,
        none => none.insert(SpeechSynthesizer::new()?),
    };
    let sound = voice
        .SynthesizeTextToStreamAsync(&HSTRING::from(text))?
        .join()?;
    let length = sound.Size()? as u32;
    let reader = DataReader::CreateDataReader(&sound.GetInputStreamAt(0)?)?;
    reader.LoadAsync(length)?.join()?;
    let mut bytes = vec![0; length as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

pub fn prepare() {
    let _ = read_aloud("Ready");
}

fn milliseconds(wave: &[u8]) -> u64 {
    let each_second = wave
        .get(28..32)
        .and_then(|bytes| bytes.try_into().ok())
        .map_or(0, u32::from_le_bytes);
    (wave.len().saturating_sub(HEADER) as u64 * 1_000)
        .checked_div(each_second.into())
        .unwrap_or_default()
}

pub fn say(text: &str) -> u64 {
    let text = text.to_owned();
    let made = thread::spawn(move || read_aloud(&text)).join();
    match made {
        Ok(Ok(wave)) => {
            let length = milliseconds(&wave);
            let mut said = SAID.lock().unwrap();
            hush();
            *said = wave;
            let _ = unsafe {
                PlaySoundW(
                    PCWSTR(said.as_ptr().cast()),
                    None,
                    SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                )
            };
            length
        }
        Ok(Err(error)) => {
            eprintln!("the answer was not read aloud: {}", error.message());
            0
        }
        Err(_) => 0,
    }
}

pub fn hush() {
    let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_ASYNC) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "makes the sound of an answer with the voice of this PC, without playing it"]
    fn show_how_long_an_answer_takes_to_say() {
        prepare();
        for text in ["The graphics card is at 61 degrees.", "Nothing is planned."] {
            let start = std::time::Instant::now();
            let wave = read_aloud(text).unwrap();
            println!(
                "{} ms long, made in {} ms, {} bytes",
                milliseconds(&wave),
                start.elapsed().as_millis(),
                wave.len()
            );
        }
    }
}
