use crate::collect::monitors;
use crate::collect::sensors::abilities;
use crate::config::{Config, Corner, Overlay};
use std::mem::take;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use windows::UI::Notifications::{ToastNotificationManager, ToastNotificationMode};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET,
    DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER, DT_EDITCONTROL, DT_END_ELLIPSIS,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteDC, DeleteObject, DrawTextW,
    GdiFlush, GetMonitorInfoW, HBITMAP, HDC, HFONT, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow, OUT_DEFAULT_PRECIS,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::{
    QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const MOST: usize = 4;
const KEPT: usize = 20;
const GAP: f32 = 8.0;
const PADDING: f32 = 14.0;
const ICON: f32 = 28.0;
const WIDEST: f32 = 300.0;
const SLIDE: f32 = 16.0;
const FADE: f32 = 0.16;
const EXAMPLE: u64 = 10;
const SURFACE: u32 = 0x131316;
const OUTLINE: u32 = 0x26262c;
const INK: u32 = 0xe8e8ea;
const MUTED: u32 = 0x8b8b95;
const CLASS: PCWSTR = w!("SlateMessage");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Done,
    Problem,
    News,
    Example,
}

impl Tone {
    fn look(self) -> (&'static str, u32) {
        match self {
            Self::Done => ("\u{e73e}", 0x46b97a),
            Self::Problem => ("\u{e7ba}", 0xd7a54a),
            Self::News | Self::Example => ("\u{ea8f}", INK),
        }
    }
}

struct Waiting {
    said: Vec<(Tone, String)>,
    showing: bool,
}

static WAITING: Mutex<Waiting> = Mutex::new(Waiting {
    said: Vec::new(),
    showing: false,
});
struct Home {
    config: Arc<Config>,
    moved: Box<dyn Fn() + Send + Sync>,
}

static HOME: OnceLock<Home> = OnceLock::new();

pub fn start(config: Arc<Config>, moved: impl Fn() + Send + Sync + 'static) {
    let _ = HOME.set(Home {
        config,
        moved: Box::new(moved),
    });
}

pub fn tell(tone: Tone, text: &str) {
    let Some(home) = HOME.get() else { return };
    let mut waiting = WAITING.lock().unwrap();
    waiting.said.push((tone, text.to_owned()));
    if waiting.said.len() > KEPT {
        waiting.said.remove(0);
    }
    if !waiting.showing {
        waiting.showing = true;
        thread::spawn(|| show(home));
    }
}

fn prepare() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
    }
}

fn show(home: &Home) {
    prepare();
    let mut cards = Vec::<Card>::new();
    let mut before = Instant::now();
    loop {
        if nobody_looks() {
            WAITING.lock().unwrap().said.splice(
                0..0,
                cards
                    .drain(..)
                    .filter(|card| !card.leaving)
                    .map(|card| card.said.clone()),
            );
            while nobody_looks() {
                thread::sleep(Duration::from_secs(1));
            }
        }
        let look = home.config.read(|settings| settings.overlay.clone());
        let said = {
            let mut waiting = WAITING.lock().unwrap();
            if waiting.said.is_empty() && cards.is_empty() {
                waiting.showing = false;
                return;
            }
            let quiet = !waiting.said.is_empty() && quiet(look.games);
            let free = MOST - cards.iter().filter(|card| !card.leaving).count();
            next(&mut waiting.said, free, quiet)
        };
        for (tone, text) in said {
            add(&mut cards, &look, tone, text);
        }
        if cards.is_empty() {
            thread::sleep(Duration::from_secs(1));
            continue;
        }
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&message) };
            touched(&mut cards, home, &message);
        }
        let now = Instant::now();
        let moving = step(&mut cards, now, (now - before).as_secs_f32());
        before = now;
        unsafe {
            if moving {
                let _ = DwmFlush();
            } else {
                MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
            }
        }
    }
}

