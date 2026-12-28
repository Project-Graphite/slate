use super::driver;
use crate::collect::monitors;
use crate::collect::routines::displays::{
    Layout, adapter_path, apply_layout, query, rescale, source_name,
};
use crate::wait::until;
use std::time::Duration;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_0, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_PIXELFORMAT_32BPP, DISPLAYCONFIG_SOURCE_MODE,
    QDC_ALL_PATHS, QDC_ONLY_ACTIVE_PATHS, SDC_APPLY, SDC_TOPOLOGY_SUPPLIED, SetDisplayConfig,
};
use windows::Win32::Foundation::{POINTL, RECT};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, DISPLAYCONFIG_PATH_ACTIVE, DISPLAYCONFIG_PATH_MODE_IDX_INVALID,
    ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsW, HMONITOR,
};
use windows::core::HSTRING;

const SETTLED_WITHIN: Duration = Duration::from_secs(5);
const HIGHEST: (u32, u32) = (2560, 1600);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    fn shape(self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }

    fn area(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    fn fits(self, most: (u32, u32)) -> bool {
        self.width.max(self.height) <= most.0 && self.width.min(self.height) <= most.1
    }
}

#[derive(PartialEq)]
pub struct Wanted {
    pub screen: Size,
    pub decodes: (u32, u32),
    pub density: f64,
}

#[derive(Clone, Debug)]
pub struct Shown {
    pub name: String,
    pub monitor: HMONITOR,
    pub area: RECT,
    pub size: Size,
}

pub struct Carried<T>(pub T);

unsafe impl<T> Send for Carried<T> {}

impl<T> Carried<T> {
    pub fn open(&self) -> &T {
        &self.0
    }
}

fn best(sizes: &[Size], wanted: &Wanted) -> Option<Size> {
    let most = (
        wanted.decodes.0.min(HIGHEST.0),
        wanted.decodes.1.min(HIGHEST.1),
    );
    sizes
        .iter()
        .filter(|size| size.fits(most) && size.area() <= wanted.screen.area())
        .min_by_key(|size| {
            let off = (size.shape() / wanted.screen.shape()).ln().abs();
            ((off * 50.0).round() as u64, u64::MAX - size.area())
        })
        .copied()
}

fn is_ours(path: &DISPLAYCONFIG_PATH_INFO, devices: &[String]) -> bool {
    let adapter = adapter_path(path.targetInfo.adapterId).to_lowercase();
    devices.iter().any(|device| {
        let device = device.replace('\\', "#").to_lowercase();
        adapter.contains(&format!("{device}#"))
    })
}

fn split((paths, modes): Layout) -> (Layout, Option<DISPLAYCONFIG_PATH_INFO>) {
    let devices = driver::instances();
    let (ours, others) = paths
        .into_iter()
        .partition::<Vec<_>, _>(|path| is_ours(path, &devices));
    ((others, modes), ours.first().copied())
}

fn sizes(path: &DISPLAYCONFIG_PATH_INFO) -> Vec<Size> {
    let name = HSTRING::from(source_name(path));
    (0..)
        .map_while(|index| {
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            unsafe { EnumDisplaySettingsW(&name, ENUM_DISPLAY_SETTINGS_MODE(index), &mut mode) }
                .as_bool()
                .then_some(Size {
                    width: mode.dmPelsWidth,
                    height: mode.dmPelsHeight,
                })
        })
        .collect()
}

