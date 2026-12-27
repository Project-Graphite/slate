use super::words::{Button, Doubt, Place, leave_button, second_button};
use super::{Call, any_of, using, windows_of};
use crate::wait::until_every;
use std::time::Duration;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition,
    IUIAutomationElement, IUIAutomationElementArray, IUIAutomationInvokePattern,
    TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_InvokePatternId,
    UIA_IsEnabledPropertyId, UIA_MenuItemControlTypeId, UIA_NamePropertyId,
    UIA_SplitButtonControlTypeId, UIA_ValueValuePropertyId,
};
use windows::core::Result as Asked;

const FOUND_IN: Duration = Duration::from_secs(4);
const LEFT_IN: Duration = Duration::from_secs(6);
const PAUSE: Duration = Duration::from_millis(250);
const ANSWERED_IN: u32 = 2_000;

struct Reader {
    automation: IUIAutomation2,
    buttons: IUIAutomationCondition,
    documents: IUIAutomationCondition,
    facts: IUIAutomationCacheRequest,
}

struct Window {
    handle: HWND,
    shrunk: bool,
}

#[derive(Default)]
struct Sight {
    places: Vec<Place>,
    elements: Vec<Vec<IUIAutomationElement>>,
}

impl Sight {
    fn press(&self, (place, button): (usize, usize)) -> Asked<()> {
        unsafe {
            self.elements[place][button]
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                .Invoke()
        }
    }

    fn name(&self, (place, button): (usize, usize)) -> &str {
        &self.places[place].buttons[button].name
    }
}

fn all(found: &IUIAutomationElementArray) -> impl Iterator<Item = IUIAutomationElement> {
    let length = unsafe { found.Length() }.unwrap_or_default();
    (0..length).filter_map(|at| unsafe { found.GetElement(at) }.ok())
}

impl Reader {
    fn open() -> Asked<Self> {
        unsafe {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(ANSWERED_IN)?;
            automation.SetTransactionTimeout(ANSWERED_IN)?;
            let is = |kind: UIA_CONTROLTYPE_ID| {
                automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind.0.into())
            };
            let facts = automation.CreateCacheRequest()?;
            for property in [
                UIA_ControlTypePropertyId,
                UIA_NamePropertyId,
                UIA_AutomationIdPropertyId,
                UIA_IsEnabledPropertyId,
                UIA_ValueValuePropertyId,
            ] {
                facts.AddProperty(property)?;
            }
            Ok(Self {
                buttons: automation.CreateOrCondition(
                    &automation.CreateOrCondition(
                        &is(UIA_ButtonControlTypeId)?,
                        &is(UIA_SplitButtonControlTypeId)?,
                    )?,
                    &is(UIA_MenuItemControlTypeId)?,
                )?,
                documents: is(UIA_DocumentControlTypeId)?,
                facts,
                automation,
            })
        }
    }

    fn inside(
        &self,
        element: &IUIAutomationElement,
        wanted: &IUIAutomationCondition,
    ) -> Asked<IUIAutomationElementArray> {
        unsafe { element.FindAllBuildCache(TreeScope_Descendants, wanted, &self.facts) }
    }

    fn look(&self, windows: &[Window], browser: bool) -> Sight {
        let mut sight = Sight::default();
        for (number, window) in windows.iter().enumerate() {
            let Ok(shown) = (unsafe { self.automation.ElementFromHandle(window.handle) }) else {
                continue;
            };
            let pages = if browser {
                self.inside(&shown, &self.documents)
                    .map(|found| all(&found).collect())
                    .unwrap_or_default()
            } else {
                vec![shown]
            };
            for page in pages {
                let Ok(found) = self.inside(&page, &self.buttons) else {
                    continue;
                };
                let (buttons, elements) = all(&found)
                    .filter(|button| {
                        unsafe { button.CachedIsEnabled() }.is_ok_and(|enabled| enabled.as_bool())
                    })
                    .map(|button| {
                        let text = |text: Asked<windows::core::BSTR>| {
                            text.map(|text| text.to_string()).unwrap_or_default()
                        };
                        let (name, id) =
                            unsafe { (button.CachedName(), button.CachedAutomationId()) };
                        (
                            Button {
                                name: text(name),
                                id: text(id),
                                in_menu: unsafe { button.CachedControlType() }
                                    == Ok(UIA_MenuItemControlTypeId),
                            },
                            button,
                        )
                    })
                    .unzip();
                sight.places.push(Place {
                    window: number,
                    shrunk: window.shrunk,
                    address: browser
                        .then(|| unsafe { page.GetCachedPropertyValue(UIA_ValueValuePropertyId) })
                        .and_then(Asked::ok)
                        .map(|address| address.to_string()),
                    buttons,
                });
                sight.elements.push(elements);
            }
        }
        sight
    }
}