fn nobody_looks() -> bool {
    let pc = abilities::now();
    pc.locked || pc.dark
}

fn quiet(games: bool) -> bool {
    let state = unsafe { SHQueryUserNotificationState() }.ok();
    held(
        state,
        unsafe { FindWindowW(w!("screenClass"), None) }.is_ok(),
        games,
        do_not_disturb(),
    )
}

fn held(
    state: Option<QUERY_USER_NOTIFICATION_STATE>,
    slide_show: bool,
    games: bool,
    undisturbed: bool,
) -> bool {
    match state {
        _ if slide_show => true,
        Some(QUNS_PRESENTATION_MODE) => true,
        Some(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN) => !games,
        _ => undisturbed,
    }
}

fn do_not_disturb() -> bool {
    ToastNotificationManager::GetDefault()
        .and_then(|toasts| toasts.NotificationMode())
        .is_ok_and(|mode| mode != ToastNotificationMode::Unrestricted)
}

fn next(said: &mut Vec<(Tone, String)>, free: usize, quiet: bool) -> Vec<(Tone, String)> {
    if quiet {
        said.retain(|(tone, _)| *tone != Tone::Done);
    }
    let mut taken = Vec::new();
    said.retain(|one| {
        let now = taken.len() < free && (!quiet || one.0 == Tone::Example);
        if now {
            taken.push(one.clone());
        }
        !now
    });
    taken
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn touched(cards: &mut [Card], home: &Home, message: &MSG) {
    let Some(touched) = cards.iter().position(|card| card.window == message.hwnd) else {
        return;
    };
    let card = &mut cards[touched];
    let to = |grab: POINT| POINT {
        x: message.pt.x - grab.x,
        y: message.pt.y - grab.y,
    };
    match message.message {
        WM_LBUTTONDOWN => {
            card.grab = Some(to(card.at));
            unsafe { SetCapture(card.window) };
        }
        WM_MOUSEMOVE => {
            card.until = card.until.max(Instant::now() + Duration::from_secs(2));
            if let Some(at) = card.grab.map(to)
                && (card.dragged
                    || (at.x - card.at.x).abs().max((at.y - card.at.y).abs()) as f32
                        > 4.0 * card.scale)
            {
                card.dragged = true;
                card.at = at;
                card.present();
            }
        }
        WM_LBUTTONUP if card.grab.take().is_some() => {
            let _ = unsafe { ReleaseCapture() };
            if !take(&mut card.dragged) {
                card.leaving = true;
            } else if let Err(error) = settle(cards, touched, home) {
                crate::log::write(&format!("the place of messages was not saved: {error}"));
            }
        }
        _ => {}
    }
}

fn settle(cards: &mut [Card], dropped: usize, home: &Home) -> std::io::Result<()> {
    let card = &mut cards[dropped];
    let monitor = unsafe { MonitorFromWindow(card.window, MONITOR_DEFAULTTONEAREST) };
    let (work, scale) = room(monitor);
    let (place, across, down) = left_at(work, card.at, card.picture.size);
    let elsewhere = (work != card.spot.work)
        .then(|| monitors::matching(|one, _| one == monitor))
        .flatten();
    card.spot = Spot {
        work,
        place,
        across,
        down,
    };
    card.lift = 0.0;
    for (index, card) in cards.iter_mut().enumerate() {
        card.leaving |= index != dropped;
    }
    let saved = home.config.update(|settings| {
        let look = &mut settings.overlay;
        look.place = place;
        look.across = across as f32 / scale;
        look.down = down as f32 / scale;
        if let Some((_, screen)) = elsewhere {
            look.screen = screen;
        }
    });
    (home.moved)();
    saved
}

fn left_at(work: RECT, at: POINT, size: SIZE) -> (Corner, i32, i32) {
    let middle = at.x + size.cx / 2;
    let place = Corner::nearest(
        at.y + size.cy / 2 < (work.top + work.bottom) / 2,
        (middle - work.left) as f32 / (work.right - work.left) as f32,
    );
    (
        place,
        match place {
            Corner::TopStart | Corner::BottomStart => (at.x - work.left).max(0),
            Corner::Top | Corner::Bottom => at.x - (work.left + work.right - size.cx) / 2,
            Corner::TopEnd | Corner::BottomEnd => (work.right - at.x - size.cx).max(0),
        },
        if place.above() {
            at.y - work.top
        } else {
            work.bottom - at.y - size.cy
        }
        .max(0),
    )
}

#[derive(Clone, Copy, PartialEq)]
struct Spot {
    work: RECT,
    place: Corner,
    across: i32,
    down: i32,
}

impl Spot {
    fn at(self, size: SIZE, lift: i32) -> POINT {
        let RECT {
            left,
            top,
            right,
            bottom,
        } = self.work;
        let (across, down) = (self.across, self.down);
        POINT {
            x: match self.place {
                Corner::TopStart | Corner::BottomStart => left + across,
                Corner::Top | Corner::Bottom => (left + right - size.cx) / 2 + across,
                Corner::TopEnd | Corner::BottomEnd => right - across - size.cx,
            }
            .min(right - size.cx)
            .max(left),
            y: if self.place.above() {
                top + down + lift
            } else {
                bottom - down - size.cy - lift
            },
        }
    }

    fn slid(self, by: f32) -> (i32, i32) {
        let by = by.round() as i32;
        match self.place {
            Corner::TopStart | Corner::BottomStart => (-by, 0),
            Corner::TopEnd | Corner::BottomEnd => (by, 0),
            Corner::Top => (0, -by),
            Corner::Bottom => (0, by),
        }
    }
}

struct Card {
    window: HWND,
    picture: Picture,
    said: (Tone, String),
    spot: Spot,
    scale: f32,
    until: Instant,
    leaving: bool,
    shown: f32,
    lift: f32,
    at: POINT,
    grab: Option<POINT>,
    dragged: bool,
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

fn add(cards: &mut Vec<Card>, look: &Overlay, tone: Tone, text: String) {
    let (work, scale) = room(screen(&look.screen));
    let spot = Spot {
        work,
        place: look.place,
        across: (look.across * scale).round() as i32,
        down: (look.down * scale).round() as i32,
    };
    let until = Instant::now()
        + Duration::from_secs(if tone == Tone::Example {
            look.seconds.max(EXAMPLE)
        } else {
            look.seconds
        });
    let said = (tone, text);
    if let Some(card) = cards
        .iter_mut()
        .find(|card| !card.leaving && card.spot == spot && card.said == said)
    {
        card.until = until;
        return;
    }
    for card in cards.iter_mut().filter(|card| card.spot != spot) {
        card.leaving = true;
    }
    let shown = Picture::of(tone, &said.1, scale).and_then(|picture| {
        let window = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                w!("Slate message"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?
        };
        cards.push(Card {
            window,
            picture,
            said,
            spot,
            scale,
            until,
            leaving: false,
            shown: 0.0,
            lift: 0.0,
            at: POINT::default(),
            grab: None,
            dragged: false,
        });
        Ok(())
    });
    if let Err(error) = shown {
        crate::log::write(&format!("message on the screen: {}", error.message()));
    }
}

fn screen(chosen: &str) -> HMONITOR {
    if chosen.is_empty() {
        return unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) };
    }
    monitors::matching(|_, id| id == chosen).map_or_else(
        || unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) },
        |(monitor, _)| monitor,
    )
}

