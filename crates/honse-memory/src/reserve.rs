use std::ffi::c_void;

use crate::compat::Sdk;

use super::chain::get_single_mode_data;
use super::il2cpp::{call_obj, read_i32_field, resolve_obj_method};

const FIELD_YEAR: &str = "year";
const FIELD_PROGRAM_ID: &str = "program_id";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservedRace {
    pub year: i32,
    pub program_id: i32,
}

pub fn read_reserved_races() -> Vec<ReservedRace> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { inner() })) {
        Ok(v) => v,
        Err(_) => {
            hlog_error!("read_reserved_races PANICKED");
            Vec::new()
        }
    }
}

unsafe fn step(obj: *mut c_void, getter: &str) -> Option<*mut c_void> {
    let mi = unsafe { resolve_obj_method(obj, getter, 0) }?;
    let next = unsafe { call_obj(obj, mi) };
    (!next.is_null()).then_some(next)
}

unsafe fn inner() -> Vec<ReservedRace> {
    let Some(wsmd) = get_single_mode_data() else {
        return Vec::new();
    };

    let chain = unsafe {
        step(wsmd, "get_RaceReserveContext")
            .and_then(|ctx| step(ctx, "get_ReserveRepository"))
            .and_then(|repo| step(repo, "GetActiveDeckEntity"))
            .and_then(|deck| step(deck, "get_DeckInfo"))
    };
    let Some(deck_info) = chain else {
        return Vec::new();
    };

    let sdk = Sdk::get();
    let deck_klass = unsafe { *(deck_info as *const *mut c_void) };
    let Some(arr_field) = sdk.get_field_from_name(deck_klass.cast(), "race_array") else {
        hlog_warn!(target: "training-tracker", "reserve: race_array field not found");
        return Vec::new();
    };
    let mut array: *mut c_void = std::ptr::null_mut();
    unsafe {
        sdk.get_field_value(
            deck_info.cast(),
            arr_field.cast(),
            std::ptr::from_mut(&mut array).cast(),
        );
    }
    if array.is_null() {
        return Vec::new();
    }

    let len = unsafe { *(array.byte_add(0x18) as *const i32) };
    if len <= 0 || len > 64 {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(len as usize);
    for i in 0..len {
        let race = unsafe { *(array.byte_add(0x20 + (i as usize) * 8) as *const *mut c_void) };
        if race.is_null() {
            continue;
        }
        let year = unsafe { read_i32_field(race, FIELD_YEAR) };
        let program_id = unsafe { read_i32_field(race, FIELD_PROGRAM_ID) };
        out.push(ReservedRace { year, program_id });
    }
    out
}
