use std::ffi::c_void;

use super::chain::get_single_mode_data;
use super::il2cpp::{call_i32, call_obj, call_obj_with_i32, dict_try_get_obj, resolve_obj_method};

#[derive(Debug, Clone, Copy)]
pub struct FiredEvent {
    pub event_id: i32,
    pub story_id: i32,
}

const MAX_TIMING_KEYS: i32 = 32;

pub fn read_fired_events() -> Vec<FiredEvent> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { inner() })) {
        Ok(v) => v,
        Err(_) => {
            hlog_error!("read_fired_events PANICKED");
            Vec::new()
        }
    }
}

unsafe fn inner() -> Vec<FiredEvent> {
    let Some(wsmd) = get_single_mode_data() else {
        return Vec::new();
    };
    let Some(m_dic) = (unsafe { resolve_obj_method(wsmd, "get_StoryInfoListDic", 0) }) else {
        return Vec::new();
    };
    let dict = unsafe { call_obj(wsmd, m_dic) };
    if dict.is_null() {
        return Vec::new();
    }
    let Some(m_try) = (unsafe { resolve_obj_method(dict, "TryGetValue", 2) }) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let mut m_count: *const c_void = std::ptr::null();
    let mut m_item: *const c_void = std::ptr::null();
    let mut m_event: *const c_void = std::ptr::null();
    let mut m_story: *const c_void = std::ptr::null();

    for key in 0..MAX_TIMING_KEYS {
        let list = unsafe { dict_try_get_obj(dict, m_try, key) };
        if list.is_null() {
            continue;
        }
        if m_count.is_null() {
            let c = unsafe { resolve_obj_method(list, "get_Count", 0) };
            let it = unsafe { resolve_obj_method(list, "get_Item", 1) };
            let (Some(c), Some(it)) = (c, it) else {
                continue;
            };
            m_count = c;
            m_item = it;
        }
        let count = unsafe { call_i32(list, m_count) };
        if !(0..=512).contains(&count) {
            continue;
        }
        for i in 0..count {
            let info = unsafe { call_obj_with_i32(list, m_item, i) };
            if info.is_null() {
                continue;
            }
            if m_event.is_null() {
                let e = unsafe { resolve_obj_method(info, "get_EventId", 0) };
                let s = unsafe { resolve_obj_method(info, "get_StoryId", 0) };
                let (Some(e), Some(s)) = (e, s) else {
                    return out;
                };
                m_event = e;
                m_story = s;
            }
            let event_id = unsafe { call_i32(info, m_event) };
            let story_id = unsafe { call_i32(info, m_story) };
            out.push(FiredEvent { event_id, story_id });
        }
    }
    out
}
