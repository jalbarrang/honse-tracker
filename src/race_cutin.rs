use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::compat::{Il2CppObject, Sdk};

static ENABLED: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);

static mut ORIG_ADD: *mut c_void = std::ptr::null_mut();
static mut ORIG_ADD_NAMED: *mut c_void = std::ptr::null_mut();

#[must_use]
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn set_enabled(enabled: bool) {
    if enabled && !install() {
        hlog_warn!(target: "training-tracker", "Race cut-in skip: hook unavailable; cut-ins will keep playing");
        return;
    }
    ENABLED.store(enabled, Ordering::Release);
    hlog_info!(target: "training-tracker", "Race cut-in skip: {}", if enabled { "on" } else { "off" });
}

fn drop_cut_in(category: i32, skill_id: i32) -> bool {
    if !is_enabled() {
        return false;
    }
    hlog_info!(target: "training-tracker", "Race cut-in skipped: skill {skill_id}, category {category}");
    true
}

type AddFn = extern "C" fn(*mut Il2CppObject, *mut c_void, i32, i32, f32, *mut c_void);

extern "C" fn add_cut_in_info(
    this: *mut Il2CppObject,
    horse: *mut c_void,
    category: i32,
    skill_id: i32,
    time: f32,
    method: *mut c_void,
) {
    if drop_cut_in(category, skill_id) {
        return;
    }
    let orig: AddFn = unsafe { std::mem::transmute(ORIG_ADD) };
    orig(this, horse, category, skill_id, time, method);
}

type AddNamedFn = extern "C" fn(*mut Il2CppObject, *mut c_void, i32, i32, *mut c_void, f32, *mut c_void);

extern "C" fn add_cut_in_info_named(
    this: *mut Il2CppObject,
    horse: *mut c_void,
    category: i32,
    skill_id: i32,
    cut_in_name: *mut c_void,
    time: f32,
    method: *mut c_void,
) {
    if drop_cut_in(category, skill_id) {
        return;
    }
    let orig: AddNamedFn = unsafe { std::mem::transmute(ORIG_ADD_NAMED) };
    orig(this, horse, category, skill_id, cut_in_name, time, method);
}

struct HookSpec {
    arity: i32,
    hook_fn: *mut c_void,
    trampoline: *mut *mut c_void,
}

fn install() -> bool {
    if INSTALLED.load(Ordering::Acquire) {
        return true;
    }
    let sdk = Sdk::get();
    let Some(img) = sdk.get_assembly_image("umamusume.dll") else {
        hlog_warn!(target: "training-tracker", "race_cutin: umamusume.dll not found");
        return false;
    };
    let Some(klass) = sdk.get_class(img, "Gallop", "RaceSkillCutInReserveCreator") else {
        hlog_warn!(target: "training-tracker", "race_cutin: RaceSkillCutInReserveCreator not found");
        return false;
    };

    let specs: &mut [HookSpec] = &mut [
        HookSpec {
            arity: 4,
            hook_fn: add_cut_in_info as *mut c_void,
            trampoline: &raw mut ORIG_ADD,
        },
        HookSpec {
            arity: 5,
            hook_fn: add_cut_in_info_named as *mut c_void,
            trampoline: &raw mut ORIG_ADD_NAMED,
        },
    ];

    for spec in specs.iter_mut() {
        let Some(addr) = sdk.get_method_addr(klass, "AddCutInInfo", spec.arity) else {
            hlog_warn!(target: "training-tracker", "race_cutin: AddCutInInfo/{} not found", spec.arity);
            return false;
        };
        let Some(tramp) = sdk.hook(addr, spec.hook_fn) else {
            hlog_warn!(target: "training-tracker", "race_cutin: hook failed for AddCutInInfo/{}", spec.arity);
            return false;
        };
        unsafe {
            *spec.trampoline = tramp;
        }
    }

    INSTALLED.store(true, Ordering::Release);
    hlog_info!(target: "training-tracker", "race_cutin: both AddCutInInfo overloads hooked");
    true
}
