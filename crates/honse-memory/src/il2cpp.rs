use std::ffi::c_void;
use std::sync::OnceLock;

use crate::compat::Sdk;

#[inline]
pub(super) unsafe fn method_ptr(method_info: *const c_void) -> usize {
    unsafe { *(method_info as *const usize) }
}

#[inline]
pub(super) unsafe fn call_obj(this: *mut c_void, mi: *const c_void) -> *mut c_void {
    let fp: extern "C" fn(*mut c_void, *const c_void) -> *mut c_void = unsafe { std::mem::transmute(method_ptr(mi)) };
    fp(this, mi)
}

#[inline]
pub(super) unsafe fn call_i32(this: *mut c_void, mi: *const c_void) -> i32 {
    let fp: extern "C" fn(*mut c_void, *const c_void) -> i32 = unsafe { std::mem::transmute(method_ptr(mi)) };
    fp(this, mi)
}

#[inline]
pub(super) unsafe fn call_i64(this: *mut c_void, mi: *const c_void) -> i64 {
    let fp: extern "C" fn(*mut c_void, *const c_void) -> i64 = unsafe { std::mem::transmute(method_ptr(mi)) };
    fp(this, mi)
}

#[inline]
pub(super) unsafe fn call_bool(this: *mut c_void, mi: *const c_void) -> bool {
    let fp: extern "C" fn(*mut c_void, *const c_void) -> u8 = unsafe { std::mem::transmute(method_ptr(mi)) };
    fp(this, mi) != 0
}

#[inline]
pub(super) unsafe fn call_bool_with_i32(this: *mut c_void, mi: *const c_void, arg: i32) -> bool {
    let fp: extern "C" fn(*mut c_void, i32, *const c_void) -> u8 = unsafe { std::mem::transmute(method_ptr(mi)) };
    fp(this, arg, mi) != 0
}

#[inline]
pub(super) unsafe fn call_i32_with_i32(this: *mut c_void, mi: *const c_void, arg: i32) -> i32 {
    let fp: extern "C" fn(*mut c_void, i32, *const c_void) -> i32 = unsafe { std::mem::transmute(method_ptr(mi)) };
    fp(this, arg, mi)
}

#[inline]
pub(super) unsafe fn call_obj_with_i32(this: *mut c_void, mi: *const c_void, arg: i32) -> *mut c_void {
    let fp: extern "C" fn(*mut c_void, i32, *const c_void) -> *mut c_void =
        unsafe { std::mem::transmute(method_ptr(mi)) };
    fp(this, arg, mi)
}

#[inline]
pub(super) unsafe fn call_obj_with_2i32(this: *mut c_void, mi: *const c_void, a: i32, b: i32) -> *mut c_void {
    let fp: extern "C" fn(*mut c_void, i32, i32, *const c_void) -> *mut c_void =
        unsafe { std::mem::transmute(method_ptr(mi)) };
    fp(this, a, b, mi)
}

#[inline]
pub(super) unsafe fn call_static_obj_with_2i32(mi: *const c_void, a: i32, b: i32) -> *mut c_void {
    let fp: extern "C" fn(i32, i32, *const c_void) -> *mut c_void = unsafe { std::mem::transmute(method_ptr(mi)) };
    fp(a, b, mi)
}

pub(super) unsafe fn read_il2cpp_string(str_obj: *mut c_void) -> Option<String> {
    unsafe {
        if str_obj.is_null() {
            return None;
        }
        let len = *(str_obj.byte_add(0x10) as *const i32);
        if len <= 0 || len > 4096 {
            return None;
        }
        let chars = str_obj.byte_add(0x14) as *const u16;
        let slice = std::slice::from_raw_parts(chars, len as usize);
        String::from_utf16(slice).ok()
    }
}

const OBSCURED_BUF: usize = 64;

