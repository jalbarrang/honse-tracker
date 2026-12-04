use std::collections::HashSet;
use std::ffi::{c_char, c_void, CStr};
use std::sync::OnceLock;

use honse_career_meta::Unreadable;
use honse_memory::OBSCURED_FALSE;
use serde_json::{Map, Number, Value};

use crate::compat::Sdk;

const MAX_DEPTH: usize = 24;
const MAX_ARRAY: usize = 4096;

const FIELD_STATIC: i32 = 0x0010;
const FIELD_LITERAL: i32 = 0x0040;

const OBJECT_HEADER: i32 = 0x10;

struct Api {
    class_get_fields: unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> *mut c_void,
    class_get_name: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    class_from_type: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    class_is_enum: unsafe extern "C" fn(*mut c_void) -> bool,
    class_is_valuetype: unsafe extern "C" fn(*mut c_void) -> bool,
    class_get_element_class: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    class_value_size: unsafe extern "C" fn(*mut c_void, *mut u32) -> i32,
    field_get_name: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    field_get_offset: unsafe extern "C" fn(*mut c_void) -> i32,
    field_get_flags: unsafe extern "C" fn(*mut c_void) -> i32,
    field_get_type: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    field_static_get_value: unsafe extern "C" fn(*mut c_void, *mut c_void),
    type_get_type: unsafe extern "C" fn(*mut c_void) -> i32,
    object_get_class: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    array_length: unsafe extern "C" fn(*mut c_void) -> u32,
}

unsafe impl Send for Api {}
unsafe impl Sync for Api {}

static API: OnceLock<Option<Api>> = OnceLock::new();

fn api() -> Option<&'static Api> {
    API.get_or_init(|| {
        let sdk = Sdk::get();
        unsafe {
            Some(Api {
                class_get_fields: std::mem::transmute(sdk.resolve_symbol("il2cpp_class_get_fields")?),
                class_get_name: std::mem::transmute(sdk.resolve_symbol("il2cpp_class_get_name")?),
                class_from_type: std::mem::transmute(sdk.resolve_symbol("il2cpp_class_from_il2cpp_type")?),
                class_is_enum: std::mem::transmute(sdk.resolve_symbol("il2cpp_class_is_enum")?),
                class_is_valuetype: std::mem::transmute(sdk.resolve_symbol("il2cpp_class_is_valuetype")?),
                class_get_element_class: std::mem::transmute(sdk.resolve_symbol("il2cpp_class_get_element_class")?),
                class_value_size: std::mem::transmute(sdk.resolve_symbol("il2cpp_class_value_size")?),
                field_get_name: std::mem::transmute(sdk.resolve_symbol("il2cpp_field_get_name")?),
                field_get_offset: std::mem::transmute(sdk.resolve_symbol("il2cpp_field_get_offset")?),
                field_get_flags: std::mem::transmute(sdk.resolve_symbol("il2cpp_field_get_flags")?),
                field_get_type: std::mem::transmute(sdk.resolve_symbol("il2cpp_field_get_type")?),
                field_static_get_value: std::mem::transmute(sdk.resolve_symbol("il2cpp_field_static_get_value")?),
                type_get_type: std::mem::transmute(sdk.resolve_symbol("il2cpp_type_get_type")?),
                object_get_class: std::mem::transmute(sdk.resolve_symbol("il2cpp_object_get_class")?),
                array_length: std::mem::transmute(sdk.resolve_symbol("il2cpp_array_length")?),
            })
        }
    })
    .as_ref()
}

#[must_use]
pub fn is_available() -> bool {
    api().is_some()
}

pub struct Walked {
    pub value: Value,
    pub unreadable: Vec<Unreadable>,
}

#[must_use]
pub unsafe fn object_to_json(obj: *mut c_void) -> Option<Walked> {
    if obj.is_null() {
        return None;
    }
    api()?;
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut walk = Walk::new();
        let value = unsafe { object(obj, &mut walk) };
        Walked {
            value,
            unreadable: walk.unreadable,
        }
    })) {
        Ok(walked) => Some(walked),
        Err(_) => {
            hlog_error!("il2cpp_json: object_to_json PANICKED");
            None
        }
    }
}

unsafe fn name_of(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
}

struct Walk {
    trail: Vec<String>,
    path: HashSet<usize>,
    unreadable: Vec<Unreadable>,
}

