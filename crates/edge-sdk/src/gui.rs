#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::{
    collections::HashMap,
    ffi::{c_void, CString},
};

use once_cell::sync::Lazy;
use parking_lot::Mutex;

use crate::{
    api::Api,
    ffi::{GuiMenuCallback, GuiMenuSectionCallback, GuiWindowCallback},
};

#[must_use]
pub unsafe fn ui_from_ptr<'a>(ui: *mut c_void) -> &'a mut egui::Ui {
    unsafe { &mut *(ui as *mut egui::Ui) }
}

type UiFn = Box<dyn FnMut(*mut c_void) + Send>;

struct WindowCallbacks {
    contents: UiFn,
    bottom: Option<UiFn>,
}

static WINDOW_REGISTRY: Lazy<Mutex<HashMap<i32, Box<WindowCallbacks>>>> = Lazy::new(|| Mutex::new(HashMap::new()));

struct MenuSectionUserdata {
    callback: Box<dyn FnMut(*mut c_void) + Send>,
}

#[must_use]
pub fn new_window_id() -> i32 {
    let Some(api) = Api::try_get() else {
        return -1;
    };
    let Some(f) = api.gui_new_window_id else {
        return -1;
    };
    unsafe { f() }
}

extern "C" fn window_contents_trampoline(ui: *mut c_void, userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }
    let cbs = unsafe { &mut *(userdata as *mut WindowCallbacks) };
    (cbs.contents)(ui);
}

extern "C" fn window_bottom_trampoline(ui: *mut c_void, userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }
    let cbs = unsafe { &mut *(userdata as *mut WindowCallbacks) };
    if let Some(ref mut bottom) = cbs.bottom {
        bottom(ui);
    }
}

pub fn show_window(
    id: i32,
    title: &str,
    mut contents: impl FnMut(&mut egui::Ui) + Send + 'static,
    bottom: Option<impl FnMut(&mut egui::Ui) + Send + 'static>,
) -> bool {
    let Some(api) = Api::try_get() else {
        return Default::default();
    };
    let Some(f) = api.gui_show_window else {
        return false;
    };
    let Ok(title_c) = CString::new(title) else {
        return false;
    };

    let contents_fn: UiFn = Box::new(move |ui_ptr| {
        if ui_ptr.is_null() {
            return;
        }
        let ui = unsafe { ui_from_ptr(ui_ptr) };
        contents(ui);
    });
    let bottom_fn: Option<UiFn> = bottom.map(|mut b| {
        let f: UiFn = Box::new(move |ui_ptr: *mut c_void| {
            if ui_ptr.is_null() {
                return;
            }
            let ui = unsafe { ui_from_ptr(ui_ptr) };
            b(ui);
        });
        f
    });
    let has_bottom = bottom_fn.is_some();

    let boxed = Box::new(WindowCallbacks {
        contents: contents_fn,
        bottom: bottom_fn,
    });
    let userdata = Box::into_raw(boxed) as *mut c_void;
    {
        let mut reg = WINDOW_REGISTRY.lock();
        let boxed = unsafe { Box::from_raw(userdata as *mut WindowCallbacks) };
        reg.insert(id, boxed);
    }

    let contents_cb: Option<GuiWindowCallback> = Some(window_contents_trampoline);
    let bottom_cb: Option<GuiWindowCallback> = if has_bottom {
        Some(window_bottom_trampoline)
    } else {
        None
    };

    unsafe { f(id, title_c.as_ptr(), contents_cb, bottom_cb, userdata) }
}

