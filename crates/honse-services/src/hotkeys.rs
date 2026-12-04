use std::{
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
};

use once_cell::sync::Lazy;
use parking_lot::Mutex;

use crate::next_handle;

pub const MOD_CTRL: u8 = 1 << 0;
pub const MOD_SHIFT: u8 = 1 << 1;
pub const MOD_ALT: u8 = 1 << 2;

pub const MOD_OVERLAY: u8 = MOD_CTRL | MOD_SHIFT;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Chord {
    pub mods: u8,
    pub vk: u16,
}

impl Chord {
    #[must_use]
    pub fn new(mods: u8, vk: u16) -> Self {
        Self { mods, vk }
    }

    #[must_use]
    pub fn is_bound(self) -> bool {
        self.vk != 0
    }

    #[must_use]
    pub fn matches(self, other: Chord) -> bool {
        self.is_bound() && self.vk == other.vk && self.mods == other.mods
    }
}

#[must_use]
pub fn should_fire(was_down: bool, is_down: bool) -> bool {
    !was_down && is_down
}

pub type HotkeyCallback = extern "C" fn(userdata: *mut c_void);

const REPEAT_DELAY_FRAMES: u32 = 24;
const REPEAT_EVERY_FRAMES: u32 = 4;

struct Registration {
    handle: u64,
    id: String,
    #[allow(dead_code)]
    label: String,
    chord: Chord,
    callback: HotkeyCallback,
    userdata: usize,
    was_down: bool,
    repeat: bool,
    held_frames: u32,
}

impl Registration {
    fn tick(&mut self, is_down: bool) -> bool {
        if !is_down {
            self.was_down = false;
            self.held_frames = 0;
            return false;
        }
        let first = !self.was_down;
        self.was_down = true;
        if first {
            self.held_frames = 0;
            return true;
        }
        if !self.repeat {
            return false;
        }
        self.held_frames += 1;
        self.held_frames >= REPEAT_DELAY_FRAMES
            && (self.held_frames - REPEAT_DELAY_FRAMES).is_multiple_of(REPEAT_EVERY_FRAMES)
    }
}

static HOTKEYS: Lazy<Mutex<Vec<Registration>>> = Lazy::new(|| Mutex::new(Vec::new()));
static POLL_INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[must_use]
pub const fn mods_are_typable(mods: u8) -> bool {
    mods & (MOD_CTRL | MOD_ALT) == 0
}

pub fn register_hotkey(
    id: &str,
    label: &str,
    default_mods: u8,
    default_vk: u16,
    callback: HotkeyCallback,
    userdata: *mut c_void,
) -> u64 {
    if id.is_empty() {
        return 0;
    }
    if default_vk != 0 && mods_are_typable(default_mods) {
        log::error!(
            "honse-services: refusing hotkey '{id}' — mods {default_mods:#04b} need Ctrl or Alt, \
             or the player cannot type"
        );
        return 0;
    }
    install_poll_job();
    let mut hotkeys = HOTKEYS.lock();
    hotkeys.retain(|h| h.id != id);
    let handle = next_handle();
    hotkeys.push(Registration {
        handle,
        id: id.to_owned(),
        label: label.to_owned(),
        chord: Chord::new(default_mods, default_vk),
        callback,
        userdata: userdata as usize,
        was_down: false,
        repeat: false,
        held_frames: 0,
    });
    handle
}

pub fn set_repeat(handle: u64, repeat: bool) -> bool {
    let mut hotkeys = HOTKEYS.lock();
    match hotkeys.iter_mut().find(|h| h.handle == handle) {
        Some(h) => {
            h.repeat = repeat;
            true
        }
        None => false,
    }
}

#[must_use]
pub fn chord_registered(vk: u16, mods: u8) -> bool {
    HOTKEYS.lock().iter().any(|h| h.chord.matches(Chord::new(mods, vk)))
}

#[must_use]
pub fn any_chord_uses(mods: u8) -> bool {
    mods != 0
        && HOTKEYS
            .lock()
            .iter()
            .any(|h| h.chord.is_bound() && h.chord.mods == mods)
}

pub fn unregister(handle: u64) -> bool {
    let mut hotkeys = HOTKEYS.lock();
    let before = hotkeys.len();
    hotkeys.retain(|h| h.handle != handle);
    hotkeys.len() != before
}

fn install_poll_job() {
    if POLL_INSTALLED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    crate::frame::register_frame_job(Box::new(|| {
        #[cfg(windows)]
        crate::input_block::ensure_installed();
        poll_hotkeys(platform_key_down, platform_is_foreground);
    }));
}

