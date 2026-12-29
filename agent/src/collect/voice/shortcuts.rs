use super::change;
use super::listen::{Ask, start, stop};
use crate::config::Config;
use crate::hotkeys::Hotkeys;
use crate::hub::Hub;
use crate::keys;
use crate::overlay::{self, Tone};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

const TICK: Duration = Duration::from_millis(10);
const TAPPED: Duration = Duration::from_millis(300);
const DICTATION: usize = 1;

pub static KEYS: Hotkeys<2> = Hotkeys::new();

pub fn choose(config: &Config, wanted: &str, dictates: bool) -> Result<(), String> {
    if !wanted.is_empty() {
        keys::shortcut(wanted)?;
    }
    change(config, |kept| {
        wanted.clone_into(if dictates {
            &mut kept.dictation
        } else {
            &mut kept.keys
        });
    })?;
    KEYS.renew();
    Ok(())
}

fn wanted(config: &Config, which: usize) -> String {
    if !config.allows("voice") {
        return String::new();
    }
    config.read(|settings| match which {
        DICTATION => settings.voice.dictation.clone(),
        _ => settings.voice.keys.clone(),
    })
}

pub fn watch(hub: &Arc<Hub>, config: &Config) {
    KEYS.watch(
        |which| wanted(config, which),
        |which, key| {
            let pressed = Instant::now();
            let how = Ask::Start {
                dictates: which == DICTATION,
            };
            if let Err(why) = start(hub, config, None, how) {
                overlay::tell(Tone::Problem, &why);
                return;
            }
            while unsafe { GetAsyncKeyState(key.0.into()) } < 0 {
                thread::sleep(TICK);
            }
            stop(
                hub,
                None,
                Ask::Stop {
                    tap: pressed.elapsed() < TAPPED,
                },
            );
        },
    );
}