fn value_size_api() -> Option<&'static (
    unsafe extern "C" fn(*const c_void) -> *mut c_void,
    unsafe extern "C" fn(*mut c_void, *mut u32) -> i32,
)> {
    #[allow(clippy::type_complexity)]
    static API: OnceLock<
        Option<(
            unsafe extern "C" fn(*const c_void) -> *mut c_void,
            unsafe extern "C" fn(*mut c_void, *mut u32) -> i32,
        )>,
    > = OnceLock::new();
    API.get_or_init(|| {
        let sdk = Sdk::get();
        let api = unsafe {
            Some((
                std::mem::transmute(sdk.resolve_symbol("il2cpp_class_from_il2cpp_type")?),
                std::mem::transmute(sdk.resolve_symbol("il2cpp_class_value_size")?),
            ))
        };
        hlog_info!(
            "obscured size guard: {}",
            if api.is_some() {
                "active"
            } else {
                "unavailable, trusting documented layouts"
            }
        );
        api
    })
    .as_ref()
}

unsafe fn value_fits_buffer(field: *mut c_void) -> bool {
    let Some((class_from_type, class_value_size)) = value_size_api() else {
        return true;
    };
    let ftype = unsafe { *(field as *const *const c_void).add(1) };
    if ftype.is_null() {
        return true;
    }
    let klass = unsafe { class_from_type(ftype) };
    if klass.is_null() {
        return true;
    }
    let mut align: u32 = 0;
    let size = unsafe { class_value_size(klass, &raw mut align) };
    if size <= OBSCURED_BUF as i32 {
        return true;
    }
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        hlog_error!("obscured read skipped: field wants {size} bytes, buffer is {OBSCURED_BUF}");
    }
    false
}

pub(super) unsafe fn read_obscured_int_field(obj: *mut c_void, field: *mut c_void) -> i32 {
    if !unsafe { value_fits_buffer(field) } {
        return 0;
    }
    let mut buf = [0u8; OBSCURED_BUF];
    unsafe {
        Sdk::get().get_field_value(obj.cast(), field.cast(), buf.as_mut_ptr() as *mut c_void);
    }
    let key = i32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let hidden = i32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
    hidden ^ key
}

pub(super) unsafe fn resolve_obj_method(obj: *mut c_void, name: &str, args: i32) -> Option<*const c_void> {
    if obj.is_null() {
        return None;
    }
    let klass = unsafe { *(obj as *const *mut c_void) };
    Sdk::get().get_method(klass.cast(), name, args).map(|m| m.cast())
}

pub(super) unsafe fn dict_try_get_obj(dict: *mut c_void, mi: *const c_void, key: i32) -> *mut c_void {
    let mut out = [std::ptr::null_mut::<c_void>(); 4];
    let fp: extern "C" fn(*mut c_void, i32, *mut c_void, *const c_void) -> u8 =
        unsafe { std::mem::transmute(method_ptr(mi)) };
    let ok = fp(dict, key, out.as_mut_ptr() as *mut c_void, mi);
    if ok != 0 {
        out[0]
    } else {
        std::ptr::null_mut()
    }
}

pub unsafe fn read_list_field(obj: *mut c_void, field_name: &str) -> Option<(*mut c_void, i32, *const c_void)> {
    let sdk = Sdk::get();
    let field = unsafe { field_by_name(obj, &[field_name]) }?;

    let mut list_ptr: *mut c_void = std::ptr::null_mut();
    unsafe {
        sdk.get_field_value(obj.cast(), field.cast(), &mut list_ptr as *mut _ as *mut c_void);
    }
    if list_ptr.is_null() {
        return None;
    }

    let list_klass = unsafe { *(list_ptr as *const *mut c_void) };
    let m_count = sdk.get_method(list_klass.cast(), "get_Count", 0)?;
    let m_item = sdk.get_method(list_klass.cast(), "get_Item", 1)?;

    let count = unsafe { call_i32(list_ptr, m_count.cast()) };
    Some((list_ptr, count, m_item.cast()))
}

pub(super) unsafe fn read_list_items(obj: *mut c_void, names: &[&str]) -> Vec<*mut c_void> {
    let list = unsafe { read_ref_field(obj, names) };
    unsafe { read_list_elements(list) }
}

pub(super) unsafe fn read_list_elements(list: *mut c_void) -> Vec<*mut c_void> {
    if list.is_null() {
        return Vec::new();
    }
    let items = unsafe { read_ref_field(list, &["items"]) };
    let size = unsafe { read_i32_field_any(list, &["size"]) };
    let Some((base, capacity)) = (unsafe { read_obj_array(items) }) else {
        return Vec::new();
    };
    let len = usize::try_from(size).unwrap_or(0).min(capacity);
    (0..len)
        .map(|i| unsafe { *base.add(i) })
        .filter(|item| !item.is_null())
        .collect()
}

