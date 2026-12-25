use super::display::meets;
use crate::collect::{monitors, openwindows};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::WindowsAndMessaging::{
    ClipCursor, GUI_INMOVESIZE, GUITHREADINFO, GetClipCursor, GetCursorPos, GetForegroundWindow,
    GetGUIThreadInfo, SetCursorPos,
};

const GLANCE: Duration = Duration::from_millis(300);
const SETTLING: Duration = Duration::from_secs(5);
const MOST: u8 = 5;

pub struct Mouse {
    area: RECT,
    last: Option<POINT>,
    here: bool,
    fence: Option<RECT>,
}

fn holds(area: &RECT, at: POINT) -> bool {
    (area.left..area.right).contains(&at.x) && (area.top..area.bottom).contains(&at.y)
}

fn share_an_edge(one: &RECT, other: &RECT) -> bool {
    meets(one, other, 1)
        && (one.left.max(other.left) < one.right.min(other.right)
            || one.top.max(other.top) < one.bottom.min(other.bottom))
}

fn around_main(mut apart: Vec<RECT>) -> Vec<RECT> {
    apart.sort_by_key(|area| !holds(area, POINT::default()));
    let mut near = apart.drain(..apart.len().min(1)).collect::<Vec<_>>();
    while let Some(next) = apart
        .iter()
        .position(|one| near.iter().any(|other| share_an_edge(one, other)))
    {
        near.push(apart.swap_remove(next));
    }
    near
}

fn wall(area: &RECT, others: &[RECT]) -> Option<RECT> {
    others
        .iter()
        .copied()
        .reduce(|one, other| RECT {
            left: one.left.min(other.left),
            top: one.top.min(other.top),
            right: one.right.max(other.right),
            bottom: one.bottom.max(other.bottom),
        })
        .filter(|around| !meets(around, area, 0))
}

fn refuge(last: Option<POINT>, others: &[RECT]) -> Option<POINT> {
    last.filter(|at| others.iter().any(|other| holds(other, *at)))
        .or_else(|| {
            others
                .iter()
                .find(|other| holds(other, POINT::default()))
                .or(others.first())
                .map(|other| POINT {
                    x: i32::midpoint(other.left, other.right),
                    y: i32::midpoint(other.top, other.bottom),
                })
        })
}

fn clip() -> Option<RECT> {
    let mut clip = RECT::default();
    unsafe { GetClipCursor(&mut clip) }.ok().map(|()| clip)
}

impl Mouse {
    pub fn around(area: RECT) -> Self {
        Self {
            area,
            last: None,
            here: false,
            fence: None,
        }
    }

    fn others(&self) -> Vec<RECT> {
        around_main(
            monitors::areas()
                .into_iter()
                .filter(|area| *area != self.area)
                .collect(),
        )
    }

    pub fn tick(&mut self, welcome: bool) -> Option<bool> {
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at) }.ok()?;
        let others = self.others();
        let mut here = holds(&self.area, at);
        let home = others.iter().any(|other| holds(other, at));
        if home {
            self.last = Some(at);
        }
        if welcome {
            self.free();
        } else {
            if here && let Some(back) = refuge(self.last, &others) {
                here = unsafe { SetCursorPos(back.x, back.y) }.is_err();
            }
            if home
                && let Some(wall) = wall(&self.area, &others)
                && clip().is_some_and(|clip| meets(&clip, &self.area, 0))
                && unsafe { ClipCursor(Some(&raw const wall)) }.is_ok()
            {
                self.fence = Some(wall);
            }
        }
        (here != self.here).then(|| {
            self.here = here;
            here
        })
    }

    fn free(&mut self) {
        if let Some(fence) = self.fence.take()
            && clip() == Some(fence)
        {
            let _ = unsafe { ClipCursor(None) };
        }
    }
}

impl Drop for Mouse {
    fn drop(&mut self) {
        self.free();
    }
}

