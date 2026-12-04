use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use edge_sdk::Sdk;
use once_cell::sync::Lazy;
use parking_lot::Mutex;

pub type GameReadyCallback = unsafe extern "C" fn(*mut c_void);

#[derive(Debug, Clone, Default)]
pub struct InitOptions;

static GAME_READY: AtomicBool = AtomicBool::new(false);
static ON_GAME_READY: Lazy<Mutex<Vec<(usize, usize)>>> = Lazy::new(|| Mutex::new(Vec::new()));

pub fn init(_opts: InitOptions) {
    if Sdk::try_get().is_none() {
        log::warn!("honse-services::init called before Sdk init");
        return;
    }
    crate::frame::install_frame_source();
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn register_on_game_ready(callback: GameReadyCallback, userdata: *mut c_void) {
    if GAME_READY.load(Ordering::Acquire) {
        unsafe { callback(userdata) };
        return;
    }
    ON_GAME_READY.lock().push((callback as usize, userdata as usize));
}

#[must_use]
pub fn is_game_ready() -> bool {
    GAME_READY.load(Ordering::Acquire)
}

pub(crate) fn poll_bootstrap() {
    if GAME_READY.load(Ordering::Acquire) {
        return;
    }
    let Some(sdk) = Sdk::try_get() else {
        return;
    };
    if sdk.get_assembly_image("umamusume.dll").is_none() {
        return;
    }
    GAME_READY.store(true, Ordering::Release);
    crate::view_hook::install_view_poll();
    let listeners = std::mem::take(&mut *ON_GAME_READY.lock());
    log::info!(
        "honse-services: game ready (first present, IL2CPP up); firing {} on-ready listener(s)",
        listeners.len()
    );
    for (cb, ud) in listeners {
        if cb == 0 {
            continue;
        }
        let cb: GameReadyCallback = unsafe { std::mem::transmute::<usize, GameReadyCallback>(cb) };
        unsafe { cb(ud as *mut c_void) };
    }
}
