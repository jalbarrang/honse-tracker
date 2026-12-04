use std::ffi::c_void;

pub type EventFn = extern "C" fn(event_id: u32, data: *const c_void, userdata: *mut c_void);

pub const FRAME: u32 = 1;
pub const SHUTDOWN: u32 = 3;
pub const VIEW_CHANGE: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ViewChangeEvent {
    pub view_id: i32,
}
