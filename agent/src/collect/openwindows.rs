use crate::apps;
use crate::collect::audio::{prepare, process_path};
use crate::collect::extrascreen::guard;
use crate::hub::Hub;
use crate::wait::until;
use serde_json::{Value, json};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow,
    GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed, PostMessageW,
    SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
    SetWindowPos, ShowWindowAsync, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST,
};
use windows::core::{BOOL, w};

const PATIENCE: Duration = Duration::from_secs(3);
const SETTLED: Duration = Duration::from_millis(250);
const FRAME_HOST: &str = r"\applicationframehost.exe";

pub struct Open {
    pub handle: HWND,
    pub title: String,
    path: String,
    pub app: String,
}

#[derive(Default)]
pub struct OpenWindows;

impl OpenWindows {
    pub fn run(&self, hub: &Hub) -> ! {
        prepare();
        hub.collect("windows", Duration::from_millis(700), || Some(state()))
    }

    pub fn act(&self, message: &Value) -> Result<Value, String> {
        prepare();
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let action = message["act"].as_str().unwrap_or_default();
        let (wanted, missing) = match message.get("window") {
            Some(window) => (window.as_u64(), "That window already closed"),
            None if action == "window.front" => return Err(format!("{action} needs window")),
            None => (
                Some(number(unsafe { GetForegroundWindow() })),
                "No window is in front",
            ),
        };
        let open = list()
            .into_iter()
            .find(|open| Some(number(open.handle)) == wanted)
            .ok_or(missing)?;
        let Open { handle, app, .. } = &open;
        let handle = *handle;
        let refused = || format!("Windows did not allow it. {app} may run as administrator");
        let expect = |done: &mut dyn FnMut() -> bool| {
            until(PATIENCE, done).then_some(()).ok_or_else(refused)
        };
        let said = match action {
            "window.front" => front_of(&open)?,
            "window.minimise" => {
                show(
                    handle,
                    if unsafe { GetForegroundWindow() } == handle {
                        SW_MINIMIZE
                    } else {
                        SW_SHOWMINNOACTIVE
                    },
                );
                expect(&mut || minimised(handle))?;
                format!("{app} is minimised")
            }
            "window.maximise" => {
                show(handle, SW_MAXIMIZE);
                expect(&mut || maximised(handle) && !minimised(handle))?;
                format!("{app} is maximised")
            }
            "window.restore" => {
                let shrink = !minimised(handle);
                show(handle, SW_RESTORE);
                expect(&mut || !minimised(handle) && !(shrink && maximised(handle)))?;
                format!("{app} is restored")
            }
            "window.close" => {
                unsafe { PostMessageW(Some(handle), WM_CLOSE, WPARAM(0), LPARAM(0)) }
                    .map_err(|_| refused())?;
                until(PATIENCE, || unsafe {
                    !IsWindow(Some(handle)).as_bool() || !IsWindowVisible(handle).as_bool()
                })
                .then(|| format!("{app} is closed"))
                .ok_or_else(|| format!("{app} is still open. It may be asking you something"))?
            }
            "window.top" => {
                let on = message["value"].as_bool().unwrap_or(!on_top(handle));
                unsafe {
                    SetWindowPos(
                        handle,
                        Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                    )
                }
                .map_err(|_| refused())?;
                expect(&mut || on_top(handle) == on)?;
                if on {
                    format!("{app} stays on top")
                } else {
                    format!("{app} no longer stays on top")
                }
            }
            "window.snap" => {
                let side = match message["side"].as_str() {
                    Some(side @ ("left" | "right")) => side,
                    _ => return Err("window.snap needs side, left or right".to_owned()),
                };
                unshrink(handle).ok_or_else(refused)?;
                let screens = screens();
                let at = screen_of(&screens, handle);
                let target = half(
                    screens.get(at).ok_or("No screen was found")?.1,
                    side == "left",
                );
                if !place(handle, target) {
                    return Err(format!("{app} would not move there"));
                }
                format!("{app} is on the {side} of screen {}", at + 1)
            }
            "window.move" => {
                let screens = screens();
                if screens.len() < 2 {
                    return Err("There is only one screen".to_owned());
                }
                let from = screen_of(&screens, handle);
                let wanted = message["monitor"].as_u64();
                let targets = match wanted {
                    Some(number) => vec![
                        (number as usize)
                            .checked_sub(1)
                            .filter(|to| *to < screens.len())
                            .ok_or_else(|| format!("There is no screen {number}"))?,
                    ],
                    None => (1..screens.len())
                        .map(|step| (from + step) % screens.len())
                        .filter(|to| !guard::is_extra(screens[*to].0))
                        .collect::<Vec<_>>(),
                };
                if targets.is_empty() {
                    return Err("There is only one screen".to_owned());
                }
                let there = guard::by_hand([handle], || carry(handle, &screens, from, targets))
                    .ok_or_else(refused)?;
                match (there, wanted) {
                    (Some(to), _) => format!("{app} is on screen {}", to + 1),
                    (None, Some(number)) => {
                        return Err(format!("{app} would not stay on screen {number}"));
                    }
                    (None, None) => return Err(format!("{app} would not stay on another screen")),
                }
            }
            other => return Err(format!("unknown window action {other}")),
        };
        Ok(said.into())
    }
}

