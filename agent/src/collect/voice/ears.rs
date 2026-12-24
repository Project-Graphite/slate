use super::phrases::{Lists, Piece, aloud, optional, pieces, ways};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{WAVE_FORMAT_PCM, WAVEFORMATEX};
use windows::Win32::Media::Speech::{
    ISpObjectToken, ISpObjectTokenCategory, ISpRecoContext, ISpRecoGrammar, ISpRecoResult,
    ISpRecognizer, ISpStream, SPCAT_RECOGNIZERS, SPEI_END_SR_STREAM, SPEI_FALSE_RECOGNITION,
    SPEI_RECOGNITION, SPEVENT, SPEVENTENUM, SPLO_STATIC, SPPROP_PERSISTED_BACKGROUND_ADAPTATION,
    SPPROP_PERSISTED_LANGUAGE_MODEL_ADAPTATION, SPRAF_Active, SPRAF_TopLevel, SPRS_ACTIVE,
    SPRST_ACTIVE_ALWAYS, SPRST_INACTIVE_WITH_PURGE, SPSTATEHANDLE, SPWT_LEXICAL,
    SpInprocRecognizer, SpObjectTokenCategory, SpStream,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Error, GUID, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

pub const RATE: u32 = 16_000;
const WAVE: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
const ENGLISH: [(PCWSTR, u16); 4] = [
    (w!("Language=409"), 0x409),
    (w!("Language=809"), 0x809),
    (w!("Language=1009"), 0x1009),
    (w!("Language=c09"), 0xc09),
];
const ANY_WORD: SPSTATEHANDLE = SPSTATEHANDLE(-3isize as *mut _);
const END: SPSTATEHANDLE = SPSTATEHANDLE(std::ptr::null_mut());
const ALWAYS_KNOWN: [&str; 6] = ["yes", "yes do it", "do it", "no", "cancel", "never mind"];
const PATIENCE: Duration = Duration::from_secs(3);
const OTHER: &str = "other";

pub const FORMAT: WAVEFORMATEX = WAVEFORMATEX {
    wFormatTag: WAVE_FORMAT_PCM as u16,
    nChannels: 1,
    nSamplesPerSec: RATE,
    nAvgBytesPerSec: RATE * 2,
    nBlockAlign: 2,
    wBitsPerSample: 16,
    cbSize: 0,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub text: String,
    pub sure: f32,
    pub from: usize,
}

type Known = (
    String,
    Vec<String>,
    BTreeMap<&'static str, BTreeSet<String>>,
);

pub struct Ears {
    engine: ISpRecognizer,
    context: ISpRecoContext,
    grammar: ISpRecoGrammar,
    language: u16,
    known: Known,
}

fn english() -> Result<Option<(ISpObjectToken, u16)>> {
    unsafe {
        let category: ISpObjectTokenCategory =
            CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
        category.SetId(SPCAT_RECOGNIZERS, false)?;
        for (wanted, language) in ENGLISH {
            let mut token = None;
            category
                .EnumTokens(wanted, PCWSTR::null())?
                .Next(1, &mut token, None)?;
            if let Some(token) = token {
                return Ok(Some((token, language)));
            }
        }
        Ok(None)
    }
}

fn spoken_times() -> Vec<Vec<Piece>> {
    [
        "{count} second",
        "{count} seconds",
        "{count} minute",
        "{count} minutes",
        "{count} hour",
        "{count} hours",
        "{count} and a half minutes",
        "{count} and a half hours",
        "{count} minutes and {count} seconds",
        "{count} hour and {count} minutes",
        "{count} hours and {count} minutes",
        "a minute",
        "an hour",
        "half an hour",
        "half a minute",
        "a quarter of an hour",
        "an hour and a half",
    ]
    .iter()
    .map(|phrase| pieces(phrase))
    .collect()
}

fn spoken_clocks() -> Vec<Vec<Piece>> {
    let ends = ["", " am", " pm", " in the morning", " in the evening"];
    let mut all = Vec::new();
    for time in [
        "{hour}",
        "{hour} {minute}",
        "{hour} o'clock",
        "half past {hour}",
        "quarter past {hour}",
        "quarter to {hour}",
        "{minute} past {hour}",
        "{minute} to {hour}",
    ] {
        all.extend(ends.iter().map(|end| pieces(&format!("{time}{end}"))));
    }
    all.extend(["noon", "midday", "midnight"].map(pieces));
    all
}

impl Ears {
    pub fn new() -> std::result::Result<Self, String> {
        let failed = |error: Error| format!("Windows' speech recogniser: {}", error.message());
        let (token, language) = english()
            .map_err(failed)?
            .ok_or("Windows has no English speech recogniser here")?;
        let made = || -> Result<Self> {
            unsafe {
                let engine: ISpRecognizer =
                    CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL)?;
                engine.SetRecognizer(&token)?;
                for kept in [
                    SPPROP_PERSISTED_BACKGROUND_ADAPTATION,
                    SPPROP_PERSISTED_LANGUAGE_MODEL_ADAPTATION,
                ] {
                    engine.SetPropertyNum(kept, 0)?;
                }
                let context = engine.CreateRecoContext()?;
                context.SetNotifyWin32Event()?;
                let wanted = [SPEI_RECOGNITION, SPEI_FALSE_RECOGNITION, SPEI_END_SR_STREAM]
                    .iter()
                    .fold(1 << 30 | 1 << 33, |all, one| all | 1u64 << one.0);
                context.SetInterest(wanted, wanted)?;
                let grammar = context.CreateGrammar(1)?;
                Ok(Self {
                    engine,
                    context,
                    grammar,
                    language,
                    known: Known::default(),
                })
            }
        };
        made().map_err(failed)
    }

    pub fn learn(&mut self, keyword: &str, phrases: Vec<String>, lists: &Lists) -> Result<()> {
        let names = lists
            .iter()
            .map(|(slot, names)| (*slot, ways(names)))
            .filter(|(_, ways)| !ways.is_empty())
            .collect();
        let known = (keyword.to_owned(), phrases, names);
        if known == self.known {
            return Ok(());
        }
        self.known = Known::default();
        self.write(&known)?;
        self.known = known;
        Ok(())
    }

    fn write(&self, (keyword, phrases, names): &Known) -> Result<()> {
        unsafe { self.grammar.ResetGrammar(self.language)? };
        let numbers =
            |from: u64, to: u64| (from..=to).filter_map(|number| aloud(&number.to_string()));
        let mut rules = BTreeMap::new();
        for (slot, words) in [
            ("number", numbers(0, 100).collect::<Vec<_>>()),
            ("count", numbers(1, 90).collect()),
            ("hour", numbers(1, 24).collect()),
            ("minute", numbers(1, 59).collect()),
        ]
        .into_iter()
        .chain(
            names
                .iter()
                .map(|(slot, ways)| (*slot, ways.iter().cloned().collect())),
        ) {
            let rule = self.rule(slot, 0)?;
            for words in words {
                self.word(rule, END, &words)?;
            }
            rules.insert(slot, rule);
        }
        for (slot, all) in [("time", spoken_times()), ("clock", spoken_clocks())] {
            let rule = self.rule(slot, 0)?;
            for pieces in all {
                self.phrase(rule, &pieces, &rules)?;
            }
            rules.insert(slot, rule);
        }
        let listening = (SPRAF_TopLevel.0 | SPRAF_Active.0) as u32;
        let mut top = self.rule("said", listening)?;
        if !keyword.is_empty() {
            let called = self.state(top)?;
            self.word(top, called, keyword)?;
            self.silent(called, END)?;
            top = called;
            self.phrase(self.rule(OTHER, listening)?, &pieces("{text}"), &rules)?;
        }
        for phrase in ALWAYS_KNOWN {
            self.word(top, END, phrase)?;
        }
        for phrase in phrases {
            let pieces = pieces(phrase);
            let whole = pieces.iter().all(|piece| match piece {
                Piece::Word(_) => true,
                Piece::Slot(slot) => slot == "text" || rules.contains_key(slot.as_str()),
            });
            if whole && !pieces.is_empty() {
                self.phrase(top, &pieces, &rules)?;
            }
        }
        unsafe {
            self.grammar.Commit(0)?;
            self.grammar.LoadDictation(PCWSTR::null(), SPLO_STATIC)?;
            self.grammar
                .SetRuleState(PCWSTR::null(), std::ptr::null_mut(), SPRS_ACTIVE)
        }
    }

    fn rule(&self, name: &str, attributes: u32) -> Result<SPSTATEHANDLE> {
        let mut start = END;
        unsafe {
            self.grammar
                .GetRule(&HSTRING::from(name), 0, attributes, true, &mut start)?;
        }
        Ok(start)
    }

    fn word(&self, from: SPSTATEHANDLE, to: SPSTATEHANDLE, words: &str) -> Result<()> {
        unsafe {
            self.grammar.AddWordTransition(
                from,
                to,
                &HSTRING::from(words),
                w!(" "),
                SPWT_LEXICAL,
                1.0,
                std::ptr::null(),
            )
        }
    }

    fn silent(&self, from: SPSTATEHANDLE, to: SPSTATEHANDLE) -> Result<()> {
        unsafe {
            self.grammar.AddWordTransition(
                from,
                to,
                PCWSTR::null(),
                PCWSTR::null(),
                SPWT_LEXICAL,
                1.0,
                std::ptr::null(),
            )
        }
    }

    fn state(&self, beside: SPSTATEHANDLE) -> Result<SPSTATEHANDLE> {
        let mut fresh = END;
        unsafe { self.grammar.CreateNewState(beside, &mut fresh)? };
        Ok(fresh)
    }

    fn follow(&self, from: SPSTATEHANDLE, to: SPSTATEHANDLE, rule: SPSTATEHANDLE) -> Result<()> {
        unsafe {
            self.grammar
                .AddRuleTransition(from, to, rule, 1.0, std::ptr::null())
        }
    }

    fn phrase(
        &self,
        start: SPSTATEHANDLE,
        pieces: &[Piece],
        rules: &BTreeMap<&str, SPSTATEHANDLE>,
    ) -> Result<()> {
        let mut from = self.state(start)?;
        self.silent(start, from)?;
        for (at, piece) in pieces.iter().enumerate() {
            let to = if at + 1 == pieces.len() {
                END
            } else {
                self.state(start)?
            };
            match piece {
                Piece::Word(word) => {
                    self.word(from, to, word)?;
                    if optional(word) && to != END {
                        self.silent(from, to)?;
                    }
                }
                Piece::Slot(slot) if slot == "text" => {
                    let more = self.state(start)?;
                    self.follow(from, more, ANY_WORD)?;
                    self.follow(more, more, ANY_WORD)?;
                    self.silent(more, to)?;
                }
                Piece::Slot(slot) => self.follow(from, to, rules[slot.as_str()])?,
            }
            from = to;
        }
        Ok(())
    }

    pub fn hear(&self, sound: &[u8]) -> Result<Vec<Said>> {
        unsafe {
            let memory = SHCreateMemStream(Some(sound)).ok_or_else(Error::from_thread)?;
            let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL)?;
            stream.SetBaseStream(&memory, &WAVE, &FORMAT)?;
            self.engine.SetInput(&stream, true)?;
            self.engine.SetRecoState(SPRST_ACTIVE_ALWAYS)?;
            let said = self.said();
            self.engine.SetRecoState(SPRST_INACTIVE_WITH_PURGE)?;
            self.engine.SetInput(None, true)?;
            said
        }
    }

    fn said(&self) -> Result<Vec<Said>> {
        let began = Instant::now();
        let mut all = Vec::new();
        while began.elapsed() < PATIENCE {
            unsafe {
                let _ = self.context.WaitForNotifyEvent(200);
                loop {
                    let mut event = SPEVENT::default();
                    let mut count = 0;
                    self.context.GetEvents(1, &mut event, &mut count)?;
                    if count == 0 {
                        break;
                    }
                    let kind = SPEVENTENUM(event._bitfield & 0xffff);
                    if kind == SPEI_END_SR_STREAM {
                        return Ok(all);
                    }
                    if [SPEI_RECOGNITION, SPEI_FALSE_RECOGNITION].contains(&kind)
                        && event.lParam.0 != 0
                    {
                        all.extend(self.read(&ISpRecoResult::from_raw(event.lParam.0 as *mut _))?);
                    }
                }
            }
        }
        Ok(all)
    }

    fn read(&self, result: &ISpRecoResult) -> Result<Option<Said>> {
        let called = self.known.0.split_whitespace().count();
        unsafe {
            let mut text = PWSTR::null();
            result.GetText(u32::MAX, u32::MAX, false, &mut text, None)?;
            let said = if text.is_null() {
                String::new()
            } else {
                crate::collect::audio::take(text)
            };
            let phrase = result.GetPhrase()?;
            let about = (*phrase).Base;
            let other = !about.Rule.pszName.is_null()
                && about
                    .Rule
                    .pszName
                    .to_string()
                    .is_ok_and(|name| name == OTHER);
            let from = (called > 0 && about.Rule.ulCountOfElements as usize >= called).then(|| {
                let last = &*(*phrase).Base.pElements.add(called - 1);
                about.ullAudioStreamPosition as usize
                    + (last.ulAudioStreamOffset + last.ulAudioSizeBytes) as usize
            });
            CoTaskMemFree(Some(phrase.cast()));
            Ok((!other).then(|| Said {
                text: said.split(' ').skip(called).collect::<Vec<_>>().join(" "),
                sure: about.Rule.SREngineConfidence,
                from: from.unwrap_or_default(),
            }))
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::phrases::{Named, Understood, understand};
    use super::super::ready::READY;
    use super::*;
    use crate::apps;
    use std::collections::HashMap;
    use windows::Win32::Media::Speech::{ISpVoice, SPCAT_VOICES, SPF_DEFAULT, SpVoice};
    use windows::Win32::System::Com::STREAM_SEEK_SET;

    pub fn voices() -> Vec<ISpObjectToken> {
        unsafe {
            let category: ISpObjectTokenCategory =
                CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL).unwrap();
            category.SetId(SPCAT_VOICES, false).unwrap();
            let all = category.EnumTokens(PCWSTR::null(), PCWSTR::null()).unwrap();
            std::iter::from_fn(|| {
                let mut token = None;
                let _ = all.Next(1, &mut token, None);
                token
            })
            .collect()
        }
    }

    pub fn spoken(voice: &ISpObjectToken, text: &str) -> Vec<u8> {
        unsafe {
            let memory = SHCreateMemStream(None).unwrap();
            let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_ALL).unwrap();
            stream.SetBaseStream(&memory, &WAVE, &FORMAT).unwrap();
            let speaker: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL).unwrap();
            speaker.SetVoice(voice).unwrap();
            speaker.SetOutput(&stream, false).unwrap();
            speaker
                .Speak(&HSTRING::from(text), SPF_DEFAULT.0 as u32, None)
                .unwrap();
            let mut length = 0;
            memory
                .Seek(
                    0,
                    windows::Win32::System::Com::STREAM_SEEK_END,
                    Some(&mut length),
                )
                .unwrap();
            memory.Seek(0, STREAM_SEEK_SET, None).unwrap();
            let mut sound = vec![0; length as usize];
            memory
                .Read(sound.as_mut_ptr().cast(), length as u32, None)
                .unwrap();
            sound
        }
    }

    #[test]
    #[ignore = "uses the speech recogniser, voices and apps of this PC, without a sound"]
    fn show_what_the_pc_hears() {
        crate::collect::audio::prepare();
        let apps = apps::known().unwrap();
        let names = |all: &[&str]| {
            all.iter()
                .map(|name| Named::new((*name).into(), name))
                .collect::<Vec<_>>()
        };
        let lists: Lists = HashMap::from([
            (
                "app",
                apps.as_array()
                    .unwrap()
                    .iter()
                    .map(|app| Named::new(app["id"].clone(), app["name"].as_str().unwrap()))
                    .collect(),
            ),
            (
                "page",
                names(&["Home", "Deck", "Agents", "Screen", "System"]),
            ),
            (
                "game",
                names(&["Rocket League", "Call of Duty", "Hades II"]),
            ),
            ("routine", names(&["Focus", "Movie night"])),
        ]);
        let says = READY
            .iter()
            .map(|one| {
                one.say
                    .iter()
                    .map(|say| (*say).to_owned())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let began = Instant::now();
        let mut ears = Ears::new().unwrap();
        println!("ready in {} ms", began.elapsed().as_millis());
        let began = Instant::now();
        ears.learn("", says.concat(), &lists).unwrap();
        println!(
            "learned {} phrases and {} app names in {} ms",
            says.concat().len(),
            ways(&lists["app"]).len(),
            began.elapsed().as_millis()
        );
        let (mut right, mut wrong, mut slowest, mut total) = (0, 0, 0, 0);
        let mut levels = [0; 10];
        for voice in voices() {
            for one in READY.iter() {
                for say in one.say {
                    let text = [
                        ("{number}", "forty"),
                        ("{time}", "twenty minutes"),
                        ("{clock}", "half past seven"),
                        ("{text}", "buy some milk"),
                        ("{app}", "discord"),
                        ("{page}", "agents"),
                        ("{game}", "rocket league"),
                        ("{routine}", "focus"),
                    ]
                    .iter()
                    .fold((*say).to_owned(), |said, (slot, word)| {
                        said.replace(slot, word)
                    });
                    let sound = spoken(&voice, &text);
                    let began = Instant::now();
                    let heard = ears.hear(&sound).unwrap();
                    let took = began.elapsed().as_millis();
                    (slowest, total) = (slowest.max(took), total + took);
                    let best = heard
                        .iter()
                        .max_by(|one, other| one.sure.total_cmp(&other.sure));
                    let known = best.and_then(|said| {
                        match understand(std::slice::from_ref(&said.text), &says, &lists) {
                            Understood::Sure(heard) => Some(READY[heard.at].id),
                            Understood::Unsure(_) => None,
                        }
                    });
                    if known == Some(one.id) {
                        right += 1;
                        levels[((best.unwrap().sure * 10.0) as usize).min(9)] += 1;
                        if best.unwrap().sure < 0.7 && !say.contains("{text}") {
                            println!("“{text}” is right but unsure: {best:?}");
                        }
                    } else {
                        wrong += 1;
                        println!(
                            "“{text}” ({}) was heard as {known:?} {best:?} in {took} ms",
                            one.id
                        );
                    }
                }
            }
        }
        println!(
            "{right} right, {wrong} wrong, by how sure in tenths {levels:?}, {} ms on average, {slowest} ms at most",
            total / (right + wrong)
        );
        for text in [
            "what are you doing tonight",
            "i think we should go now",
            "the next episode starts soon",
            "he said it was fine",
            "did you see the game yesterday",
            "we can talk about it later",
            "that is a nice colour",
            "she opened the door and left",
            "how much does it cost",
        ] {
            println!(
                "“{text}”: {:?}",
                ears.hear(&spoken(&voices()[0], text)).unwrap()
            );
        }
    }
}
