use crate::keys;
use serde_json::Value;
use std::collections::VecDeque;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const TEXT_LIMIT: usize = 4_000;

#[derive(Default)]
pub struct Held {
    buttons: Vec<String>,
    keys: Vec<String>,
}

impl Held {
    pub fn is_empty(&self) -> bool {
        self.buttons.is_empty() && self.keys.is_empty()
    }

    pub fn release(&mut self) {
        if let Err(error) = send(&self.released()) {
            crate::log::write(&format!("letting go failed: {error}"));
        }
    }

    fn released(&mut self) -> Vec<INPUT> {
        let buttons = self
            .buttons
            .drain(..)
            .filter_map(|button| button_stroke(&button, false).ok());
        let keys = self
            .keys
            .drain(..)
            .filter_map(|combo| keys::strokes(&combo, false, true).ok())
            .flatten();
        buttons.chain(keys).collect()
    }
}

pub fn act(message: &Value, held: &mut Held) -> Result<Value, String> {
    let (strokes, said) = plan(message, held)?;
    send(&strokes)?;
    Ok(said)
}

fn send(strokes: &[INPUT]) -> Result<(), String> {
    if strokes.is_empty()
        || unsafe { SendInput(strokes, size_of::<INPUT>() as i32) } as usize == strokes.len()
    {
        Ok(())
    } else {
        Err("Windows blocked it. The app in front may be running as administrator".to_owned())
    }
}

fn plan(message: &Value, held: &mut Held) -> Result<(Vec<INPUT>, Value), String> {
    let action = message["act"].as_str().unwrap_or_default();
    let text = |key: &str| {
        message[key]
            .as_str()
            .ok_or_else(|| format!("{action} needs {key}"))
    };
    let amount = |key: &str| message[key].as_i64().unwrap_or(0).clamp(-4_000, 4_000) as i32;
    let strokes = match action {
        "input.move" => vec![mouse(amount("dx"), amount("dy"), 0, MOUSEEVENTF_MOVE)],
        "input.scroll" => [("dy", MOUSEEVENTF_WHEEL), ("dx", MOUSEEVENTF_HWHEEL)]
            .into_iter()
            .filter(|(axis, _)| amount(axis) != 0)
            .map(|(axis, wheel)| mouse(0, 0, amount(axis), wheel))
            .collect(),
        "input.zoom" => {
            let mut strokes = keys::strokes("ctrl", true, false)?;
            strokes.push(mouse(0, 0, amount("by"), MOUSEEVENTF_WHEEL));
            strokes.extend(keys::strokes("ctrl", false, true)?);
            strokes
        }
        "input.click" => {
            let button = text("button")?;
            vec![button_stroke(button, true)?, button_stroke(button, false)?]
        }
        "input.button" => {
            let button = text("button")?;
            let down = message["down"] == true;
            let stroke = button_stroke(button, down)?;
            held.buttons.retain(|known| known != button);
            if down {
                held.buttons.push(button.to_owned());
            }
            vec![stroke]
        }
        "input.hold" => {
            let combo = text("keys")?;
            let down = message["down"] == true;
            let strokes = keys::strokes(combo, down, !down)?;
            held.keys.retain(|known| known != combo);
            if down {
                held.keys.push(combo.to_owned());
            }
            strokes
        }
        "input.alive" => Vec::new(),
        "input.press" => keys::strokes(text("keys")?, true, true)?,
        "input.erase" => {
            let mut strokes = Vec::new();
            for _ in 0..amount("count") {
                strokes.extend(keys::strokes("backspace", true, true)?);
            }
            return Ok((strokes, "Removed what was typed".into()));
        }
        "input.text" => {
            let typed = text("text")?;
            if typed.chars().count() > TEXT_LIMIT {
                return Err(format!("The text is longer than {TEXT_LIMIT} letters"));
            }
            return Ok((typing(typed)?, "Typed the text".into()));
        }
        _ => return Err(format!("unknown input action {action}")),
    };
    Ok((strokes, Value::Null))
}

