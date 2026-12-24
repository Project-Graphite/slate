use serde_json::Value;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Controls::{
    CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE,
    POINTER_FEEDBACK_DEFAULT, POINTER_TYPE_INFO, POINTER_TYPE_INFO_0,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::Pointer::{
    InjectSyntheticPointerInput, POINTER_FLAG_DOWN, POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE,
    POINTER_FLAG_UP, POINTER_FLAG_UPDATE, POINTER_FLAGS, POINTER_INFO, POINTER_TOUCH_INFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, PT_TOUCH, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

const MOST: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Finger {
    id: u32,
    x: i32,
    y: i32,
}

pub struct Fingers {
    device: HSYNTHETICPOINTERDEVICE,
    pub area: RECT,
    down: Vec<Finger>,
}

fn fingers(said: &Value, area: RECT) -> Vec<Finger> {
    let along = |part: &Value, from: i32, to: i32| {
        let length = f64::from(to - from);
        Some(from + (part.as_f64()? * length).clamp(0.0, length - 1.0) as i32)
    };
    said.as_array()
        .into_iter()
        .flatten()
        .filter_map(|finger| {
            Some(Finger {
                id: finger[0].as_u64().filter(|id| *id < u64::from(MOST))? as u32,
                x: along(&finger[1], area.left, area.right)?,
                y: along(&finger[2], area.top, area.bottom)?,
            })
        })
        .collect()
}

fn steps(before: &[Finger], now: &[Finger]) -> Vec<(Finger, POINTER_FLAGS)> {
    let touching = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
    let known = |list: &[Finger], id| list.iter().any(|finger| finger.id == id);
    before
        .iter()
        .filter(|finger| !known(now, finger.id))
        .map(|finger| (*finger, POINTER_FLAG_UP))
        .chain(now.iter().map(|finger| {
            let step = if known(before, finger.id) {
                POINTER_FLAG_UPDATE
            } else {
                POINTER_FLAG_DOWN
            };
            (*finger, step | touching)
        }))
        .collect()
}

impl Fingers {
    pub fn on(area: RECT) -> windows::core::Result<Self> {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            Ok(Self {
                device: CreateSyntheticPointerDevice(PT_TOUCH, MOST, POINTER_FEEDBACK_DEFAULT)?,
                area,
                down: Vec::new(),
            })
        }
    }

    pub fn touch(&mut self, said: &Value) {
        self.move_to(fingers(said, self.area));
    }

    pub fn hold(&mut self) {
        self.move_to(self.down.clone());
    }

    fn move_to(&mut self, now: Vec<Finger>) {
        let (left, top) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
            )
        };
        let input = steps(&self.down, &now)
            .into_iter()
            .map(|(finger, flags)| POINTER_TYPE_INFO {
                r#type: PT_TOUCH,
                Anonymous: POINTER_TYPE_INFO_0 {
                    touchInfo: POINTER_TOUCH_INFO {
                        pointerInfo: POINTER_INFO {
                            pointerType: PT_TOUCH,
                            pointerId: finger.id,
                            pointerFlags: flags,
                            ptPixelLocation: POINT {
                                x: finger.x - left,
                                y: finger.y - top,
                            },
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                },
            })
            .collect::<Vec<_>>();
        if input.is_empty() {
            return;
        }
        self.down = match unsafe { InjectSyntheticPointerInput(self.device, &input) } {
            Ok(()) => now,
            Err(_) => Vec::new(),
        };
    }
}

impl Drop for Fingers {
    fn drop(&mut self) {
        self.move_to(Vec::new());
        unsafe { DestroySyntheticPointerDevice(self.device) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const AREA: RECT = RECT {
        left: 2560,
        top: 100,
        right: 4360,
        bottom: 1180,
    };

    #[test]
    fn a_touch_lands_on_the_same_spot_of_the_extra_screen() {
        let found = fingers(
            &json!([
                [0, 0.5, 0.5],
                [1, 0, 1.0],
                [2, -1, 7],
                [10, 0.1, 0.1],
                [3, "x", 0]
            ]),
            AREA,
        );
        let spots = found
            .iter()
            .map(|finger| (finger.id, finger.x, finger.y))
            .collect::<Vec<_>>();
        assert_eq!(spots, [(0, 3460, 640), (1, 2560, 1179), (2, 2560, 1179)]);
    }

    #[test]
    fn fingers_go_down_once_then_move_and_are_lifted_when_gone() {
        let finger = |id| Finger { id, x: 1, y: 2 };
        let touching = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
        let step = |before: &[Finger], now: &[Finger]| {
            steps(before, now)
                .into_iter()
                .map(|(finger, flags)| (finger.id, flags))
                .collect::<Vec<_>>()
        };
        assert_eq!(step(&[], &[finger(0)]), [(0, POINTER_FLAG_DOWN | touching)]);
        assert_eq!(
            step(&[finger(0)], &[finger(0), finger(1)]),
            [
                (0, POINTER_FLAG_UPDATE | touching),
                (1, POINTER_FLAG_DOWN | touching)
            ]
        );
        assert_eq!(
            step(&[finger(0), finger(1)], &[finger(1)]),
            [(0, POINTER_FLAG_UP), (1, POINTER_FLAG_UPDATE | touching)]
        );
        assert_eq!(step(&[], &[]), []);
    }
}
