use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub fn strokes(combo: &str, down: bool, up: bool) -> Result<Vec<INPUT>, String> {
    let keys = combo
        .split('+')
        .map(|name| code(name.trim()).ok_or_else(|| format!("There is no key called “{name}”")))
        .collect::<Result<Vec<_>, _>>()?;
    if keys.is_empty() || keys.len() > 6 {
        return Err("A hotkey has one to six keys".to_owned());
    }
    let pressed = keys.iter().filter(|_| down).map(|key| stroke(*key, false));
    let released = keys
        .iter()
        .rev()
        .filter(|_| up)
        .map(|key| stroke(*key, true));
    Ok(pressed.chain(released).collect())
}

pub fn shortcut(combo: &str) -> Result<(HOT_KEY_MODIFIERS, VIRTUAL_KEY), String> {
    let (held, last) = combo.rsplit_once('+').unwrap_or_default();
    let last = if held.is_empty() { combo } else { last };
    let mut with = HOT_KEY_MODIFIERS(0);
    for name in held.split('+').filter(|name| !name.is_empty()) {
        with |= match name.trim().to_ascii_lowercase().as_str() {
            "ctrl" => MOD_CONTROL,
            "alt" => MOD_ALT,
            "shift" => MOD_SHIFT,
            "win" => MOD_WIN,
            _ => return Err("A shortcut has one key besides Ctrl, Alt, Shift and Win".to_owned()),
        };
    }
    let key = code(last.trim()).ok_or_else(|| format!("There is no key called “{last}”"))?;
    if [VK_CONTROL, VK_MENU, VK_RMENU, VK_SHIFT, VK_LWIN].contains(&key) {
        return Err("Add one more key to Ctrl, Alt, Shift or Win".to_owned());
    }
    let alone = key == VK_PAUSE || (VK_F1.0..=VK_F24.0).contains(&key.0);
    if !alone && !with.contains(MOD_CONTROL) && !with.contains(MOD_ALT) && !with.contains(MOD_WIN) {
        return Err("Add Ctrl, Alt or Win so you can still type the key normally".to_owned());
    }
    Ok((with, key))
}

pub fn press(combo: &str) -> Result<String, String> {
    let strokes = strokes(combo, true, true)?;
    if send(&strokes) {
        Ok(format!("Pressed {}", combo.replace('+', " + ")))
    } else {
        Err("Windows blocked the keys. The active app may be running as administrator".to_owned())
    }
}

pub fn send(strokes: &[INPUT]) -> bool {
    let presses = strokes.iter().any(|stroke| {
        stroke.r#type == INPUT_KEYBOARD
            && !unsafe { stroke.Anonymous.ki }
                .dwFlags
                .contains(KEYEVENTF_KEYUP)
    });
    !(presses && out_of_reach())
        && unsafe { SendInput(strokes, size_of::<INPUT>() as i32) } as usize == strokes.len()
}

fn out_of_reach() -> bool {
    let mut front = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut front)) };
    let Ok(front) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, front) })
    else {
        return false;
    };
    let above = elevated(front) && !elevated(unsafe { GetCurrentProcess() });
    let _ = unsafe { CloseHandle(front) };
    above
}

fn elevated(process: HANDLE) -> bool {
    let mut token = HANDLE::default();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let asked = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut 0,
        )
    };
    let _ = unsafe { CloseHandle(token) };
    asked.is_ok() && elevation.TokenIsElevated != 0
}

fn stroke(key: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if extended(key) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: unsafe { MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC) } as u16,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn extended(key: VIRTUAL_KEY) -> bool {
    matches!(
        key,
        VK_LWIN
            | VK_RMENU
            | VK_INSERT
            | VK_DELETE
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_SNAPSHOT
    ) || (VK_BROWSER_BACK.0..=VK_LAUNCH_APP2.0).contains(&key.0)
}

fn layouts() -> impl Iterator<Item = HKL> {
    let mut installed = [HKL::default(); 16];
    unsafe {
        let count = GetKeyboardLayoutList(Some(&mut installed)) as usize;
        std::iter::once(GetKeyboardLayout(0)).chain(installed.into_iter().take(count))
    }
}

fn code(name: &str) -> Option<VIRTUAL_KEY> {
    let name = name.to_ascii_lowercase();
    if let [letter] = name.as_bytes() {
        if letter.is_ascii_alphanumeric() {
            return Some(VIRTUAL_KEY(letter.to_ascii_uppercase().into()));
        }
        return layouts()
            .map(|layout| unsafe { VkKeyScanExW((*letter).into(), layout) })
            .find(|typed| (0..=0xff).contains(typed))
            .map(|typed| VIRTUAL_KEY(typed as u16));
    }
    if let Some(number) = name
        .strip_prefix('f')
        .and_then(|number| number.parse::<u16>().ok())
    {
        return (1..=24)
            .contains(&number)
            .then(|| VIRTUAL_KEY(VK_F1.0 + number - 1));
    }
    Some(match name.as_str() {
        "ctrl" => VK_CONTROL,
        "alt" => VK_MENU,
        "altgr" => VK_RMENU,
        "shift" => VK_SHIFT,
        "win" => VK_LWIN,
        "enter" => VK_RETURN,
        "esc" => VK_ESCAPE,
        "tab" => VK_TAB,
        "space" => VK_SPACE,
        "backspace" => VK_BACK,
        "delete" => VK_DELETE,
        "insert" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "printscreen" => VK_SNAPSHOT,
        "pause" => VK_PAUSE,
        "plus" => VK_OEM_PLUS,
        "playpause" => VK_MEDIA_PLAY_PAUSE,
        "nexttrack" => VK_MEDIA_NEXT_TRACK,
        "prevtrack" => VK_MEDIA_PREV_TRACK,
        "volumeup" => VK_VOLUME_UP,
        "volumedown" => VK_VOLUME_DOWN,
        "volumemute" => VK_VOLUME_MUTE,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_keys() {
        assert_eq!(code("Ctrl"), Some(VK_CONTROL));
        assert_eq!(code("f13"), Some(VK_F13));
        assert_eq!(code("a"), Some(VK_A));
        assert!(code("/").is_some() && code("'").is_some());
        assert_eq!(code("f25"), None);
        assert_eq!(code("hyper"), None);
    }

    #[test]
    fn punctuation_is_found_whichever_layout_is_active() {
        for layout in layouts() {
            unsafe { ActivateKeyboardLayout(layout, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)) }.unwrap();
            assert_eq!(code("/"), Some(VK_OEM_2));
            assert_eq!(code("'"), Some(VK_OEM_7));
        }
    }

    #[test]
    fn a_shortcut_never_takes_a_key_that_types() {
        assert_eq!(shortcut("win+`"), Ok((MOD_WIN, VK_OEM_3)));
        assert_eq!(
            shortcut("Ctrl + Alt + v"),
            Ok((MOD_CONTROL | MOD_ALT, VK_V))
        );
        assert_eq!(shortcut("f13"), Ok((HOT_KEY_MODIFIERS(0), VK_F13)));
        for refused in ["v", "shift+v", "ctrl", "ctrl+alt", "a+b", "ctrl+nope", ""] {
            assert!(shortcut(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn nonsense_is_refused_before_any_key_is_sent() {
        assert!(press("ctrl+nope").is_err());
        assert!(press("a+b+c+d+e+f+g").is_err());
    }
}