pub fn gather(message: &mut Value, waiting: &mut VecDeque<Value>) {
    if !(message["act"] == "input.move" || message["act"] == "input.scroll") {
        return;
    }
    while waiting
        .front()
        .is_some_and(|next| next["act"] == message["act"] && next["ask"].is_null())
    {
        let Some(next) = waiting.pop_front() else {
            return;
        };
        for axis in ["dx", "dy"] {
            message[axis] =
                (message[axis].as_i64().unwrap_or(0) + next[axis].as_i64().unwrap_or(0)).into();
        }
    }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn button_stroke(button: &str, down: bool) -> Result<INPUT, String> {
    let (press, release) = match button {
        "left" => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        other => return Err(format!("unknown mouse button {other}")),
    };
    Ok(mouse(0, 0, 0, if down { press } else { release }))
}

fn typing(text: &str) -> Result<Vec<INPUT>, String> {
    let mut strokes = Vec::new();
    for letter in text.chars() {
        match letter {
            '\r' => {}
            '\n' => strokes.extend(keys::strokes("enter", true, true)?),
            '\t' => strokes.extend(keys::strokes("tab", true, true)?),
            letter => {
                for unit in letter.encode_utf16(&mut [0; 2]) {
                    for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
                        strokes.push(INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 {
                                ki: KEYBDINPUT {
                                    wScan: *unit,
                                    dwFlags: flags,
                                    ..Default::default()
                                },
                            },
                        });
                    }
                }
            }
        }
    }
    Ok(strokes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mice(strokes: &[INPUT]) -> Vec<(i32, i32, i32, MOUSE_EVENT_FLAGS)> {
        strokes
            .iter()
            .filter(|stroke| stroke.r#type == INPUT_MOUSE)
            .map(|stroke| unsafe {
                let mouse = stroke.Anonymous.mi;
                (mouse.dx, mouse.dy, mouse.mouseData as i32, mouse.dwFlags)
            })
            .collect()
    }

    fn keyboard(strokes: &[INPUT]) -> Vec<(u16, u16, bool)> {
        strokes
            .iter()
            .filter(|stroke| stroke.r#type == INPUT_KEYBOARD)
            .map(|stroke| unsafe {
                let key = stroke.Anonymous.ki;
                (key.wVk.0, key.wScan, key.dwFlags.contains(KEYEVENTF_KEYUP))
            })
            .collect()
    }

    fn planned(message: Value) -> Vec<INPUT> {
        plan(&message, &mut Held::default()).unwrap().0
    }

    #[test]
    fn moves_clicks_and_scrolls_become_mouse_events() {
        assert_eq!(
            mice(&planned(json!({"act": "input.move", "dx": 4, "dy": -9}))),
            [(4, -9, 0, MOUSEEVENTF_MOVE)]
        );
        assert_eq!(
            mice(&planned(
                json!({"act": "input.scroll", "dx": 0, "dy": -240})
            )),
            [(0, 0, -240, MOUSEEVENTF_WHEEL)]
        );
        assert_eq!(
            mice(&planned(json!({"act": "input.click", "button": "right"}))),
            [
                (0, 0, 0, MOUSEEVENTF_RIGHTDOWN),
                (0, 0, 0, MOUSEEVENTF_RIGHTUP)
            ]
        );
        let zoom = planned(json!({"act": "input.zoom", "by": 120}));
        assert_eq!(mice(&zoom), [(0, 0, 120, MOUSEEVENTF_WHEEL)]);
        assert_eq!(
            keyboard(&zoom)
                .iter()
                .map(|key| (key.0, key.2))
                .collect::<Vec<_>>(),
            [(VK_CONTROL.0, false), (VK_CONTROL.0, true)]
        );
    }

    #[test]
    fn text_is_typed_as_unicode_with_real_enter_and_tab() {
        let strokes = planned(json!({"act": "input.text", "text": "é😀\r\n"}));
        let keys = keyboard(&strokes);
        assert_eq!(
            keys.iter().map(|key| key.1).take(6).collect::<Vec<_>>(),
            [0xe9, 0xe9, 0xd83d, 0xd83d, 0xde00, 0xde00]
        );
        assert_eq!(keys[6].0, VK_RETURN.0);
        assert_eq!(keys.len(), 8);
        assert!(
            plan(
                &json!({"act": "input.text", "text": "a".repeat(TEXT_LIMIT + 1)}),
                &mut Held::default()
            )
            .is_err()
        );
    }

    #[test]
    fn erasing_presses_backspace_and_never_backwards() {
        let strokes = planned(json!({"act": "input.erase", "count": 2}));
        assert_eq!(keyboard(&strokes).len(), 4);
        assert!(keyboard(&strokes).iter().all(|key| key.0 == VK_BACK.0));
        assert!(planned(json!({"act": "input.erase", "count": -5})).is_empty());
    }

    #[test]
    fn everything_held_is_let_go() {
        let mut held = Held::default();
        for message in [
            json!({"act": "input.button", "button": "left", "down": true}),
            json!({"act": "input.hold", "keys": "ctrl+m", "down": true}),
        ] {
            plan(&message, &mut held).unwrap();
        }
        assert!(!held.is_empty());
        let released = held.released();
        assert_eq!(mice(&released), [(0, 0, 0, MOUSEEVENTF_LEFTUP)]);
        assert!(keyboard(&released).iter().all(|key| key.2));
        assert_eq!(keyboard(&released).len(), 2);
        assert!(held.is_empty() && held.released().is_empty());
        assert!(
            plan(
                &json!({"act": "input.button", "button": "thumb", "down": true}),
                &mut held
            )
            .is_err()
        );
        assert!(held.is_empty());
    }

    #[test]
    fn waiting_moves_become_one_and_nothing_jumps_a_click() {
        let movement = |dx: i64| json!({"act": "input.move", "dx": dx, "dy": 1});
        let click = json!({"act": "input.click", "button": "left"});
        let mut waiting = VecDeque::from([movement(2), movement(3), click.clone(), movement(4)]);
        let mut first = movement(1);
        gather(&mut first, &mut waiting);
        assert_eq!(
            (first["dx"].as_i64(), first["dy"].as_i64()),
            (Some(6), Some(3))
        );
        assert_eq!(waiting, VecDeque::from([click, movement(4)]));
    }
}
