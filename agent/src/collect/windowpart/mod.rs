mod film;

use crate::apps::base64;
use crate::collect::library::picture::{self, Frame};
use crate::collect::openwindows::{self, minimised, number};
use crate::config::Config;
use crate::registry::{Pipe, Registry};
use crate::wait::until_every;
use film::{Area, Eye, Film, Pixels};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowDisplayAffinity, IsWindow, IsWindowVisible,
};

const PACE: Duration = Duration::from_millis(200);
const LOOK_AGAIN: Duration = Duration::from_secs(1);
const CHECK: Duration = Duration::from_secs(1);
const QUIET: Duration = Duration::from_secs(3);
const FIRST: Duration = Duration::from_secs(2);
const MOST_HEARD: usize = 64 * 1024;
const ALIKE: f64 = 0.5;

static FOUND: LazyLock<Mutex<HashMap<(u64, String), u64>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    width: f64,
    height: f64,
}

fn span(from: f64, to: f64, was: f64, now: f64) -> (f64, f64) {
    let kept = |at: f64| if at <= was / 2. { at } else { now - (was - at) }.clamp(0., now);
    if kept(to) - kept(from) >= (to - from).min(now) / 2. {
        (kept(from), kept(to))
    } else {
        (from * now / was, to * now / was)
    }
}

impl Part {
    fn read(value: &Value) -> Option<Self> {
        let at = |index: usize| value[index].as_f64();
        let part = Self {
            left: at(0)?,
            top: at(1)?,
            right: at(2)?,
            bottom: at(3)?,
            width: at(4)?,
            height: at(5)?,
        };
        (0. <= part.left
            && part.left < part.right
            && part.right <= part.width
            && 0. <= part.top
            && part.top < part.bottom
            && part.bottom <= part.height)
            .then_some(part)
    }

    fn on(self, width: u32, height: u32, scale: f64) -> Area {
        let side = |from, to, was, now: u32| {
            let (start, end) = span(from, to, was, f64::from(now) / scale);
            let start = ((start * scale).round() as u32).min(now - 1);
            (
                start,
                ((end * scale).round() as u32).clamp(start + 1, now) - start,
            )
        };
        let (left, wide) = side(self.left, self.right, self.width, width);
        let (top, high) = side(self.top, self.bottom, self.height, height);
        Area {
            left,
            top,
            width: wide,
            height: high,
        }
    }
}

struct Wish {
    app: String,
    title: String,
    window: u64,
    alone: bool,
    part: Part,
    frame: Frame,
}

impl Wish {
    fn read(hello: &Value) -> Option<Self> {
        Some(Self {
            app: hello["app"].as_str()?.to_owned(),
            title: hello["title"].as_str()?.to_owned(),
            window: hello["window"].as_u64().unwrap_or_default(),
            alone: hello["alone"] == true,
            part: Part::read(&hello["part"])?,
            frame: frame(hello)?,
        })
    }

    fn key(&self) -> (u64, String) {
        (self.window, self.title.clone())
    }
}

fn frame(message: &Value) -> Option<Frame> {
    let side = |key: &str| {
        message[key]
            .as_u64()
            .map(|side| side.clamp(1, 4_096) as u32)
    };
    Some(Frame {
        width: side("width")?,
        height: side("height")?,
        fill: false,
    })
}

fn words(title: &str, app: &str) -> HashSet<String> {
    let split = |text: &str| {
        text.to_lowercase()
            .split(|letter: char| !letter.is_alphanumeric())
            .filter(|word| word.chars().any(char::is_alphabetic))
            .map(str::to_owned)
            .collect::<HashSet<_>>()
    };
    &split(title) - &split(app)
}

fn alike(one: &HashSet<String>, other: &HashSet<String>) -> f64 {
    one.intersection(other).count() as f64 / one.len().max(other.len()).max(1) as f64
}