pub fn reshow_window(old_id: i32, new_id: i32, title: &str) -> bool {
    let Some(api) = Api::try_get() else {
        return Default::default();
    };
    let Some(f) = api.gui_show_window else {
        return false;
    };
    let Ok(title_c) = CString::new(title) else {
        return false;
    };

    let userdata = {
        let mut reg = WINDOW_REGISTRY.lock();
        let Some(boxed) = reg.remove(&old_id) else {
            return false;
        };
        let has_bottom = boxed.bottom.is_some();
        let userdata = Box::into_raw(boxed) as *mut c_void;
        let boxed = unsafe { Box::from_raw(userdata as *mut WindowCallbacks) };
        reg.insert(new_id, boxed);
        (userdata, has_bottom)
    };

    let contents_cb: Option<GuiWindowCallback> = Some(window_contents_trampoline);
    let bottom_cb: Option<GuiWindowCallback> = if userdata.1 {
        Some(window_bottom_trampoline)
    } else {
        None
    };

    unsafe { f(new_id, title_c.as_ptr(), contents_cb, bottom_cb, userdata.0) }
}

pub fn close_window(id: i32) {
    let Some(api) = Api::try_get() else {
        return Default::default();
    };
    if let Some(f) = api.gui_close_window {
        unsafe { f(id) };
    }
    let mut reg = WINDOW_REGISTRY.lock();
    let _ = reg.remove(&id);
}

struct MenuItemUserdata {
    on_click: Box<dyn FnMut() + Send>,
}

extern "C" fn menu_item_trampoline(userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }
    let data = unsafe { &mut *(userdata as *mut MenuItemUserdata) };
    (data.on_click)();
}

pub fn register_menu_item(label: &str, on_click: impl FnMut() + Send + 'static) -> bool {
    let Some(api) = Api::try_get() else {
        return Default::default();
    };
    let Some(f) = api.gui_register_menu_item else {
        return false;
    };
    let Ok(label_c) = CString::new(label) else {
        return false;
    };
    let data = Box::new(MenuItemUserdata {
        on_click: Box::new(on_click),
    });
    let userdata = Box::into_raw(data) as *mut c_void;
    unsafe {
        f(
            label_c.as_ptr(),
            Some(menu_item_trampoline as GuiMenuCallback),
            userdata,
        )
    }
}

extern "C" fn menu_section_trampoline(ui: *mut c_void, userdata: *mut c_void) {
    if userdata.is_null() {
        return;
    }
    let data = unsafe { &mut *(userdata as *mut MenuSectionUserdata) };
    (data.callback)(ui);
}

pub fn register_menu_section_raw(mut draw: impl FnMut(*mut c_void) + Send + 'static) -> bool {
    let Some(api) = Api::try_get() else {
        return Default::default();
    };
    let Some(f) = api.gui_register_menu_section else {
        return false;
    };
    let data = Box::new(MenuSectionUserdata {
        callback: Box::new(move |ui_ptr| {
            if ui_ptr.is_null() {
                return;
            }
            draw(ui_ptr);
        }),
    });
    let userdata = Box::into_raw(data) as *mut c_void;
    unsafe { f(Some(menu_section_trampoline as GuiMenuSectionCallback), userdata) }
}

pub fn register_menu_section(mut draw: impl FnMut(&mut egui::Ui) + Send + 'static) -> bool {
    let Some(api) = Api::try_get() else {
        return Default::default();
    };
    let Some(f) = api.gui_register_menu_section else {
        return false;
    };
    let data = Box::new(MenuSectionUserdata {
        callback: Box::new(move |ui_ptr| {
            if ui_ptr.is_null() {
                return;
            }
            let ui = unsafe { ui_from_ptr(ui_ptr) };
            draw(ui);
        }),
    });
    let userdata = Box::into_raw(data) as *mut c_void;
    unsafe { f(Some(menu_section_trampoline as GuiMenuSectionCallback), userdata) }
}