fn carry(
    handle: HWND,
    screens: &[(HMONITOR, RECT)],
    from: usize,
    targets: Vec<usize>,
) -> Option<Option<usize>> {
    let large = maximised(handle);
    unshrink(handle)?;
    let before = frame(handle);
    let there = targets.into_iter().find(|to| {
        place(handle, moved(before, screens[from].1, screens[*to].1));
        std::thread::sleep(SETTLED);
        screen_of(screens, handle) == *to
    });
    if there.is_none() {
        place(handle, before);
    }
    if large {
        show(handle, SW_MAXIMIZE);
        until(PATIENCE, || maximised(handle)).then_some(())?;
    }
    Some(there)
}

pub fn bring_back(handle: HWND, from: HMONITOR, home: Option<HMONITOR>) -> bool {
    let screens = screens();
    let at = |wanted: HMONITOR| screens.iter().position(|(screen, _)| *screen == wanted);
    let main = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    let targets = home
        .into_iter()
        .chain([main])
        .chain(screens.iter().map(|(screen, _)| *screen))
        .filter(|screen| *screen != from)
        .filter_map(at)
        .collect();
    at(from)
        .and_then(|from| carry(handle, &screens, from, targets).flatten())
        .is_some()
}

pub fn front(program_path: &str) -> Result<String, String> {
    prepare();
    let open = list()
        .into_iter()
        .find(|open| open.path.eq_ignore_ascii_case(program_path))
        .ok_or_else(|| format!("{} has no window to show", apps::title(program_path)))?;
    front_of(&open)
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Spot {
    pub path: String,
    pub title: String,
    pub screen: usize,
    pub part: [f64; 4],
    pub minimised: bool,
    pub maximised: bool,
}

fn part(window: RECT, work: RECT) -> [f64; 4] {
    let wide = f64::from((work.right - work.left).max(1));
    let high = f64::from((work.bottom - work.top).max(1));
    [
        f64::from(window.left - work.left) / wide,
        f64::from(window.top - work.top) / high,
        f64::from(window.right - window.left) / wide,
        f64::from(window.bottom - window.top) / high,
    ]
}

fn spread(part: [f64; 4], work: RECT) -> RECT {
    let wide = f64::from(work.right - work.left);
    let high = f64::from(work.bottom - work.top);
    let width = (part[2] * wide).round().min(wide) as i32;
    let height = (part[3] * high).round().min(high) as i32;
    let left = (work.left + (part[0] * wide).round() as i32)
        .clamp(work.left - 8, work.right - width.min(100));
    let top =
        (work.top + (part[1] * high).round() as i32).clamp(work.top, work.bottom - height.min(100));
    RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

fn pick(spots: &[Spot], open: &[(&str, &str)]) -> Vec<Option<usize>> {
    let mut taken = vec![false; open.len()];
    let mut found = vec![None; spots.len()];
    for exact in [true, false] {
        for (spot, chosen) in spots.iter().zip(&mut found) {
            if chosen.is_some() {
                continue;
            }
            *chosen = (0..open.len()).find(|&at| {
                !taken[at]
                    && open[at].0.eq_ignore_ascii_case(&spot.path)
                    && (!exact || open[at].1 == spot.title)
            });
            if let Some(at) = *chosen {
                taken[at] = true;
            }
        }
    }
    found
}

pub fn aware() {
    prepare();
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn arrangement() -> Vec<Spot> {
    aware();
    let screens = screens();
    list()
        .into_iter()
        .filter(|open| !open.path.is_empty())
        .map(|open| {
            let screen = screen_of(&screens, open.handle);
            let placed = frame(open.handle);
            Spot {
                screen,
                part: screens
                    .get(screen)
                    .map_or_else(Default::default, |(_, work)| part(placed, *work)),
                minimised: minimised(open.handle),
                maximised: maximised(open.handle),
                title: open.title,
                path: open.path,
            }
        })
        .collect()
}

pub fn called(spots: &[Spot]) -> String {
    let mut seen = spots
        .iter()
        .filter(|spot| !spot.minimised)
        .map(|spot| {
            let size = if spot.maximised {
                1.0
            } else {
                spot.part[2] * spot.part[3]
            };
            (size, apps::title(&spot.path))
        })
        .collect::<Vec<_>>();
    seen.sort_by(|one, other| other.0.total_cmp(&one.0));
    let mut names = seen.into_iter().map(|(_, name)| name).collect::<Vec<_>>();
    let mut known = std::collections::HashSet::new();
    names.retain(|name| known.insert(name.clone()));
    names.truncate(2);
    if names.is_empty() {
        "My windows".to_owned()
    } else {
        names.join(" and ")
    }
}

pub fn areas() -> Vec<[i32; 4]> {
    aware();
    screens()
        .into_iter()
        .map(|(_, work)| {
            [
                work.left,
                work.top,
                work.right - work.left,
                work.bottom - work.top,
            ]
        })
        .collect()
}

pub fn coming_from(spots: &[Spot], now: &[Spot]) -> Vec<Option<usize>> {
    let open = now
        .iter()
        .map(|spot| (spot.path.as_str(), spot.title.as_str()))
        .collect::<Vec<_>>();
    pick(spots, &open)
}

pub fn arrange(spots: &[Spot]) -> Result<String, String> {
    aware();
    let open = list();
    let screens = screens();
    let names = open
        .iter()
        .map(|open| (open.path.as_str(), open.title.as_str()))
        .collect::<Vec<_>>();
    let picked = pick(spots, &names);
    let moved = picked.iter().flatten().map(|at| open[*at].handle);
    guard::by_hand(moved, || put_back(spots, &picked, &open, &screens))
}

fn put_back(
    spots: &[Spot],
    picked: &[Option<usize>],
    open: &[Open],
    screens: &[(HMONITOR, RECT)],
) -> Result<String, String> {
    let (mut placed, mut stuck) = (0, Vec::new());
    for (spot, at) in spots.iter().zip(picked) {
        let Some(window) = at.map(|at| &open[at]) else {
            continue;
        };
        let handle = window.handle;
        let (_, work) = screens
            .get(spot.screen.min(screens.len().saturating_sub(1)))
            .ok_or("No screen was found")?;
        let done = if spot.minimised {
            show(handle, SW_SHOWMINNOACTIVE);
            until(PATIENCE, || minimised(handle))
        } else {
            let normal = unshrink(handle).is_some();
            let moved = normal && place(handle, spread(spot.part, *work));
            if moved && spot.maximised {
                show(handle, SW_MAXIMIZE);
                until(PATIENCE, || maximised(handle))
            } else {
                moved || spot.maximised
            }
        };
        if done {
            placed += 1;
        } else {
            stuck.push(window.app.clone());
        }
    }
    let gone = spots.len() - placed - stuck.len();
    let mut said = format!("{placed} of {} windows are back", spots.len());
    if gone > 0 {
        said.push_str(&format!(", {gone} are not open"));
    }
    if stuck.is_empty() {
        Ok(said)
    } else {
        Err(format!("{said}. {} would not move", stuck.join(", ")))
    }
}

pub fn shown(program: &str) -> Option<Open> {
    list().into_iter().find(|open| {
        !minimised(open.handle)
            && open
                .path
                .rsplit('\\')
                .next()
                .is_some_and(|file| file.to_ascii_lowercase().starts_with(program))
    })
}

pub fn front_of(open: &Open) -> Result<String, String> {
    let handle = open.handle;
    if minimised(handle) {
        show(handle, SW_RESTORE);
    }
    let take = || {
        let _ = unsafe { SetForegroundWindow(handle) };
        until(Duration::from_millis(500), || {
            (unsafe { GetForegroundWindow() }) == handle && !minimised(handle)
        })
    };
    if !take() {
        nudge();
        if !take() {
            return Err(format!(
                "Windows did not let {} come to the front",
                open.app
            ));
        }
    }
    Ok(format!("{} is in front", open.app))
}

fn nudge() {
    let still = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: MOUSEEVENTF_MOVE,
                ..Default::default()
            },
        },
    };
    unsafe { SendInput(&[still], size_of::<INPUT>() as i32) };
}

