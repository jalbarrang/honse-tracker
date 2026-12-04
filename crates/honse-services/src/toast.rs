#![cfg(windows)]

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_TIP, NIIF_NONE, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClassLongPtrW, LoadIconW, GCLP_HICON, HICON, IDI_APPLICATION};

const ICON_ID: u32 = 0x484f_4e53;

static REGISTERED: AtomicBool = AtomicBool::new(false);
static OWNER: AtomicIsize = AtomicIsize::new(0);

const RETRY_GAPS_MS: &[u64] = &[120, 300, 700, 1500];

pub fn prepare() {
    if REGISTERED.load(Ordering::Acquire) {
        return;
    }
    std::thread::spawn(|| {
        if let Some(hwnd) = crate::input_block::game_window() {
            ensure_icon(hwnd);
        }
    });
}

pub fn show(title: &str, body: &str) {
    let (title, body) = (title.to_owned(), body.to_owned());
    std::thread::spawn(move || show_blocking(&title, &body));
}

pub fn remove() {
    if !REGISTERED.swap(false, Ordering::AcqRel) {
        return;
    }
    let data = icon_data(HWND(OWNER.swap(0, Ordering::AcqRel) as *mut std::ffi::c_void));
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &raw const data) };
}

fn show_blocking(title: &str, body: &str) {
    let Some(hwnd) = crate::input_block::game_window() else {
        log::warn!("honse-services: no game window yet; notification dropped");
        return;
    };
    if !ensure_icon(hwnd) {
        return;
    }

    if balloon(hwnd, title, body) {
        return;
    }
    for gap in RETRY_GAPS_MS {
        std::thread::sleep(std::time::Duration::from_millis(*gap));
        if balloon(hwnd, title, body) {
            return;
        }
    }
    log::warn!("honse-services: Shell_NotifyIcon(NIM_MODIFY) refused the notification");
}

fn balloon(hwnd: HWND, title: &str, body: &str) -> bool {
    let mut data = icon_data(hwnd);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_NONE;
    write_wide(&mut data.szInfoTitle, title);
    write_wide(&mut data.szInfo, body);

    let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &raw const data) }.as_bool();
    if ok {
        log::info!("honse-services: notification shown ({title})");
    }
    ok
}

fn ensure_icon(hwnd: HWND) -> bool {
    if REGISTERED.load(Ordering::Acquire) {
        return true;
    }
    let mut data = icon_data(hwnd);
    data.uFlags = NIF_ICON | NIF_TIP;
    data.hIcon = window_icon(hwnd);
    write_wide(&mut data.szTip, "Honse Tracker");

    if !unsafe { Shell_NotifyIconW(NIM_ADD, &raw const data) }.as_bool() {
        log::warn!("honse-services: could not add the tray icon; notifications unavailable");
        return false;
    }
    OWNER.store(hwnd.0 as isize, Ordering::Release);
    REGISTERED.store(true, Ordering::Release);
    log::info!("honse-services: tray icon registered for notifications");
    true
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: u32::try_from(std::mem::size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
        hWnd: hwnd,
        uID: ICON_ID,
        ..Default::default()
    }
}

fn window_icon(hwnd: HWND) -> HICON {
    let handle = unsafe { GetClassLongPtrW(hwnd, GCLP_HICON) };
    if handle != 0 {
        return HICON(handle as *mut std::ffi::c_void);
    }
    unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default()
}

fn write_wide(buffer: &mut [u16], text: &str) {
    let limit = buffer.len().saturating_sub(1);
    let mut written = 0;
    for unit in text.encode_utf16().take(limit) {
        buffer[written] = unit;
        written += 1;
    }
    buffer[written] = 0;
}

#[cfg(test)]
mod tests {
    use super::write_wide;

    fn read_back(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&u| u == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    #[test]
    fn text_round_trips_nul_terminated() {
        let mut buffer = [0xFFFFu16; 16];
        write_wide(&mut buffer, "done");
        assert_eq!(read_back(&buffer), "done");
        assert_eq!(buffer[4], 0);
    }

    #[test]
    fn over_long_text_clips_and_still_terminates() {
        let mut buffer = [0xFFFFu16; 8];
        write_wide(&mut buffer, "far too long to fit");
        assert_eq!(read_back(&buffer), "far too");
        assert_eq!(buffer[7], 0);
    }

    #[test]
    fn empty_text_is_just_a_terminator() {
        let mut buffer = [0xFFFFu16; 4];
        write_wide(&mut buffer, "");
        assert_eq!(buffer[0], 0);
    }
}
