#![cfg(windows)]

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTHEADER, RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, EnumWindows, FlashWindowEx, GetClientRect, GetForegroundWindow,
    GetWindowThreadProcessId, IsWindowVisible, SetWindowLongPtrW, FLASHWINFO, FLASHW_TIMERNOFG, FLASHW_TRAY,
    GWLP_WNDPROC, WHEEL_DELTA, WM_CHAR, WM_INPUT, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSCHAR, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

use crate::pointer::{self, PointerEvent};

static ORIGINAL: AtomicIsize = AtomicIsize::new(0);
static HOOKED: AtomicBool = AtomicBool::new(false);
static RENDER_WINDOW: AtomicIsize = AtomicIsize::new(0);
static LOGGED: AtomicU32 = AtomicU32::new(0);
static LOGGED_RAW: AtomicU32 = AtomicU32::new(0);
const LOG_LIMIT: u32 = 24;

pub fn note_render_window(hwnd: isize) {
    if RENDER_WINDOW.swap(hwnd, Ordering::AcqRel) != hwnd {
        log::info!("honse-services: render window is {hwnd:#x}");
    }
}

pub fn ensure_installed() -> bool {
    if HOOKED.load(Ordering::Acquire) {
        return true;
    }
    let render = RENDER_WINDOW.load(Ordering::Acquire);
    let Some(hwnd) = game_window() else {
        return false;
    };
    let previous = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, wndproc as *const () as isize) };
    if previous == 0 {
        log::error!("honse-services: could not subclass the game window; overlay keys will reach the game");
        HOOKED.store(true, Ordering::Release);
        return false;
    }
    ORIGINAL.store(previous, Ordering::Release);
    HOOKED.store(true, Ordering::Release);
    log::info!(
        "honse-services: subclassed window {:#x} ({}); overlay chords will be consumed",
        hwnd.0 as isize,
        if render == 0 { "enumerated" } else { "from swapchain" }
    );
    true
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_INPUT && unsafe { swallows_raw_input(lparam) } {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    if swallows(msg, wparam) {
        return LRESULT(0);
    }
    if mouse_message(msg, wparam, lparam) == Some(Consumed::Yes) {
        return LRESULT(0);
    }
    let original = ORIGINAL.load(Ordering::Acquire);
    if original == 0 {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    unsafe {
        CallWindowProcW(
            Some(std::mem::transmute::<
                isize,
                unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            >(original)),
            hwnd,
            msg,
            wparam,
            lparam,
        )
    }
}

fn swallows(msg: u32, wparam: WPARAM) -> bool {
    match msg {
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
            let vk = (wparam.0 & 0xFFFF) as u16;
            let mods = held_mods();
            let eat = crate::hotkeys::chord_registered(vk, mods);
            if mods != 0 && LOGGED.fetch_add(1, Ordering::Relaxed) < LOG_LIMIT {
                log::info!("honse-services: wndproc key msg={msg:#x} vk={vk:#04x} mods={mods:#04b} eat={eat}");
            }
            eat
        }
        WM_CHAR | WM_SYSCHAR => crate::hotkeys::any_chord_uses(held_mods()),
        _ => false,
    }
}

unsafe fn swallows_raw_input(lparam: LPARAM) -> bool {
    let mut raw = RAWINPUT::default();
    let mut size = u32::try_from(std::mem::size_of::<RAWINPUT>()).unwrap_or(0);
    let read = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut std::ffi::c_void),
            RID_INPUT,
            Some((&raw mut raw).cast()),
            &raw mut size,
            u32::try_from(std::mem::size_of::<RAWINPUTHEADER>()).unwrap_or(0),
        )
    };
    if read == u32::MAX {
        return false;
    }
    if raw.header.dwType == RIM_TYPEMOUSE.0 {
        let buttons = unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags };
        return buttons != 0 && pointer::is_capturing();
    }
    if raw.header.dwType != RIM_TYPEKEYBOARD.0 {
        return false;
    }
    let vk = unsafe { raw.data.keyboard.VKey };
    let mods = held_mods();
    let eat = crate::hotkeys::chord_registered(vk, mods);
    if mods != 0 && LOGGED_RAW.fetch_add(1, Ordering::Relaxed) < LOG_LIMIT {
        log::info!("honse-services: wndproc raw key vk={vk:#04x} mods={mods:#04b} eat={eat}");
    }
    eat
}