fn state() -> Value {
    let screens = screens();
    let front = unsafe { GetForegroundWindow() };
    let windows = list()
        .into_iter()
        .map(|open| {
            apps::remember_program(&open.app, &open.path);
            json!({
                "id": number(open.handle),
                "title": open.title,
                "app": open.app,
                "entry": apps::entry(&open.path, &open.app),
                "monitor": screen_of(&screens, open.handle) + 1,
                "minimised": minimised(open.handle),
                "maximised": maximised(open.handle),
                "front": open.handle == front,
                "top": on_top(open.handle),
            })
        })
        .collect::<Vec<_>>();
    json!({"monitors": screens.len(), "windows": windows})
}

unsafe extern "system" fn keep_window(handle: HWND, list: LPARAM) -> BOOL {
    unsafe { (*(list.0 as *mut Vec<HWND>)).push(handle) };
    true.into()
}

fn handles() -> Vec<HWND> {
    let mut handles = Vec::<HWND>::new();
    let _ = unsafe { EnumWindows(Some(keep_window), LPARAM((&raw mut handles) as isize)) };
    handles.retain(|handle| unsafe { IsWindowVisible(*handle) }.as_bool());
    handles
}

pub struct Shown {
    pub handle: HWND,
    pub title: String,
    pub path: String,
    pub shrunk: bool,
}

