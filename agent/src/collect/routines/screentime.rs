use super::world::{self, idle_seconds};
use crate::apps;
use crate::collect::audio::{prepare, process_path};
use crate::config::{self, Config};
use crate::hub::Hub;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::thread;
use std::time::Instant;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetTimer,
    WINEVENT_OUTOFCONTEXT, WM_QUIT, WM_TIMER,
};

const KEPT_DAYS: u64 = 30;
const BEAT_MS: u32 = 60_000;
const LONGEST: u64 = 90;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Timing {
    pub on: bool,
    pub idle: u64,
    pub ignore: Vec<String>,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            on: false,
            idle: 5,
            ignore: Vec::new(),
        }
    }
}

type Days = BTreeMap<u64, BTreeMap<String, u64>>;

#[derive(Default)]
struct Shared {
    days: Mutex<Days>,
    wake: Condvar,
    listening: Mutex<Option<u32>>,
}

static SHARED: LazyLock<Shared> = LazyLock::new(Shared::default);

struct Watch {
    config: Arc<Config>,
    hub: Arc<Hub>,
    app: String,
    since: Instant,
}

thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

fn counted(elapsed: u64, idle: u64, limit: u64) -> u64 {
    let elapsed = elapsed.min(LONGEST);
    elapsed - elapsed.min(idle.saturating_sub(limit))
}

fn ignored(app: &str, ignore: &[String]) -> bool {
    let app = app.to_lowercase();
    ignore
        .iter()
        .any(|one| !one.trim().is_empty() && app.contains(&one.trim().to_lowercase()))
}

fn today() -> u64 {
    let day = world::clock().day;
    let date = format!(
        "{:04}-{:02}-{:02}T00:00:00",
        day / 10_000,
        day / 100 % 100,
        day % 100
    );
    world::epoch_ms(&date).unwrap_or_default() / 86_400_000
}

fn add(days: &mut Days, day: u64, app: &str, seconds: u64) {
    days.retain(|known, _| *known + KEPT_DAYS > day);
    if seconds > 0 && !app.is_empty() {
        *days
            .entry(day)
            .or_default()
            .entry(app.to_owned())
            .or_default() += seconds;
    }
}

fn account(watch: &mut Watch) {
    let timing = watch.config.read(|settings| settings.routines.time.clone());
    let locked = watch.hub.last("pc").is_some_and(|pc| pc["locked"] == true);
    let elapsed = watch.since.elapsed().as_secs();
    if elapsed == 0 {
        return;
    }
    watch.since = Instant::now();
    if locked || ignored(&watch.app, &timing.ignore) {
        return;
    }
    let mut days = SHARED.days.lock().unwrap();
    add(
        &mut days,
        today(),
        &watch.app,
        counted(elapsed, idle_seconds(), timing.idle * 60),
    );
}

fn keep(config: &Config, days: &Days) {
    let written = serde_json::to_vec(days)
        .map_err(std::io::Error::from)
        .and_then(|bytes| config::write(&config.folder().join("time.json"), &bytes));
    if let Err(error) = written {
        crate::log::write(&format!("computer time was not kept: {error}"));
    }
}

fn front(window: HWND) -> String {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process_path(process)
        .filter(|path| {
            let path = path.to_ascii_lowercase();
            !path.ends_with(r"\lockapp.exe") && !path.ends_with(r"\pickerhost.exe")
        })
        .map(|path| apps::title(&path))
        .unwrap_or_default()
}

fn turn(window: Option<HWND>) {
    WATCH.with_borrow_mut(|watch| {
        if let Some(watch) = watch {
            account(watch);
            match window {
                Some(window) => watch.app = front(window),
                None => keep(&watch.config, &SHARED.days.lock().unwrap()),
            }
        }
    });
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
    turn(Some(window));
}

fn listen(config: Arc<Config>, hub: Arc<Hub>) {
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
        SetTimer(None, 0, BEAT_MS, None);
        WATCH.set(Some(Watch {
            app: front(GetForegroundWindow()),
            config,
            hub,
            since: Instant::now(),
        }));
        *SHARED.listening.lock().unwrap() = Some(GetCurrentThreadId());
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message == WM_TIMER {
                turn(None);
            }
            DispatchMessageW(&message);
        }
        turn(None);
        let _ = UnhookWinEvent(hook);
    }
}

