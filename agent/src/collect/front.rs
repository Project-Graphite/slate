use crate::apps;
use crate::collect::audio::prepare;
use crate::collect::openwindows::{hosted, program_path};
use crate::hub::Hub;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

thread_local! {
    static HUB: RefCell<Option<Arc<Hub>>> = const { RefCell::new(None) };
}

pub fn run(hub: &Arc<Hub>) -> ! {
    loop {
        hub.wait_watched("front");
        let (ready, started) = channel();
        let listening = {
            let hub = hub.clone();
            thread::spawn(move || listen(hub, ready))
        };
        if let Ok(id) = started.recv() {
            hub.wait_for("front", Duration::MAX, |watched| !watched);
            if let Err(error) = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) } {
                crate::log::write(&format!("front: {error}"));
            }
        }
        if listening.join().is_err() {
            crate::log::write("front: the listener stopped");
        }
    }
}

fn listen(hub: Arc<Hub>, ready: Sender<u32>) {
    prepare();
    let mut message = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        HUB.set(Some(hub));
        report(GetForegroundWindow());
        if ready.send(GetCurrentThreadId()).is_ok() {
            SetTimer(None, 0, 1_000, None);
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if message.message == WM_TIMER {
                    report(GetForegroundWindow());
                } else {
                    DispatchMessageW(&message);
                }
            }
        }
        let _ = UnhookWinEvent(hook);
    }
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    report(window);
}

fn report(window: HWND) {
    let Some(path) = program_path(window) else {
        return;
    };
    let state = json!({
        "program": file_name(&path),
        "title": apps::title(&path),
        "full": full_screen(window),
    });
    HUB.with_borrow(|hub| {
        if let Some(hub) = hub {
            hub.publish("front", &state);
        }
    });
}

pub fn file_name(path: &str) -> String {
    path.rsplit('\\')
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase()
}

pub fn full_screen(window: HWND) -> bool {
    let mut class = [0; 32];
    let mut bounds = RECT::default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let length = GetClassNameW(window, &mut class) as usize;
        let name = String::from_utf16_lossy(&class[..length]);
        name != "Progman"
            && name != "WorkerW"
            && GetWindowRect(window, &mut bounds).is_ok()
            && GetMonitorInfoW(
                MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
            .as_bool()
            && covers(&bounds, &monitor.rcMonitor)
    }
}

fn covers(window: &RECT, screen: &RECT) -> bool {
    window.left <= screen.left
        && window.top <= screen.top
        && window.right >= screen.right
        && window.bottom >= screen.bottom
}

pub fn program() -> Option<String> {
    program_path(unsafe { GetForegroundWindow() }).map(|path| file_name(&path))
}

pub fn open() -> Value {
    prepare();
    let mut paths = Vec::<String>::new();
    if let Err(error) = unsafe { EnumWindows(Some(add), LPARAM((&raw mut paths) as isize)) } {
        crate::log::write(&format!("front: {error}"));
    }
    let mut programs = paths
        .iter()
        .map(|path| (apps::title(path), file_name(path)))
        .collect::<Vec<_>>();
    programs.sort_by_key(|(title, program)| (title.to_lowercase(), program.clone()));
    programs.dedup();
    programs
        .into_iter()
        .map(|(title, program)| json!({"program": program, "title": title}))
        .collect()
}

unsafe extern "system" fn add(window: HWND, found: LPARAM) -> BOOL {
    unsafe {
        if IsWindowVisible(window).as_bool()
            && GetWindowTextLengthW(window) > 0
            && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
            && !cloaked(window)
            && let Some(path) = program_path(window)
            && !hosted(&path)
        {
            (*(found.0 as *mut Vec<String>)).push(path);
        }
    }
    true.into()
}

fn cloaked(window: HWND) -> bool {
    let mut hidden = 0u32;
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut hidden).cast(),
            size_of::<u32>() as u32,
        )
    }
    .is_ok()
        && hidden != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_over_the_whole_screen_is_full_screen() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };
        assert!(covers(&screen, &screen));
        assert!(!covers(
            &RECT {
                bottom: 1392,
                ..screen
            },
            &screen
        ));
        assert_eq!(file_name(r"C:\Games\Doom.EXE"), "doom.exe");
    }

    #[test]
    #[ignore = "reads the windows open on this PC"]
    fn show_the_open_programs() {
        println!("{:#}", open());
    }
}
