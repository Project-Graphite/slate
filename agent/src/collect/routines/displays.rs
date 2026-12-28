use crate::config::Config;
use crate::overlay::{self, Tone};
use crate::server::{hex, now_ms, unhex};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_ADAPTER_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, DisplayConfigSetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QUERY_DISPLAY_CONFIG_FLAGS,
    QueryDisplayConfig, SDC_ALLOW_CHANGES, SDC_APPLY, SDC_SAVE_TO_DATABASE,
    SDC_USE_SUPPLIED_DISPLAY_CONFIG, SET_DISPLAY_CONFIG_FLAGS, SetDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, LUID};

const KEEP_WITHIN: Duration = Duration::from_secs(15);
const PERCENTS: [u32; 12] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500];
const GET_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-3);
const SET_SCALE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(-4);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub hertz: u32,
    pub x: i32,
    pub y: i32,
    pub scale: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Screens {
    pub name: String,
    pub screens: Vec<Screen>,
    paths: String,
    modes: String,
    adapters: Vec<(u64, String)>,
}

#[repr(C)]
struct Scale {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    lowest: i32,
    current: i32,
    highest: i32,
}

#[repr(C)]
struct NewScale {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    relative: i32,
}

fn wide(text: &[u16]) -> String {
    let end = text
        .iter()
        .position(|letter| *letter == 0)
        .unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

fn luid(id: LUID) -> u64 {
    (id.HighPart as u64) << 32 | u64::from(id.LowPart)
}

fn header<T>(
    kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    adapter: LUID,
    id: u32,
) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: size_of::<T>() as u32,
        adapterId: adapter,
        id,
    }
}

fn percent(lowest: i32, current: i32) -> Option<u32> {
    PERCENTS
        .get(usize::try_from(current - lowest).ok()?)
        .copied()
}

fn relative(lowest: i32, highest: i32, wanted: u32) -> Option<i32> {
    let at = PERCENTS.iter().position(|one| *one == wanted)? as i32 + lowest;
    (lowest..=highest).contains(&at).then_some(at)
}

fn scale(adapter: LUID, source: u32) -> Option<Scale> {
    let mut scale = Scale {
        header: header::<Scale>(GET_SCALE, adapter, source),
        lowest: 0,
        current: 0,
        highest: 0,
    };
    (unsafe { DisplayConfigGetDeviceInfo(&mut scale.header) } == 0).then_some(scale)
}

pub type Layout = (Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>);

pub fn query(which: QUERY_DISPLAY_CONFIG_FLAGS) -> Result<Layout, String> {
    let (mut paths, mut modes) = (0, 0);
    let sized = unsafe { GetDisplayConfigBufferSizes(which, &mut paths, &mut modes) };
    if sized != ERROR_SUCCESS {
        return Err("Windows did not list the screens".to_owned());
    }
    let mut path_list = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
    let mut mode_list = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
    let read = unsafe {
        QueryDisplayConfig(
            which,
            &mut paths,
            path_list.as_mut_ptr(),
            &mut modes,
            mode_list.as_mut_ptr(),
            None,
        )
    };
    if read != ERROR_SUCCESS {
        return Err("Windows did not list the screens".to_owned());
    }
    path_list.truncate(paths as usize);
    mode_list.truncate(modes as usize);
    Ok((path_list, mode_list))
}

pub fn adapter_path(adapter: LUID) -> String {
    let mut name = DISPLAYCONFIG_ADAPTER_NAME {
        header: header::<DISPLAYCONFIG_ADAPTER_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_ADAPTER_NAME,
            adapter,
            0,
        ),
        ..Default::default()
    };
    unsafe { DisplayConfigGetDeviceInfo(&mut name.header) };
    wide(&name.adapterDevicePath)
}

pub fn source_name(path: &DISPLAYCONFIG_PATH_INFO) -> String {
    let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            path.sourceInfo.adapterId,
            path.sourceInfo.id,
        ),
        ..Default::default()
    };
    unsafe { DisplayConfigGetDeviceInfo(&mut name.header) };
    wide(&name.viewGdiDeviceName)
}

