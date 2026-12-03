//! The slice of the plugin's SDK shim the readers call.
//!
//! The readers were written against the honse-tracker plugin's `compat::Sdk`,
//! whose IL2CPP pointers are `c_void` aliases. This keeps that surface, so the
//! moved code reads the same, and only the IL2CPP methods the readers use are
//! here. Each delegates to `edge_sdk::Sdk`; the casts are between the aliases and
//! edge-sdk's opaque FFI structs, and the address does not change.

use std::ffi::c_void;

use edge_sdk::Sdk as EdgeSdk;

pub type Il2CppClass = c_void;
pub type Il2CppImage = c_void;
pub type Il2CppObject = c_void;
pub type MethodInfo = c_void;
pub type FieldInfo = c_void;

// ── Logging: forward to `log` (edge-sdk installs a log adapter). ──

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
macro_rules! hlog_trace {
    (target: $target:literal, $($arg:tt)*) => { ::log::trace!(target: $target, $($arg)*) };
    ($($arg:tt)*) => { ::log::trace!($($arg)*) };
}

/// Stateless façade over edge-sdk. Obtained via [`Sdk::get`].
#[derive(Clone, Copy)]
pub struct Sdk;

static SDK: Sdk = Sdk;

impl Sdk {
    #[must_use]
    pub fn get() -> &'static Sdk {
        &SDK
    }

    #[must_use]
    pub fn resolve_symbol(&self, name: &str) -> Option<*mut c_void> {
        EdgeSdk::get().resolve_symbol(name)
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
    pub fn get_field_from_name(&self, class: *mut Il2CppClass, name: &str) -> Option<*mut FieldInfo> {
        EdgeSdk::get().get_field_from_name(class.cast(), name).map(|p| p.cast())
    }

    /// Read a field value into `out_value`.
    ///
    /// # Safety
    /// `obj`, `field`, and `out_value` must be valid IL2CPP pointers with a size
    /// matching the field type.
    pub unsafe fn get_field_value(&self, obj: *mut Il2CppObject, field: *mut FieldInfo, out_value: *mut c_void) {
        // SAFETY: caller guarantees valid IL2CPP pointers; cast is address-preserving.
        unsafe { EdgeSdk::get().get_field_value(obj.cast(), field.cast(), out_value) };
    }

    #[must_use]
    pub fn get_singleton(&self, class: *mut Il2CppClass) -> Option<*mut Il2CppObject> {
        EdgeSdk::get().get_singleton(class.cast()).map(|p| p.cast())
    }
}