pub fn of(wanted: impl Fn(&str) -> bool) -> Vec<Shown> {
    handles()
        .into_iter()
        .filter_map(|handle| {
            let path = program_path(handle).filter(|path| wanted(path))?;
            Some(Shown {
                handle,
                title: title(handle),
                path,
                shrunk: minimised(handle),
            })
        })
        .collect()
}

pub fn list() -> Vec<Open> {
    handles().into_iter().filter_map(read).collect()
}

pub fn places() -> Vec<(HWND, Option<HMONITOR>)> {
    handles()
        .into_iter()
        .filter(|handle| is_app(*handle, false, &title(*handle)))
        .map(|handle| {
            let there = !cloaked(handle) && !minimised(handle);
            let screen =
                there.then(|| unsafe { MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST) });
            (handle, screen)
        })
        .collect()
}

pub fn title(handle: HWND) -> String {
    text(|buffer| unsafe { GetWindowTextW(handle, buffer) })
}

fn cloaked(handle: HWND) -> bool {
    let mut cloaked = 0u32;
    let _ = unsafe {
        DwmGetWindowAttribute(
            handle,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    cloaked != 0
}

fn is_app(handle: HWND, cloaked: bool, title: &str) -> bool {
    let owned = unsafe { GetWindow(handle, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
    listed(cloaked, title, style(handle), owned)
        && text(|buffer| unsafe { GetClassNameW(handle, buffer) }) != "Progman"
}

fn read(handle: HWND) -> Option<Open> {
    let title = title(handle);
    if !is_app(handle, cloaked(handle), &title) {
        return None;
    }
    let path = program_path(handle).unwrap_or_default();
    let app = if path.is_empty() || hosted(&path) {
        title.clone()
    } else {
        apps::title(&path)
    };
    Some(Open {
        handle,
        title,
        path,
        app,
    })
}

pub fn front_entry() -> Option<String> {
    let open = read(unsafe { GetForegroundWindow() })?;
    apps::entry(&open.path, &open.app)
}

pub fn program_path(handle: HWND) -> Option<String> {
    let path = process_path(process(handle))?;
    if !hosted(&path) {
        return Some(path);
    }
    match unsafe { FindWindowExW(Some(handle), None, w!("Windows.UI.Core.CoreWindow"), None) } {
        Ok(inner) => process_path(process(inner)),
        Err(_) => Some(path),
    }
}

pub fn hosted(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(FRAME_HOST)
}

fn listed(cloaked: bool, title: &str, style: u32, owned: bool) -> bool {
    let has = |flag: u32| style & flag != 0;
    !cloaked
        && !title.is_empty()
        && (has(WS_EX_APPWINDOW.0)
            || !(owned || has(WS_EX_TOOLWINDOW.0) || has(WS_EX_NOACTIVATE.0)))
}

fn text(read: impl FnOnce(&mut [u16]) -> i32) -> String {
    let mut buffer = [0; 512];
    let length = read(&mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

pub fn number(handle: HWND) -> u64 {
    handle.0 as usize as u64
}

fn process(handle: HWND) -> u32 {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(handle, Some(&mut id)) };
    id
}

fn style(handle: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(handle, GWL_EXSTYLE) as u32 }
}

fn on_top(handle: HWND) -> bool {
    style(handle) & WS_EX_TOPMOST.0 != 0
}

pub fn minimised(handle: HWND) -> bool {
    unsafe { IsIconic(handle) }.as_bool()
}

fn maximised(handle: HWND) -> bool {
    unsafe { IsZoomed(handle) }.as_bool()
}

fn show(handle: HWND, how: windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD) {
    let _ = unsafe { ShowWindowAsync(handle, how) };
}

fn unshrink(handle: HWND) -> Option<()> {
    for _ in 0..2 {
        if !minimised(handle) && !maximised(handle) {
            break;
        }
        let was = (minimised(handle), maximised(handle));
        show(handle, SW_SHOWNOACTIVATE);
        until(PATIENCE, || (minimised(handle), maximised(handle)) != was).then_some(())?;
    }
    (!minimised(handle) && !maximised(handle)).then_some(())
}

unsafe extern "system" fn keep_screen(
    screen: HMONITOR,
    _: HDC,
    _: *mut RECT,
    list: LPARAM,
) -> BOOL {
    let mut about = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(screen, &mut about) }.as_bool() {
        unsafe { (*(list.0 as *mut Vec<(HMONITOR, RECT)>)).push((screen, about.rcWork)) };
    }
    true.into()
}

pub fn screens() -> Vec<(HMONITOR, RECT)> {
    let mut screens = Vec::<(HMONITOR, RECT)>::new();
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(keep_screen),
            LPARAM((&raw mut screens) as isize),
        )
    };
    screens.sort_by_key(|(_, work)| (work.left, work.top));
    screens
}

pub fn screen_of(screens: &[(HMONITOR, RECT)], handle: HWND) -> usize {
    let found = unsafe { MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST) };
    screens
        .iter()
        .position(|(screen, _)| *screen == found)
        .unwrap_or_default()
}