impl Walk {
    fn new() -> Self {
        Self {
            trail: Vec::new(),
            path: HashSet::new(),
            unreadable: Vec::new(),
        }
    }

    fn enter(&mut self, segment: &str, f: impl FnOnce(&mut Self) -> Value) -> Value {
        self.trail.push(pointer_segment(segment));
        let value = if self.trail.len() > MAX_DEPTH {
            self.give_up("max depth")
        } else {
            f(self)
        };
        self.trail.pop();
        value
    }

    fn give_up(&mut self, reason: &str) -> Value {
        self.unreadable.push(Unreadable {
            at: self.pointer(),
            reason: reason.to_string(),
        });
        Value::Null
    }

    fn pointer(&self) -> String {
        self.trail.iter().map(|s| format!("/{s}")).collect()
    }
}

fn pointer_segment(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

struct FieldInfo {
    ptr: *mut c_void,
    flags: i32,
    offset: i32,
    name: String,
}

impl FieldInfo {
    fn is_static(&self) -> bool {
        self.flags & FIELD_STATIC != 0
    }

    fn is_enum_member(&self) -> bool {
        self.is_static() && self.flags & FIELD_LITERAL != 0
    }

    fn instance_offset(&self) -> Option<usize> {
        if self.is_static() || self.offset < OBJECT_HEADER {
            return None;
        }
        usize::try_from(self.offset - OBJECT_HEADER).ok()
    }
}

unsafe fn fields_of(klass: *mut c_void) -> Vec<FieldInfo> {
    let Some(api) = api() else { return Vec::new() };
    let mut out = Vec::new();
    let mut iter: *mut c_void = std::ptr::null_mut();
    loop {
        let ptr = unsafe { (api.class_get_fields)(klass, &raw mut iter) };
        if ptr.is_null() {
            return out;
        }
        let (flags, offset, name) = unsafe {
            (
                (api.field_get_flags)(ptr),
                (api.field_get_offset)(ptr),
                name_of((api.field_get_name)(ptr)),
            )
        };
        out.push(FieldInfo {
            ptr,
            flags,
            offset,
            name,
        });
    }
}

unsafe fn object(obj: *mut c_void, walk: &mut Walk) -> Value {
    if obj.is_null() {
        return Value::Null;
    }
    let Some(api) = api() else { return Value::Null };
    if !walk.path.insert(obj as usize) {
        return walk.give_up("cycle");
    }

    let klass = unsafe { (api.object_get_class)(obj) };
    let value = if klass.is_null() {
        Value::Null
    } else {
        let class_name = unsafe { name_of((api.class_get_name)(klass)) };
        if class_name.ends_with("[]") {
            unsafe { array(obj, klass, walk) }
        } else if class_name == "String" {
            unsafe { read_string(obj, walk) }
        } else {
            unsafe { fields(obj.byte_add(OBJECT_HEADER as usize), klass, walk) }
        }
    };

    walk.path.remove(&(obj as usize));
    value
}

unsafe fn fields(base: *mut c_void, klass: *mut c_void, walk: &mut Walk) -> Value {
    let Some(api) = api() else { return Value::Null };
    let mut map = Map::new();
    for field in unsafe { fields_of(klass) } {
        let Some(rel) = field.instance_offset() else {
            continue;
        };
        let (addr, ftype) = unsafe { (base.byte_add(rel), (api.field_get_type)(field.ptr)) };
        let name = normalise(&field.name);
        let value = walk.enter(&name, |w| unsafe { read(addr, ftype, w) });
        map.insert(name, value);
    }
    Value::Object(map)
}

unsafe fn read(addr: *mut c_void, ftype: *mut c_void, walk: &mut Walk) -> Value {
    let Some(api) = api() else { return Value::Null };
    let kind = unsafe { (api.type_get_type)(ftype) };
    unsafe {
        match kind {
            0x02 => Value::Bool(*addr.cast::<u8>() != 0),
            0x03..=0x09 => Value::Number(Number::from(*addr.cast::<i32>())),
            0x0A | 0x0B => Value::Number(Number::from(*addr.cast::<i64>())),
            0x0C => finite(f64::from(*addr.cast::<f32>())),
            0x0D => finite(*addr.cast::<f64>()),
            0x0E | 0x12 | 0x1C | 0x1D | 0x14 | 0x15 => object(*addr.cast::<*mut c_void>(), walk),
            0x11 => value_type(addr, ftype, walk),
            _ => Value::Number(Number::from(*addr.cast::<i32>())),
        }
    }
}

unsafe fn value_type(addr: *mut c_void, ftype: *mut c_void, walk: &mut Walk) -> Value {
    let Some(api) = api() else { return Value::Null };
    let klass = unsafe { (api.class_from_type)(ftype) };
    if klass.is_null() {
        return walk.give_up("unknown struct");
    }
    let name = unsafe { name_of((api.class_get_name)(klass)) };

    if name.starts_with("Obscured") {
        if let Some(plain) = unsafe { obscured(addr, klass, &name) } {
            return plain;
        }
    }
    if unsafe { (api.class_is_enum)(klass) } {
        return unsafe { enum_name(addr, klass) };
    }
    unsafe { fields(addr, klass, walk) }
}

unsafe fn obscured(addr: *mut c_void, klass: *mut c_void, class_name: &str) -> Option<Value> {
    let (mut hidden_at, mut key_at) = (None, None);
    for field in unsafe { fields_of(klass) } {
        let Some(rel) = field.instance_offset() else {
            continue;
        };
        match field.name.as_str() {
            "hiddenValue" => hidden_at = Some(rel),
            "currentCryptoKey" | "cryptoKey" => key_at = Some(rel),
            _ => {}
        }
    }
    let (hidden_at, key_at) = (hidden_at?, key_at?);
    unsafe {
        let h32 = || *addr.byte_add(hidden_at).cast::<i32>();
        let k32 = || *addr.byte_add(key_at).cast::<i32>();
        let h64 = || *addr.byte_add(hidden_at).cast::<i64>();
        let k64 = || *addr.byte_add(key_at).cast::<i64>();
        let k8 = || i32::from(*addr.byte_add(key_at).cast::<u8>());
        match class_name {
            "ObscuredInt" => Some(Value::Number(Number::from(h32() ^ k32()))),
            "ObscuredLong" => Some(Value::Number(Number::from(h64() ^ k64()))),
            "ObscuredBool" => Some(Value::Bool((h32() ^ k8()) != OBSCURED_FALSE)),
            "ObscuredFloat" => Some(finite(f64::from(f32::from_bits((h32() as u32) ^ (k32() as u32))))),
            "ObscuredDouble" => Some(finite(f64::from_bits((h64() as u64) ^ (k64() as u64)))),
            _ => None,
        }
    }
}

unsafe fn enum_name(addr: *mut c_void, klass: *mut c_void) -> Value {
    let Some(api) = api() else { return Value::Null };
    let current = unsafe { *addr.cast::<i32>() };
    for field in unsafe { fields_of(klass) } {
        if !field.is_enum_member() {
            continue;
        }
        let mut member: i32 = 0;
        unsafe { (api.field_static_get_value)(field.ptr, (&raw mut member).cast()) };
        if member == current {
            return Value::String(field.name);
        }
    }
    Value::Number(Number::from(current))
}

unsafe fn array(obj: *mut c_void, klass: *mut c_void, walk: &mut Walk) -> Value {
    let Some(api) = api() else { return Value::Null };
    let len = unsafe { (api.array_length)(obj) } as usize;
    if len > MAX_ARRAY {
        return walk.give_up(&format!("array of {len} elements, not expanded"));
    }
    let data = unsafe { obj.byte_add(0x20) };

    let element = unsafe { (api.class_get_element_class)(klass) };
    if element.is_null() {
        return Value::Null;
    }
    if !unsafe { (api.class_is_valuetype)(element) } {
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let item = unsafe { *data.cast::<*mut c_void>().add(i) };
            out.push(walk.enter(&i.to_string(), |w| unsafe { object(item, w) }));
        }
        return Value::Array(out);
    }

    let mut align: u32 = 0;
    let stride = unsafe { (api.class_value_size)(element, &raw mut align) };
    let Ok(stride) = usize::try_from(stride).map(|s| s.max(1)) else {
        return walk.give_up("array of unknown stride");
    };
    let is_enum = unsafe { (api.class_is_enum)(element) };
    let name = unsafe { name_of((api.class_get_name)(element)) };

    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let at = unsafe { data.byte_add(i * stride) };
        let value = if is_enum {
            unsafe { enum_name(at, element) }
        } else if name.starts_with("Obscured") {
            unsafe { obscured(at, element, &name) }.unwrap_or(Value::Null)
        } else if let Some(plain) = unsafe { primitive(at, &name) } {
            plain
        } else {
            walk.enter(&i.to_string(), |w| unsafe { fields(at, element, w) })
        };
        out.push(value);
    }
    Value::Array(out)
}