fn source(layout: &Layout, path: &DISPLAYCONFIG_PATH_INFO) -> Option<DISPLAYCONFIG_SOURCE_MODE> {
    let index = unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize;
    layout
        .1
        .get(index)
        .filter(|mode| mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
        .map(|mode| unsafe { mode.Anonymous.sourceMode })
}

fn remembered(paths: &[DISPLAYCONFIG_PATH_INFO]) -> bool {
    let bare = paths
        .iter()
        .map(|path| without_modes(*path))
        .collect::<Vec<_>>();
    unsafe { SetDisplayConfig(Some(&bare), None, SDC_APPLY | SDC_TOPOLOGY_SUPPLIED) == 0 }
}

fn without_modes(mut path: DISPLAYCONFIG_PATH_INFO) -> DISPLAYCONFIG_PATH_INFO {
    path.flags |= DISPLAYCONFIG_PATH_ACTIVE;
    path.sourceInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
    path.targetInfo.Anonymous.modeInfoIdx = DISPLAYCONFIG_PATH_MODE_IDX_INVALID;
    path
}

fn areas(layout: &Layout) -> Vec<RECT> {
    layout
        .0
        .iter()
        .filter_map(|path| source(layout, path))
        .map(|mode| area(mode.position, mode.width, mode.height))
        .collect()
}

fn area(corner: POINTL, width: u32, height: u32) -> RECT {
    RECT {
        left: corner.x,
        top: corner.y,
        right: corner.x + width as i32,
        bottom: corner.y + height as i32,
    }
}

pub fn meets(one: &RECT, other: &RECT, gap: i32) -> bool {
    one.left < other.right + gap
        && other.left < one.right + gap
        && one.top < other.bottom + gap
        && other.top < one.bottom + gap
}

fn corner(last: Option<(i32, i32)>, size: Size, others: &[RECT]) -> POINTL {
    last.map(|(x, y)| POINTL { x, y })
        .filter(|corner| {
            let ours = area(*corner, size.width, size.height);
            others.iter().any(|other| meets(&ours, other, 1))
                && !others.iter().any(|other| meets(&ours, other, 0))
        })
        .or_else(|| {
            others
                .iter()
                .max_by_key(|other| other.right)
                .map(|other| POINTL {
                    x: other.right,
                    y: other.top,
                })
        })
        .unwrap_or_default()
}
fn place(
    others: Layout,
    path: DISPLAYCONFIG_PATH_INFO,
    size: Size,
    position: POINTL,
) -> Result<(), String> {
    let mut path = without_modes(path);
    let (mut paths, mut modes) = others;
    path.sourceInfo.Anonymous.modeInfoIdx = modes.len() as u32;
    modes.push(DISPLAYCONFIG_MODE_INFO {
        infoType: DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
        id: path.sourceInfo.id,
        adapterId: path.sourceInfo.adapterId,
        Anonymous: DISPLAYCONFIG_MODE_INFO_0 {
            sourceMode: DISPLAYCONFIG_SOURCE_MODE {
                width: size.width,
                height: size.height,
                pixelFormat: DISPLAYCONFIG_PIXELFORMAT_32BPP,
                position,
            },
        },
    });
    paths.push(path);
    apply_layout(&(paths, modes))
}

pub fn is_on() -> bool {
    query(QDC_ONLY_ACTIVE_PATHS).is_ok_and(|layout| split(layout).1.is_some())
}

pub fn turn_off() -> Result<Option<(i32, i32)>, String> {
    let (others, ours) = split(query(QDC_ONLY_ACTIVE_PATHS)?);
    let Some(ours) = ours else {
        return Ok(None);
    };
    let last = source(&others, &ours).map(|mode| (mode.position.x, mode.position.y));
    match apply_layout(&others) {
        Err(why) if !remembered(&others.0) => Err(why),
        _ => Ok(last),
    }
}

pub fn turn_on(wanted: &Wanted, last: Option<(i32, i32)>, keep: bool) -> Result<Shown, String> {
    let offered = |path: &DISPLAYCONFIG_PATH_INFO| {
        best(&sizes(path), wanted).ok_or("The screen driver reported no supported resolutions")
    };
    let (others, ours) = split(query(QDC_ONLY_ACTIVE_PATHS)?);
    let now = ours.and_then(|ours| source(&others, &ours));
    if let (Some(ours), Some(now)) = (ours, now) {
        let size = offered(&ours)?;
        if !keep && (now.width, now.height) != (size.width, size.height) {
            place(others, ours, size, now.position)?;
        }
    } else {
        let (_, ours) = split(query(QDC_ALL_PATHS)?);
        let ours = ours.ok_or("The screen driver is not running. Restart the PC")?;
        let size = offered(&ours)?;
        let corner = corner(last, size, &areas(&others));
        place(others, ours, size, corner)?;
    }
    until(SETTLED_WITHIN, is_on);
    let (others, ours) = split(query(QDC_ONLY_ACTIVE_PATHS)?);
    let ours = ours.ok_or("Windows did not switch the extra screen on")?;
    let now = source(&others, &ours).ok_or("Windows could not read the extra screen’s settings")?;
    let size = Size {
        width: now.width,
        height: now.height,
    };
    rescale(
        &ours,
        wanted.density * f64::from(size.width) / f64::from(wanted.screen.width) * 100.0,
    );
    let name = source_name(&ours);
    let mut shown = None;
    until(SETTLED_WITHIN, || {
        shown = monitors::named(&name)
            .filter(|(_, area)| {
                (area.right - area.left, area.bottom - area.top)
                    == (size.width as i32, size.height as i32)
            })
            .map(|(monitor, area)| Shown {
                name: name.clone(),
                monitor,
                area,
                size,
            });
        shown.is_some()
    });
    shown.ok_or_else(|| {
        "Windows could not set the requested resolution for the extra screen".to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes_of(pairs: &[(u32, u32)]) -> Vec<Size> {
        pairs
            .iter()
            .map(|(width, height)| Size {
                width: *width,
                height: *height,
            })
            .collect()
    }

    #[test]
    fn the_shape_comes_first_and_then_the_most_detail_the_device_can_play() {
        let offered = sizes_of(&[
            (1280, 768),
            (1800, 1080),
            (1920, 1080),
            (2000, 1200),
            (1080, 1800),
            (2400, 1080),
        ]);
        let pick = |screen: (u32, u32), decodes| {
            best(
                &offered,
                &Wanted {
                    screen: Size {
                        width: screen.0,
                        height: screen.1,
                    },
                    decodes,
                    density: 1.5,
                },
            )
            .map(|size| (size.width, size.height))
        };
        assert_eq!(pick((2000, 1200), (1920, 1088)), Some((1800, 1080)));
        assert_eq!(pick((1200, 2000), (1920, 1088)), Some((1080, 1800)));
        assert_eq!(pick((2000, 1200), (4096, 2176)), Some((2000, 1200)));
        assert_eq!(pick((3200, 1440), (4096, 2176)), Some((2400, 1080)));
        assert_eq!(pick((1280, 800), (1920, 1088)), Some((1280, 768)));
        assert_eq!(pick((640, 480), (1920, 1088)), None);
    }

    #[test]
    fn the_screen_returns_to_its_place_only_while_it_fits_there() {
        let size = Size {
            width: 1800,
            height: 1080,
        };
        let main = area(POINTL { x: 0, y: 0 }, 2560, 1440);
        let tall = area(POINTL { x: -1080, y: -169 }, 1080, 1920);
        let place = |last| {
            let corner = corner(last, size, &[main, tall]);
            (corner.x, corner.y)
        };
        assert_eq!(place(None), (2560, 0));
        assert_eq!(place(Some((300, 1440))), (300, 1440));
        assert_eq!(place(Some((300, 1000))), (2560, 0));
        assert_eq!(place(Some((9000, 0))), (2560, 0));
    }

    #[test]
    #[ignore = "switches the extra screen of this PC on and off again"]
    fn the_extra_screen_comes_and_goes() {
        let before = query(QDC_ONLY_ACTIVE_PATHS).unwrap().0.len();
        println!("devices {:?}, on {}", driver::instances(), is_on());
        let shown = turn_on(
            &Wanted {
                screen: Size {
                    width: 2000,
                    height: 1200,
                },
                decodes: (1920, 1088),
                density: 1.5,
            },
            None,
            false,
        );
        println!("{shown:?}");
        println!(
            "{:#?}",
            crate::collect::routines::displays::current("")
                .unwrap()
                .screens
        );
        println!("it was at {:?}", turn_off().unwrap());
        assert!(!is_on());
        println!(
            "screens {before}, now {}",
            query(QDC_ONLY_ACTIVE_PATHS).unwrap().0.len()
        );
        shown.unwrap();
    }
}
