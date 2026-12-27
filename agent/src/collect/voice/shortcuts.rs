use super::change;
use super::listen::{Ask, start, stop};
use crate::config::Config;
use crate::hub::Hub;
use crate::keys;
use crate::overlay::{self, Tone};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY,
};

const TICK: Duration = Duration::from_millis(10);
const TAPPED: Duration = Duration::from_millis(300);
const COMMANDS: usize = 0;
const DICTATION: usize = 1;

static THREAD: AtomicU32 = AtomicU32::new(0);
static TROUBLE: Mutex<[Option<String>; 2]> = Mutex::new([None, None]);

pub fn trouble() -> [Option<String>; 2] {
    TROUBLE.lock().unwrap().clone()
}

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
    renew();
    Ok(())
}

pub fn renew() {
    let thread = THREAD.load(Ordering::Relaxed);
    if thread != 0
        && let Err(error) = unsafe { PostThreadMessageW(thread, WM_APP, WPARAM(0), LPARAM(0)) }
    {
        crate::log::write(&format!("voice: the shortcut stays as it was: {error}"));
    }
}

fn take(config: &Config, which: usize) -> Result<Option<VIRTUAL_KEY>, String> {
    let wanted = config.read(|settings| match which {
        DICTATION => settings.voice.dictation.clone(),
        _ => settings.voice.keys.clone(),
    });
    if wanted.is_empty() || !config.allows("voice") {
        return Ok(None);
    }
    let (with, key) = keys::shortcut(&wanted)?;
    unsafe { RegisterHotKey(None, which as i32, with | MOD_NOREPEAT, key.0.into()) }
        .map(|()| Some(key))
        .map_err(|_| "Another program uses this shortcut. Choose another one".to_owned())
}

pub fn watch(hub: &Arc<Hub>, config: &Config) {
    let mut message = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut message, None, WM_APP, WM_APP, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
    }
    loop {
        let taken = [COMMANDS, DICTATION].map(|which| take(config, which));
        *TROUBLE.lock().unwrap() = taken.clone().map(Result::err);
        let taken = taken.map(|key| key.ok().flatten());
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            if message.message == WM_APP {
                break;
            }
            let which = message.wParam.0;
            if message.message == WM_HOTKEY
                && let Some(key) = taken.get(which).copied().flatten()
            {
                let pressed = Instant::now();
                let how = Ask::Start {
                    dictates: which == DICTATION,
                };
                if let Err(why) = start(hub, config, None, how) {
                    overlay::tell(Tone::Problem, &why);
                    continue;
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
            }
        }
        for (which, key) in taken.iter().enumerate() {
            if key.is_some() {
                let _ = unsafe { UnregisterHotKey(None, which as i32) };
            }
        }
    }
}
