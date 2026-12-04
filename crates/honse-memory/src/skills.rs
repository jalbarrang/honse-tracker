use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::compat::Sdk;

use super::chain::get_chara_ptr;
use super::il2cpp::{call_i32, call_obj, call_obj_with_i32, read_il2cpp_string, read_list_field};

#[derive(Debug, Clone)]
pub struct AcquiredSkillInfo {
    pub master_id: i32,
    pub level: i32,
    pub name: String,
}

pub fn read_acquired_skill_list() -> Option<(*mut c_void, i32)> {
    let chara = get_chara_ptr()?;
    unsafe {
        let (list_ptr, count, _) = read_list_field(chara, "_acquiredSkillList")?;
        Some((list_ptr, count))
    }
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn read_acquired_skill_ids(chara: *mut c_void) -> Vec<i32> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        super::il2cpp::read_list_items(chara, &["_acquiredSkillList"])
            .into_iter()
            .map(|item| super::il2cpp::read_obscured_int(item, "masterId"))
            .filter(|&id| id > 0)
            .collect()
    })) {
        Ok(ids) => ids,
        Err(_) => {
            hlog_error!("read_acquired_skill_ids PANICKED");
            Vec::new()
        }
    }
}

pub fn read_acquired_skills() -> Vec<AcquiredSkillInfo> {
    match get_chara_ptr() {
        Some(chara) => read_acquired_skills_of(chara),
        None => Vec::new(),
    }
}

fn read_acquired_skills_of(chara: *mut c_void) -> Vec<AcquiredSkillInfo> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        read_acquired_skills_inner(chara)
    })) {
        Ok(v) => v,
        Err(_) => {
            hlog_error!("read_acquired_skills PANICKED");
            Vec::new()
        }
    }
}

unsafe fn read_acquired_skills_inner(chara: *mut c_void) -> Vec<AcquiredSkillInfo> {
    let (list_ptr, count, m_get_item) = match unsafe { read_list_field(chara, "_acquiredSkillList") } {
        Some(v) => v,
        None => return Vec::new(),
    };

    if count <= 0 || count > 200 {
        return Vec::new();
    }

    let sdk = Sdk::get();
    let mut skills = Vec::with_capacity(count as usize);
    let mut m_master_id: *const c_void = std::ptr::null();
    let mut m_level: *const c_void = std::ptr::null();
    let mut m_master_data: *const c_void = std::ptr::null();
    let mut m_name: *const c_void = std::ptr::null();
    let mut methods_resolved = false;

    for i in 0..count {
        let item = unsafe { call_obj_with_i32(list_ptr, m_get_item, i) };
        if item.is_null() {
            continue;
        }

        if !methods_resolved {
            methods_resolved = true;
            let klass = unsafe { *(item as *const *mut c_void) };

            let (Some(mid), Some(lvl)) = (
                sdk.get_method(klass.cast(), "get_MasterId", 0),
                sdk.get_method(klass.cast(), "get_Level", 0),
            ) else {
                hlog_warn!("SkillDataBase methods not found (get_MasterId/get_Level)");
                return Vec::new();
            };
            m_master_id = mid.cast();
            m_level = lvl.cast();
            m_master_data = sdk
                .get_method(klass.cast(), "get_MasterData", 0)
                .map(|m| m.cast())
                .unwrap_or(std::ptr::null());

            static LOGGED: AtomicBool = AtomicBool::new(false);
            if !LOGGED.swap(true, Ordering::Relaxed) {
                hlog_info!(
                    "AcquiredSkill: resolved get_MasterId={} get_Level={} get_MasterData={}",
                    !m_master_id.is_null(),
                    !m_level.is_null(),
                    !m_master_data.is_null()
                );
            }
        }

        let master_id = unsafe { call_i32(item, m_master_id) };
        let level = unsafe { call_i32(item, m_level) };

        let name = if !m_master_data.is_null() {
            let master_obj = unsafe { call_obj(item, m_master_data) };
            if !master_obj.is_null() {
                if m_name.is_null() {
                    let master_klass = unsafe { *(master_obj as *const *mut c_void) };
                    m_name = sdk
                        .get_method(master_klass.cast(), "get_Name", 0)
                        .map(|m| m.cast())
                        .unwrap_or(std::ptr::null());
                }
                if !m_name.is_null() {
                    let str_obj = unsafe { call_obj(master_obj, m_name) };
                    unsafe { read_il2cpp_string(str_obj) }.unwrap_or_default()
                } else {
                    String::new()
                }
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        skills.push(AcquiredSkillInfo { master_id, level, name });
    }

    skills
}