fn room(monitor: HMONITOR) -> (RECT, f32) {
    unsafe {
        let mut about = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut about);
        let (mut across, mut down) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut across, &mut down);
        (about.rcWork, across as f32 / 96.0)
    }
}

fn step(cards: &mut Vec<Card>, now: Instant, passed: f32) -> bool {
    let animated = animated();
    let mut moving = false;
    let mut above = 0.0;
    for card in cards.iter_mut().rev() {
        card.leaving |= now >= card.until && card.grab.is_none();
        let goal = if card.leaving { 0.0 } else { 1.0 };
        let was = (card.shown, card.lift);
        if animated {
            let more = passed.min(0.03) / FADE;
            card.shown = card.shown + (goal - card.shown).clamp(-more, more);
            card.lift += (above - card.lift) * (more * 3.0).min(1.0);
            if card.shown == 0.0 && !card.leaving || (above - card.lift).abs() < 0.5 {
                card.lift = above;
            }
        } else {
            (card.shown, card.lift) = (goal, above);
        }
        if (card.shown, card.lift) != was {
            card.present();
            moving = true;
        }
        if !card.leaving {
            above += card.picture.size.cy as f32 + GAP * card.scale;
        }
    }
    cards.retain(|card| !card.leaving || card.shown > 0.0);
    moving
}

