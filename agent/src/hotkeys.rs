use crate::keys;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY,
};

const TAKEN_WITHIN: Duration = Duration::from_secs(1);

struct Taken<const N: usize> {
    round: u64,
    trouble: [Option<String>; N],
}

pub struct Hotkeys<const N: usize> {
    thread: AtomicU32,
    taken: Mutex<Taken<N>>,
    renewed: Condvar,
}

impl<const N: usize> Hotkeys<N> {
    pub const fn new() -> Self {
        Self {
            thread: AtomicU32::new(0),
            taken: Mutex::new(Taken {
                round: 0,
                trouble: [const { None }; N],
            }),
            renewed: Condvar::new(),
        }
    }

    pub fn trouble(&self) -> [Option<String>; N] {
        self.taken.lock().unwrap().trouble.clone()
    }

    pub fn renew(&self) {
        let thread = self.thread.load(Ordering::Relaxed);
        if thread == 0 {
            return;
        }
        let taken = self.taken.lock().unwrap();
        let round = taken.round;
        if let Err(error) = unsafe { PostThreadMessageW(thread, WM_APP, WPARAM(0), LPARAM(0)) } {
            crate::log::write(&format!("a shortcut stays as it was: {error}"));
            return;
        }
        drop(
            self.renewed
                .wait_timeout_while(taken, TAKEN_WITHIN, |taken| taken.round == round)
                .unwrap(),
        );
    }

    pub fn watch(&self, wanted: impl Fn(usize) -> String, press: impl Fn(usize, VIRTUAL_KEY)) {
        let mut message = MSG::default();
        unsafe {
            let _ = PeekMessageW(&mut message, None, WM_APP, WM_APP, PM_NOREMOVE);
            self.thread.store(GetCurrentThreadId(), Ordering::Relaxed);
        }
        loop {
            let keys: [_; N] = std::array::from_fn(|which| take(which, &wanted(which)));
            {
                let mut taken = self.taken.lock().unwrap();
                taken.trouble = keys.clone().map(Result::err);
                taken.round += 1;
            }
            self.renewed.notify_all();
            let keys = keys.map(|key| key.ok().flatten());
            while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
                if message.message == WM_APP {
                    break;
                }
                let which = message.wParam.0;
                if message.message == WM_HOTKEY
                    && let Some(key) = keys.get(which).copied().flatten()
                {
                    press(which, key);
                }
            }
            for (which, key) in keys.iter().enumerate() {
                if key.is_some() {
                    let _ = unsafe { UnregisterHotKey(None, which as i32) };
                }
            }
        }
    }
}

fn take(which: usize, wanted: &str) -> Result<Option<VIRTUAL_KEY>, String> {
    if wanted.is_empty() {
        return Ok(None);
    }
    let (with, key) = keys::shortcut(wanted)?;
    unsafe { RegisterHotKey(None, which as i32, with | MOD_NOREPEAT, key.0.into()) }
        .map(|()| Some(key))
        .map_err(|_| "Shortcut in use by another program. Choose another".to_owned())
}