fn screens((paths, modes): &Layout) -> Vec<Screen> {
    paths
        .iter()
        .map(|path| {
            let target = path.targetInfo;
            let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(
                    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    target.adapterId,
                    target.id,
                ),
                ..Default::default()
            };
            unsafe { DisplayConfigGetDeviceInfo(&mut name.header) };
            let source = modes.iter().find(|mode| {
                mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE
                    && mode.id == path.sourceInfo.id
                    && luid(mode.adapterId) == luid(path.sourceInfo.adapterId)
            });
            let (width, height, x, y) = source.map_or((0, 0, 0, 0), |mode| {
                let source = unsafe { mode.Anonymous.sourceMode };
                (
                    source.width,
                    source.height,
                    source.position.x,
                    source.position.y,
                )
            });
            let rate = target.refreshRate;
            Screen {
                name: match wide(&name.monitorFriendlyDeviceName) {
                    name if name.is_empty() => "Screen".to_owned(),
                    name => name,
                },
                width,
                height,
                hertz: (rate.Numerator + rate.Denominator / 2)
                    .checked_div(rate.Denominator)
                    .unwrap_or_default(),
                x,
                y,
                scale: scale(path.sourceInfo.adapterId, path.sourceInfo.id)
                    .and_then(|scale| percent(scale.lowest, scale.current)),
            }
        })
        .collect()
}

fn bytes<T: Copy>(list: &[T]) -> String {
    hex(unsafe { std::slice::from_raw_parts(list.as_ptr().cast::<u8>(), size_of_val(list)) })
}

fn items<T: Copy>(text: &str) -> Option<Vec<T>> {
    let bytes = unhex(text)?;
    (bytes.len() % size_of::<T>() == 0).then(|| {
        bytes
            .chunks_exact(size_of::<T>())
            .map(|chunk| unsafe { std::ptr::read_unaligned(chunk.as_ptr().cast::<T>()) })
            .collect()
    })
}

pub fn current(name: &str) -> Result<Screens, String> {
    let layout = query(QDC_ONLY_ACTIVE_PATHS)?;
    let mut adapters = Vec::<(u64, String)>::new();
    for path in &layout.0 {
        let adapter = path.sourceInfo.adapterId;
        if !adapters.iter().any(|(id, _)| *id == luid(adapter)) {
            adapters.push((luid(adapter), adapter_path(adapter)));
        }
    }
    Ok(Screens {
        name: name.to_owned(),
        screens: screens(&layout),
        paths: bytes(&layout.0),
        modes: bytes(&layout.1),
        adapters,
    })
}

fn called(screens: &[Screen]) -> String {
    match screens {
        [one] if !one.name.is_empty() => format!("Only {}", one.name),
        [_] => "One screen".to_owned(),
        all => format!("{} screens", all.len()),
    }
}

fn renumber(saved: &Screens, now: &[(u64, String)], id: LUID) -> Result<LUID, String> {
    let path = saved
        .adapters
        .iter()
        .find(|(old, _)| *old == luid(id))
        .map(|(_, path)| path)
        .ok_or("Incomplete screen profile. Save it again")?;
    let new = now
        .iter()
        .find(|(_, known)| known == path)
        .map(|(id, _)| *id)
        .ok_or("A graphics card used by this profile is missing")?;
    Ok(LUID {
        LowPart: new as u32,
        HighPart: (new >> 32) as i32,
    })
}

fn restored(saved: &Screens, adapters: &[(u64, String)]) -> Result<Layout, String> {
    let broken = "Could not read the screen profile. Save it again";
    let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = items(&saved.paths).ok_or(broken)?;
    let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = items(&saved.modes).ok_or(broken)?;
    for path in &mut paths {
        path.sourceInfo.adapterId = renumber(saved, adapters, path.sourceInfo.adapterId)?;
        path.targetInfo.adapterId = renumber(saved, adapters, path.targetInfo.adapterId)?;
    }
    for mode in &mut modes {
        mode.adapterId = renumber(saved, adapters, mode.adapterId)?;
    }
    Ok((paths, modes))
}

fn set(layout: &Layout, how: SET_DISPLAY_CONFIG_FLAGS) -> Result<(), String> {
    match unsafe {
        SetDisplayConfig(
            Some(&layout.0),
            Some(&layout.1),
            how | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES,
        )
    } {
        0 => Ok(()),
        code => Err(format!(
            "Windows did not accept these screen settings (error {code}). Check that every screen is connected"
        )),
    }
}

