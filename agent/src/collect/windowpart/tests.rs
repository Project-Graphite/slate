use super::*;
use windows::Win32::Foundation::{COLORREF, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOWNA,
    SetWindowDisplayAffinity, ShowWindow, ULW_OPAQUE, UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE,
    WDA_NONE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

fn part(sides: [f64; 4], width: f64, height: f64) -> Part {
    let [left, top, right, bottom] = sides;
    Part::read(&json!([left, top, right, bottom, width, height])).unwrap()
}

fn area(left: u32, top: u32, width: u32, height: u32) -> Area {
    Area {
        left,
        top,
        width,
        height,
    }
}

fn wish(title: &str, window: u64, alone: bool) -> Wish {
    Wish {
        app: "Code".to_owned(),
        title: title.to_owned(),
        window,
        alone,
        part: part([0., 0., 10., 10.], 10., 10.),
        frame: Frame {
            width: 10,
            height: 10,
            fill: false,
        },
    }
}

#[test]
fn a_part_keeps_its_place_at_the_side_it_is_near() {
    let corner = part([800., 500., 1000., 600.], 1000., 600.);
    assert_eq!(corner.on(1000, 600, 1.), area(800, 500, 200, 100));
    assert_eq!(corner.on(1600, 900, 1.), area(1400, 800, 200, 100));
    let bar = part([0., 0., 1000., 40.], 1000., 600.);
    assert_eq!(bar.on(1600, 900, 1.), area(0, 0, 1600, 40));
}

#[test]
fn a_part_follows_the_scale_of_the_monitor() {
    let corner = part([800., 500., 1000., 600.], 1000., 600.);
    assert_eq!(corner.on(1500, 900, 1.5), area(1200, 750, 300, 150));
}

#[test]
fn a_part_that_would_shrink_away_takes_its_share_of_the_window() {
    let middle = part([300., 100., 700., 500.], 1000., 600.);
    assert_eq!(middle.on(500, 600, 1.), area(150, 100, 200, 400));
    assert_eq!(middle.on(1, 1, 1.), area(0, 0, 1, 1));
}

#[test]
fn a_part_outside_its_window_is_refused() {
    for wrong in [
        json!([0, 0, 1001, 600, 1000, 600]),
        json!([500, 0, 500, 600, 1000, 600]),
        json!([-1, 0, 500, 600, 1000, 600]),
        json!([0, 0, 500]),
        Value::Null,
    ] {
        assert_eq!(Part::read(&wrong), None, "{wrong}");
    }
}

#[test]
fn a_window_is_found_again_by_program_and_title() {
    let open = [
        (1, "Edge", "main.rs - slate"),
        (2, "Code", "notes.md - diary"),
        (3, "Code", "main.rs - slate"),
    ];
    let title = "main.rs - slate";
    assert_eq!(again(&wish(title, 9, false), None, &open), Some(2));
    assert_eq!(again(&wish(title, 2, false), None, &open), Some(1));
    assert_eq!(again(&wish(title, 2, false), Some(3), &open), Some(2));
    assert_eq!(again(&wish(title, 1, false), None, &open), Some(2));
}

#[test]
fn a_window_whose_title_changed_a_little_is_still_found() {
    let open = [
        (2, "Code", "notes.md - diary - Code"),
        (3, "Code", "Build 71% - slate - Code"),
    ];
    let find = |title: &str, alone| again(&wish(title, 9, alone), None, &open);
    assert_eq!(find("Build 4% - slate - Code", false), Some(1));
    assert_eq!(find("Something else - Code", false), None);
    assert_eq!(find("Something else - Code", true), None);
}

#[test]
fn the_only_window_of_a_program_is_found_whatever_its_title_says() {
    let open = [(1, "Edge", "News"), (2, "Code", "notes.md")];
    assert_eq!(again(&wish("41%", 9, true), None, &open), Some(1));
    assert_eq!(again(&wish("41%", 9, false), None, &open), None);
    assert_eq!(again(&wish("41%", 9, true), None, &open[..1]), None);
}

#[test]
fn a_packet_says_how_long_it_is() {
    assert_eq!(packet(b"{}"), [0, 0, 0, 2, b'{', b'}']);
    assert_eq!(packet(&[]), [0; 4]);
}

struct Hidden(HWND);

impl Hidden {
    fn open(width: i32, height: i32, colour: u32) -> Self {
        let window = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("Static"),
                w!("Slate test"),
                WS_POPUP,
                -30_000,
                -30_000,
                width,
                height,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        };
        let hidden = Self(window);
        hidden.paint(width, height, colour);
        let _ = unsafe { ShowWindow(window, SW_SHOWNA) };
        hidden
    }

    fn paint(&self, width: i32, height: i32, colour: u32) {
        let pixels = vec![colour; (width * height) as usize];
        unsafe {
            let board = CreateCompatibleDC(None);
            let picture = CreateBitmap(width, height, 1, 32, Some(pixels.as_ptr().cast()));
            let before = SelectObject(board, picture.into());
            UpdateLayeredWindow(
                self.0,
                None,
                None,
                Some(&SIZE {
                    cx: width,
                    cy: height,
                }),
                Some(board),
                Some(&POINT::default()),
                COLORREF(0),
                None,
                ULW_OPAQUE,
            )
            .unwrap();
            SelectObject(board, before);
            let _ = DeleteObject(picture.into());
            let _ = DeleteDC(board);
        }
    }

    fn watched(&self) -> Watch {
        let scale = scale_of(self.0);
        let mut wish = wish("Slate test", number(self.0), true);
        wish.part = part(
            [0., 0., 200. / scale, 150. / scale],
            400. / scale,
            300. / scale,
        );
        let mut watch = Watch::on(wish);
        watch.window = Some(self.0);
        watch
    }

    fn pictured(&self, watch: &mut Watch) -> Option<(u32, u32, u32)> {
        let mut seen = None;
        until_every(Duration::from_secs(3), Duration::from_millis(20), || {
            let mut message = MSG::default();
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
            if watch.picture().unwrap().is_some() {
                seen = watch.shown.as_ref().map(|pixels| {
                    let colour = u32::from_le_bytes(pixels.bytes[..4].try_into().unwrap());
                    (pixels.width, pixels.height, colour & 0xff_ffff)
                });
            }
            seen.is_some()
        });
        seen
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[test]
#[ignore = "films a window of its own outside every monitor"]
fn windows_films_a_window_that_nobody_sees() {
    openwindows::aware();
    let window = Hidden::open(400, 300, 0x20_3040);
    let mut watch = window.watched();
    assert_eq!(watch.look(), Sight::Live);
    assert_eq!(window.pictured(&mut watch), Some((200, 150, 0x20_3040)));
    assert_eq!(window.pictured(&mut watch), None);
    window.paint(400, 300, 0x60_2010);
    assert_eq!(window.pictured(&mut watch), Some((200, 150, 0x60_2010)));
    window.paint(600, 500, 0x10_6020);
    assert_eq!(window.pictured(&mut watch), Some((200, 150, 0x10_6020)));
    unsafe { SetWindowDisplayAffinity(window.0, WDA_EXCLUDEFROMCAPTURE).unwrap() };
    assert_eq!(watch.look(), Sight::Protected);
    assert!(watch.film.is_none());
    unsafe { SetWindowDisplayAffinity(window.0, WDA_NONE).unwrap() };
    assert_eq!(watch.look(), Sight::Live);
    assert_eq!(window.pictured(&mut watch), Some((200, 150, 0x10_6020)));
    let handle = window.0;
    drop(window);
    assert_eq!(Sight::of(handle), Sight::Gone);
    watch.look();
    assert!(watch.film.is_none());
}

#[test]
#[ignore = "films windows of its own outside every monitor"]
fn windows_that_close_while_they_are_filmed_hold_nobody_up() {
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        openwindows::aware();
        for _ in 0..200 {
            let window = Hidden::open(400, 300, 0x20_3040);
            let mut watch = window.watched();
            window.pictured(&mut watch);
            drop(window);
            assert_eq!(watch.look(), Sight::Gone);
        }
        done.send(()).unwrap();
    });
    assert_eq!(finished.recv_timeout(Duration::from_secs(50)), Ok(()));
}