fn again(wish: &Wish, last: Option<u64>, open: &[(u64, &str, &str)]) -> Option<usize> {
    let of_app = || (0..open.len()).filter(|at| open[*at].1 == wish.app);
    let same = |id: u64| of_app().find(|at| open[*at].0 == id);
    if let Some(at) = last
        .and_then(same)
        .or_else(|| same(wish.window))
        .or_else(|| of_app().find(|at| open[*at].2 == wish.title))
    {
        return Some(at);
    }
    let wanted = words(&wish.title, &wish.app);
    of_app()
        .map(|at| (at, alike(&wanted, &words(open[at].2, &wish.app))))
        .filter(|(_, likeness)| *likeness >= ALIKE)
        .max_by(|one, other| one.1.total_cmp(&other.1))
        .map(|(at, _)| at)
        .or_else(|| {
            of_app()
                .next()
                .filter(|_| wish.alone && of_app().count() == 1)
        })
}

fn found(wish: &Wish) -> Option<HWND> {
    let open = openwindows::list();
    let known = open
        .iter()
        .map(|open| (number(open.handle), open.app.as_str(), open.title.as_str()))
        .collect::<Vec<_>>();
    let mut last = FOUND.lock().unwrap();
    let at = again(wish, last.get(&wish.key()).copied(), &known)?;
    last.insert(wish.key(), known[at].0);
    Some(open[at].handle)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sight {
    Live,
    Gone,
    Minimised,
    Protected,
    Failed,
}

impl Sight {
    fn of(window: HWND) -> Self {
        if !unsafe { IsWindow(Some(window)).as_bool() && IsWindowVisible(window).as_bool() } {
            Self::Gone
        } else if minimised(window) {
            Self::Minimised
        } else {
            let mut hidden = 0;
            match unsafe { GetWindowDisplayAffinity(window, &mut hidden) } {
                Ok(()) if hidden != 0 => Self::Protected,
                _ => Self::Live,
            }
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Gone => "gone",
            Self::Minimised => "minimised",
            Self::Protected => "protected",
            Self::Failed => "failed",
        }
    }
}

fn scale_of(window: HWND) -> f64 {
    let (mut across, mut down) = (96, 96);
    let _ = unsafe {
        GetDpiForMonitor(
            MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
            MDT_EFFECTIVE_DPI,
            &mut across,
            &mut down,
        )
    };
    f64::from(across) / 96.
}

struct Watch {
    wish: Wish,
    eye: Option<Eye>,
    film: Option<Film>,
    window: Option<HWND>,
    shown: Option<Pixels>,
    rest: Instant,
}

impl Watch {
    fn on(wish: Wish) -> Self {
        Self {
            wish,
            eye: None,
            film: None,
            window: None,
            shown: None,
            rest: Instant::now(),
        }
    }

    fn look(&mut self) -> Sight {
        if self
            .window
            .is_none_or(|window| Sight::of(window) == Sight::Gone)
        {
            (self.window, self.film, self.shown) = (None, None, None);
            if Instant::now() >= self.rest {
                self.rest = Instant::now() + LOOK_AGAIN;
                self.window = found(&self.wish);
            }
        }
        let sight = self.window.map_or(Sight::Gone, Sight::of);
        if sight != Sight::Live {
            self.film = None;
            self.shown = None;
        }
        sight
    }

    fn picture(&mut self) -> windows::core::Result<Option<Vec<u8>>> {
        let Some(window) = self.window else {
            return Ok(None);
        };
        if self.eye.is_none() {
            self.eye = Some(Eye::open()?);
        }
        let Some(eye) = &self.eye else {
            return Ok(None);
        };
        if self.film.is_none() {
            self.film = Some(eye.film(window)?);
        }
        let Some((film, frame)) = self
            .film
            .as_ref()
            .and_then(|film| Some((film, film.take()?)))
        else {
            return Ok(None);
        };
        if !film.fits(&frame) {
            self.film = None;
            return Ok(None);
        }
        let scale = scale_of(window);
        let pixels = eye.read(&frame, |width, height| {
            self.wish.part.on(width, height, scale)
        })?;
        if self.shown.as_ref() == Some(&pixels) {
            return Ok(None);
        }
        let jpeg =
            picture::from_pixels(&pixels.bytes, pixels.width, pixels.height, self.wish.frame)?;
        self.shown = Some(pixels);
        Ok(Some(jpeg))
    }
}

fn packet(bytes: &[u8]) -> Vec<u8> {
    [&(bytes.len() as u32).to_be_bytes(), bytes].concat()
}

fn stream(config: &Config, wish: Wish, pipe: &mut dyn Pipe) -> io::Result<()> {
    let mut watch = Watch::on(wish);
    let (mut heard, mut waits) = (Vec::new(), false);
    let mut told = None;
    let mut due = Instant::now();
    let (mut spoke, mut checked) = (Instant::now(), Instant::now());
    loop {
        heard.extend(
            pipe.take(
                due.saturating_duration_since(Instant::now())
                    .max(Duration::from_millis(1)),
            )?,
        );
        if let Some(end) = heard.iter().rposition(|byte| *byte == b'\n') {
            heard.drain(..=end);
            waits = false;
        }
        if heard.len() > MOST_HEARD {
            return Ok(());
        }
        if checked.elapsed() > CHECK {
            if !pipe.alive() || !config.allows("windows") {
                return Ok(());
            }
            checked = Instant::now();
        }
        if Instant::now() < due {
            continue;
        }
        due = Instant::now() + PACE;
        let mut sight = watch.look();
        let mut jpeg = None;
        if sight == Sight::Live && !waits {
            match watch.picture() {
                Ok(picture) => jpeg = picture,
                Err(error) => {
                    if told.is_none_or(|(before, _)| before != Sight::Failed) {
                        crate::log::write(&format!("part of a window: {}", error.message()));
                    }
                    (watch.eye, watch.film) = (None, None);
                    due = Instant::now() + LOOK_AGAIN;
                    sight = Sight::Failed;
                }
            }
        }
        let now = (sight, watch.window.map(number));
        if told != Some(now) {
            told = Some(now);
            let note = json!({"state": sight.name(), "window": now.1});
            pipe.send(&packet(note.to_string().as_bytes()))?;
            spoke = Instant::now();
        }
        if let Some(jpeg) = jpeg {
            pipe.send(&packet(&jpeg))?;
            waits = true;
            spoke = Instant::now();
        }
        if spoke.elapsed() > QUIET {
            pipe.send(&packet(&[]))?;
            spoke = Instant::now();
        }
    }
}

fn show(config: &Config, hello: &Value, pipe: &mut dyn Pipe) {
    openwindows::aware();
    let (reply, wish) = match Wish::read(hello) {
        Some(wish) => (json!({"ok": true, "say": ""}), Some(wish)),
        None => (
            json!({"ok": false, "say": "Choose the window and the part again"}),
            None,
        ),
    };
    if pipe.send(format!("{reply}\n").as_bytes()).is_ok()
        && let Some(wish) = wish
    {
        let _ = stream(config, wish, pipe);
    }
}

fn whole(message: &Value) -> Result<Value, String> {
    openwindows::aware();
    let wanted = message["window"]
        .as_u64()
        .ok_or("windowpart.picture needs window")?;
    let frame = frame(message).ok_or("windowpart.picture needs width and height")?;
    let open = openwindows::list()
        .into_iter()
        .find(|open| number(open.handle) == wanted)
        .ok_or("That window already closed")?;
    match Sight::of(open.handle) {
        Sight::Minimised => return Err(format!("{} is minimised", open.app)),
        Sight::Protected => {
            return Err(format!("{} does not let its window be shown", open.app));
        }
        _ => {}
    }
    let failed = |error: windows::core::Error| error.message();
    let eye = Eye::open().map_err(failed)?;
    let film = eye.film(open.handle).map_err(failed)?;
    let mut first = None;
    until_every(FIRST, Duration::from_millis(15), || {
        first = film.take();
        first.is_some()
    });
    let pixels = eye
        .read(
            &first.ok_or_else(|| format!("Windows has no picture of {} right now", open.app))?,
            |width, height| Area {
                left: 0,
                top: 0,
                width,
                height,
            },
        )
        .map_err(failed)?;
    let jpeg =
        picture::from_pixels(&pixels.bytes, pixels.width, pixels.height, frame).map_err(failed)?;
    let scale = scale_of(open.handle);
    Ok(json!({
        "image": base64(&jpeg),
        "width": f64::from(pixels.width) / scale,
        "height": f64::from(pixels.height) / scale,
    }))
}

pub fn register(registry: &mut Registry) {
    let config = registry.config.clone();
    registry.stream("windowpart", move |hello, pipe| show(&config, hello, pipe));
    registry.family("windowpart", &[], |message| match message["act"].as_str() {
        Some("windowpart.picture") => whole(message),
        _ => Err("unknown action".to_owned()),
    });
}

#[cfg(test)]
mod tests;
