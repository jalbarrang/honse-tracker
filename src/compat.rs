use std::ffi::{c_char, c_void, CStr};

use edge_sdk::Sdk as EdgeSdk;

pub type Il2CppClass = c_void;
pub type Il2CppImage = c_void;
pub type Il2CppObject = c_void;
pub type MethodInfo = c_void;
pub type FieldInfo = c_void;

pub mod event {
    pub use honse_services::{FRAME, SHUTDOWN, VIEW_CHANGE};
    pub const CONFIG_RELOAD: u32 = 2;
    pub const CAREER_START: u32 = 5;
    pub const CAREER_END: u32 = 6;
    pub const TRAINING_COMMAND: u32 = 7;
    pub const SPLASH_SHOWN: u32 = 8;
}

pub mod capability {
    pub const GUI: u64 = 1 << 0;
    pub const OVERLAY: u64 = 1 << 1;
    pub const EVENTS: u64 = 1 << 2;
    pub const IL2CPP: u64 = 1 << 3;
    pub const DATA_PATHS: u64 = 1 << 4;
}

pub type PluginEventFn = honse_services::EventFn;

pub use honse_services::ViewChangeEvent;

#[allow(unused_macros)]
macro_rules! hlog_info {
    (target: $target:literal, $($arg:tt)*) => { ::log::info!(target: $target, $($arg)*) };
    ($($arg:tt)*) => { ::log::info!($($arg)*) };
}
macro_rules! hlog_warn {
    (target: $target:literal, $($arg:tt)*) => { ::log::warn!(target: $target, $($arg)*) };
    ($($arg:tt)*) => { ::log::warn!($($arg)*) };
}
macro_rules! hlog_error {
    (target: $target:literal, $($arg:tt)*) => { ::log::error!(target: $target, $($arg)*) };
    ($($arg:tt)*) => { ::log::error!($($arg)*) };
}
#[allow(unused_macros)]
macro_rules! hlog_debug {
    (target: $target:literal, $($arg:tt)*) => { ::log::debug!(target: $target, $($arg)*) };
    ($($arg:tt)*) => { ::log::debug!($($arg)*) };
}
#[allow(unused_macros)]
macro_rules! hlog_trace {
    (target: $target:literal, $($arg:tt)*) => { ::log::trace!(target: $target, $($arg)*) };
    ($($arg:tt)*) => { ::log::trace!($($arg)*) };
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub struct ApiVersion(i32);

impl ApiVersion {
    #[must_use]
    pub const fn new(v: i32) -> Self {
        Self(v)
    }
    #[must_use]
    pub const fn raw(self) -> i32 {
        self.0
    }
    #[must_use]
    pub const fn at_least(self, _min: i32) -> bool {
        true
    }
}

#[derive(Clone, Copy)]
pub struct Sdk;

static SDK: Sdk = Sdk;

impl Sdk {
    #[must_use]
    pub fn get() -> &'static Sdk {
        &SDK
    }
    #[must_use]
    pub fn try_get() -> Option<&'static Sdk> {
        Some(&SDK)
    }
    #[must_use]
    pub fn version(&self) -> ApiVersion {
        ApiVersion::new(3)
    }
    #[must_use]
    pub fn has_capability(&self, _cap: u64) -> bool {
        true
    }

    #[must_use]
    pub fn resolve_symbol(&self, name: &str) -> Option<*mut c_void> {
        EdgeSdk::get().resolve_symbol(name)
    }

    #[must_use]
    pub fn dlsym(&self, name: &str) -> Option<*mut c_void> {
        EdgeSdk::get().dlsym(name)
    }

    #[must_use]
    pub fn get_assembly_image(&self, assembly: &str) -> Option<*const Il2CppImage> {
        EdgeSdk::get().get_assembly_image(assembly).map(|p| p.cast())
    }

    #[must_use]
    pub fn get_class(&self, image: *const Il2CppImage, namespace: &str, class_name: &str) -> Option<*mut Il2CppClass> {
        EdgeSdk::get()
            .get_class(image.cast(), namespace, class_name)
            .map(|p| p.cast())
    }

    #[must_use]
    pub fn get_method(&self, class: *mut Il2CppClass, name: &str, args_count: i32) -> Option<*const MethodInfo> {
        EdgeSdk::get()
            .get_method(class.cast(), name, args_count)
            .map(|p| p.cast())
    }

    #[must_use]
    pub fn get_method_addr(&self, class: *mut Il2CppClass, name: &str, args_count: i32) -> Option<*mut c_void> {
        EdgeSdk::get().get_method_addr(class.cast(), name, args_count)
    }

    #[must_use]
    pub fn find_nested_class(&self, parent: *mut Il2CppClass, name: &str) -> Option<*mut Il2CppClass> {
        EdgeSdk::get().find_nested_class(parent.cast(), name).map(|p| p.cast())
    }

    #[must_use]
    pub fn get_field_from_name(&self, class: *mut Il2CppClass, name: &str) -> Option<*mut FieldInfo> {
        EdgeSdk::get().get_field_from_name(class.cast(), name).map(|p| p.cast())
    }

    pub unsafe fn get_field_value(&self, obj: *mut Il2CppObject, field: *mut FieldInfo, out_value: *mut c_void) {
        unsafe { EdgeSdk::get().get_field_value(obj.cast(), field.cast(), out_value) };
    }

    #[must_use]
    pub fn get_singleton(&self, class: *mut Il2CppClass) -> Option<*mut Il2CppObject> {
        EdgeSdk::get().get_singleton(class.cast()).map(|p| p.cast())
    }

    #[must_use]
    pub fn class_get_methods(&self, klass: *mut Il2CppClass, iter: *mut *mut c_void) -> *const MethodInfo {
        EdgeSdk::get().class_get_methods(klass.cast(), iter).cast()
    }

    pub fn schedule_on_main_thread(&self, callback: unsafe extern "C" fn()) -> bool {
        EdgeSdk::get().schedule_on_main_thread(callback)
    }

    pub fn free_il2cpp_string(&self, ptr: *mut c_char) {
        EdgeSdk::get().free_il2cpp_string(ptr);
    }

    #[must_use]
    pub fn hook(&self, orig_addr: *mut c_void, hook_addr: *mut c_void) -> Option<*mut c_void> {
        EdgeSdk::get().hook(orig_addr, hook_addr)
    }

    pub fn unhook(&self, hook_addr: *mut c_void) -> Option<*mut c_void> {
        EdgeSdk::get().unhook(hook_addr)
    }

    pub fn on(&self, event_id: u32, callback: PluginEventFn, userdata: *mut c_void) -> u64 {
        honse_services::on(event_id, callback, userdata)
    }

    pub fn off(&self, handle: u64) {
        honse_services::off(handle);
    }

    pub fn show_notification(&self, message: &str) -> bool {
        EdgeSdk::get().show_notification(message)
    }

    #[must_use]
    pub fn host_data_path(&self, rel: &str) -> Option<std::path::PathBuf> {
        EdgeSdk::get().data_path(rel)
    }

    #[must_use]
    pub fn gametora_data_dir(&self) -> Option<std::path::PathBuf> {
        honse_services::gametora_data_dir()
    }

    #[must_use]
    pub fn view_name(&self, view_id: i32) -> Option<&'static str> {
        honse_services::view_name(view_id)
    }
}

#[allow(dead_code)]
pub(crate) fn cstr_to_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().ok().map(ToOwned::to_owned)
}