fn outer(handle: HWND) -> RECT {
    let mut rect = RECT::default();
    let _ = unsafe { GetWindowRect(handle, &mut rect) };
    rect
}

fn frame(handle: HWND) -> RECT {
    let mut rect = RECT::default();
    let seen = unsafe {
        DwmGetWindowAttribute(
            handle,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        )
    };
    if seen.is_ok() { rect } else { outer(handle) }
}

fn place(handle: HWND, wanted: RECT) -> bool {
    (0..2).any(|_| {
        let target = widened(wanted, outer(handle), frame(handle));
        let _ = unsafe {
            SetWindowPos(
                handle,
                None,
                target.left,
                target.top,
                target.right - target.left,
                target.bottom - target.top,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            )
        };
        until(Duration::from_millis(600), || {
            let now = frame(handle);
            (now.left - wanted.left).abs() <= 2 && (now.top - wanted.top).abs() <= 2
        })
    })
}

fn widened(wanted: RECT, outer: RECT, frame: RECT) -> RECT {
    RECT {
        left: wanted.left - (frame.left - outer.left),
        top: wanted.top - (frame.top - outer.top),
        right: wanted.right + (outer.right - frame.right),
        bottom: wanted.bottom + (outer.bottom - frame.bottom),
    }
}

fn half(work: RECT, left: bool) -> RECT {
    let middle = work.left + (work.right - work.left) / 2;
    if left {
        RECT {
            right: middle,
            ..work
        }
    } else {
        RECT {
            left: middle,
            ..work
        }
    }
}

