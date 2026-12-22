use crate::wait::until;
use std::time::Duration;
use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

pub const UNICODE_TEXT: u32 = 13;

pub fn opened<T>(owner: Option<HWND>, work: impl FnOnce() -> T) -> Option<T> {
    until(Duration::from_millis(250), || {
        unsafe { OpenClipboard(owner) }.is_ok()
    })
    .then(|| {
        let done = work();
        let _ = unsafe { CloseClipboard() };
        done
    })
}

pub fn data(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let start = GlobalLock(memory).cast::<u8>();
        if start.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(start, GlobalSize(memory)).to_vec();
        let _ = GlobalUnlock(memory);
        Some(bytes)
    }
}

pub fn unicode(bytes: &[u8]) -> String {
    let letters = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|letter| *letter != 0)
        .collect::<Vec<_>>();
    String::from_utf16_lossy(&letters)
}

pub fn text() -> Option<String> {
    opened(None, || data(UNICODE_TEXT).map(|bytes| unicode(&bytes))).flatten()
}
