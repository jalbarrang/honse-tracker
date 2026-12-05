#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::{
    ffi::{c_char, c_void, CStr, CString},
    path::{Path, PathBuf},
    sync::Mutex,
};

use once_cell::sync::OnceCell;

use crate::{
    api::Api,
    ffi::{
        FieldInfo, GuiMenuSectionCallback, Il2CppClass, Il2CppImage, Il2CppObject, Il2CppThread, Interceptor,
        MethodInfo,
    },
};

pub const EDGE_API_VERSION: i32 = 3;

#[derive(Clone, Copy)]
pub struct Sdk;

struct CachedInterceptor(*const Interceptor);
unsafe impl Send for CachedInterceptor {}
unsafe impl Sync for CachedInterceptor {}

static INTERCEPTOR: OnceCell<CachedInterceptor> = OnceCell::new();
static INTERCEPTOR_LOCK: Mutex<()> = Mutex::new(());

impl Sdk {
    #[must_use]
    pub fn get() -> &'static Sdk {
        let _ = Api::get();
        &Sdk
    }

    #[must_use]
    pub fn try_get() -> Option<&'static Sdk> {
        Api::try_get().map(|_| &Sdk)
    }

    #[must_use]
    pub fn version(&self) -> i32 {
        EDGE_API_VERSION
    }

    #[must_use]
    pub fn resolve_symbol(&self, name: &str) -> Option<*mut c_void> {
        let api = Api::get();
        let f = api.il2cpp_resolve_symbol?;
        let c_name = CString::new(name).ok()?;
        let ptr = unsafe { f(c_name.as_ptr()) };
        (!ptr.is_null()).then_some(ptr)
    }

    #[must_use]
    pub fn dlsym(&self, name: &str) -> Option<*mut c_void> {
        self.resolve_symbol(name)
    }

    #[must_use]
    pub fn get_assembly_image(&self, assembly: &str) -> Option<*const Il2CppImage> {
        let api = Api::get();
        let f = api.il2cpp_get_assembly_image?;
        let c_name = CString::new(assembly).ok()?;
        let ptr = unsafe { f(c_name.as_ptr()) };
        (!ptr.is_null()).then_some(ptr)
    }

    #[must_use]
    pub fn get_class(&self, image: *const Il2CppImage, namespace: &str, class_name: &str) -> Option<*mut Il2CppClass> {
        let api = Api::get();
        let f = api.il2cpp_get_class?;
        let ns = CString::new(namespace).ok()?;
        let cls = CString::new(class_name).ok()?;
        let ptr = unsafe { f(image, ns.as_ptr(), cls.as_ptr()) };
        (!ptr.is_null()).then_some(ptr)
    }

    #[must_use]
    pub fn get_method(&self, class: *mut Il2CppClass, name: &str, args_count: i32) -> Option<*const MethodInfo> {
        let api = Api::get();
        let f = api.il2cpp_get_method?;
        let c_name = CString::new(name).ok()?;
        let ptr = unsafe { f(class, c_name.as_ptr(), args_count) };
        (!ptr.is_null()).then_some(ptr)
    }

    #[must_use]
    pub fn get_method_addr(&self, class: *mut Il2CppClass, name: &str, args_count: i32) -> Option<*mut c_void> {
        let api = Api::get();
        let f = api.il2cpp_get_method_addr?;
        let c_name = CString::new(name).ok()?;
        let ptr = unsafe { f(class, c_name.as_ptr(), args_count) };
        (!ptr.is_null()).then_some(ptr)
    }

    #[must_use]
    pub fn find_nested_class(&self, parent: *mut Il2CppClass, name: &str) -> Option<*mut Il2CppClass> {
        let api = Api::get();
        let f = api.il2cpp_find_nested_class?;
        let c_name = CString::new(name).ok()?;
        let ptr = unsafe { f(parent, c_name.as_ptr()) };
        (!ptr.is_null()).then_some(ptr)
    }

    #[must_use]
    pub fn get_field_from_name(&self, class: *mut Il2CppClass, name: &str) -> Option<*mut FieldInfo> {
        let api = Api::get();
        let f = api.il2cpp_get_field_from_name?;
        let c_name = CString::new(name).ok()?;
        let ptr = unsafe { f(class, c_name.as_ptr()) };
        (!ptr.is_null()).then_some(ptr)
    }

    pub unsafe fn get_field_value(&self, obj: *mut Il2CppObject, field: *mut FieldInfo, out_value: *mut c_void) {
        let api = Api::get();
        let Some(f) = api.il2cpp_get_field_value else {
            return;
        };
        unsafe { f(obj, field, out_value) };
    }

    #[must_use]
    pub fn get_singleton(&self, class: *mut Il2CppClass) -> Option<*mut Il2CppObject> {
        let api = Api::get();
        let f = api.il2cpp_get_singleton_like_instance?;
        let ptr = unsafe { f(class) };
        (!ptr.is_null()).then_some(ptr)
    }

    #[must_use]
    pub fn object_new(&self, class: *const Il2CppClass) -> Option<*mut Il2CppObject> {
        let api = Api::get();
        let f = api.il2cpp_object_new?;
        let ptr = unsafe { f(class) };
        (!ptr.is_null()).then_some(ptr)
    }

    #[must_use]
    pub fn class_get_methods(&self, klass: *mut Il2CppClass, iter: *mut *mut c_void) -> *const MethodInfo {
        let api = Api::get();
        let Some(f) = api.il2cpp_class_get_methods else {
            return std::ptr::null();
        };
        unsafe { f(klass, iter) }
    }

    pub fn schedule_on_main_thread(&self, callback: unsafe extern "C" fn()) -> bool {
        let api = Api::get();
        let Some(get_main) = api.il2cpp_get_main_thread else {
            return false;
        };
        let Some(schedule) = api.il2cpp_schedule_on_thread else {
            return false;
        };
        let thread: *mut Il2CppThread = unsafe { get_main() };
        if thread.is_null() {
            return false;
        }
        unsafe { schedule(thread, callback) };
        true
    }

    pub fn free_il2cpp_string(&self, ptr: *mut c_char) {
        if ptr.is_null() {
            return;
        }
        if let Some(free_fn) = self.resolve_symbol("il2cpp_free") {
            type Il2CppFree = unsafe extern "C" fn(*mut c_void);
            let free: Il2CppFree = unsafe { std::mem::transmute_copy(&free_fn) };
            unsafe { free(ptr.cast()) };
        }
    }

    fn interceptor(&self) -> Option<*const Interceptor> {
        if let Some(CachedInterceptor(p)) = INTERCEPTOR.get() {
            return Some(*p);
        }
        let _guard = INTERCEPTOR_LOCK.lock().ok()?;
        if let Some(CachedInterceptor(p)) = INTERCEPTOR.get() {
            return Some(*p);
        }
        let api = Api::get();
        let instance = api.hachimi_instance?;
        let get_interceptor = api.hachimi_get_interceptor?;
        let hachimi = unsafe { instance() };
        if hachimi.is_null() {
            return None;
        }
        let interceptor = unsafe { get_interceptor(hachimi) };
        if interceptor.is_null() {
            return None;
        }
        let _ = INTERCEPTOR.set(CachedInterceptor(interceptor));
        Some(interceptor)
    }

    #[must_use]
    pub fn hook(&self, orig_addr: *mut c_void, hook_addr: *mut c_void) -> Option<*mut c_void> {
        let api = Api::get();
        let f = api.interceptor_hook?;
        let interceptor = self.interceptor()?;
        let ptr = unsafe { f(interceptor, orig_addr, hook_addr) };
        (!ptr.is_null()).then_some(ptr)
    }

    pub fn unhook(&self, hook_addr: *mut c_void) -> Option<*mut c_void> {
        let api = Api::get();
        let f = api.interceptor_unhook?;
        let interceptor = self.interceptor()?;
        let ptr = unsafe { f(interceptor, hook_addr) };
        (!ptr.is_null()).then_some(ptr)
    }

    pub fn register_menu_section(&self, callback: GuiMenuSectionCallback, userdata: *mut c_void) -> u64 {
        let api = Api::get();
        let Some(f) = api.gui_register_menu_section else {
            return 0;
        };
        let ok = unsafe { f(Some(callback), userdata) };
        u64::from(ok)
    }

    pub fn register_menu_section_with_icon(
        &self,
        title: &str,
        icon_uri: Option<&str>,
        icon_bytes: &[u8],
        callback: GuiMenuSectionCallback,
        userdata: *mut c_void,
    ) -> u64 {
        let api = Api::get();
        let Some(f) = api.gui_register_menu_section_with_icon else {
            return 0;
        };
        let Ok(title_c) = CString::new(title) else {
            return 0;
        };
        let uri_c = icon_uri.and_then(|u| CString::new(u).ok());
        let uri_ptr = uri_c.as_ref().map(|c| c.as_ptr()).unwrap_or(std::ptr::null());
        let ok = unsafe {
            f(
                title_c.as_ptr(),
                uri_ptr,
                icon_bytes.as_ptr(),
                icon_bytes.len(),
                Some(callback),
                userdata,
            )
        };
        u64::from(ok)
    }

    pub fn show_notification(&self, message: &str) -> bool {
        let api = Api::get();
        let Some(f) = api.gui_show_notification else {
            return false;
        };
        let Ok(msg) = CString::new(message) else {
            return false;
        };
        unsafe { f(msg.as_ptr()) }
    }

    pub fn register_present_callback(&self, callback: crate::ffi::PresentCallback, userdata: *mut c_void) -> bool {
        let api = Api::get();
        let Some(f) = api.hachimi_register_present_callback else {
            return false;
        };
        unsafe { f(Some(callback), userdata) }
    }

    pub fn register_on_game_initialized(
        &self,
        callback: crate::ffi::GameInitializedCallback,
        userdata: *mut c_void,
    ) -> bool {
        let api = Api::get();
        let Some(f) = api.hachimi_register_on_game_initialized else {
            return false;
        };
        unsafe { f(Some(callback), userdata) }
    }

    #[must_use]
    pub fn base_dir(&self) -> Option<PathBuf> {
        let api = Api::get();
        let f = api.hachimi_get_base_dir?;
        let ptr = unsafe { f() };
        if ptr.is_null() {
            return None;
        }
        let s = unsafe { CStr::from_ptr(ptr) }.to_str().ok()?;
        Some(PathBuf::from(s))
    }

    #[must_use]
    pub fn data_path(&self, rel: &str) -> Option<PathBuf> {
        let p = Path::new(rel);
        if p.has_root() || rel.split(['/', '\\']).any(|c| c == "..") {
            return None;
        }
        let api = Api::get();
        let f = api.hachimi_get_data_path?;
        let ptr = unsafe { f() };
        if ptr.is_null() {
            return None;
        }
        let root = unsafe { CStr::from_ptr(ptr) }.to_str().ok()?;
        Some(Path::new(root).join(rel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn try_get_is_none_before_init() {
        assert!(Sdk::try_get().is_none());
    }
}
