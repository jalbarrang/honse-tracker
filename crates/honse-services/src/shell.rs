#![cfg(windows)]

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const CF_UNICODETEXT: u32 = 13;

pub fn open_url(url: &str) -> bool {
    let operation = HSTRING::from("open");
    let target = HSTRING::from(url);
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    result.0 as usize > 32
}

pub fn copy_text(text: &str) -> bool {
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    utf16.push(0);
    let bytes = std::mem::size_of_val(utf16.as_slice());

    if unsafe { OpenClipboard(Some(HWND::default())) }.is_err() {
        return false;
    }
    let placed = place(&utf16, bytes);
    let _ = unsafe { CloseClipboard() };
    placed
}

fn place(utf16: &[u16], bytes: usize) -> bool {
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    let Ok(handle) = (unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }) else {
        return false;
    };

    let ptr = unsafe { GlobalLock(handle) };
    if ptr.is_null() {
        let _ = unsafe { GlobalFree(Some(handle)) };
        return false;
    }
    unsafe { std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr.cast::<u16>(), utf16.len()) };
    let _ = unsafe { GlobalUnlock(handle) };

    match unsafe { SetClipboardData(CF_UNICODETEXT, Some(HANDLE(handle.0))) } {
        Ok(_) => true,
        Err(_) => {
            let _ = unsafe { GlobalFree(Some(handle)) };
            false
        }
    }
}
