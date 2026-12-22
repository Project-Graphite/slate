use crate::collect::{calendar, discord};
use crate::server::Server;
use crate::window;
use crate::{clipboard, credentials};
use std::ffi::OsStr;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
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
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_NOSOUND, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFY_ICON_MESSAGE, NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, HSTRING, PCWSTR, w};

const ICON_EVENT: u32 = WM_APP + 1;
const REFRESH: u32 = WM_APP + 2;
const PAIR: usize = 1;
const STARTUP: usize = 2;
const FOLDER: usize = 3;
const QUIT: usize = 4;
const WINDOW_ITEM: usize = 9;
const STRATA: usize = 5;
const DISCORD: usize = 6;
const DISCORD_PHONEBOX: usize = 7;
const DISCORD_DISCONNECT: usize = 8;
const FORGET: usize = 100;
const TELL: u32 = WM_APP + 3;
const OPEN: u32 = WM_APP + 4;
const PAIRING: PCWSTR = w!("Pair a tablet with Slate");
const DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static SERVER: OnceLock<Arc<Server>> = OnceLock::new();
static DISPLAYS_OFF: AtomicBool = AtomicBool::new(false);
static SAID: Mutex<String> = Mutex::new(String::new());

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
        "“{name}” wants to control this PC.\n\nPair it only if the tablet shows this code:\n\n{code}"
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
            .map_err(|_| "No tablet is waiting to pair".to_owned())?;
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

pub fn tell(text: &str) {
    text.clone_into(&mut SAID.lock().unwrap());
    post(TELL);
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
    let first_run = server.config.read(|settings| settings.devices.is_empty());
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
        notify_icon(window, NIM_ADD, "");
        if first_run {
            crate::log::write("no tablet is paired yet, so pairing is open");
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        notify_icon(window, NIM_DELETE, "");
    }
    Ok(())
}

unsafe fn notify_icon(window: HWND, action: NOTIFY_ICON_MESSAGE, said: &str) {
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
        if !said.is_empty() {
            data.uFlags |= NIF_INFO;
            data.dwInfoFlags = NIIF_NOSOUND;
            copy("Slate", &mut data.szInfoTitle);
            copy(said, &mut data.szInfo);
        }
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
        "no tablet connected".to_owned()
    } else {
        format!("{} connected", connected.join(", "))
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
            REFRESH => notify_icon(window, NIM_MODIFY, ""),
            TELL => notify_icon(window, NIM_MODIFY, &SAID.lock().unwrap()),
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
                        std::thread::sleep(std::time::Duration::from_millis(300));
                    }
                }
                return LRESULT(1);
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
            WM_DESTROY => PostQuitMessage(0),
            _ if message == taskbar_created() => notify_icon(window, NIM_ADD, ""),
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
        add(MF_STRING, WINDOW_ITEM, "Open Slate");
        add(MF_STRING, PAIR, "Pair a tablet");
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
        let strata = if calendar::connected() {
            "Disconnect Strata"
        } else {
            "Connect Strata"
        };
        add(MF_STRING, STRATA, strata);
        match discord::set_up() {
            None => {
                add(MF_STRING, DISCORD, "Connect Discord");
                if discord::phonebox_has_app() {
                    add(
                        MF_STRING,
                        DISCORD_PHONEBOX,
                        "Use the app you made for PhoneBox",
                    );
                }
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
                "Open Slate on the tablet and choose this PC.\n\nPairing stays open for three minutes.",
            );
        }
        STARTUP => {
            if let Err(error) = toggle_startup() {
                crate::log::write(&format!("start with Windows: {error}"));
            }
        }
        STRATA => {
            std::thread::spawn(|| connect_strata(server));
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
        DISCORD_PHONEBOX => {
            std::thread::spawn(|| {
                report(server.actions.discord.connect(discord::Source::PhoneBox));
            });
        }
        DISCORD_DISCONNECT => {
            std::thread::spawn(|| report(server.actions.discord.disconnect()));
        }
        FOLDER => open(server.config.folder().as_os_str()),
        QUIT => unsafe {
            let _ = DestroyWindow(window);
        },
        item if item >= FORGET => {
            let Some(device) = server
                .config
                .read(|settings| settings.devices.get(item - FORGET).cloned())
            else {
                return;
            };
            if let Err(error) = server.forget(&device.id) {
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

fn connect_strata(server: &Server) {
    if calendar::connected() {
        if let Err(error) = credentials::delete(credentials::STRATA) {
            alert(&error.message());
        }
    } else {
        match calendar::connect(&clipboard::text().unwrap_or_default()) {
            Ok(true) => alert_info("Strata is connected. Its calendar is on the tablet now."),
            Ok(false) => {
                open(calendar::token_page().as_ref());
                alert_info(
                    "Create an access token that can read and change items on the page that just opened and copy it.\n\nThen choose Connect Strata here again.",
                );
            }
            Err(problem) => alert(&problem),
        }
    }
    server.hub.poke("calendar");
}

fn report(done: Result<String, String>) {
    match done {
        Ok(said) => tell(&said),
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
