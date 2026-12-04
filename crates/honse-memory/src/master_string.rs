use std::ffi::c_void;
use std::sync::OnceLock;

use crate::compat::Sdk;

use super::il2cpp::{call_obj_with_2i32, read_il2cpp_string, resolve_obj_method};

struct StringTable {
    obj: *mut c_void,
    get_text: *const c_void,
}
unsafe impl Send for StringTable {}
unsafe impl Sync for StringTable {}

static MASTER_DATA_KLASS: OnceLock<usize> = OnceLock::new();

pub(super) fn master_data_manager() -> Option<*mut c_void> {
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

fn string_table() -> Option<&'static StringTable> {
    static TABLE: OnceLock<Option<StringTable>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let mdm = master_data_manager()?;
            let sdk = Sdk::get();
            let klass = unsafe { *(mdm as *const *mut c_void) };
            let field = sdk.get_field_from_name(klass.cast(), "<masterString>k__BackingField")?;
            let mut obj: *mut c_void = std::ptr::null_mut();
            unsafe {
                sdk.get_field_value(mdm.cast(), field, &mut obj as *mut _ as *mut c_void);
            }
            if obj.is_null() {
                return None;
            }
            let get_text = unsafe { resolve_obj_method(obj, "GetText", 2)? };
            Some(StringTable { obj, get_text })
        })
        .as_ref()
}

pub(super) fn text(category: i32, index: i32) -> Option<String> {
    let table = string_table()?;
    let s = unsafe { call_obj_with_2i32(table.obj, table.get_text, category, index) };
    unsafe { read_il2cpp_string(s) }.filter(|t| !t.is_empty())
}
