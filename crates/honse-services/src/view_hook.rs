use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};

use edge_sdk::ffi::{Il2CppClass, Il2CppObject, MethodInfo};
use edge_sdk::Sdk;

use crate::events::dispatch_view_change;

static POLL_ENABLED: AtomicBool = AtomicBool::new(false);
static POLL_HOLD: AtomicBool = AtomicBool::new(false);
static POLL_READY: AtomicBool = AtomicBool::new(false);
static SCENE_MANAGER_KLASS: AtomicUsize = AtomicUsize::new(0);
static GET_CURRENT_VIEW_ID_ADDR: AtomicUsize = AtomicUsize::new(0);
static GET_CURRENT_VIEW_ID_MI: AtomicUsize = AtomicUsize::new(0);
static LAST_VIEW_ID: AtomicI32 = AtomicI32::new(-1);

type GetI32Fn = extern "C" fn(this: *mut Il2CppObject, method: *const MethodInfo) -> i32;

pub fn install_view_poll() {
    if POLL_READY.load(Ordering::Acquire) {
        return;
    }
    let Some(sdk) = Sdk::try_get() else {
        log::warn!("honse-services: install_view_poll before Sdk init");
        return;
    };
    let Some(image) = sdk.get_assembly_image("umamusume.dll") else {
        log::error!("honse-services: umamusume.dll image not found; view gate disabled");
        return;
    };
    let Some(class) = sdk.get_class(image, "Gallop", "SceneManager") else {
        log::error!("honse-services: Gallop.SceneManager not found; view gate disabled");
        return;
    };
    let Some(addr) = sdk.get_method_addr(class, "GetCurrentViewId", 0) else {
        log::error!("honse-services: SceneManager.GetCurrentViewId not found; view gate disabled");
        return;
    };
    let Some(mi) = sdk.get_method(class, "GetCurrentViewId", 0) else {
        log::error!("honse-services: SceneManager.GetCurrentViewId MethodInfo not found; view gate disabled");
        return;
    };
    SCENE_MANAGER_KLASS.store(class as usize, Ordering::Release);
    GET_CURRENT_VIEW_ID_ADDR.store(addr as usize, Ordering::Release);
    GET_CURRENT_VIEW_ID_MI.store(mi as usize, Ordering::Release);
    POLL_READY.store(true, Ordering::Release);
    log::info!("honse-services: view-id poll installed (SceneManager.GetCurrentViewId)");
}

pub fn set_view_poll_enabled(enabled: bool) {
    POLL_ENABLED.store(enabled, Ordering::Release);
    reset_baseline_if_idle();
}

pub fn set_view_poll_hold(hold: bool) {
    POLL_HOLD.store(hold, Ordering::Release);
    reset_baseline_if_idle();
}

#[must_use]
pub fn view_poll_active() -> bool {
    POLL_ENABLED.load(Ordering::Acquire) || POLL_HOLD.load(Ordering::Acquire)
}

#[must_use]
pub fn current_view_id() -> i32 {
    LAST_VIEW_ID.load(Ordering::Acquire)
}

fn reset_baseline_if_idle() {
    if !view_poll_active() {
        LAST_VIEW_ID.store(-1, Ordering::Release);
    }
}

pub fn poll_view_change() {
    if !view_poll_active() || !POLL_READY.load(Ordering::Acquire) {
        return;
    }
    let addr = GET_CURRENT_VIEW_ID_ADDR.load(Ordering::Acquire);
    if addr == 0 {
        return;
    }
    let Some(sdk) = Sdk::try_get() else {
        return;
    };
    let klass = SCENE_MANAGER_KLASS.load(Ordering::Acquire) as *mut Il2CppClass;
    let Some(singleton) = sdk.get_singleton(klass) else {
        return;
    };
    let mi = GET_CURRENT_VIEW_ID_MI.load(Ordering::Acquire) as *const MethodInfo;
    let f: GetI32Fn = unsafe { std::mem::transmute::<usize, GetI32Fn>(addr) };
    let id = f(singleton, mi);

    let prev = LAST_VIEW_ID.swap(id, Ordering::AcqRel);
    if prev != id && prev != -1 {
        if let Some(name) = crate::scene_views::view_name(id) {
            log::debug!("honse-services: view {prev} -> {id} ({name})");
        } else {
            log::debug!("honse-services: view {prev} -> {id}");
        }
        dispatch_view_change(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_detection_logic() {
        let last = AtomicI32::new(-1);
        let step = |id: i32| -> bool {
            let prev = last.swap(id, Ordering::AcqRel);
            prev != id && prev != -1
        };
        assert!(!step(101), "first observation never dispatches");
        assert!(!step(101), "same id does not dispatch");
        assert!(step(1101), "change dispatches");
        assert!(!step(1101), "settle");
        assert!(step(101), "change back dispatches");
    }
}