fn animated() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    on.as_bool()
}

impl Card {
    fn present(&mut self) {
        let seen = 1.0 - (1.0 - self.shown).powi(3);
        if !self.dragged {
            let (aside, down) = self.spot.slid((1.0 - seen) * SLIDE * self.scale);
            self.at = self.spot.at(self.picture.size, self.lift.round() as i32);
            self.at.x += aside;
            self.at.y += down;
        }
        unsafe {
            let _ = UpdateLayeredWindow(
                self.window,
                None,
                Some(&self.at),
                Some(&self.picture.size),
                Some(self.picture.canvas),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: (seen * 255.0) as u8,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                }),
                ULW_ALPHA,
            );
            let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
        }
    }
}

struct Picture {
    canvas: HDC,
    bitmap: HBITMAP,
    size: SIZE,
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.canvas);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

struct Words {
    text: Vec<u16>,
    font: HFONT,
    colour: u32,
    size: SIZE,
}

impl Drop for Words {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font.into());
        }
    }
}

const WRAPPED: DRAW_TEXT_FORMAT =
    DRAW_TEXT_FORMAT(DT_WORDBREAK.0 | DT_EDITCONTROL.0 | DT_NOPREFIX.0);

impl Words {
    fn measured(
        canvas: HDC,
        text: &str,
        face: &str,
        height: f32,
        colour: u32,
        widest: i32,
        lines: i32,
    ) -> Self {
        let mut words = Self {
            text: text.encode_utf16().collect(),
            font: font(face, height),
            colour,
            size: SIZE::default(),
        };
        if !words.text.is_empty() {
            let mut line = RECT::default();
            let mut all = RECT {
                right: widest,
                ..Default::default()
            };
            unsafe {
                SelectObject(canvas, words.font.into());
                DrawTextW(
                    canvas,
                    &mut [u16::from(b'X')],
                    &mut line,
                    DT_CALCRECT | DT_SINGLELINE,
                );
                DrawTextW(
                    canvas,
                    &mut words.text.clone(),
                    &mut all,
                    DT_CALCRECT | WRAPPED,
                );
            }
            words.size = SIZE {
                cx: all.right.min(widest),
                cy: all.bottom.min(line.bottom * lines),
            };
        }
        words
    }

    fn draw(&mut self, canvas: HDC, mut within: RECT, format: DRAW_TEXT_FORMAT) {
        if self.text.is_empty() {
            return;
        }
        unsafe {
            SelectObject(canvas, self.font.into());
            SetTextColor(canvas, COLORREF(self.colour.swap_bytes() >> 8));
            DrawTextW(canvas, &mut self.text, &mut within, format);
        }
    }
}

fn font(face: &str, height: f32) -> HFONT {
    unsafe {
        CreateFontW(
            -height.round() as i32,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            &HSTRING::from(face),
        )
    }
}

