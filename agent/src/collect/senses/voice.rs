use crate::collect::audio;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{WAVE_FORMAT_PCM, WAVEFORMATEX};
use windows::Win32::Media::Speech::{
    ISpRecoResult, ISpRecognizer, ISpStream, SPEI_END_SR_STREAM, SPEI_FALSE_RECOGNITION,
    SPEI_RECOGNITION, SPEVENT, SPEVENTENUM, SPRAF_Active, SPRAF_TopLevel, SPRS_ACTIVE,
    SPSTATEHANDLE, SPWT_LEXICAL, SpInprocRecognizer, SpStream,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IStream};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Error, GUID, HSTRING, Interface, PWSTR, Result, w};

const WAVE: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
const PATIENCE: Duration = Duration::from_secs(6);
const RATE: u32 = 16_000;
const NAME: &str = "slate";
const WHOLE: u32 = u32::MAX;
const RULE: u32 = 1;

fn told(event: SPEVENTENUM) -> u64 {
    1 << event.0 | 1 << 30 | 1 << 33
}

fn stream(sound: &IStream) -> Result<ISpStream> {
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)?;
        stream.SetBaseStream(sound, &WAVE, &format)?;
        Ok(stream)
    }
}

fn heard(result: &ISpRecoResult) -> Result<Option<String>> {
    unsafe {
        let phrase = result.GetPhrase()?;
        let sure = (*phrase).Base.Rule.Confidence >= 0;
        CoTaskMemFree(Some(phrase.cast()));
        let mut text = PWSTR::null();
        result.GetText(WHOLE, WHOLE, true, &mut text, None)?;
        let said = text.to_hstring().to_string();
        CoTaskMemFree(Some(text.0.cast()));
        Ok(said
            .strip_prefix(NAME)
            .filter(|_| sure)
            .map(|command| command.trim().to_owned()))
    }
}

fn recognise(sound: &[u8], commands: &[&str]) -> Result<Option<String>> {
    let sound = unsafe { SHCreateMemStream(Some(sound)) }.ok_or_else(Error::from_thread)?;
    unsafe {
        let recogniser: ISpRecognizer = CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL)?;
        recogniser.SetInput(&stream(&sound)?, false)?;
        let context = recogniser.CreateRecoContext()?;
        context.SetNotifyWin32Event()?;
        let wanted =
            told(SPEI_RECOGNITION) | told(SPEI_FALSE_RECOGNITION) | told(SPEI_END_SR_STREAM);
        context.SetInterest(wanted, wanted)?;
        let grammar = context.CreateGrammar(1)?;
        let mut start = SPSTATEHANDLE::default();
        grammar.GetRule(
            w!("command"),
            RULE,
            (SPRAF_TopLevel.0 | SPRAF_Active.0) as u32,
            true,
            &mut start,
        )?;
        for command in commands {
            grammar.AddWordTransition(
                start,
                SPSTATEHANDLE(null_mut()),
                &HSTRING::from(format!("{NAME} {command}")),
                w!(" "),
                SPWT_LEXICAL,
                1.0,
                null(),
            )?;
        }
        grammar.Commit(0)?;
        grammar.SetRuleIdState(RULE, SPRS_ACTIVE)?;
        let until = Instant::now() + PATIENCE;
        let mut said = None;
        while Instant::now() < until {
            context.WaitForNotifyEvent(200)?;
            loop {
                let mut event = SPEVENT::default();
                let mut count = 0;
                context.GetEvents(1, &mut event, &mut count)?;
                if count == 0 {
                    break;
                }
                let kind = event._bitfield & 0xffff;
                if kind == SPEI_END_SR_STREAM.0 {
                    return Ok(said);
                }
                if kind == SPEI_RECOGNITION.0 || kind == SPEI_FALSE_RECOGNITION.0 {
                    let result = ISpRecoResult::from_raw(event.lParam.0 as *mut _);
                    if kind == SPEI_RECOGNITION.0 {
                        said = said.or(heard(&result)?);
                    }
                }
            }
        }
        Ok(said)
    }
}

pub fn understood(sound: &[u8], commands: &[&str]) -> std::result::Result<Option<String>, String> {
    audio::prepare();
    recognise(sound, commands).map_err(|error| {
        format!(
            "Windows could not listen to the command: {}",
            error.message()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::senses::doing;
    use windows::Win32::Media::Speech::{ISpVoice, SPF_DEFAULT, SpVoice};
    use windows::Win32::System::Com::STREAM_SEEK_SET;

    fn spoken(text: &str) -> Vec<u8> {
        audio::prepare();
        unsafe {
            let sound = SHCreateMemStream(None).unwrap();
            let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL).unwrap();
            voice.SetOutput(&stream(&sound).unwrap(), false).unwrap();
            voice
                .Speak(&HSTRING::from(text), SPF_DEFAULT.0 as u32, None)
                .unwrap();
            sound.Seek(0, STREAM_SEEK_SET, None).unwrap();
            let mut all = Vec::new();
            loop {
                let mut part = vec![0u8; 65_536];
                let mut count = 0;
                sound
                    .Read(
                        part.as_mut_ptr().cast(),
                        part.len() as u32,
                        Some(&mut count),
                    )
                    .unwrap();
                if count == 0 {
                    return all;
                }
                all.extend_from_slice(&part[..count as usize]);
            }
        }
    }

    #[test]
    #[ignore = "needs the speech recogniser of this PC"]
    fn show_what_this_pc_understands() {
        let commands = doing::commands();
        let phrases = commands
            .iter()
            .map(|(phrase, _)| *phrase)
            .collect::<Vec<_>>();
        let mut wrong = Vec::new();
        for phrase in &phrases {
            let said = understood(&spoken(&format!("Slate, {phrase}")), &phrases).unwrap();
            println!("{phrase}: {said:?}");
            if said.as_deref() != Some(phrase) {
                wrong.push(*phrase);
            }
        }
        for other in [
            "The weather is nice today and I am going out",
            "Pause",
            "I saw the plate on the table",
        ] {
            let said = understood(&spoken(other), &phrases).unwrap();
            println!("not a command, {other}: {said:?}");
            assert_eq!(said, None, "{other}");
        }
        assert_eq!(understood(&vec![0; 64_000], &phrases).unwrap(), None);
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}