struct Window {
    since: Instant,
    home: Option<isize>,
    invited: bool,
    sent: u8,
}

struct Seen {
    window: isize,
    screen: Option<isize>,
    moving: bool,
    front: bool,
}

struct Known {
    windows: BTreeMap<isize, Window>,
    screens: Vec<isize>,
    extra: Option<isize>,
    placed: Vec<isize>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known::new());

impl Known {
    const fn new() -> Self {
        Self {
            windows: BTreeMap::new(),
            screens: Vec::new(),
            extra: None,
            placed: Vec::new(),
        }
    }

    fn look(
        &mut self,
        extra: isize,
        screens: Vec<isize>,
        seen: &[Seen],
        now: Instant,
    ) -> Vec<(isize, Option<isize>)> {
        self.windows
            .retain(|window, _| seen.iter().any(|one| one.window == *window));
        if self.screens != screens {
            for window in self.windows.values_mut() {
                window.since = now;
            }
            self.screens = screens;
        }
        self.extra = Some(extra);
        let placed = std::mem::take(&mut self.placed);
        let alone = self.screens.len() < 2;
        seen.iter()
            .filter_map(|one| {
                let window = self.windows.entry(one.window).or_insert(Window {
                    since: now,
                    home: None,
                    invited: false,
                    sent: 0,
                });
                let screen = one.screen?;
                if screen != extra {
                    window.home = Some(screen);
                    window.invited = false;
                    return None;
                }
                let settled = window.home.is_some() && now - window.since >= SETTLING;
                window.invited |=
                    one.moving || one.front && settled || placed.contains(&one.window);
                if window.invited || alone || window.sent == MOST {
                    return None;
                }
                window.sent += 1;
                window.since = now;
                Some((one.window, window.home))
            })
            .collect()
    }
}

fn number(window: HWND) -> isize {
    window.0 as isize
}

fn moving() -> Option<isize> {
    let mut about = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(0, &mut about) }.ok()?;
    about
        .flags
        .contains(GUI_INMOVESIZE)
        .then(|| number(about.hwndMoveSize))
}

pub fn keep_clear(name: &str, left: &Receiver<()>) {
    while left.recv_timeout(GLANCE) == Err(RecvTimeoutError::Timeout) {
        if let Some((extra, _)) = monitors::named(name) {
            clear(extra, openwindows::places());
        }
    }
}

fn clear(extra: HMONITOR, places: Vec<(HWND, Option<HMONITOR>)>) {
    let (moving, front) = (moving(), number(unsafe { GetForegroundWindow() }));
    let seen = places
        .into_iter()
        .map(|(window, screen)| Seen {
            window: number(window),
            screen: screen.map(|screen| screen.0 as isize),
            moving: moving == Some(number(window)),
            front: front == number(window),
        })
        .collect::<Vec<_>>();
    let screens = openwindows::screens()
        .iter()
        .map(|(screen, _)| screen.0 as isize)
        .collect();
    let strays = KNOWN
        .lock()
        .unwrap()
        .look(extra.0 as isize, screens, &seen, Instant::now());
    for (window, home) in strays {
        let home = home.map(|home| HMONITOR(home as _));
        if !openwindows::bring_back(HWND(window as _), extra, home) {
            crate::log::write("extra screen: a window would not leave it");
        }
    }
}
pub fn is_extra(screen: HMONITOR) -> bool {
    KNOWN.lock().unwrap().extra == Some(screen.0 as isize)
}

pub fn by_hand<T>(windows: impl IntoIterator<Item = HWND>, place: impl FnOnce() -> T) -> T {
    let mut known = KNOWN.lock().unwrap();
    let done = place();
    if known.extra.is_some() {
        known.placed.extend(windows.into_iter().map(number));
    }
    done
}

