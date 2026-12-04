use std::ffi::{c_void, CStr};
use std::os::raw::c_char;
use std::sync::OnceLock;

use crate::compat::Sdk;

use super::il2cpp::{call_obj, call_obj_with_i32, method_ptr, read_il2cpp_string, resolve_obj_method};

#[repr(C)]
struct FieldInfoCompat {
    name: *const c_char,
    type_: *const c_void,
}

static MASTER_DATA_KLASS: OnceLock<usize> = OnceLock::new();

fn master_data_manager() -> Option<*mut c_void> {
    let sdk = Sdk::get();
    let klass = *MASTER_DATA_KLASS.get_or_init(|| {
        sdk.get_assembly_image("umamusume.dll")
            .and_then(|img| sdk.get_class(img.cast(), "Gallop", "MasterDataManager"))
            .map_or(0usize, |k| k as usize)
    });
    if klass == 0 {
        return None;
    }
    sdk.get_singleton(klass as *mut c_void).map(|p| p.cast())
}

fn chara_name_method() -> *const c_void {
    let sdk = Sdk::get();
    sdk.get_assembly_image("umamusume.dll")
        .and_then(|img| sdk.get_class(img.cast(), "Gallop", "MasterDataUtil"))
        .and_then(|mdu| sdk.get_method(mdu, "GetCharaNameByCharaId", 1))
        .map_or(std::ptr::null(), |m| m.cast())
}

unsafe fn chara_name(m_name: *const c_void, chara_id: i32) -> String {
    if m_name.is_null() || chara_id == 0 {
        return String::new();
    }
    let str_obj = unsafe {
        let fp: extern "C" fn(i32, *const c_void) -> *mut c_void = std::mem::transmute(method_ptr(m_name));
        fp(chara_id, m_name)
    };
    unsafe { read_il2cpp_string(str_obj) }.unwrap_or_default()
}

pub fn probe(target_ids: &[i32]) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { inner(target_ids) })).is_err() {
        hlog_error!("eval_master::probe PANICKED");
    }
}

unsafe fn inner(target_ids: &[i32]) {
    let Some(mdm) = master_data_manager() else {
        hlog_warn!(target: "training-tracker", "eval_master: MasterDataManager singleton unavailable");
        return;
    };
    let Some(m_tbl) = (unsafe { resolve_obj_method(mdm, "get_masterSingleModeEvaluation", 0) }) else {
        hlog_warn!(target: "training-tracker", "eval_master: get_masterSingleModeEvaluation not found");
        return;
    };
    let table = unsafe { call_obj(mdm, m_tbl) };
    if table.is_null() {
        hlog_warn!(target: "training-tracker", "eval_master: masterSingleModeEvaluation table is null");
        return;
    }
    let Some(m_get) = (unsafe { resolve_obj_method(table, "Get", 1) }) else {
        hlog_warn!(target: "training-tracker", "eval_master: Get(1) not found");
        return;
    };

    let m_name = chara_name_method();
    let get_fields: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> *mut c_void =
        match Sdk::get().resolve_symbol("il2cpp_class_get_fields") {
            Some(p) => unsafe { std::mem::transmute(p) },
            None => {
                hlog_warn!(target: "training-tracker", "eval_master: il2cpp_class_get_fields unavailable");
                return;
            }
        };

    let sdk = Sdk::get();
    hlog_info!(target: "training-tracker", "eval_master probe ({} target_ids):", target_ids.len());
    for &tid in target_ids {
        let rec = unsafe { call_obj_with_i32(table, m_get, tid) };
        if rec.is_null() {
            hlog_info!(target: "training-tracker", "  target_id={} -> (no record)", tid);
            continue;
        }
        let klass = unsafe { *(rec as *const *mut c_void) };

        let mut parts: Vec<String> = Vec::new();
        let mut chara_id = 0i32;
        let mut iter: *mut c_void = std::ptr::null_mut();
        loop {
            let field = unsafe { get_fields(klass, &mut iter) };
            if field.is_null() {
                break;
            }
            let name = unsafe {
                let fi = &*(field as *const FieldInfoCompat);
                if fi.name.is_null() {
                    String::from("?")
                } else {
                    CStr::from_ptr(fi.name).to_string_lossy().into_owned()
                }
            };
            let mut value = 0i32;
            unsafe {
                sdk.get_field_value(rec.cast(), field.cast(), &mut value as *mut _ as *mut c_void);
            }
            if name.to_ascii_lowercase().contains("chara") && name.to_ascii_lowercase().contains("id") {
                chara_id = value;
            }
            parts.push(format!("{}={}", name, value));
        }
        let name = unsafe { chara_name(m_name, chara_id) };
        hlog_info!(
            target: "training-tracker",
            "  target_id={} fields=[{}] chara_id={} name={:?}",
            tid, parts.join(", "), chara_id, name
        );
    }
}
