use super::Book;
use super::clock::Zone;
use super::due::{Kind, News};
use super::state::{Ring, Run};
use crate::actions::Actions;
use crate::hub::Hub;
use crate::overlay::{self, Tone};
use crate::server::now_ms;
use serde_json::{Value, json};
use std::sync::Arc;
use std::thread::{self, Thread};
use std::time::Duration;
use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FLAGS, SND_LOOP};
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, PowerGetActiveScheme,
    PowerReadACValueIndex, PowerReadDCValueIndex, SetThreadExecutionState,
};
use windows::Win32::System::Threading::{
    CancelWaitableTimer, CreateWaitableTimerW, INFINITE, SetWaitableTimer, WaitForMultipleObjects,
};
use windows::core::{GUID, PCWSTR, w};

const SINCE_1601: i64 = 11_644_473_600_000;
const SLEEP_SETTINGS: GUID = GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20);
const WAKE_TIMERS: GUID = GUID::from_u128(0xbd3b718a_0680_4d9d_8ab2_e1d2b4ac806d);

pub fn wake_problem() -> Option<&'static str> {
    unsafe {
        let mut scheme = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut scheme).is_err() {
            return Some("Windows could not verify whether timers can wake this PC");
        }
        let (mut plugged, mut battery) = (0, 0);
        let read = PowerReadACValueIndex(
            None,
            Some(scheme),
            Some(&SLEEP_SETTINGS),
            Some(&WAKE_TIMERS),
            &mut plugged,
        );
        let other = PowerReadDCValueIndex(
            None,
            Some(scheme),
            Some(&SLEEP_SETTINGS),
            Some(&WAKE_TIMERS),
            &mut battery,
        );
        LocalFree(Some(HLOCAL(scheme.cast())));
        if read.is_err() || other != 0 {
            Some("Windows could not verify whether timers can wake this PC")
        } else if plugged != 1 {
            Some(
                "Windows does not let alarms wake this PC. Turn on Allow wake timers in Power Options, under Sleep",
            )
        } else if battery != 1 {
            Some("On battery, Windows does not let alarms wake this PC")
        } else {
            None
        }
    }
}

fn set(timer: HANDLE, at: Option<i64>, resume: bool) {
    let done = unsafe {
        match at {
            Some(at) => {
                let due = (at + SINCE_1601) * 10_000;
                SetWaitableTimer(timer, &due, 0, None, None, resume)
            }
            None => CancelWaitableTimer(timer),
        }
    };
    if let Err(error) = done {
        crate::log::write(&format!("alarms: {error}"));
    }
}

fn play(sound: Option<(PCWSTR, SND_FLAGS)>) {
    let (name, flags) = sound.unwrap_or((PCWSTR::null(), SND_FLAGS(0)));
    let _ = unsafe { PlaySoundW(name, None, flags) };
}

pub(super) fn looping(ringing: &[Ring]) -> Option<PCWSTR> {
    let sounds = |from: &str| ringing.iter().any(|ring| ring.sound && ring.from == from);
    if sounds("alarm") {
        Some(w!("Notification.Looping.Alarm"))
    } else if sounds("timer") {
        Some(w!("Notification.Looping.Alarm2"))
    } else {
        None
    }
}

fn run_then(hub: Arc<Hub>, actions: Arc<Actions>, title: String, steps: Vec<Run>) {
    thread::spawn(move || {
        for step in steps {
            thread::sleep(Duration::from_millis(step.wait));
            let mut message = step.with;
            message.insert("act".to_owned(), step.act.into());
            if let Err(error) = actions.run(&Value::Object(message), &mut Default::default()) {
                let text = format!("{title}: {error}");
                overlay::tell(Tone::Problem, &text);
                say(&hub, &title, &error, false);
                break;
            }
        }
    });
}

fn say(hub: &Hub, title: &str, text: &str, sound: bool) {
    hub.broadcast(
        format!(
            "{}\n",
            json!({"t": "reminder", "title": title, "text": text, "sound": sound})
        )
        .into(),
    );
}

fn announce(hub: &Arc<Hub>, actions: &Arc<Actions>, news: Vec<News>, loops: bool) {
    if news.is_empty() {
        return;
    }
    overlay::tell(
        Tone::News,
        &news
            .iter()
            .map(|news| format!("{}: {}", news.ring.title, news.ring.text))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let once = news.iter().any(|news| {
        news.ring.sound
            && news.kind != Kind::Missed
            && !matches!(news.ring.from.as_str(), "alarm" | "timer")
    });
    if once && !loops {
        play(Some((w!("Notification.Reminder"), SND_ALIAS | SND_ASYNC)));
    }
    for News { kind, ring } in news {
        if kind != Kind::Ringing {
            say(hub, &ring.title, &ring.text, ring.sound);
        } else if !ring.run.is_empty() {
            run_then(hub.clone(), actions.clone(), ring.title, ring.run);
        }
    }
}

pub fn run(book: &Book, hub: &Arc<Hub>, actions: &Arc<Actions>, focus: &Thread) {
    let timers = unsafe {
        CreateWaitableTimerW(None, false, None)
            .and_then(|next| Ok([next, CreateWaitableTimerW(None, false, None)?]))
    };
    let [next, waking] = match timers {
        Ok(timers) => timers,
        Err(error) => return crate::log::write(&format!("alarms: {error}")),
    };
    let mut playing = None;
    loop {
        let now = now_ms() as i64;
        let (news, ringing, wake, after) = book.tick(now, Zone::Local);
        focus.unpark();
        let wanted = looping(&ringing);
        announce(hub, actions, news, wanted.is_some());
        if wanted.map(|name| name.0) != playing.map(|name: PCWSTR| name.0) {
            play(wanted.map(|name| (name, SND_ALIAS | SND_ASYNC | SND_LOOP)));
            playing = wanted;
        }
        let awake = if ringing.iter().any(|ring| ring.insists) {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        unsafe { SetThreadExecutionState(awake) };
        set(next, Some(after), false);
        set(waking, wake, true);
        unsafe { WaitForMultipleObjects(&[book.changed(), next, waking], false, INFINITE) };
    }
}