unsafe fn primitive(at: *mut c_void, class_name: &str) -> Option<Value> {
    unsafe {
        Some(match class_name {
            "Boolean" => Value::Bool(*at.cast::<u8>() != 0),
            "SByte" => Value::from(*at.cast::<i8>()),
            "Byte" => Value::from(*at.cast::<u8>()),
            "Int16" => Value::from(*at.cast::<i16>()),
            "UInt16" | "Char" => Value::from(*at.cast::<u16>()),
            "Int32" => Value::from(*at.cast::<i32>()),
            "UInt32" => Value::from(*at.cast::<u32>()),
            "Int64" => Value::from(*at.cast::<i64>()),
            "UInt64" => Value::from(*at.cast::<u64>()),
            "Single" => finite(f64::from(*at.cast::<f32>())),
            "Double" => finite(*at.cast::<f64>()),
            _ => return None,
        })
    }
}

unsafe fn read_string(obj: *mut c_void, walk: &mut Walk) -> Value {
    let len = unsafe { *obj.byte_add(0x10).cast::<i32>() };
    let Ok(len) = usize::try_from(len) else {
        return Value::Null;
    };
    if len == 0 {
        return Value::String(String::new());
    }
    if len > 1 << 20 {
        return walk.give_up("string too long");
    }
    let units = unsafe { std::slice::from_raw_parts(obj.byte_add(0x14).cast::<u16>(), len) };
    Value::String(String::from_utf16_lossy(units))
}