pub(super) unsafe fn read_obj_array(array: *mut c_void) -> Option<(*const *mut c_void, usize)> {
    if array.is_null() {
        return None;
    }
    let len = unsafe { *(array.byte_add(0x18) as *const usize) };
    if len > 4096 {
        return None;
    }
    let base = unsafe { array.byte_add(0x20) as *const *mut c_void };
    Some((base, len))
}

pub(super) unsafe fn read_obscured_int_array(array: *mut c_void) -> Vec<i32> {
    if array.is_null() {
        return Vec::new();
    }
    let len = unsafe { *(array.byte_add(0x18) as *const usize) };
    if len > 4096 {
        return Vec::new();
    }
    let Some(stride) = (unsafe { array_element_size(array) }) else {
        return Vec::new();
    };
    let base = unsafe { array.byte_add(0x20) as *const u8 };
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let key = unsafe { *(base.add(i * stride) as *const i32) };
        let hidden = unsafe { *(base.add(i * stride + 4) as *const i32) };
        out.push(hidden ^ key);
    }
    out
}

unsafe fn array_element_size(array: *mut c_void) -> Option<usize> {
    let element_size_fn = array_metadata_fns().1?;
    let element_class = unsafe { array_element_class(array) }?;
    let element_size: unsafe extern "C" fn(*mut c_void) -> i32 = unsafe { std::mem::transmute(element_size_fn) };
    let size = unsafe { element_size(element_class) };
    let stride = usize::try_from(size).ok().filter(|&s| s >= 8);
    static REPORTED: std::sync::Once = std::sync::Once::new();
    REPORTED.call_once(|| {
        hlog_info!("il2cpp array element size reported as {size} (using {stride:?})");
    });
    stride
}

static ARRAY_METADATA_FNS: OnceLock<(Option<usize>, Option<usize>)> = OnceLock::new();

fn array_metadata_fns() -> (Option<usize>, Option<usize>) {
    *ARRAY_METADATA_FNS.get_or_init(|| {
        let sdk = Sdk::get();
        let fns = (
            sdk.resolve_symbol("il2cpp_class_get_element_class"),
            sdk.resolve_symbol("il2cpp_class_array_element_size"),
        );
        if fns.0.is_none() || fns.1.is_none() {
            hlog_error!("il2cpp array metadata exports unavailable; typed arrays cannot be read");
        }
        (fns.0.map(|p| p as usize), fns.1.map(|p| p as usize))
    })
}

pub(super) unsafe fn array_element_class(array: *mut c_void) -> Option<*mut c_void> {
    let element_class_fn = array_metadata_fns().0?;
    let array_class = unsafe { *(array as *const *mut c_void) };
    if array_class.is_null() {
        return None;
    }
    let get_element_class: unsafe extern "C" fn(*mut c_void) -> *mut c_void =
        unsafe { std::mem::transmute(element_class_fn) };
    let element = unsafe { get_element_class(array_class) };
    (!element.is_null()).then_some(element)
}

pub(super) unsafe fn read_i32_field(obj: *mut c_void, field_name: &str) -> i32 {
    if obj.is_null() {
        return 0;
    }
    let sdk = Sdk::get();
    let klass = unsafe { *(obj as *const *mut c_void) };
    let Some(field) = sdk.get_field_from_name(klass.cast(), field_name) else {
        return 0;
    };
    let mut val: i32 = 0;
    unsafe {
        sdk.get_field_value(obj.cast(), field, &mut val as *mut _ as *mut c_void);
    }
    val
}

fn field_name_variants(name: &str) -> [String; 4] {
    let base = name.strip_prefix('_').unwrap_or(name);
    let mut capitalized = String::with_capacity(base.len());
    let mut chars = base.chars();
    if let Some(first) = chars.next() {
        capitalized.extend(first.to_uppercase());
        capitalized.push_str(chars.as_str());
    }
    [
        name.to_string(),
        format!("_{base}"),
        format!("<{capitalized}>k__BackingField"),
        capitalized,
    ]
}