pub fn register_menu_section_with_icon(
    title: &str,
    icon_uri: Option<&str>,
    icon_bytes: &[u8],
    mut draw: impl FnMut(&mut egui::Ui) + Send + 'static,
) -> bool {
    let Some(api) = Api::try_get() else {
        return Default::default();
    };
    let Some(f) = api.gui_register_menu_section_with_icon else {
        return false;
    };
    let Ok(title_c) = CString::new(title) else {
        return false;
    };
    let uri_c = icon_uri.and_then(|u| CString::new(u).ok());
    let uri_ptr = uri_c.as_ref().map(|c| c.as_ptr()).unwrap_or(std::ptr::null());

    let data = Box::new(MenuSectionUserdata {
        callback: Box::new(move |ui_ptr| {
            if ui_ptr.is_null() {
                return;
            }
            let ui = unsafe { ui_from_ptr(ui_ptr) };
            draw(ui);
        }),
    });
    let userdata = Box::into_raw(data) as *mut c_void;
    unsafe {
        f(
            title_c.as_ptr(),
            uri_ptr,
            icon_bytes.as_ptr(),
            icon_bytes.len(),
            Some(menu_section_trampoline as GuiMenuSectionCallback),
            userdata,
        )
    }
}

pub mod ui {
    use std::ffi::{c_void, CString};

    use crate::api::Api;

    fn text_widget(
        ui: *mut c_void,
        text: &str,
        pick: impl FnOnce(&Api) -> Option<unsafe extern "C" fn(*mut c_void, *const std::ffi::c_char) -> bool>,
    ) -> bool {
        let Some(api) = Api::try_get() else {
            return false;
        };
        let Some(f) = pick(api) else {
            return false;
        };
        let Ok(text_c) = CString::new(text) else {
            return false;
        };
        unsafe { f(ui, text_c.as_ptr()) }
    }

    pub fn heading(ui: *mut c_void, text: &str) {
        let _ = text_widget(ui, text, |api| api.gui_ui_heading);
    }

    pub fn label(ui: *mut c_void, text: &str) {
        let _ = text_widget(ui, text, |api| api.gui_ui_label);
    }

    pub fn small(ui: *mut c_void, text: &str) {
        let _ = text_widget(ui, text, |api| api.gui_ui_small);
    }

    pub fn separator(ui: *mut c_void) {
        let Some(api) = Api::try_get() else {
            return;
        };
        let Some(f) = api.gui_ui_separator else {
            return;
        };
        let _ = unsafe { f(ui) };
    }

    #[must_use]
    pub fn button(ui: *mut c_void, text: &str) -> bool {
        text_widget(ui, text, |api| api.gui_ui_button)
    }

    #[must_use]
    pub fn small_button(ui: *mut c_void, text: &str) -> bool {
        text_widget(ui, text, |api| api.gui_ui_small_button)
    }

    pub fn checkbox(ui: *mut c_void, text: &str, value: bool) -> (bool, bool) {
        let Some(api) = Api::try_get() else {
            return (value, false);
        };
        let Some(f) = api.gui_ui_checkbox else {
            return (value, false);
        };
        let Ok(text_c) = CString::new(text) else {
            return (value, false);
        };
        let mut slot = value;
        unsafe { f(ui, text_c.as_ptr(), &raw mut slot) };
        (slot, slot != value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_trampoline_invokes_boxed_userdata_with_null_ui() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static HITS: AtomicU32 = AtomicU32::new(0);
        HITS.store(0, Ordering::SeqCst);
        let mut cbs = WindowCallbacks {
            contents: Box::new(|ui| {
                assert!(ui.is_null());
                HITS.fetch_add(1, Ordering::SeqCst);
            }),
            bottom: None,
        };
        let userdata = &mut cbs as *mut WindowCallbacks as *mut c_void;
        window_contents_trampoline(std::ptr::null_mut(), userdata);
        assert_eq!(HITS.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn window_registry_reclaims_on_close_without_api() {
        let boxed = Box::new(WindowCallbacks {
            contents: Box::new(|_| {}),
            bottom: None,
        });
        let id = 42_001;
        {
            let mut reg = WINDOW_REGISTRY.lock();
            reg.insert(id, boxed);
            assert!(reg.contains_key(&id));
        }
        {
            let mut reg = WINDOW_REGISTRY.lock();
            assert!(reg.remove(&id).is_some());
            assert!(!reg.contains_key(&id));
        }
    }
}