pub fn run(config: &Arc<Config>, hub: &Arc<Hub>) -> ! {
    if let Ok(bytes) = fs::read(config.folder().join("time.json")) {
        match serde_json::from_slice(&bytes) {
            Ok(days) => *SHARED.days.lock().unwrap() = days,
            Err(error) => crate::log::write(&format!("computer time is unreadable: {error}")),
        }
    }
    loop {
        let mut listening = SHARED.listening.lock().unwrap();
        while !(config.allows("screentime") && config.read(|settings| settings.routines.time.on)) {
            listening = SHARED.wake.wait(listening).unwrap();
        }
        drop(listening);
        let (config, hub) = (config.clone(), hub.clone());
        if thread::spawn(move || listen(config, hub)).join().is_err() {
            crate::log::write("computer time: the listener stopped");
        }
    }
}

fn sum<'a>(days: impl Iterator<Item = &'a BTreeMap<String, u64>>) -> Vec<Value> {
    let mut total = BTreeMap::<&str, u64>::new();
    for day in days {
        for (app, seconds) in day {
            *total.entry(app).or_default() += seconds;
        }
    }
    let mut total = total.into_iter().collect::<Vec<_>>();
    total.sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
    total
        .into_iter()
        .map(|(app, seconds)| json!({"app": app, "seconds": seconds}))
        .collect()
}

fn report(days: &Days, today: u64, timing: &Timing) -> Value {
    let week = (today.saturating_sub(6)..=today).collect::<Vec<_>>();
    json!({
        "on": timing.on,
        "idle": timing.idle,
        "ignore": timing.ignore,
        "today": sum(days.get(&today).into_iter()),
        "week": sum(week.iter().filter_map(|day| days.get(day))),
        "days": week
            .iter()
            .map(|day| days.get(day).map_or(0, |apps| apps.values().sum::<u64>()))
            .collect::<Vec<_>>(),
    })
}

pub fn restart() {
    if let Some(thread) = SHARED.listening.lock().unwrap().take()
        && let Err(error) = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }
    {
        crate::log::write(&format!("computer time: {}", error.message()));
    }
    SHARED.wake.notify_all();
}

pub fn state(config: &Config) -> Value {
    let timing = config.read(|settings| settings.routines.time.clone());
    report(&SHARED.days.lock().unwrap(), today(), &timing)
}

pub fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let said = match message["act"].as_str().unwrap_or_default() {
        "screentime.settings" => {
            let mut timing = config.read(|settings| settings.routines.time.clone());
            timing.on = message["on"].as_bool().unwrap_or(timing.on);
            timing.idle = message["idle"].as_u64().unwrap_or(timing.idle).clamp(1, 60);
            if let Some(ignore) = message["ignore"].as_array() {
                timing.ignore = ignore
                    .iter()
                    .filter_map(|one| one.as_str().map(|one| one.trim().to_owned()))
                    .filter(|one| !one.is_empty())
                    .collect();
            }
            super::change(config, &mut |kept| {
                kept.time = timing.clone();
                Ok(String::new())
            })?;
            restart();
            if timing.on {
                "Computer time is recorded on this PC"
            } else {
                "Computer time is off"
            }
        }
        "screentime.clear" => {
            let mut days = SHARED.days.lock().unwrap();
            days.clear();
            keep(config, &days);
            "Computer time is cleared"
        }
        other => return Err(format!("unknown computer time action {other}")),
    };
    Ok(said.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_time_and_ignored_apps_are_left_out_and_old_days_go() {
        assert_eq!(counted(60, 0, 300), 60);
        assert_eq!(counted(60, 320, 300), 40);
        assert_eq!(counted(60, 900, 300), 0);
        assert_eq!(counted(28_800, 0, 300), LONGEST);
        assert!(ignored("KeePass Password Safe", &["keepass".to_owned()]));
        assert!(!ignored("Editor", &[String::new()]));
        let mut days = Days::new();
        add(&mut days, 100, "Editor", 30);
        add(&mut days, 129, "Editor", 10);
        add(&mut days, 129, "Browser", 20);
        add(&mut days, 130, "", 20);
        assert!(!days.contains_key(&100));
        let report = report(&days, 130, &Timing::default());
        assert_eq!(report["today"], json!([]));
        assert_eq!(report["week"][0]["app"], "Browser");
        assert_eq!(report["days"], json!([0, 0, 0, 0, 0, 30, 0]));
    }
}
