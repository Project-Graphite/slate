use super::{audio, privacy};
use crate::keys;
use crate::registry::Registry;
use crate::wait::until;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

const PATIENCE: Duration = Duration::from_secs(3);

pub fn register(registry: &mut Registry) {
    registry.topic("dictation", |hub| {
        audio::prepare();
        hub.collect("dictation", Duration::from_secs(1), || {
            running().ok().map(|running| json!({"running": running}))
        })
    });
    registry.family("dictation", &["dictation"], |message| {
        audio::prepare();
        change(message["act"].as_str().unwrap_or_default(), running, || {
            keys::press("win+h").map(drop)
        })
    });
}

fn running() -> Result<bool, String> {
    let microphones: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|error| error.message())?;
    Ok(privacy::recording(&microphones)
        .map_err(|error| error.message())?
        .iter()
        .any(|path| voice_typing(path)))
}

fn voice_typing(path: &str) -> bool {
    Path::new(path).file_name().is_some_and(|name| {
        ["TextInputHost.exe", "SpeechRuntime.exe"]
            .iter()
            .any(|host| name.eq_ignore_ascii_case(host))
    })
}

fn change(
    action: &str,
    running: impl Fn() -> Result<bool, String>,
    press: impl FnOnce() -> Result<(), String>,
) -> Result<Value, String> {
    let before = running()?;
    let wanted = match action {
        "dictation.start" => true,
        "dictation.stop" => false,
        "dictation.toggle" => !before,
        other => return Err(format!("Slate does not know {other}")),
    };
    if before != wanted {
        press()?;
        if !until(PATIENCE, || running() == Ok(wanted)) {
            return Err(if wanted {
                "Windows voice typing did not start. Click in a text box on the PC first"
            } else {
                "Voice typing is still listening"
            }
            .to_owned());
        }
    }
    Ok(if wanted {
        "Voice typing is listening on the PC"
    } else {
        "Voice typing stopped"
    }
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn the_keys_are_pressed_only_when_something_has_to_change() {
        let listening = Cell::new(false);
        let pressed = Cell::new(0);
        let press = || {
            pressed.set(pressed.get() + 1);
            listening.set(!listening.get());
            Ok(())
        };
        let ask = |action: &str| change(action, || Ok(listening.get()), press);
        assert_eq!(ask("dictation.stop").unwrap(), "Voice typing stopped");
        assert_eq!(pressed.get(), 0);
        assert!(ask("dictation.toggle").is_ok() && listening.get());
        assert!(ask("dictation.start").is_ok());
        assert!(ask("dictation.toggle").is_ok() && !listening.get());
        assert_eq!(pressed.get(), 2);
    }

    #[test]
    fn only_windows_voice_typing_counts() {
        assert!(voice_typing(
            r"C:\Windows\SystemApps\host\TextInputHost.exe"
        ));
        assert!(!voice_typing(r"C:\Apps\recorder.exe"));
    }
}
