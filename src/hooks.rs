use std::ffi::c_void;

use crate::compat::{capability, event, Sdk};

extern "C" fn on_frame(_event_id: u32, _data: *const c_void, _userdata: *mut c_void) {
    crate::career_poll::tick();
    crate::idle_training::tick();
    honse_memory::poll_venus_live();
}

extern "C" fn on_view_change(_event_id: u32, data: *const c_void, _userdata: *mut c_void) {
    let view_id = if data.is_null() {
        None
    } else {
        Some(unsafe { (*data.cast::<crate::compat::ViewChangeEvent>()).view_id })
    };
    crate::career_poll::note_view_change(view_id.unwrap_or(i32::MIN));
    crate::career_poll::diag_settle_edge("ViewChange", "event", "view_change", view_id, false);
}

extern "C" fn on_shutdown(_event_id: u32, _data: *const c_void, _userdata: *mut c_void) {
    crate::career_poll::shutdown();
    crate::command_hooks::uninstall();
    crate::apply_hooks::uninstall();
    hlog_info!("Shutdown: capture stopped, hooks removed");
}

pub fn subscribe_events() -> bool {
    let sdk = Sdk::get();
    if !sdk.has_capability(capability::EVENTS) {
        hlog_warn!("Host does not advertise the EVENTS capability");
        return false;
    }
    sdk.on(event::SHUTDOWN, on_shutdown, std::ptr::null_mut());
    sdk.on(event::FRAME, on_frame, std::ptr::null_mut());
    sdk.on(event::VIEW_CHANGE, on_view_change, std::ptr::null_mut());
    true
}
