use crate::wait::until;
use std::time::Duration;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern, TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_ButtonControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_ControlTypePropertyId, UIA_InvokePatternId, UIA_PROPERTY_ID, UIA_SelectionItemPatternId,
    UIA_TabItemControlTypeId, UIA_TogglePatternId, UIA_WindowControlTypeId,
};
use windows::core::Result as Asked;

const PATIENCE: Duration = Duration::from_secs(3);

pub struct Picker {
    automation: IUIAutomation,
    discord: IUIAutomationElement,
}

impl Picker {
    pub fn open(window: HWND) -> Result<Self, String> {
        let hidden = |_| "Windows did not let Slate read Discord's window".to_owned();
        let automation: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
                .map_err(hidden)?;
        let discord = unsafe { automation.ElementFromHandle(window) }.map_err(hidden)?;
        let picker = Self {
            automation,
            discord,
        };
        if !until(PATIENCE, || {
            picker.tabs().is_ok() || picker.named("rtc-stream").is_ok()
        }) {
            return Err(
                "Slate can't find Discord's share button. Share from Discord on the PC".to_owned(),
            );
        }
        if picker.tabs().is_err() {
            let pressed = picker.named("rtc-stream").and_then(|button| unsafe {
                button
                    .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?
                    .Toggle()
            });
            if pressed.is_err() || !until(PATIENCE, || picker.tabs().is_ok()) {
                return Err("Discord did not open its share window".to_owned());
            }
        }
        Ok(picker)
    }

    pub fn choose(&self, screen: usize, screens: usize) -> Result<(), String> {
        let mut tiles = Vec::new();
        let listed = self
            .screens_tab()
            .and_then(|tab| unsafe { tab.Select() })
            .is_ok()
            && until(PATIENCE, || {
                tiles = self.tiles().unwrap_or_default();
                numbered(tiles.iter().map(|(name, _)| name.as_str()), screens)
            });
        listed
            .then(|| tiles.get(screen.checked_sub(1)?))
            .flatten()
            .and_then(|(_, tile)| unsafe { tile.Invoke() }.ok())
            .ok_or_else(|| {
                "Slate can't tell Discord's screens apart. Choose one in Discord on the PC"
                    .to_owned()
            })
    }

    pub fn confirm(&self) {
        let _ = self
            .named("go-live-stream")
            .and_then(|button| unsafe { press(&button)?.Invoke() });
    }

    fn named(&self, id: &str) -> Asked<IUIAutomationElement> {
        self.first(&self.discord, UIA_AutomationIdPropertyId, id.into())
    }

    fn dialog(&self) -> Asked<IUIAutomationElement> {
        self.first(
            &self.discord,
            UIA_ControlTypePropertyId,
            UIA_WindowControlTypeId.0.into(),
        )
    }

    fn tabs(&self) -> Asked<Vec<IUIAutomationElement>> {
        let tabs = self.all(&self.dialog()?, UIA_TabItemControlTypeId)?;
        (tabs.len() > 1)
            .then_some(tabs)
            .ok_or_else(windows::core::Error::empty)
    }

    fn screens_tab(&self) -> Asked<IUIAutomationSelectionItemPattern> {
        unsafe { self.tabs()?[1].GetCurrentPatternAs(UIA_SelectionItemPatternId) }
    }

    fn tiles(&self) -> Asked<Vec<(String, IUIAutomationInvokePattern)>> {
        if !unsafe { self.screens_tab()?.CurrentIsSelected() }?.as_bool() {
            return Ok(Vec::new());
        }
        Ok(self
            .all(&self.dialog()?, UIA_ButtonControlTypeId)?
            .iter()
            .filter_map(|button| {
                Some((
                    unsafe { button.CurrentName() }.ok()?.to_string(),
                    press(button).ok()?,
                ))
            })
            .collect())
    }

    fn first(
        &self,
        inside: &IUIAutomationElement,
        property: UIA_PROPERTY_ID,
        value: VARIANT,
    ) -> Asked<IUIAutomationElement> {
        unsafe {
            inside.FindFirst(
                TreeScope_Descendants,
                &self.automation.CreatePropertyCondition(property, &value)?,
            )
        }
    }

    fn all(
        &self,
        inside: &IUIAutomationElement,
        kind: UIA_CONTROLTYPE_ID,
    ) -> Asked<Vec<IUIAutomationElement>> {
        unsafe {
            let found = inside.FindAll(
                TreeScope_Descendants,
                &self
                    .automation
                    .CreatePropertyCondition(UIA_ControlTypePropertyId, &kind.0.into())?,
            )?;
            (0..found.Length()?)
                .map(|at| found.GetElement(at))
                .collect()
        }
    }
}

fn press(button: &IUIAutomationElement) -> Asked<IUIAutomationInvokePattern> {
    unsafe { button.GetCurrentPatternAs(UIA_InvokePatternId) }
}

fn numbered<'a>(names: impl Iterator<Item = &'a str>, screens: usize) -> bool {
    let mut count = 0;
    let ordered = names.into_iter().all(|name| {
        count += 1;
        name.split(|letter: char| !letter.is_ascii_digit())
            .any(|part| part == count.to_string())
    });
    ordered && count == screens
}

#[cfg(test)]
mod tests {
    use super::numbered;

    #[test]
    fn only_a_full_list_of_screens_in_order_is_trusted() {
        assert!(numbered(["Screen 1", "Screen 2"].into_iter(), 2));
        assert!(numbered(["Bildschirm 1"].into_iter(), 1));
        assert!(!numbered(["Screen 1", "Screen 2"].into_iter(), 3));
        assert!(!numbered(["Screen 2", "Screen 1"].into_iter(), 2));
        assert!(!numbered(["Call of Duty", "Slack"].into_iter(), 2));
        assert!(!numbered([].into_iter(), 1));
    }
}