pub fn apply_layout(layout: &Layout) -> Result<(), String> {
    set(layout, SDC_APPLY | SDC_SAVE_TO_DATABASE)
}

fn set_scale(path: &DISPLAYCONFIG_PATH_INFO, scale: &Scale, percent: u32) {
    if let Some(relative) = relative(scale.lowest, scale.highest, percent)
        && relative != scale.current
    {
        let new = NewScale {
            header: header::<NewScale>(SET_SCALE, path.sourceInfo.adapterId, path.sourceInfo.id),
            relative,
        };
        unsafe { DisplayConfigSetDeviceInfo(&new.header) };
    }
}

pub fn rescale(path: &DISPLAYCONFIG_PATH_INFO, wanted: f64) {
    let Some(scale) = scale(path.sourceInfo.adapterId, path.sourceInfo.id) else {
        return;
    };
    let nearest = PERCENTS
        .into_iter()
        .filter(|percent| relative(scale.lowest, scale.highest, *percent).is_some())
        .min_by_key(|percent| (f64::from(*percent) - wanted).abs() as u32);
    if let Some(percent) = nearest
        && scale.current == 0
    {
        set_scale(path, &scale, percent);
    }
}

fn apply(saved: &Screens) -> Result<(), String> {
    let now = current("")?;
    apply_layout(&restored(saved, &now.adapters)?)?;
    let layout = query(QDC_ONLY_ACTIVE_PATHS)?;
    for path in &layout.0 {
        let found = screens(&(vec![*path], layout.1.clone()));
        let Some(wanted) = saved.screens.iter().find(|screen| {
            found
                .iter()
                .any(|one| (one.x, one.y) == (screen.x, screen.y))
        }) else {
            continue;
        };
        let Some(percent) = wanted.scale else {
            continue;
        };
        if let Some(scale) = scale(path.sourceInfo.adapterId, path.sourceInfo.id) {
            set_scale(path, &scale, percent);
        }
    }
    let after = screens(&query(QDC_ONLY_ACTIVE_PATHS)?);
    let matches = saved.screens.len() == after.len()
        && saved.screens.iter().all(|wanted| {
            after.iter().any(|one| {
                (one.width, one.height, one.x, one.y)
                    == (wanted.width, wanted.height, wanted.x, wanted.y)
                    && one.hertz.abs_diff(wanted.hertz) <= 1
                    && (wanted.scale.is_none() || one.scale == wanted.scale)
            })
        });
    matches
        .then_some(())
        .ok_or_else(|| "Windows applied only some of the saved screen settings".to_owned())
}

struct Trial {
    keep: Sender<bool>,
    until: u64,
}

static TRIAL: Mutex<Option<Trial>> = Mutex::new(None);

fn settle(keep: bool) -> bool {
    TRIAL
        .lock()
        .unwrap()
        .take()
        .is_some_and(|trial| trial.keep.send(keep).is_ok())
}

pub fn trial() -> Option<u64> {
    TRIAL.lock().unwrap().as_ref().map(|trial| trial.until)
}

fn try_out(saved: Screens) -> Result<String, String> {
    if trial().is_some() {
        return Err("Keep or undo the last change first".to_owned());
    }
    let before = current("")?;
    if let Err(why) = apply(&saved) {
        return Err(match apply(&before) {
            Ok(()) => format!("{why}. Previous screen settings restored"),
            Err(back) => format!("{why}. Could not restore previous settings: {back}"),
        });
    }
    let (keep, answer) = channel();
    *TRIAL.lock().unwrap() = Some(Trial {
        keep,
        until: now_ms() + KEEP_WITHIN.as_millis() as u64,
    });
    thread::spawn(move || {
        let kept = answer.recv_timeout(KEEP_WITHIN).unwrap_or_default();
        TRIAL.lock().unwrap().take();
        if !kept && let Err(why) = apply(&before) {
            crate::log::write(&format!("screens: {why}"));
            overlay::tell(Tone::Problem, &why);
        }
    });
    Ok(format!(
        "Applied {}. Select Keep within {} seconds",
        saved.name,
        KEEP_WITHIN.as_secs()
    ))
}