#[must_use]
pub fn chord_is_down(chord: Chord, key_down: &dyn Fn(u16) -> bool) -> bool {
    if !chord.is_bound() {
        return false;
    }
    if !key_down(chord.vk) {
        return false;
    }
    let ctrl = key_down(vk_control());
    let shift = key_down(vk_shift());
    let alt = key_down(vk_menu());
    let mods = (u8::from(ctrl) * MOD_CTRL) | (u8::from(shift) * MOD_SHIFT) | (u8::from(alt) * MOD_ALT);
    mods == chord.mods
}

fn vk_control() -> u16 {
    0x11
}
fn vk_shift() -> u16 {
    0x10
}
fn vk_menu() -> u16 {
    0x12
}

pub fn poll_hotkeys(key_down: impl Fn(u16) -> bool, is_foreground: impl Fn() -> bool) {
    if !is_foreground() {
        for h in HOTKEYS.lock().iter_mut() {
            h.was_down = false;
            h.held_frames = 0;
        }
        return;
    }

    let mut to_fire: Vec<(HotkeyCallback, usize)> = Vec::new();
    {
        let mut hotkeys = HOTKEYS.lock();
        for h in hotkeys.iter_mut() {
            let is_down = chord_is_down(h.chord, &key_down);
            if h.tick(is_down) {
                to_fire.push((h.callback, h.userdata));
            }
        }
    }
    for (callback, userdata) in to_fire {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            callback(userdata as *mut c_void);
        }));
    }
}

#[cfg(windows)]
fn platform_key_down(vk: u16) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
}

#[cfg(not(windows))]
fn platform_key_down(_vk: u16) -> bool {
    false
}

#[cfg(windows)]
fn platform_is_foreground() -> bool {
    use windows::Win32::{
        Foundation::HWND,
        System::Threading::GetCurrentProcessId,
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    };
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

#[cfg(not(windows))]
fn platform_is_foreground() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    use crate::TEST_LOCK;

    static HITS: AtomicU32 = AtomicU32::new(0);

    extern "C" fn count(_u: *mut c_void) {
        HITS.fetch_add(1, Ordering::Relaxed);
    }

    fn clear() {
        HOTKEYS.lock().clear();
    }

    #[test]
    fn should_fire_truth_table() {
        assert!(!should_fire(false, false));
        assert!(should_fire(false, true));
        assert!(!should_fire(true, true));
        assert!(!should_fire(true, false));
    }

    #[test]
    fn chord_match_with_synthetic_key_state() {
        let chord = Chord::new(MOD_CTRL, 0x70);
        let down = |vk: u16| matches!(vk, 0x70 | 0x11);
        assert!(chord_is_down(chord, &down));
        let no_ctrl = |vk: u16| vk == 0x70;
        assert!(!chord_is_down(chord, &no_ctrl));
        let wrong_key = |vk: u16| matches!(vk, 0x71 | 0x11);
        assert!(!chord_is_down(chord, &wrong_key));
        assert!(!chord_is_down(Chord::new(0, 0), &down));
    }

    #[test]
    fn register_fire_once_across_held_frames_then_unregister() {
        let _guard = TEST_LOCK.lock();
        clear();
        HITS.store(0, Ordering::Relaxed);

        let h = register_hotkey("test.f1", "Ctrl+F1", MOD_CTRL, 0x70, count, std::ptr::null_mut());
        assert_ne!(h, 0);

        let held = |vk: u16| matches!(vk, 0x70 | 0x11);
        poll_hotkeys(held, || true);
        assert_eq!(HITS.load(Ordering::Relaxed), 1);
        poll_hotkeys(held, || true);
        assert_eq!(HITS.load(Ordering::Relaxed), 1);

        assert!(unregister(h));
        poll_hotkeys(held, || true);
        assert_eq!(HITS.load(Ordering::Relaxed), 1);
        clear();
    }

    #[test]
    fn foreground_gate_suppresses_fire() {
        let _guard = TEST_LOCK.lock();
        clear();
        HITS.store(0, Ordering::Relaxed);
        let h = register_hotkey("test.fg", "Ctrl+F1", MOD_CTRL, 0x70, count, std::ptr::null_mut());
        assert_ne!(h, 0, "otherwise this passes because nothing was bound");
        poll_hotkeys(|vk| matches!(vk, 0x70 | 0x11), || false);
        assert_eq!(HITS.load(Ordering::Relaxed), 0);
        clear();
    }
}