fn mouse_message(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Consumed> {
    let button = |b, pressed| PointerEvent::Button {
        pos: client_pos(lparam),
        button: b,
        pressed,
    };
    let event = match msg {
        WM_MOUSEMOVE => PointerEvent::Moved(client_pos(lparam)),
        WM_KILLFOCUS => PointerEvent::Gone,
        WM_LBUTTONDOWN => button(egui::PointerButton::Primary, true),
        WM_LBUTTONUP => button(egui::PointerButton::Primary, false),
        WM_RBUTTONDOWN => button(egui::PointerButton::Secondary, true),
        WM_RBUTTONUP => button(egui::PointerButton::Secondary, false),
        WM_MBUTTONDOWN => button(egui::PointerButton::Middle, true),
        WM_MBUTTONUP => button(egui::PointerButton::Middle, false),
        WM_MOUSEWHEEL => PointerEvent::Wheel(wheel_notches(wparam)),
        _ => return None,
    };
    pointer::push(event);
    let movement = matches!(event, PointerEvent::Moved(_) | PointerEvent::Gone);
    Some(if !movement && pointer::is_capturing() {
        Consumed::Yes
    } else {
        Consumed::No
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Consumed {
    Yes,
    No,
}

fn client_pos(lparam: LPARAM) -> egui::Pos2 {
    let x = (lparam.0 & 0xFFFF) as u16 as i16;
    let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16;
    egui::pos2(f32::from(x), f32::from(y))
}

fn wheel_notches(wparam: WPARAM) -> f32 {
    let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
    f32::from(delta) / WHEEL_DELTA as f32
}

#[must_use]
pub fn client_size() -> Option<(f32, f32)> {
    let hwnd = RENDER_WINDOW.load(Ordering::Acquire);
    if hwnd == 0 {
        return None;
    }
    let mut rect = RECT::default();
    unsafe { GetClientRect(HWND(hwnd as *mut std::ffi::c_void), &raw mut rect) }.ok()?;
    let (w, h) = ((rect.right - rect.left) as f32, (rect.bottom - rect.top) as f32);
    (w > 0.0 && h > 0.0).then_some((w, h))
}

pub(crate) fn held_mods() -> u8 {
    let down = |vk: u16| unsafe { GetKeyState(i32::from(vk)) < 0 };
    (u8::from(down(VK_CONTROL.0)) * crate::hotkeys::MOD_CTRL)
        | (u8::from(down(VK_SHIFT.0)) * crate::hotkeys::MOD_SHIFT)
        | (u8::from(down(VK_MENU.0)) * crate::hotkeys::MOD_ALT)
}

pub(crate) fn game_window() -> Option<HWND> {
    match RENDER_WINDOW.load(Ordering::Acquire) {
        0 => main_window(),
        render => Some(HWND(render as *mut std::ffi::c_void)),
    }
}

fn main_window() -> Option<HWND> {
    struct Search {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
        if pid == search.pid && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            search.found = Some(hwnd);
            return false.into();
        }
        true.into()
    }

    let mut search = Search {
        pid: unsafe { GetCurrentProcessId() },
        found: None,
    };
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
    search.found
}

pub fn flash_window() {
    let Some(hwnd) = game_window() else {
        return;
    };
    if unsafe { GetForegroundWindow() } == hwnd {
        return;
    }
    let info = FLASHWINFO {
        cbSize: u32::try_from(std::mem::size_of::<FLASHWINFO>()).unwrap_or(0),
        hwnd,
        dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
        uCount: 0,
        dwTimeout: 0,
    };
    let _ = unsafe { FlashWindowEx(&raw const info) };
}

#[must_use]
pub fn is_installed() -> bool {
    ORIGINAL.load(Ordering::Acquire) != 0
}

pub fn uninstall() {
    let original = ORIGINAL.swap(0, Ordering::AcqRel);
    if original == 0 {
        return;
    }
    if let Some(hwnd) = main_window() {
        unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, original) };
        log::info!("honse-services: game window procedure restored");
    }
}
