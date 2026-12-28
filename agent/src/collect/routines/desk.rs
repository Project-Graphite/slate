use crate::collect::startup::registry;
use crate::keys;
use crate::wait::until;
use serde_json::{Value, json};
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_SUCCESS, HLOCAL, LocalFree};
use windows::Win32::System::Power::{
    ACCESS_SCHEME, PowerEnumerate, PowerGetActiveScheme, PowerReadFriendlyName,
    PowerSetActiveScheme,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY};
use windows::core::GUID;

const STRENGTHS: [u128; 4] = [
    0xa1841308_3541_4fab_bc81_f71556f20b4a,
    0x381b4222_f694_41f0_9685_ff5bb260df2e,
    0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c,
    0xe9a42b02_d5df_448d_aa00_03f14749eb61,
];
const DESKTOPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

fn active() -> Option<GUID> {
    let mut found = std::ptr::null_mut();
    if unsafe { PowerGetActiveScheme(None, &mut found) } != ERROR_SUCCESS {
        return None;
    }
    let scheme = unsafe { *found };
    unsafe { LocalFree(Some(HLOCAL(found.cast()))) };
    Some(scheme)
}

fn name(scheme: &GUID) -> String {
    let mut buffer = [0u8; 512];
    let mut size = buffer.len() as u32;
    let read = unsafe {
        PowerReadFriendlyName(
            None,
            Some(scheme),
            None,
            None,
            Some(buffer.as_mut_ptr()),
            &mut size,
        )
    };
    if read != ERROR_SUCCESS {
        return format!("{scheme:?}");
    }
    let wide = buffer[..size as usize]
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|letter| *letter != 0)
        .collect::<Vec<_>>();
    String::from_utf16_lossy(&wide)
}

fn schemes() -> Vec<GUID> {
    (0..)
        .map_while(|index| {
            let mut scheme = GUID::zeroed();
            let mut size = size_of::<GUID>() as u32;
            let found = unsafe {
                PowerEnumerate(
                    None,
                    None,
                    None,
                    ACCESS_SCHEME,
                    index,
                    Some((&raw mut scheme).cast()),
                    &mut size,
                )
            };
            (found == ERROR_SUCCESS).then_some(scheme)
        })
        .collect()
}

fn strength(scheme: &GUID) -> Option<usize> {
    STRENGTHS
        .iter()
        .position(|known| scheme.to_u128() == *known)
}

pub fn plans() -> Vec<Value> {
    let current = active();
    schemes()
        .iter()
        .map(|scheme| {
            json!({"id": format!("{scheme:?}"), "name": name(scheme), "active": current == Some(*scheme), "strength": strength(scheme)})
        })
        .collect()
}

pub fn set_plan(message: &Value) -> Result<Value, String> {
    let wanted = message["id"].as_str().or_else(|| message["name"].as_str());
    let scheme = schemes()
        .into_iter()
        .find(|scheme| {
            Some(format!("{scheme:?}").as_str()) == wanted || Some(name(scheme).as_str()) == wanted
        })
        .ok_or("This power plan is no longer available")?;
    let said = name(&scheme);
    let done = unsafe { PowerSetActiveScheme(None, Some(&scheme)) };
    if done != ERROR_SUCCESS || active() != Some(scheme) {
        return Err(format!("Windows did not switch to {said}"));
    }
    Ok(format!("{said} is on").into())
}

fn place(ids: &[u8], current: &[u8]) -> Option<(usize, usize)> {
    let at = ids
        .as_chunks::<16>()
        .0
        .iter()
        .position(|id| id == current)?;
    Some((at + 1, ids.len() / 16))
}

pub fn desktops() -> Option<(usize, usize)> {
    let read = |name: &str| registry(HKEY_CURRENT_USER, DESKTOPS, name, RRF_RT_REG_BINARY);
    place(&read("VirtualDesktopIDs")?, &read("CurrentVirtualDesktop")?)
}

fn steps(at: usize, wanted: usize) -> Vec<&'static str> {
    let key = if wanted > at {
        "win+ctrl+right"
    } else {
        "win+ctrl+left"
    };
    vec![key; wanted.abs_diff(at)]
}

pub fn go(message: &Value) -> Result<Value, String> {
    let before = desktops();
    let arrived = |wanted: (usize, usize)| {
        until(Duration::from_secs(2), || desktops() == Some(wanted))
            .then(|| format!("Desktop {} of {}", wanted.0, wanted.1))
            .ok_or_else(|| "Windows did not change the desktop".to_owned())
    };
    let press = |combos: &[&str]| {
        combos.iter().try_for_each(|combo| {
            keys::press(combo)?;
            std::thread::sleep(Duration::from_millis(120));
            Ok::<_, String>(())
        })
    };
    let said = match message["to"].as_str() {
        Some(to @ ("next" | "previous")) => {
            let key = if to == "next" {
                "win+ctrl+right"
            } else {
                "win+ctrl+left"
            };
            press(&[key])?;
            match before {
                Some((at, count)) => {
                    let wanted = if to == "next" {
                        (at + 1).min(count)
                    } else {
                        at.saturating_sub(1).max(1)
                    };
                    arrived((wanted, count))?
                }
                None => "Changed desktop".to_owned(),
            }
        }
        Some(to @ ("new" | "close")) => {
            press(&[if to == "new" {
                "win+ctrl+d"
            } else {
                "win+ctrl+f4"
            }])?;
            let (at, count) = before.unwrap_or((1, 1));
            if to == "close" && count == 1 {
                return Err("There is only one desktop".to_owned());
            }
            if !until(Duration::from_secs(2), || {
                desktops().is_some_and(|(_, now)| {
                    if to == "new" {
                        now == count + 1
                    } else {
                        now + 1 == count
                    }
                })
            }) {
                return Err("Windows could not change desktops".to_owned());
            }
            if to == "new" {
                format!("Created desktop {}", count + 1)
            } else {
                format!("Desktop {at} is closed")
            }
        }
        _ => {
            let wanted = message["number"].as_u64().ok_or("Choose a desktop")? as usize;
            let (at, count) = before.ok_or("Windows could not list the desktops")?;
            if !(1..=count).contains(&wanted) {
                return Err(format!("There is no desktop {wanted}"));
            }
            press(&steps(at, wanted))?;
            arrived((wanted, count))?
        }
    };
    Ok(said.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_in_front_is_found_and_walked_to() {
        let ids = [[1u8; 16], [2; 16], [3; 16]].concat();
        assert_eq!(place(&ids, &[2; 16]), Some((2, 3)));
        assert_eq!(place(&ids, &[9; 16]), None);
        assert_eq!(steps(3, 1), ["win+ctrl+left"; 2]);
        assert!(steps(2, 2).is_empty());
    }

    #[test]
    fn the_plans_of_windows_are_known_from_slow_to_fast() {
        let plan = |known: u128| strength(&GUID::from_u128(known));
        assert_eq!(plan(0xa1841308_3541_4fab_bc81_f71556f20b4a), Some(0));
        assert_eq!(plan(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c), Some(2));
        assert_eq!(plan(7), None);
    }

    #[test]
    #[ignore = "reads this PC's power plans and desktops"]
    fn show_the_plans() {
        println!("{:?} {:?}", plans(), desktops());
    }
}