unsafe fn field_by_name(obj: *mut c_void, names: &[&str]) -> Option<*mut c_void> {
    if obj.is_null() {
        return None;
    }
    let klass = unsafe { *(obj as *const *mut c_void) };
    let sdk = Sdk::get();
    names
        .iter()
        .flat_map(|name| field_name_variants(name))
        .find_map(|name| sdk.get_field_from_name(klass.cast(), &name))
        .map(|f| f.cast())
}

pub(super) unsafe fn read_ref_field(obj: *mut c_void, names: &[&str]) -> *mut c_void {
    let Some(field) = (unsafe { field_by_name(obj, names) }) else {
        return std::ptr::null_mut();
    };
    let mut out = [0u8; OBSCURED_BUF];
    unsafe {
        Sdk::get().get_field_value(obj.cast(), field.cast(), out.as_mut_ptr().cast());
    }
    unsafe { out.as_ptr().cast::<*mut c_void>().read_unaligned() }
}

pub(super) unsafe fn read_i32_field_any(obj: *mut c_void, names: &[&str]) -> i32 {
    let Some(field) = (unsafe { field_by_name(obj, names) }) else {
        return 0;
    };
    let mut val: i32 = 0;
    unsafe {
        Sdk::get().get_field_value(obj.cast(), field.cast(), (&raw mut val).cast());
    }
    val
}

pub(super) unsafe fn read_obscured_int(obj: *mut c_void, name: &str) -> i32 {
    let Some(field) = (unsafe { field_by_name(obj, &[name]) }) else {
        return 0;
    };
    unsafe { read_obscured_int_field(obj, field) }
}

pub(super) unsafe fn read_obscured_long(obj: *mut c_void, name: &str) -> i64 {
    let Some(field) = (unsafe { field_by_name(obj, &[name]) }) else {
        return 0;
    };
    if !unsafe { value_fits_buffer(field) } {
        return 0;
    }
    let mut buf = [0u8; OBSCURED_BUF];
    unsafe {
        Sdk::get().get_field_value(obj.cast(), field.cast(), buf.as_mut_ptr().cast());
    }
    let key = i64::from_le_bytes(buf[0..8].try_into().unwrap_or_default());
    let hidden = i64::from_le_bytes(buf[8..16].try_into().unwrap_or_default());
    hidden ^ key
}

pub const OBSCURED_FALSE: i32 = 0xB5;

pub(super) unsafe fn read_obscured_bool(obj: *mut c_void, name: &str) -> bool {
    let Some(field) = (unsafe { field_by_name(obj, &[name]) }) else {
        return false;
    };
    if !unsafe { value_fits_buffer(field) } {
        return false;
    }
    let mut buf = [0u8; OBSCURED_BUF];
    unsafe {
        Sdk::get().get_field_value(obj.cast(), field.cast(), buf.as_mut_ptr().cast());
    }
    let key = i32::from(buf[0]);
    let hidden = i32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
    (hidden ^ key) != OBSCURED_FALSE
}

pub(super) unsafe fn read_obscured_string(obj: *mut c_void, name: &str) -> String {
    let wrapper = unsafe { read_ref_field(obj, &[name]) };
    if wrapper.is_null() {
        return String::new();
    }
    let key = unsafe { read_ref_field(wrapper, &["currentCryptoKey"]) };
    let hidden = unsafe { read_ref_field(wrapper, &["hiddenValue"]) };
    let Some(key) = (unsafe { read_il2cpp_string(key) }) else {
        return String::new();
    };
    let bytes = unsafe { read_byte_array(hidden) };
    decode_obscured_string(&key, &bytes)
}

pub(super) fn decode_obscured_string(key: &str, hidden: &[u8]) -> String {
    let key: Vec<u16> = key.encode_utf16().collect();
    if key.is_empty() || hidden.len() < 2 {
        return String::new();
    }
    let decoded: Vec<u16> = hidden
        .chunks_exact(2)
        .enumerate()
        .map(|(i, pair)| u16::from_le_bytes([pair[0], pair[1]]) ^ key[i % key.len()])
        .collect();
    String::from_utf16_lossy(&decoded).trim_end_matches('\u{0}').to_owned()
}

pub(super) unsafe fn read_byte_array(array: *mut c_void) -> Vec<u8> {
    if array.is_null() {
        return Vec::new();
    }
    let len = unsafe { *(array.byte_add(0x18) as *const usize) };
    if len > (1 << 20) {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(array.byte_add(0x20) as *const u8, len) }.to_vec()
}

