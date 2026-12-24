use crate::clipboard;
use crate::collect::{bridge, discord, extrascreen, library, pad};
use crate::config::Config;
use crate::overlay;
use crate::server::Server;
use crate::window;
use serde_json::json;
use std::ffi::OsStr;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, OnceLock};
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFY_ICON_MESSAGE,
    NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, HSTRING, PCWSTR, w};

const ICON_EVENT: u32 = WM_APP + 1;
const REFRESH: u32 = WM_APP + 2;
const PAIR: usize = 1;
const REST: usize = 5;
const STARTUP: usize = 2;
const FOLDER: usize = 3;
const QUIT: usize = 4;
const WINDOW_ITEM: usize = 9;
const DISCORD: usize = 6;
const DISCORD_DISCONNECT: usize = 8;
const RING: usize = 40;
const FORGET: usize = 100;
const OPEN: u32 = WM_APP + 4;
const PAIRING: PCWSTR = w!("Pair a device with Slate");
const DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static SERVER: OnceLock<Arc<Server>> = OnceLock::new();
static DISPLAYS_OFF: AtomicBool = AtomicBool::new(false);

pub fn claim_single_instance() -> windows::core::Result<Option<HANDLE>> {
    unsafe {
        let mutex = CreateMutexW(None, true, w!("Local\\ProjectGraphite.Slate"))?;
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Ok(Some(mutex));
        }
        if let Ok(running) = FindWindowW(w!("SlateAgent"), w!("Slate")) {
            let mut process = 0;
            GetWindowThreadProcessId(running, Some(&mut process));
            let _ = AllowSetForegroundWindow(process);
            PostMessageW(Some(running), OPEN, WPARAM(0), LPARAM(0))?;
        }
        Ok(None)
    }
}

pub fn alert(text: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("Slate"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

pub fn confirm_pairing(name: &str, code: &str) -> bool {
    let text = format!(
        "“{name}” wants to control this PC.\n\nPair it only if the device shows this code:\n\n{code}"
    );
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            PAIRING,
            MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST,
        ) == IDOK
    }
}

pub fn answer_pairing(accept: bool) -> Result<(), String> {
    let button = if accept { IDOK } else { IDCANCEL };
    unsafe {
        let asking = FindWindowW(w!("#32770"), PAIRING)
            .map_err(|_| "No device is waiting to pair".to_owned())?;
        PostMessageW(
            Some(asking),
            WM_COMMAND,
            WPARAM(button.0 as usize),
            LPARAM(0),
        )
        .map_err(|error| error.message())
    }
}

pub fn displays_off() -> bool {
    DISPLAYS_OFF.load(Ordering::Relaxed)
}

pub fn quit() {
    post(WM_CLOSE);
}

pub fn refresh() {
    post(REFRESH);
}

