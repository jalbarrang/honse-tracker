use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::compat::Sdk;

static INSTALLED: AtomicBool = AtomicBool::new(false);
static LAST_REPORT: AtomicU64 = AtomicU64::new(u64::MAX);

static mut ORIG: *mut c_void = std::ptr::null_mut();
static mut ORIG_BASE: *mut c_void = std::ptr::null_mut();
static mut ORIG_TREE: *mut c_void = std::ptr::null_mut();
static mut ORIG_TREE_TAT: *mut c_void = std::ptr::null_mut();

type SlotSetupFn = extern "C" fn(*mut c_void, *mut c_void, i32, i32);

extern "C" fn setup_tat_icon(this: *mut c_void, layer: *mut c_void, order: i32, hash: i32) {
    let orig: SlotSetupFn = unsafe { std::mem::transmute(ORIG) };
    orig(this, layer, order, hash);
    honse_memory::venus_art::capture_slot(this as usize);
    flush_report();
}

type TreeSetupFn = extern "C" fn(*mut c_void, *mut c_void, *mut c_void);

unsafe extern "C" fn tree_setup(tree: *mut c_void, infos: *mut c_void, click: *mut c_void) {
    let orig: TreeSetupFn = unsafe { std::mem::transmute(ORIG_TREE) };
    orig(tree, infos, click);
    honse_memory::venus_art::capture_tree(tree as usize);
    flush_report();
}

unsafe extern "C" fn tree_tat_icons(tree: *mut c_void, layer: *mut c_void, order: i32, hash: i32) {
    let orig: SlotSetupFn = unsafe { std::mem::transmute(ORIG_TREE_TAT) };
    orig(tree, layer, order, hash);
    honse_memory::venus_art::capture_tree(tree as usize);
    flush_report();
}

type BaseImageFn = extern "C" fn(*mut c_void);

extern "C" fn set_base_image(this: *mut c_void) {
    let orig: BaseImageFn = unsafe { std::mem::transmute(ORIG_BASE) };
    orig(this);
    honse_memory::venus_art::capture_slot(this as usize);
    flush_report();
}

fn hoke_tree(sdk: &Sdk) {
    let Some(image) = sdk.get_assembly_image("umamusume.dll") else {
        return;
    };
    let Some(class) = sdk.get_class(image, "Gallop", "PartsSingleModeScenarioVenusSpiritTree") else {
        return;
    };
    if let Some(addr) = sdk.get_method_addr(class, "Setup", 2).filter(|addr| !addr.is_null()) {
        if let Some(original) = sdk.hook(addr, tree_setup as *mut c_void) {
            unsafe {
                ORIG_TREE = original;
            }
            hlog_info!(target: "venus-art", "venus art: tree setup hook installed");
        }
    }
    if let Some(addr) = sdk
        .get_method_addr(class, "SetupTatSpiritIcon", 3)
        .filter(|addr| !addr.is_null())
    {
        if let Some(original) = sdk.hook(addr, tree_tat_icons as *mut c_void) {
            unsafe {
                ORIG_TREE_TAT = original;
            }
            hlog_info!(target: "venus-art", "venus art: tree tat hook installed");
        }
    }
}

pub fn flush_report() {
    if !INSTALLED.load(Ordering::Acquire) {
        return;
    }
    let report = honse_memory::venus_art::report();
    let key = (report.calls as u64) << 48
        | (report.sprites as u64) << 40
        | (report.placements as u64) << 24
        | (report.atlases as u64) << 12
        | report.unreadable as u64;
    if LAST_REPORT.swap(key, Ordering::Relaxed) == key {
        return;
    }
    let Some(base) = edge_sdk::Sdk::get().base_dir() else {
        return;
    };
    let mut text = format!(
        "installed={} calls={} sprites={} atlases={} placements={} unreadable={} unplaced={}\n",
        report.installed,
        report.calls,
        report.sprites,
        report.atlases,
        report.placements,
        report.unreadable,
        report.unplaced
    );
    for line in honse_memory::venus_art::shapes() {
        text.push_str(&line);
        text.push('\n');
    }
    for index in 0..report.atlases {
        if let Some(atlas) = honse_memory::venus_art::atlas(index) {
            text.push_str(&format!("atlas {index}: {}x{}\n", atlas.width, atlas.height));
        }
    }
    for placement in honse_memory::venus_art::placements() {
        text.push_str(&format!(
            "slot {}: atlas {} uv [{:.4}, {:.4}, {:.4}, {:.4}]\n",
            placement.slot, placement.atlas, placement.uv[0], placement.uv[1], placement.uv[2], placement.uv[3]
        ));
    }
    let _ = std::fs::write(base.join("honse-tracker-art.txt"), text);
}

#[must_use]
pub fn install() -> bool {
    if INSTALLED.load(Ordering::Acquire) {
        return true;
    }
    let sdk = Sdk::get();
    let Some(image) = sdk.get_assembly_image("umamusume.dll") else {
        hlog_warn!(target: "venus-art", "venus art: umamusume.dll image not found");
        return false;
    };
    let Some(class) = sdk.get_class(image, "Gallop", "PartsSingleModeScenarioVenusSpiritTreeSlot") else {
        hlog_warn!(target: "venus-art", "venus art: slot class not found");
        return false;
    };
    let Some(addr) = sdk.get_method_addr(class, "SetTatSpiritIcon", 3) else {
        hlog_warn!(target: "venus-art", "venus art: SetTatSpiritIcon not found");
        return false;
    };
    if addr.is_null() {
        return false;
    }
    let Some(original) = sdk.hook(addr, setup_tat_icon as *mut c_void) else {
        hlog_warn!(target: "venus-art", "venus art: hook rejected");
        return false;
    };
    unsafe {
        ORIG = original;
    }
    if let Some(base) = sdk
        .get_method_addr(class, "SetBaseImage", 0)
        .filter(|addr| !addr.is_null())
    {
        if let Some(original) = sdk.hook(base, set_base_image as *mut c_void) {
            unsafe {
                ORIG_BASE = original;
            }
            hlog_info!(target: "venus-art", "venus art: base-image hook installed");
        }
    }
    honse_memory::venus_art::reset();
    INSTALLED.store(true, Ordering::Release);
    hoke_tree(sdk);
    hlog_info!(target: "venus-art", "venus art: hooks installed");
    true
}