pub(super) unsafe fn dict_values(dict: *mut c_void) -> Vec<*mut c_void> {
    if dict.is_null() {
        return Vec::new();
    }
    let entries = unsafe { read_ref_field(dict, &["entries", "_entries"]) };
    if entries.is_null() {
        return Vec::new();
    }
    let count = unsafe { read_i32_field_any(dict, &["count", "_count"]) };

    let Some((stride, element)) = (unsafe { array_layout(entries) }) else {
        return Vec::new();
    };
    let sdk = Sdk::get();
    let (Some(hash_at), Some(value_at)) = (
        field_offset(sdk.get_field_from_name(element.cast(), "hashCode")),
        field_offset(sdk.get_field_from_name(element.cast(), "value")),
    ) else {
        hlog_warn!(target: "training-tracker", "dict_values: Entry has no hashCode/value field");
        return Vec::new();
    };

    let capacity = unsafe { *(entries.byte_add(0x18) as *const usize) };
    let used = usize::try_from(count).unwrap_or(0).min(capacity);
    let base = unsafe { entries.byte_add(0x20) as *const u8 };

    let mut out = Vec::with_capacity(used);
    for i in 0..used {
        let (hash, value) = unsafe {
            let slot = base.add(i * stride);
            (
                *(slot.add(hash_at) as *const i32),
                *(slot.add(value_at) as *const *mut c_void),
            )
        };
        if hash > 0 && !value.is_null() {
            out.push(value);
        }
    }
    out
}

pub(super) unsafe fn array_layout(array: *mut c_void) -> Option<(usize, *mut c_void)> {
    let stride = unsafe { array_element_size(array) }?;
    let element = unsafe { array_element_class(array) }?;
    Some((stride, element))
}

fn field_offset(field: Option<*mut crate::compat::FieldInfo>) -> Option<usize> {
    const OBJECT_HEADER: i32 = 0x10;
    let field = field?;
    let get_offset =
        (*FIELD_OFFSET_FN.get_or_init(|| Sdk::get().resolve_symbol("il2cpp_field_get_offset").map(|p| p as usize)))?;
    let f: unsafe extern "C" fn(*mut c_void) -> i32 = unsafe { std::mem::transmute(get_offset) };
    let offset = unsafe { f(field.cast()) };
    (offset >= OBJECT_HEADER).then(|| (offset - OBJECT_HEADER) as usize)
}

static FIELD_OFFSET_FN: OnceLock<Option<usize>> = OnceLock::new();

#[cfg(test)]
mod tests {
    use super::{decode_obscured_string, field_name_variants};

    fn encrypt(plain: &str, key: &str) -> Vec<u8> {
        let key: Vec<u16> = key.encode_utf16().collect();
        plain
            .encode_utf16()
            .enumerate()
            .flat_map(|(i, unit)| (unit ^ key[i % key.len()]).to_le_bytes())
            .collect()
    }

    #[test]
    fn an_obscured_string_round_trips() {
        let plain = "2026-03-14 23:42:18";
        let key = "k3y";
        assert_eq!(decode_obscured_string(key, &encrypt(plain, key)), plain);
    }

    #[test]
    fn a_trailing_terminator_is_dropped() {
        let key = "abc";
        assert_eq!(decode_obscured_string(key, &encrypt("hi\u{0}\u{0}", key)), "hi");
    }

    #[test]
    fn nothing_readable_decodes_to_nothing() {
        assert_eq!(decode_obscured_string("", &[1, 2]), "");
        assert_eq!(decode_obscured_string("key", &[]), "");
    }

    #[test]
    fn one_logical_name_covers_the_four_ways_csharp_spells_a_field() {
        assert!(field_name_variants("viewerId").contains(&"_viewerId".to_string()));
        assert!(field_name_variants("scenarioId").contains(&"<ScenarioId>k__BackingField".to_string()));
        assert!(field_name_variants("type").contains(&"Type".to_string()));
        assert_eq!(field_name_variants("_dataDic")[0], "_dataDic");
        assert!(field_name_variants("_skillTipsList").contains(&"<SkillTipsList>k__BackingField".to_string()));
    }
}