pub fn forget() {
    *KNOWN.lock().unwrap() = Known::new();
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXTRA: isize = 9;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    fn at(window: isize, screen: isize) -> Seen {
        Seen {
            window,
            screen: Some(screen),
            moving: false,
            front: true,
        }
    }

    #[test]
    fn the_mouse_is_kept_on_the_other_screens() {
        let (main, second) = (rect(0, 0, 2560, 1440), rect(-1920, 0, 0, 1080));
        let extra = rect(2560, 0, 4480, 1080);
        assert_eq!(
            wall(&extra, &[main, second]),
            Some(rect(-1920, 0, 2560, 1440))
        );
        assert_eq!(wall(&rect(-1920, 1080, 0, 2160), &[main, second]), None);
        assert_eq!(wall(&extra, &[]), None);
        let point = |x, y| POINT { x, y };
        assert_eq!(
            refuge(Some(point(-5, 7)), &[main, second]),
            Some(point(-5, 7))
        );
        for lost in [None, Some(point(9000, 0))] {
            assert_eq!(refuge(lost, &[second, main]), Some(point(1280, 720)));
        }
        assert_eq!(refuge(None, &[]), None);
    }

    #[test]
    fn a_screen_behind_the_extra_one_does_not_open_the_wall() {
        let (main, tall) = (rect(0, 0, 2560, 1440), rect(-1080, -209, 0, 1711));
        let extra = rect(-2880, 631, -1080, 1711);
        let behind = rect(-3000, 1711, -1080, 2175);
        assert_eq!(wall(&extra, &[main, tall, behind]), None);
        let near = around_main(vec![behind, tall, main]);
        assert_eq!(near, [main, tall]);
        assert_eq!(wall(&extra, &near), Some(rect(-1080, -209, 2560, 1711)));
        assert_eq!(
            refuge(Some(POINT { x: -2000, y: 1800 }), &near),
            Some(POINT { x: 1280, y: 720 })
        );
        assert_eq!(around_main(vec![extra, behind, tall, main]).len(), 4);
        assert!(around_main(Vec::new()).is_empty());
    }

    #[test]
    fn a_window_that_opens_on_the_extra_screen_is_sent_back() {
        let mut known = Known::new();
        let start = Instant::now();
        let mut look = |seen: &[Seen], seconds: u64| {
            known.look(
                EXTRA,
                vec![1, 2, EXTRA],
                seen,
                start + Duration::from_secs(seconds),
            )
        };
        assert_eq!(look(&[at(5, EXTRA), at(6, 2)], 0), [(5, None)]);
        assert_eq!(look(&[at(5, 1), at(6, EXTRA)], 1), [(6, Some(2))]);
        assert!(look(&[at(5, EXTRA), at(6, 2)], 9).is_empty());
        assert!(look(&[at(6, 2)], 10).is_empty());
        assert_eq!(look(&[at(5, EXTRA), at(6, 2)], 11), [(5, None)]);
    }

    #[test]
    fn a_window_somebody_puts_there_stays() {
        let mut known = Known::new();
        let start = Instant::now();
        let screens = || vec![1, EXTRA];
        let dragged = Seen {
            moving: true,
            ..at(5, EXTRA)
        };
        assert!(known.look(EXTRA, screens(), &[dragged], start).is_empty());
        let shrunk = Seen {
            screen: None,
            ..at(5, EXTRA)
        };
        assert!(known.look(EXTRA, screens(), &[shrunk], start).is_empty());
        assert!(
            known
                .look(EXTRA, screens(), &[at(5, EXTRA)], start)
                .is_empty()
        );
        known.placed.push(6);
        let seen = [at(6, EXTRA), at(7, EXTRA)];
        assert_eq!(known.look(EXTRA, screens(), &seen, start), [(7, None)]);
        assert!(known.placed.is_empty());
    }

    #[test]
    fn windows_that_windows_moves_when_a_screen_goes_are_brought_back() {
        let mut known = Known::new();
        let start = Instant::now();
        let later = start + SETTLING * 2;
        assert!(
            known
                .look(EXTRA, vec![1, EXTRA], &[at(5, 1)], start)
                .is_empty()
        );
        assert!(
            known
                .look(EXTRA, vec![EXTRA], &[at(5, EXTRA)], later)
                .is_empty()
        );
        assert_eq!(
            known.look(EXTRA, vec![1, EXTRA], &[at(5, EXTRA)], later),
            [(5, Some(1))]
        );
    }

    #[test]
    fn a_window_that_keeps_coming_back_is_left_alone() {
        let mut known = Known::new();
        let now = Instant::now();
        let sent = (0..20)
            .filter(|_| {
                !known
                    .look(EXTRA, vec![1, EXTRA], &[at(5, EXTRA)], now)
                    .is_empty()
            })
            .count();
        assert_eq!(sent, usize::from(MOST));
    }

    #[test]
    #[ignore = "moves the mouse of this PC and a window of its own between two of its screens"]
    fn a_real_screen_keeps_a_window_and_the_mouse_out() {
        use std::thread::{sleep, spawn};
        use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, IsZoomed, MSG, PM_REMOVE, PeekMessageW, SW_MAXIMIZE,
            SW_SHOWNA, ShowWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
        };
        use windows::core::w;

        let areas = monitors::areas();
        let area = *areas
            .iter()
            .find(|area| {
                let others = areas.iter().filter(|other| other != area);
                !holds(area, POINT::default())
                    && wall(area, &others.copied().collect::<Vec<_>>()).is_some()
            })
            .expect("this needs two screens");
        let put = || {
            let _ = unsafe { SetCursorPos(area.left + 200, area.top + 200) };
        };
        let place = || {
            let mut at = POINT::default();
            unsafe { GetCursorPos(&mut at) }.unwrap();
            at
        };
        let now = || (holds(&area, place()), !meets(&clip().unwrap(), &area, 0));
        let before = place();
        let mut mouse = Mouse::around(area);
        let mut told = Vec::new();
        let mut states = Vec::new();
        for (welcome, puts) in [(false, true), (true, true), (false, false)] {
            told.push(mouse.tick(welcome));
            if puts {
                put();
            }
            told.push(mouse.tick(welcome));
            states.push(now());
        }
        drop(mouse);
        states.push(now());
        let _ = unsafe { SetCursorPos(before.x, before.y) };
        println!("around {area:?}: {states:?}, told {told:?}");

        let (made, handle) = std::sync::mpsc::channel();
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let owner = spawn(move || unsafe {
            monitors::areas();
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Slate window test"),
                WS_OVERLAPPEDWINDOW,
                area.left + 50,
                area.top + 50,
                600,
                300,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = ShowWindow(window, SW_SHOWNA);
            let _ = ShowWindow(window, SW_MAXIMIZE);
            made.send(number(window)).unwrap();
            let mut message = MSG::default();
            while stopped.recv_timeout(Duration::from_millis(5)) == Err(RecvTimeoutError::Timeout) {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
        });
        let window = HWND(handle.recv().unwrap() as _);
        sleep(GLANCE);
        let screen = || unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
        let ours = || {
            openwindows::places()
                .into_iter()
                .filter(|(one, _)| *one == window)
                .collect::<Vec<_>>()
        };
        let there = screen();
        let found = ours();
        clear(there, found.clone());
        let (moved, large) = (screen() != there, unsafe { IsZoomed(window) }.as_bool());
        stop.send(()).unwrap();
        owner.join().unwrap();
        forget();
        println!(
            "window seen {}, moved {moved}, still large {large}",
            found.len()
        );
        assert_eq!(
            states,
            [(false, true), (true, false), (false, true), (false, false)]
        );
        assert_eq!(told, [None, None, None, Some(true), Some(false), None]);
        assert!(found.len() == 1 && moved && large);
    }
}