impl Picture {
    fn of(tone: Tone, text: &str, scale: f32) -> windows::core::Result<Self> {
        let px = |size: f32| (size * scale).round() as i32;
        let (first, rest) = text.trim().split_once('\n').unwrap_or((text.trim(), ""));
        let (glyph, colour) = tone.look();
        let (padding, icon) = (px(PADDING), px(ICON));
        let beside = padding + icon + px(12.0);
        let canvas = unsafe { CreateCompatibleDC(None) };
        let words = |text: &str, face, height: f32, colour, lines| {
            Words::measured(
                canvas,
                text,
                face,
                height * scale,
                colour,
                px(WIDEST),
                lines,
            )
        };
        let mut head = words(first.trim(), "Segoe UI Semibold", 14.0, INK, 2);
        let mut body = words(rest.trim(), "Segoe UI", 13.0, MUTED, 3);
        let mut sign = words(glyph, "Segoe MDL2 Assets", 14.0, colour, 1);
        let tall = head.size.cy + body.size.cy;
        let size = SIZE {
            cx: beside + head.size.cx.max(body.size.cx) + padding + px(4.0),
            cy: padding * 2 + tall.max(icon),
        };
        let mut pixels = std::ptr::null_mut();
        let bitmap = unsafe {
            CreateDIBSection(
                Some(canvas),
                &BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: size.cx,
                        biHeight: -size.cy,
                        biPlanes: 1,
                        biBitCount: 32,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                DIB_RGB_COLORS,
                &mut pixels,
                None,
                0,
            )
        }
        .inspect_err(|_| unsafe {
            let _ = DeleteDC(canvas);
        })?;
        let picture = Self {
            canvas,
            bitmap,
            size,
        };
        let pixels = unsafe {
            SelectObject(canvas, bitmap.into());
            SetBkMode(canvas, TRANSPARENT);
            std::slice::from_raw_parts_mut(pixels.cast::<u32>(), (size.cx * size.cy) as usize)
        };
        let (wide, high) = (size.cx as f32, size.cy as f32);
        let points = || {
            (0..size.cy).flat_map(|y| (0..size.cx).map(move |x| (x as f32 + 0.5, y as f32 + 0.5)))
        };
        let round = icon as f32 / 2.0;
        let middle = padding as f32 + round;
        for (pixel, (x, y)) in pixels.iter_mut().zip(points()) {
            let inside = covered((x - middle).hypot(y - middle) - round);
            *pixel = mix(SURFACE, colour, inside * 0.16);
        }
        sign.draw(
            canvas,
            RECT {
                left: padding,
                top: padding,
                right: padding + icon,
                bottom: padding + icon,
            },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        let mut top = padding + (icon - tall).max(0) / 2;
        for words in [&mut head, &mut body] {
            let bottom = top + words.size.cy;
            words.draw(
                canvas,
                RECT {
                    left: beside,
                    top,
                    right: beside + px(WIDEST),
                    bottom,
                },
                WRAPPED | DT_END_ELLIPSIS,
            );
            top = bottom;
        }
        unsafe {
            let _ = GdiFlush();
        }
        for (pixel, (x, y)) in pixels.iter_mut().zip(points()) {
            let edge = edge(x - wide / 2.0, y - high / 2.0, wide, high, 12.0 * scale);
            let line = covered(edge) - covered(edge + scale.round().max(1.0));
            *pixel = clear(mix(*pixel, OUTLINE, line), covered(edge));
        }
        Ok(picture)
    }
}

fn edge(x: f32, y: f32, wide: f32, high: f32, round: f32) -> f32 {
    let (across, down) = (x.abs() - wide / 2.0 + round, y.abs() - high / 2.0 + round);
    across.max(0.0).hypot(down.max(0.0)) + across.max(down).min(0.0) - round
}

fn covered(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

fn channels(colour: u32, change: impl Fn(u32, u32) -> f32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |all, shift| {
        all | (change(colour >> shift & 0xff, shift).round() as u32) << shift
    })
}

fn mix(under: u32, over: u32, amount: f32) -> u32 {
    channels(under, |value, shift| {
        let over = (over >> shift & 0xff) as f32;
        value as f32 + (over - value as f32) * amount
    })
}

fn clear(colour: u32, solid: f32) -> u32 {
    channels(colour, |value, _| value as f32 * solid) | ((solid * 255.0).round() as u32) << 24
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT {
        left: 1920,
        top: 40,
        right: 3840,
        bottom: 1080,
    };
    const SMALL: SIZE = SIZE { cx: 300, cy: 60 };

    #[test]
    fn every_place_stays_inside_its_own_screen_and_stacks_away_from_the_edge() {
        for (place, first, second) in [
            (Corner::TopStart, (1936, 56), (1936, 124)),
            (Corner::Top, (2746, 56), (2746, 124)),
            (Corner::TopEnd, (3524, 56), (3524, 124)),
            (Corner::BottomStart, (1936, 1004), (1936, 936)),
            (Corner::Bottom, (2746, 1004), (2746, 936)),
            (Corner::BottomEnd, (3524, 1004), (3524, 936)),
        ] {
            let spot = Spot {
                work: WORK,
                place,
                across: 16,
                down: 16,
            };
            let at = |lift| {
                let POINT { x, y } = spot.at(SMALL, lift);
                (x, y)
            };
            assert_eq!((at(0), at(68)), (first, second), "{place:?}");
        }
    }

    #[test]
    fn a_card_stays_where_it_was_dropped_and_never_leaves_the_screen() {
        for (x, y) in [
            (1920, 40),
            (2100, 700),
            (2700, 300),
            (2800, 1020),
            (3540, 45),
        ] {
            let (place, across, down) = left_at(WORK, POINT { x, y }, SMALL);
            let spot = Spot {
                work: WORK,
                place,
                across,
                down,
            };
            assert_eq!(spot.at(SMALL, 0), POINT { x, y }, "{place:?}");
        }
        let (place, across, down) = left_at(WORK, POINT { x: 3700, y: 1060 }, SMALL);
        assert_eq!((place, across, down), (Corner::BottomEnd, 0, 0));
    }

    #[test]
    fn a_card_is_solid_inside_clear_at_its_corners_and_grows_with_text_and_scale() {
        let one = Picture::of(Tone::Done, "Recording saved", 1.0).unwrap();
        let more = Picture::of(Tone::News, "Mail\nAnna: see you at eight", 1.0).unwrap();
        let big = Picture::of(Tone::Done, "Recording saved", 2.0).unwrap();
        let long = Picture::of(Tone::Problem, &"word ".repeat(400), 1.0).unwrap();
        assert!(more.size.cy >= one.size.cy);
        assert!((big.size.cx - one.size.cx * 2).abs() < 24);
        assert!(long.size.cx < 400 && long.size.cy < 100);
        let alpha =
            |x: i32, y: i32| unsafe { windows::Win32::Graphics::Gdi::GetPixel(one.canvas, x, y).0 };
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(one.size.cx - 6, one.size.cy / 2), 0x161313);
    }