fn moved(window: RECT, from: RECT, to: RECT) -> RECT {
    let scale = |value: i32, old: i32, new: i32| {
        (i64::from(value) * i64::from(new) / i64::from(old.max(1))) as i32
    };
    let (from_wide, from_high) = (from.right - from.left, from.bottom - from.top);
    let (to_wide, to_high) = (to.right - to.left, to.bottom - to.top);
    let wide = scale(window.right - window.left, from_wide, to_wide).min(to_wide);
    let high = scale(window.bottom - window.top, from_high, to_high).min(to_high);
    let left = (to.left + scale(window.left - from.left, from_wide, to_wide))
        .clamp(to.left, to.right - wide);
    let top =
        (to.top + scale(window.top - from.top, from_high, to_high)).clamp(to.top, to.bottom - high);
    RECT {
        left,
        top,
        right: left + wide,
        bottom: top + high,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOWNA, ShowWindow,
        WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn only_windows_a_person_would_switch_to_are_listed() {
        assert!(listed(false, "Notes", 0, false));
        assert!(!listed(true, "Notes", 0, false));
        assert!(!listed(false, "", 0, false));
        assert!(!listed(false, "Palette", WS_EX_TOOLWINDOW.0, false));
        assert!(!listed(false, "Dialog", 0, true));
        assert!(listed(false, "Dialog", WS_EX_APPWINDOW.0, true));
    }

    #[test]
    fn halves_and_moves_stay_inside_the_work_area() {
        let wide = rect(0, 0, 2000, 1000);
        let small = rect(-1000, 0, 0, 500);
        assert_eq!(half(wide, true), rect(0, 0, 1000, 1000));
        assert_eq!(half(wide, false), rect(1000, 0, 2000, 1000));
        assert_eq!(
            moved(rect(200, 100, 1200, 600), wide, small),
            rect(-900, 50, -400, 300)
        );
        assert_eq!(moved(rect(-50, -50, 2100, 1100), wide, small), small);
        assert_eq!(
            widened(
                rect(0, 0, 100, 100),
                rect(3, 10, 217, 210),
                rect(10, 10, 210, 203)
            ),
            rect(-7, 0, 107, 107)
        );
    }

    #[test]
    fn a_saved_place_fits_another_screen_and_finds_its_window_again() {
        let wide = rect(0, 0, 2000, 1000);
        let kept = part(rect(1000, 0, 2000, 500), wide);
        assert_eq!(spread(kept, rect(-1000, 0, 0, 800)), rect(-500, 0, 0, 400));
        let spot = |path: &str, title: &str| Spot {
            path: path.to_owned(),
            title: title.to_owned(),
            ..Spot::default()
        };
        let spots = [
            spot("a.exe", "old"),
            spot("a.exe", "Mail"),
            spot("b.exe", "x"),
        ];
        let open = [("A.EXE", "Mail"), ("a.exe", "new")];
        assert_eq!(pick(&spots, &open), [Some(1), Some(0), None]);
    }

    #[test]
    fn the_host_of_store_apps_is_not_taken_for_a_program() {
        assert!(hosted(r"C:\Windows\System32\ApplicationFrameHost.exe"));
        assert!(!hosted(r"C:\Windows\System32\notepad.exe"));
    }

    #[test]
    fn a_window_must_be_named_and_still_open() {
        let windows = OpenWindows;
        assert!(windows.act(&json!({"act": "window.front"})).is_err());
        assert!(
            windows
                .act(&json!({"act": "window.close", "window": 1}))
                .unwrap_err()
                .contains("already closed")
        );
    }

    #[test]
    #[ignore = "reads this PC's open windows"]
    fn show_the_open_windows() {
        prepare();
        println!("{:#}", state());
    }

    #[test]
    #[ignore = "opens a window of its own on this PC and moves it around without taking focus"]
    fn a_window_of_our_own_can_be_driven() {
        let (made, id) = channel();
        let (stop, stopped) = channel::<()>();
        let owner = std::thread::spawn(move || unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let handle = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Slate window test"),
                WS_OVERLAPPEDWINDOW,
                100,
                100,
                640,
                480,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = ShowWindow(handle, SW_SHOWNA);
            made.send(number(handle)).unwrap();
            let mut message = MSG::default();
            while stopped.try_recv().is_err() {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    if message.message == WM_CLOSE {
                        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(handle);
                    }
                    DispatchMessageW(&message);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        let id = id.recv().unwrap();
        std::thread::sleep(Duration::from_secs(4));
        let windows = OpenWindows;
        let run = |act: &str, extra: Value| {
            let mut message = json!({"act": act, "window": id});
            if let Some(extra) = extra.as_object() {
                message.as_object_mut().unwrap().extend(extra.clone());
            }
            let said = windows.act(&message);
            println!("{act}: {said:?}");
            said
        };
        let results = [
            run("window.top", json!({"value": true})),
            run("window.top", json!({})),
            run("window.snap", json!({"side": "left"})),
            run("window.snap", json!({"side": "right"})),
            run("window.move", json!({"monitor": 2})),
            run("window.move", json!({"monitor": 3})),
            run("window.move", json!({})),
            run("window.minimise", json!({})),
            run("window.restore", json!({})),
            run("window.close", json!({})),
        ];
        stop.send(()).unwrap();
        owner.join().unwrap();
        assert!(results.iter().all(Result::is_ok));
    }
}
