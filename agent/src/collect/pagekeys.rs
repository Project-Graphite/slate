use crate::collect::extrascreen;
use crate::keys;
use crate::overlay::{self, Tone};
use crate::registry::Registry;
use serde_json::json;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_0, VK_1, VK_9, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN,
    VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, SetWindowsHookExW,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
};

const UNASSIGNED: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

static PRESSED: OnceLock<Sender<u32>> = OnceLock::new();
static HELD: AtomicU32 = AtomicU32::new(0);

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0.into()) < 0 }
}

unsafe extern "system" fn hear(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = unsafe { (*(about.0 as *const KBDLLHOOKSTRUCT)).vkCode };
        match what.0 as u32 {
            WM_KEYDOWN
                if (VK_1.0.into()..=VK_9.0.into()).contains(&key)
                    && held(VK_CONTROL)
                    && (held(VK_LWIN) || held(VK_RWIN))
                    && !held(VK_SHIFT)
                    && !held(VK_MENU) =>
            {
                if HELD.swap(key, Ordering::Relaxed) != key
                    && let Some(pressed) = PRESSED.get()
                {
                    let _ = pressed.send(key - u32::from(VK_0.0));
                }
                return LRESULT(1);
            }
            WM_KEYUP if HELD.load(Ordering::Relaxed) == key => HELD.store(0, Ordering::Relaxed),
            _ => {}
        }
    }
    unsafe { CallNextHookEx(None, code, what, about) }
}

fn listen() -> windows::core::Result<()> {
    let mut message = MSG::default();
    unsafe {
        SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(hear),
            Some(GetModuleHandleW(None)?.into()),
            0,
        )?;
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {}
    }
    Ok(())
}

pub fn register(registry: &mut Registry) {
    let config = registry.config.clone();
    registry.always("page-keys", move |hub| {
        let (pressed, presses) = channel();
        if PRESSED.set(pressed).is_err() {
            return;
        }
        thread::spawn(|| {
            if let Err(error) = listen() {
                crate::log::write(&format!("page shortcuts: {error}"));
            }
        });
        for page in presses {
            keys::send(&[
                keys::stroke(UNASSIGNED, false),
                keys::stroke(UNASSIGNED, true),
            ]);
            let turn = json!({"t": "page", "page": page.to_string(), "wake": true});
            if let Err(why) = extrascreen::tell(&hub, &config, &turn) {
                overlay::tell(Tone::Problem, &why);
            }
        }
    });
}