pub fn act(config: &Config, message: &Value) -> Result<Value, String> {
    let name = || {
        message["name"]
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| "Name the screen profile".to_owned())
    };
    let at = |displays: &[Screens], name: &str| {
        crate::collect::named(displays.iter().map(|one| one.name.as_str()), name)
    };
    let saved = |name: &str| {
        config
            .read(|settings| {
                let displays = &settings.routines.displays;
                let name = settings.routines.now_called("display", name);
                at(displays, name).map(|at| displays[at].clone())
            })
            .ok_or_else(|| format!("No screens are saved as {name}"))
    };
    let said = match message["act"].as_str().unwrap_or_default() {
        "display.save" => {
            let mut now = current(name().unwrap_or_default())?;
            let count = now.screens.len();
            super::change(config, &mut |kept| {
                if now.name.is_empty() {
                    let taken = kept.displays.iter().map(|one| one.name.as_str());
                    now.name = super::free(&called(&now.screens), taken);
                }
                match at(&kept.displays, &now.name) {
                    Some(at) => kept.displays[at] = now.clone(),
                    None => kept.displays.push(now.clone()),
                }
                Ok(format!("{} is saved with {count} screens", now.name))
            })?
        }
        "display.remove" => {
            let name = saved(name()?)?.name;
            super::change(config, &mut |kept| {
                kept.displays.retain(|one| one.name != name);
                kept.forget("display", &name);
                Ok(format!("{name} is removed"))
            })?
        }
        "display.rename" => {
            let name = saved(name()?)?.name;
            super::rename(config, "display", &name, &message["to"], |kept| {
                kept.displays.iter_mut().map(|one| &mut one.name).collect()
            })?
        }
        "display.apply" => try_out(saved(name()?)?)?,
        "display.keep" => {
            if !settle(true) {
                return Err("There is nothing to keep".to_owned());
            }
            "Screen settings saved".to_owned()
        }
        "display.back" => {
            if !settle(false) {
                return Err("There is nothing to undo".to_owned());
            }
            "Restoring previous settings".to_owned()
        }
        other => return Err(format!("unknown screen action {other}")),
    };
    Ok(said.into())
}

pub fn state(config: &Config) -> Vec<Value> {
    let now = current("").map(|now| now.screens).unwrap_or_default();
    config.read(|settings| {
        settings
            .routines
            .displays
            .iter()
            .map(|one| json!({"name": one.name, "screens": one.screens, "now": one.screens == now}))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_and_adapters_are_translated() {
        assert_eq!(percent(-1, 0), Some(125));
        assert_eq!(percent(0, -1), None);
        assert_eq!(relative(-1, 2, 100), Some(-1));
        assert_eq!(relative(-1, 2, 250), None);
        assert_eq!(relative(-1, 2, 110), None);
        let saved = Screens {
            adapters: vec![(7, "gpu".to_owned())],
            ..Screens::default()
        };
        let old = LUID {
            LowPart: 7,
            HighPart: 0,
        };
        let now = [(9, "gpu".to_owned())];
        assert_eq!(renumber(&saved, &now, old).unwrap().LowPart, 9);
        assert!(renumber(&saved, &[], old).is_err());
        assert_eq!(items::<u32>(&bytes(&[5u32, 6])), Some(vec![5, 6]));
        assert_eq!(items::<u32>("00"), None);
    }

    #[test]
    fn screens_kept_without_a_name_say_what_they_are() {
        let screen = |name: &str| Screen {
            name: name.to_owned(),
            ..Screen::default()
        };
        assert_eq!(called(&[screen("TV")]), "Only TV");
        assert_eq!(called(&[screen("")]), "One screen");
        assert_eq!(called(&[screen("TV"), screen("Desk")]), "2 screens");
    }

    #[test]
    #[ignore = "reads this PC's screens and asks Windows whether they are valid, changing nothing"]
    fn the_present_screens_are_accepted_back() {
        let now = current("now").unwrap();
        println!("{:#?}", now.screens);
        let layout = restored(&now, &now.adapters).unwrap();
        set(&layout, windows::Win32::Devices::Display::SDC_VALIDATE).unwrap();
    }
}