fn post(message: u32) {
    let window = WINDOW.load(Ordering::Relaxed);
    if window != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn run(server: Arc<Server>) -> windows::core::Result<()> {
    let config = server.config.clone();
    let _ = SERVER.set(server);
    unsafe {
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: w!("SlateAgent"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class.lpszClassName,
            w!("Slate"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        WINDOW.store(window.0 as isize, Ordering::Relaxed);
        let _ = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        let _ = RegisterPowerSettingNotification(
            HANDLE(window.0),
            &DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        notify_icon(window, NIM_ADD);
        greet(&config, open_window);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        notify_icon(window, NIM_DELETE);
    }
    library::unhush();
    extrascreen::leave(&config);
    Ok(())
}

fn greet(config: &Config, open: impl FnOnce()) {
    if config.read(|settings| settings.devices.is_empty()) {
        crate::log::write("no device is paired yet, so the window opens");
        open();
    }
}

unsafe fn notify_icon(window: HWND, action: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let module = GetModuleHandleW(None).unwrap_or_default();
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: ICON_EVENT,
            hIcon: LoadImageW(
                Some(module.into()),
                PCWSTR(1 as _),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_SHARED,
            )
            .map(|icon| HICON(icon.0))
            .unwrap_or_default(),
            ..Default::default()
        };
        copy(&format!("Slate: {}", status()), &mut data.szTip);
        let _ = Shell_NotifyIconW(action, &data);
    }
}

fn copy(text: &str, to: &mut [u16]) {
    let last = to.len() - 1;
    for (slot, unit) in to[..last].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

fn status() -> String {
    let connected = SERVER
        .get()
        .map(|server| server.hub.connected())
        .unwrap_or_default();
    if connected.is_empty() {
        "no device connected".to_owned()
    } else {
        connected
            .iter()
            .map(|(name, by)| match *by {
                "usb" => format!("{name} connected by USB cable"),
                "wifi" => format!("{name} connected over Wi-Fi"),
                _ => format!("{name} connected"),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            ICON_EVENT if lparam.0 as u32 == WM_RBUTTONUP => show_menu(window),
            ICON_EVENT if lparam.0 as u32 == WM_LBUTTONUP => open_window(),
            OPEN => open_window(),
            REFRESH => notify_icon(window, NIM_MODIFY),
            WM_POWERBROADCAST if wparam.0 as u32 == PBT_POWERSETTINGCHANGE => {
                let setting = &*(lparam.0 as *const POWERBROADCAST_SETTING);
                if setting.PowerSetting == DISPLAY_STATE {
                    DISPLAYS_OFF.store(setting.Data[0] == 0, Ordering::Relaxed);
                    if let Some(server) = SERVER.get() {
                        server.actions.set_dark(displays_off());
                    }
                }
                return LRESULT(1);
            }
            WM_POWERBROADCAST
                if matches!(wparam.0 as u32, PBT_APMSUSPEND | PBT_APMRESUMEAUTOMATIC) =>
            {
                if let Some(server) = SERVER.get() {
                    let asleep = wparam.0 as u32 == PBT_APMSUSPEND;
                    server.actions.set_asleep(asleep);
                    if asleep {
                        bridge::tablet::power_on();
                        std::thread::sleep(std::time::Duration::from_millis(300));
                    }
                }
                return LRESULT(1);
            }
            WM_ENDSESSION if wparam.0 != 0 => {
                if let Some(server) = SERVER.get() {
                    server.actions.set_asleep(true);
                    bridge::tablet::power_on();
                    std::thread::sleep(std::time::Duration::from_millis(300));
                }
            }
            WM_TIMECHANGE => pad::refresh(),
            WM_DISPLAYCHANGE => {
                if let Some(server) = SERVER.get() {
                    std::thread::spawn(|| extrascreen::settle(&server.config));
                }
            }
            WM_WTSSESSION_CHANGE => {
                if let Some(server) = SERVER.get() {
                    match wparam.0 as u32 {
                        WTS_SESSION_LOCK => server.actions.set_locked(true),
                        WTS_SESSION_UNLOCK => server.actions.set_locked(false),
                        _ => {}
                    }
                }
            }
            WM_COMMAND => choose(window, wparam.0 & 0xffff),
            WM_DESTROY => {
                bridge::tablet::power_on();
                PostQuitMessage(0);
            }
            _ if message == taskbar_created() => notify_icon(window, NIM_ADD),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        LRESULT(0)
    }
}

fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn open_window() {
    if let Some(server) = SERVER.get() {
        std::thread::spawn(|| window::open(server));
    }
}

unsafe fn show_menu(window: HWND) {
    let Some(server) = SERVER.get() else { return };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let add = |flags, id, text: &str| {
            let _ = AppendMenuW(menu, flags, id, &HSTRING::from(text));
        };
        add(MF_STRING | MF_GRAYED, 0, &format!("Slate: {}", status()));
        add(MF_SEPARATOR, 0, "");
        for (index, (_, title, snoozes)) in pad::ringing().iter().enumerate().take(5) {
            add(MF_STRING, RING + index * 2, &format!("Stop {title}"));
            if *snoozes {
                add(
                    MF_STRING,
                    RING + index * 2 + 1,
                    &format!("Snooze {title} for 10 minutes"),
                );
            }
        }
        add(MF_STRING, WINDOW_ITEM, "Open Slate");
        add(MF_STRING, PAIR, "Pair a device");
        add(MF_STRING, REST, "Rest the device screens");
        if let Ok(forget) = CreatePopupMenu() {
            let devices = server.config.read(|settings| settings.devices.clone());
            for (index, device) in devices.iter().enumerate() {
                let _ = AppendMenuW(
                    forget,
                    MF_STRING,
                    FORGET + index,
                    &HSTRING::from(device.name.as_str()),
                );
            }
            if !devices.is_empty() {
                add(MF_POPUP, forget.0 as usize, "Forget");
            }
        }
        match discord::set_up() {
            None => {
                add(MF_STRING, DISCORD, "Connect Discord");
            }
            Some(signed_in) => {
                if !signed_in {
                    add(MF_STRING, DISCORD, "Sign in to Discord");
                }
                add(MF_STRING, DISCORD_DISCONNECT, "Disconnect Discord");
            }
        }
        let checked = if starts_with_windows() {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
        add(MF_STRING | checked, STARTUP, "Start with Windows");
        add(MF_STRING, FOLDER, "Open the settings folder");
        add(MF_SEPARATOR, 0, "");
        add(MF_STRING, QUIT, "Quit");
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(window);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, point.x, point.y, None, window, None);
        let _ = DestroyMenu(menu);
    }
}

fn choose(window: HWND, item: usize) {
    let Some(server) = SERVER.get() else { return };
    match item {
        WINDOW_ITEM => open_window(),
        PAIR => {
            server.open_pairing();
            alert_info(
                "Open Slate on the device and choose this PC.\n\nPairing stays open for three minutes.",
            );
        }
        REST => report(server.rest_devices()),
        STARTUP => {
            if let Err(error) = toggle_startup() {
                crate::log::write(&format!("start with Windows: {error}"));
            }
        }
        DISCORD => {
            let source = if discord::set_up().is_some() {
                Some(discord::Source::Saved)
            } else {
                discord::from_text(&clipboard::text().unwrap_or_default())
            };
            match source {
                Some(source) => {
                    std::thread::spawn(|| report(server.actions.discord.connect(source)));
                }
                None => {
                    open("https://discord.com/developers/applications".as_ref());
                    alert_info(
                        "1. On the page that just opened, create an application.\n2. Under OAuth2, add the redirect http://127.0.0.1 and save.\n3. Copy the client ID, a space, then the client secret.\n\nThen choose Connect Discord here again.",
                    );
                }
            }
        }
        DISCORD_DISCONNECT => {
            std::thread::spawn(|| report(server.actions.discord.disconnect()));
        }
        FOLDER => open(server.config.folder().as_os_str()),
        QUIT => unsafe {
            let _ = DestroyWindow(window);
        },
        item if (RING..RING + 10).contains(&item) => {
            let Some((id, _, _)) = pad::ringing().into_iter().nth((item - RING) / 2) else {
                return;
            };
            let act = if (item - RING).is_multiple_of(2) {
                "pad.ring.stop"
            } else {
                "pad.ring.snooze"
            };
            report(
                server
                    .actions
                    .run(&json!({"act": act, "id": id}), &mut Default::default())
                    .map(|said| said.as_str().unwrap_or_default().to_owned()),
            );
        }
        item if item >= FORGET => {
            let Some(device) = server
                .config
                .read(|settings| settings.devices.get(item - FORGET).cloned())
            else {
                return;
            };
            let question = format!("Forget \"{}\"? It has to be paired again.", device.name);
            if unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(question),
                    w!("Slate"),
                    MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND,
                )
            } == IDOK
                && let Err(error) = server.forget(&device.id)
            {
                crate::log::write(&error);
            }
        }
        _ => {}
    }
}

pub fn open(target: &OsStr) {
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

fn report(done: Result<String, String>) {
    match done {
        Ok(said) => overlay::tell(overlay::Tone::Done, &said),
        Err(problem) => alert(&problem),
    }
}

fn alert_info(text: &str) {
    let text = HSTRING::from(text);
    std::thread::spawn(move || unsafe {
        MessageBoxW(
            None,
            &text,
            w!("Slate"),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    });
}

pub fn starts_with_windows() -> bool {
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            w!("Slate"),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
        .is_ok()
    }
}

pub fn set_startup(on: bool) -> windows::core::Result<()> {
    if on == starts_with_windows() {
        Ok(())
    } else {
        toggle_startup()
    }
}

fn toggle_startup() -> windows::core::Result<()> {
    unsafe {
        if starts_with_windows() {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, w!("Slate")).ok();
        }
        let program = std::env::current_exe().unwrap_or_default();
        let value = HSTRING::from(format!("\"{}\"", program.display()));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            w!("Slate"),
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            (value.len() as u32 + 1) * 2,
        )
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Device;

    #[test]
    fn the_window_opens_at_the_start_only_while_no_device_is_paired() {
        let folder = std::env::temp_dir().join(format!("slate-greet-{}", std::process::id()));
        let config = Config::at(folder.clone()).unwrap();
        let mut opened = 0;
        greet(&config, || opened += 1);
        assert_eq!(opened, 1);
        config
            .update(|settings| {
                settings.devices.push(Device {
                    id: "tablet".to_owned(),
                    name: "Tablet".to_owned(),
                    token_hash: String::new(),
                    access: Default::default(),
                });
            })
            .unwrap();
        greet(&config, || opened += 1);
        assert_eq!(opened, 1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