fn windows(call: &Call) -> Vec<Window> {
    windows_of(&call.files())
        .into_iter()
        .map(|shown| Window {
            handle: shown.handle,
            shrunk: shown.shrunk,
        })
        .collect()
}

pub fn leave(call: &Call) -> Result<String, String> {
    let name = &call.name;
    let browser = call.in_browser();
    let program = (!browser).then_some(call.id);
    let reader = Reader::open()
        .map_err(|_| "Windows did not let Slate read the window of the call".to_owned())?;
    let mut sight = Sight::default();
    let mut found = Err(Doubt::Nothing);
    until_every(FOUND_IN, PAUSE, || {
        sight = reader.look(&windows(call), browser);
        found = leave_button(program, &sight.places);
        found != Err(Doubt::Nothing)
    });
    let at = found.map_err(|doubt| match doubt {
        Doubt::Several => format!(
            "Slate sees more than one call in {name} and can't tell which one to leave. Leave it on the PC"
        ),
        Doubt::Nothing if browser => format!(
            "Slate found no button that leaves the call. Show the tab of the call in {name} on the PC, then try again"
        ),
        Doubt::Nothing => {
            format!("Slate found no button in {name} that only leaves the call. Leave it on the PC")
        }
    })?;
    let used = || using().is_ok_and(|using| any_of(&call.files(), &using));
    let before = used();
    sight
        .press(at)
        .map_err(|_| format!("{name} did not let Slate press its button. Leave it on the PC"))?;
    let pressed = sight.name(at).to_owned();
    let mut asked = false;
    until_every(LEFT_IN, PAUSE, || {
        if before && !used() {
            return true;
        }
        let now = reader.look(&windows(call), browser);
        if !before && leave_button(program, &now.places) == Err(Doubt::Nothing) {
            return true;
        }
        if !asked && let Some(second) = second_button(&pressed, &now.places) {
            asked = now.press(second).is_ok();
        }
        false
    })
    .then(|| format!("Left the call in {name}"))
    .ok_or_else(|| {
        format!(
            "Slate pressed “{pressed}” in {name}, but the call seems to go on. Look at it on the PC"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::audio::prepare;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PostThreadMessageW,
        RegisterClassW, WM_COMMAND, WM_QUIT, WNDCLASSW, WS_CHILD, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateDesktopW(
            name: PCWSTR,
            device: *const c_void,
            mode: *const c_void,
            flags: u32,
            access: u32,
            security: *const c_void,
        ) -> *mut c_void;
        fn SetThreadDesktop(desktop: *mut c_void) -> i32;
    }

    static LEFT: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn answer(
        window: HWND,
        message: u32,
        about: WPARAM,
        from: LPARAM,
    ) -> LRESULT {
        if message == WM_COMMAND && about.0 & 0xffff == 2 {
            LEFT.store(true, Ordering::SeqCst);
        }
        unsafe { DefWindowProcW(window, message, about, from) }
    }

    #[test]
    #[ignore = "makes a window on a desktop of its own that nobody sees"]
    fn a_button_is_read_and_pressed_without_the_mouse() {
        let hidden = unsafe {
            CreateDesktopW(
                w!("SlateCallRehearsal"),
                std::ptr::null(),
                std::ptr::null(),
                0,
                0x1000_0000,
                std::ptr::null(),
            )
        } as usize;
        assert_ne!(hidden, 0);
        assert_ne!(unsafe { SetThreadDesktop(hidden as *mut _) }, 0);
        let (out, opened) = channel();
        let pump = std::thread::spawn(move || unsafe {
            assert_ne!(SetThreadDesktop(hidden as *mut _), 0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(answer),
                lpszClassName: w!("SlateCallRehearsal"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.lpszClassName,
                PCWSTR::null(),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                300,
                100,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            for (at, name) in ["Mute", "Leave"].into_iter().enumerate() {
                CreateWindowExW(
                    Default::default(),
                    w!("BUTTON"),
                    &HSTRING::from(name),
                    WS_CHILD | WS_VISIBLE,
                    at as i32 * 100,
                    0,
                    90,
                    40,
                    Some(window),
                    Some(windows::Win32::UI::WindowsAndMessaging::HMENU(
                        (at + 1) as *mut _,
                    )),
                    None,
                    None,
                )
                .unwrap();
            }
            let thread = windows::Win32::System::Threading::GetCurrentThreadId();
            out.send((window.0 as usize, thread)).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        });
        let (handle, thread) = opened.recv().unwrap();
        prepare();
        let window = Window {
            handle: HWND(handle as *mut _),
            shrunk: false,
        };
        let sight = Reader::open().unwrap().look(&[window], false);
        let at = leave_button(Some("zoom"), &sight.places).unwrap();
        assert_eq!(sight.name(at), "Leave");
        sight.press(at).unwrap();
        assert!(crate::wait::until(Duration::from_secs(2), || LEFT.load(Ordering::SeqCst)));
        unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.unwrap();
        pump.join().unwrap();
    }
}