    #[test]
    #[ignore = "shows cards on this PC's screen"]
    fn show_the_messages() {
        let folder = std::env::temp_dir().join(format!("slate-cards-{}", std::process::id()));
        start(Arc::new(Config::at(folder.clone()).unwrap()), || {});
        tell(Tone::Done, "Recording saved");
        tell(Tone::Problem, "Spotify is not running");
        tell(
            Tone::News,
            "Mail\nAnna: the meeting moved to eight, and the notes from last week are in the shared folder if you want to read them before we start tomorrow",
        );
        while WAITING.lock().unwrap().showing {
            thread::sleep(Duration::from_millis(100));
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    #[ignore = "shows a card on this PC's screen"]
    fn a_dragged_card_is_where_the_next_one_comes_and_a_click_closes_it() {
        let folder = std::env::temp_dir().join(format!("slate-drag-{}", std::process::id()));
        let home = Home {
            config: Arc::new(Config::at(folder.clone()).unwrap()),
            moved: Box::new(|| {}),
        };
        let look = || home.config.read(|settings| settings.overlay.clone());
        prepare();
        let mut cards = Vec::new();
        let mouse = |cards: &mut Vec<Card>, message, pt| {
            let hwnd = cards.last().unwrap().window;
            touched(
                cards,
                &home,
                &MSG {
                    hwnd,
                    message,
                    pt,
                    ..Default::default()
                },
            );
        };
        let near = |at: POINT, by: i32| POINT {
            x: at.x + by,
            y: at.y + by,
        };
        add(&mut cards, &look(), Tone::Done, "Dragged".to_owned());
        while step(&mut cards, Instant::now(), 0.01) {
            thread::sleep(Duration::from_millis(5));
        }
        let first = cards[0].at;
        mouse(&mut cards, WM_LBUTTONDOWN, near(first, 9));
        mouse(&mut cards, WM_MOUSEMOVE, near(first, 11));
        assert_eq!(cards[0].at, first);
        mouse(&mut cards, WM_MOUSEMOVE, near(first, -191));
        let dropped = near(first, -200);
        mouse(&mut cards, WM_LBUTTONUP, near(first, -191));
        step(&mut cards, Instant::now(), 0.01);
        let mut place = RECT::default();
        unsafe { GetWindowRect(cards[0].window, &mut place) }.unwrap();
        assert_eq!(
            (cards[0].at, place.left, place.top),
            (dropped, dropped.x, dropped.y)
        );
        add(&mut cards, &look(), Tone::Done, "The next".to_owned());
        assert!(!cards[0].leaving && cards[1].spot == cards[0].spot);
        mouse(&mut cards, WM_LBUTTONDOWN, dropped);
        mouse(&mut cards, WM_LBUTTONUP, dropped);
        assert!(cards[1].leaving);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn cards_wait_for_a_presentation_and_do_not_disturb_but_not_for_a_game_that_may_show_them() {
        let normal = QUERY_USER_NOTIFICATION_STATE::default();
        assert!(held(Some(QUNS_PRESENTATION_MODE), false, true, false));
        assert!(held(Some(QUNS_BUSY), true, true, false));
        assert!(!held(Some(QUNS_BUSY), false, true, true));
        assert!(!held(Some(QUNS_RUNNING_D3D_FULL_SCREEN), false, true, true));
        assert!(held(Some(QUNS_BUSY), false, false, false));
        assert!(held(Some(normal), false, true, true));
        assert!(!held(Some(normal), false, false, false));
    }

    #[test]
    fn what_is_held_is_shown_later_and_answers_to_a_tap_are_dropped() {
        let card = |tone, text: &str| (tone, text.to_owned());
        let mut said = vec![
            card(Tone::Done, "Saved"),
            card(Tone::News, "Alarm"),
            card(Tone::Example, "Here"),
            card(Tone::Problem, "Failed"),
        ];
        assert_eq!(next(&mut said, 4, true), [card(Tone::Example, "Here")]);
        assert_eq!(
            said,
            [card(Tone::News, "Alarm"), card(Tone::Problem, "Failed")]
        );
        assert_eq!(next(&mut said, 1, false), [card(Tone::News, "Alarm")]);
        assert_eq!(said, [card(Tone::Problem, "Failed")]);
    }

    #[test]
    fn colours_mix_and_fade_channel_by_channel() {
        assert_eq!(mix(0x000000, 0xff8040, 1.0), 0xff8040);
        assert_eq!(mix(0x102030, 0xff8040, 0.0), 0x102030);
        assert_eq!(clear(0xff8040, 1.0), 0xffff8040);
        assert_eq!(clear(0xff8040, 0.0), 0);
    }
}
