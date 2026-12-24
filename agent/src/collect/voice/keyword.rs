use super::ears::{Ears, RATE};
use super::hold::{Ask, MARGIN, PADDING, Sound, Turn, ask, certain};
use super::phrases::{Piece, optional, pieces};
use super::{change, ready, tell};
use crate::collect::audio;
use crate::collect::library::sound::answer;
use crate::config::Config;
use crate::hub::Hub;
use crate::registry::Pipe;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CHECK: Duration = Duration::from_secs(1);
const RENEWED: Duration = Duration::from_secs(10);
const ECHO: Duration = Duration::from_secs(2);
const CLEAR: f32 = 0.35;
const MORE: usize = RATE as usize / 4 * 2;
const SHORTEST: usize = 4;
const MOST_WORDS: usize = 3;

static CALLED: Mutex<Option<(String, Instant)>> = Mutex::new(None);

fn wanted(config: &Config) -> String {
    if config.allows("voice") {
        config.read(|settings| settings.voice.keyword.clone())
    } else {
        String::new()
    }
}

pub fn announce(hub: &Hub, config: &Config, device: Option<&str>) {
    tell(
        hub,
        device,
        &json!({"t": "voice", "keyword": wanted(config)}),
    );
}

fn proper(typed: &str) -> Result<String, String> {
    let words = pieces(typed)
        .into_iter()
        .map(|piece| match piece {
            Piece::Word(word) => Ok(word.to_lowercase()),
            Piece::Slot(_) => Err("A keyword is plain words, without braces".to_owned()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if words.len() > MOST_WORDS {
        return Err("Use at most three words".to_owned());
    }
    let letters = words
        .iter()
        .filter(|word| !optional(word))
        .map(|word| word.chars().count())
        .sum::<usize>();
    if !words.is_empty() && letters < SHORTEST {
        return Err(
            "Choose a longer word. Short ones are heard by mistake in ordinary talk".to_owned(),
        );
    }
    Ok(words.join(" "))
}

pub fn choose(hub: &Hub, config: &Config, typed: &str) -> Result<(), String> {
    let keyword = proper(typed)?;
    change(config, |kept| kept.keyword = keyword)?;
    announce(hub, config, None);
    Ok(())
}

fn first(device: &str) -> bool {
    let mut called = CALLED.lock().unwrap();
    let echo = called
        .as_ref()
        .is_some_and(|(by, at)| by != device && at.elapsed() < ECHO);
    if !echo {
        *called = Some((device.to_owned(), Instant::now()));
    }
    !echo
}

fn rest(spoken: &[u8], from: usize) -> Vec<u8> {
    let from = from.saturating_sub(PADDING) & !1;
    if spoken.len() > from + MARGIN + MORE {
        spoken[from..].to_vec()
    } else {
        Vec::new()
    }
}

pub fn listen(hub: &Hub, config: &Config, hello: &Value, pipe: &mut dyn Pipe) {
    let device = hello["device"].as_str().unwrap_or_default();
    let keyword = wanted(config);
    if keyword.is_empty() {
        answer(pipe, Err("No keyword is chosen"));
        return;
    }
    audio::prepare();
    let mut ears = match Ears::new() {
        Ok(ears) => ears,
        Err(why) => {
            answer(pipe, Err(&why));
            return;
        }
    };
    if !answer(pipe, Ok("This device listens for the keyword")) {
        return;
    }
    let mut turn = Turn::with(hub, config, Some(device.to_owned()));
    let mut known = ready(config, &turn.near.pages);
    let mut renewed = Instant::now();
    let mut checked = Instant::now();
    let mut sound = Sound::steady();
    if let Err(error) = ears.learn(&keyword, known.says.concat(), &known.lists) {
        crate::log::write(&format!("voice: the keyword: {}", error.message()));
        return;
    }
    loop {
        let Ok(fresh) = pipe.take(Duration::from_millis(100)) else {
            return;
        };
        if checked.elapsed() > CHECK {
            if !pipe.alive() || wanted(config) != keyword {
                return;
            }
            checked = Instant::now();
        }
        sound.add(&fresh);
        if !sound.paused() {
            sound.forget();
            continue;
        }
        if renewed.elapsed() > RENEWED {
            turn = Turn::with(hub, config, Some(device.to_owned()));
            known = ready(config, &turn.near.pages);
            if let Err(error) = ears.learn(&keyword, known.says.concat(), &known.lists) {
                crate::log::write(&format!("voice: the keyword: {}", error.message()));
                return;
            }
            renewed = Instant::now();
        }
        if let Some(said) = sound
            .heard(&ears)
            .filter(|said| said.sure >= CLEAR && first(device))
        {
            if !certain(&known, &said) {
                ask(Ask::Called(
                    device.to_owned(),
                    rest(sound.spoken(), said.from),
                ));
                return;
            }
            turn.act(&known, &said);
        }
        sound.restart();
    }
}

#[cfg(test)]
mod tests {
    use super::super::ears::tests::{spoken, voices};
    use super::super::phrases::{Lists, Named};
    use super::super::ready::READY;
    use super::*;
    use crate::apps;
    use std::collections::HashMap;

    fn tone(milliseconds: usize, loud: f32) -> Vec<u8> {
        (0..RATE as usize / 1_000 * milliseconds)
            .flat_map(|at| {
                let wave = (at as f32 * 0.2).sin() * std::f32::consts::SQRT_2;
                ((wave * loud * 32_768.0) as i16).to_le_bytes()
            })
            .collect()
    }

    fn pauses(sound: &mut Sound, fresh: &[u8]) -> usize {
        fresh
            .chunks(640)
            .filter(|part| {
                sound.add(part);
                let paused = sound.paused();
                if !paused {
                    sound.forget();
                }
                paused
            })
            .count()
    }

    #[test]
    fn a_keyword_is_a_few_plain_words_and_not_too_short() {
        assert_eq!(proper(" Slate! "), Ok("slate".to_owned()));
        assert_eq!(proper("Hey Slate"), Ok("hey slate".to_owned()));
        assert_eq!(proper(""), Ok(String::new()));
        assert!(proper("pc").is_err());
        assert!(proper("my pc").is_err());
        assert!(proper("{app}").is_err());
        assert!(proper("one two three four").is_err());
    }

    #[test]
    fn speech_over_quieter_talk_is_cut_out_on_its_own() {
        let mut sound = Sound::steady();
        for _ in 0..8 {
            assert_eq!(pauses(&mut sound, &tone(250, 0.004)), 0);
            assert_eq!(pauses(&mut sound, &tone(150, 0.002)), 0);
        }
        assert!(sound.spoken().len() <= MARGIN + 640);
        assert_eq!(pauses(&mut sound, &tone(800, 0.05)), 0);
        assert_eq!(pauses(&mut sound, &tone(400, 0.004)), 1);
        let long = sound.spoken().len() / 32;
        assert!((900..=1_100).contains(&long), "{long} ms were cut out");
    }

    #[test]
    fn endless_sound_is_not_kept() {
        let mut sound = Sound::steady();
        pauses(&mut sound, &tone(500, 0.002));
        pauses(&mut sound, &tone(25_000, 0.2));
        assert!(sound.spoken().len() <= RATE as usize * 11 * 2);
    }

    #[test]
    fn only_what_follows_the_keyword_is_passed_on() {
        let spoken = vec![0; 64_000];
        assert_eq!(rest(&spoken, PADDING + 16_000).len(), 48_000);
        assert_eq!(rest(&spoken, PADDING + 60_000).len(), 0);
    }

    #[test]
    #[ignore = "speaks to itself with the voices of this PC, without a sound"]
    fn show_how_the_keyword_is_heard() {
        audio::prepare();
        let keyword = std::env::var("KEYWORD").unwrap_or_else(|_| "slate".to_owned());
        let app = apps::known()
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|app| Named::new(app["id"].clone(), app["name"].as_str().unwrap()))
            .collect();
        let page = ["Home", "Deck", "Agents"]
            .map(|name| Named::new(name.into(), name))
            .to_vec();
        let lists: Lists = HashMap::from([("app", app), ("page", page)]);
        let says = READY
            .iter()
            .flat_map(|one| one.say)
            .map(|say| (*say).to_owned())
            .collect::<Vec<_>>();
        let mut ears = Ears::new().unwrap();
        ears.learn(&keyword, says, &lists).unwrap();
        let voices = voices();
        let show = [
            "He said it was late, and she closed the door. The next song on the radio was slow.",
            "Did you see the game yesterday? I think we should open a window and talk about it.",
            "The state of the roads is bad. Let's play something else tonight, or pause for a while.",
            "It is a clean plate of food, straight from the oven, and the slate roof is old.",
        ]
        .map(|text| spoken(&voices[1], text))
        .concat();
        let sample = |bytes: &[u8], at: usize| {
            let at = at % (bytes.len() / 2) * 2;
            f32::from(i16::from_le_bytes([bytes[at], bytes[at + 1]]))
        };
        let run = |sound: &[u8]| {
            let mut gate = Sound::steady();
            let mut found = Vec::new();
            for part in sound.chunks(640) {
                gate.add(part);
                if !gate.paused() {
                    gate.forget();
                    continue;
                }
                if let Some(said) = gate.heard(&ears).filter(|said| said.sure >= CLEAR) {
                    let rest = rest(gate.spoken(), said.from).len() / 32;
                    found.push((said, rest));
                }
                gate.restart();
            }
            found
        };
        let commands = [
            "",
            "open slack",
            "open discord",
            "next song",
            "pause",
            "volume thirty",
            "lock the pc",
            "show agents",
            "timer ten minutes",
            "screen off",
            "open spotify",
        ];
        for (gain, behind) in [
            (1.0, 0.0),
            (0.1, 0.0),
            (0.1, 0.005),
            (0.1, 0.01),
            (0.1, 0.02),
        ] {
            let (mut woke, mut whole, mut sure, mut tries) = (0, 0, 0, 0);
            for (who, voice) in voices.iter().enumerate() {
                for (at, command) in commands.iter().enumerate() {
                    let said = spoken(voice, &format!("{keyword} {command}"));
                    let (before, start) = (80_000, (at * 5 + who * 3) * 16_000);
                    let mut noise = 1u32;
                    let sound = (0..before + said.len() / 2 + 24_000)
                        .flat_map(|one| {
                            noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                            let hiss = ((noise >> 16) as f32 / 32_768.0 - 1.0) * 20.0;
                            let speaks = (before..before + said.len() / 2).contains(&one);
                            let voice = if speaks {
                                sample(&said, one - before) * gain
                            } else {
                                0.0
                            };
                            ((voice + hiss + sample(&show, start + one) * behind) as i16)
                                .to_le_bytes()
                        })
                        .collect::<Vec<u8>>();
                    let heard = run(&sound);
                    tries += 1;
                    woke += usize::from(!heard.is_empty());
                    let right = heard.iter().find(|(said, _)| said.text == *command);
                    whole += usize::from(right.is_some());
                    sure += usize::from(right.is_some_and(|(said, _)| said.sure >= 0.7));
                    if right.is_none() {
                        println!("  “{keyword} {command}” was heard as {heard:?}");
                    }
                }
            }
            println!(
                "voice at {gain}, talk behind it at {behind}: of {tries}, {woke} woke it, {whole} right, {sure} sure"
            );
        }
        println!("ordinary talk woke it with {:?}", run(&show));
    }
}