fn finite(v: f64) -> Value {
    Number::from_f64(v).map_or(Value::Null, Value::Number)
}

fn normalise(raw: &str) -> String {
    let mut name = raw.trim_start_matches('_');
    if let Some(inner) = name.strip_prefix('<').and_then(|s| s.strip_suffix(">k__BackingField")) {
        name = inner.trim_start_matches('_');
    }
    let mut chars = name.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_lowercase().chain(chars).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::{finite, normalise, Walk, MAX_DEPTH};
    use serde_json::Value;

    #[test]
    fn giving_up_records_where_and_why() {
        let mut walk = Walk::new();
        assert_eq!(walk.give_up("root"), Value::Null);
        walk.enter("data", |w| {
            w.enter("odd/key~", |w| w.enter("3", |w| w.give_up("cycle")))
        });
        let at: Vec<&str> = walk.unreadable.iter().map(|u| u.at.as_str()).collect();
        assert_eq!(at, ["", "/data/odd~1key~0/3"]);
        assert_eq!(walk.unreadable[1].reason, "cycle");
        assert!(walk.trail.is_empty(), "enter unwinds");
    }

    #[test]
    fn depth_is_bounded() {
        fn descend(w: &mut Walk, n: usize) -> Value {
            w.enter("x", |w| if n == 0 { Value::from(1) } else { descend(w, n - 1) })
        }
        let mut walk = Walk::new();
        assert_eq!(descend(&mut walk, MAX_DEPTH - 1), Value::from(1));
        assert_eq!(descend(&mut walk, MAX_DEPTH), Value::Null);
        assert_eq!(walk.unreadable.len(), 1);
        assert_eq!(walk.unreadable[0].reason, "max depth");
    }

    #[test]
    fn field_names_lose_their_decoration() {
        assert_eq!(normalise("card_id"), "card_id");
        assert_eq!(normalise("_totalTurnNum"), "totalTurnNum");
        assert_eq!(normalise("<SimDataBase64>k__BackingField"), "simDataBase64");
        assert_eq!(normalise("<_charaName>k__BackingField"), "charaName");
        assert_eq!(normalise("CardId"), "cardId");
        assert_eq!(normalise(""), "");
        assert_eq!(normalise("_"), "");
    }

    #[test]
    fn non_finite_numbers_become_null() {
        assert_eq!(finite(f64::NAN), Value::Null);
        assert_eq!(finite(f64::INFINITY), Value::Null);
        assert_eq!(finite(1.5), Value::from(1.5));
    }
}
