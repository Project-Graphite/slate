use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::core::PCWSTR;

const UNICODE_TEXT: u32 = 13;

pub fn text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let copied = GetClipboardData(UNICODE_TEXT).ok().and_then(|handle| {
            let memory = HGLOBAL(handle.0);
            let text = PCWSTR(GlobalLock(memory).cast());
            let read = (!text.is_null()).then(|| text.to_string().ok()).flatten();
            let _ = GlobalUnlock(memory);
            read
        });
        let _ = CloseClipboard();
        copied
    }
}
