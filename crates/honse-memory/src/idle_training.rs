use std::ffi::c_void;
use std::sync::OnceLock;

use crate::compat::Sdk;

use super::il2cpp::{call_i32, call_i64, call_obj};
use super::master_string;

const TRAINEE_LINE_CATEGORY: i32 = 469;

const CHARA_NAME_CATEGORY: i32 = 6;

const TRAINEE_CARD_ID_GETTER: &str = "get_CharaId";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleState {
    Idle,
    Playing,
    Finished,
    LogChecked,
    Unrecognised(i32),
}

impl IdleState {
    #[must_use]
    const fn from_raw(raw: i32) -> Self {
        match raw {
            0 => Self::Idle,
            1 => Self::Playing,
            2 => Self::Finished,
            3 => Self::LogChecked,
            other => Self::Unrecognised(other),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Playing => "running",
            Self::Finished => "finished",
            Self::LogChecked => "collected",
            Self::Unrecognised(_) => "unrecognised",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraineeGreeting {
    pub name: Option<String>,
    pub line: String,
}

#[must_use]
pub fn read_trainee_greeting(chara_id: i32) -> Option<TraineeGreeting> {
    match std::panic::catch_unwind(|| {
        master_string::text(TRAINEE_LINE_CATEGORY, chara_id).map(|line| TraineeGreeting {
            name: master_string::text(CHARA_NAME_CATEGORY, chara_id),
            line,
        })
    }) {
        Ok(greeting) => greeting,
        Err(_) => {
            hlog_error!("read_trainee_greeting PANICKED");
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdleSession {
    pub state: IdleState,
    pub start_time: i64,
    pub end_time: i64,
    pub card_id: Option<i32>,
}

struct Resolved {
    wdm_klass: *mut c_void,
    m_get_idle_data: *const c_void,
    m_get_state: *const c_void,
    m_get_start_time: *const c_void,
    m_get_end_time: *const c_void,
    m_get_card_id: Option<*const c_void>,
}

unsafe impl Send for Resolved {}
unsafe impl Sync for Resolved {}

static RESOLVED: OnceLock<Resolved> = OnceLock::new();

fn ensure_resolved() -> Option<&'static Resolved> {
    if let Some(resolved) = RESOLVED.get() {
        return Some(resolved);
    }
    let resolved = try_resolve().ok()?;
    let _ = RESOLVED.set(resolved);
    RESOLVED.get()
}

fn try_resolve() -> Result<Resolved, &'static str> {
    let sdk = Sdk::get();
    let Some(image) = sdk.get_assembly_image("umamusume.dll") else {
        return Err("umamusume.dll not found");
    };
    let Some(wdm) = sdk.get_class(image, "Gallop", "WorkDataManager") else {
        return Err("WorkDataManager not found");
    };
    let Some(idle) = sdk.get_class(image, "Gallop", "WorkIdleSingleModeData") else {
        return Err("WorkIdleSingleModeData not found");
    };
    let method = |klass, name: &str| -> Result<*const c_void, &'static str> {
        sdk.get_method(klass, name, 0)
            .map(|m| m.cast::<c_void>())
            .ok_or("WorkIdleSingleModeData accessor not found")
    };

    let card_id_getter = sdk
        .get_method(idle, TRAINEE_CARD_ID_GETTER, 0)
        .map(|m| m.cast::<c_void>());

    let resolved = Resolved {
        wdm_klass: wdm.cast(),
        m_get_idle_data: method(wdm, "get_IdleSingleModeData")?,
        m_get_state: method(idle, "get_State")?,
        m_get_start_time: method(idle, "get_StartTime")?,
        m_get_end_time: method(idle, "get_EndTime")?,
        m_get_card_id: card_id_getter,
    };
    if card_id_getter.is_none() {
        hlog_warn!("Independent Training reader: no {TRAINEE_CARD_ID_GETTER}; trainee will be unnamed");
    }
    hlog_info!("Independent Training reader resolved");
    Ok(resolved)
}

#[must_use]
pub fn read_idle_session() -> Option<IdleSession> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { inner() })) {
        Ok(session) => session,
        Err(_) => {
            hlog_error!("read_idle_session PANICKED");
            None
        }
    }
}

unsafe fn inner() -> Option<IdleSession> {
    let resolved = ensure_resolved()?;
    let singleton = Sdk::get().get_singleton(resolved.wdm_klass)?.cast::<c_void>();
    let idle = unsafe { call_obj(singleton, resolved.m_get_idle_data) };
    if idle.is_null() {
        return None;
    }
    let card_id = resolved.m_get_card_id.and_then(|method| {
        let value = unsafe { call_i32(idle, method) };
        (value != 0).then_some(value)
    });

    unsafe {
        Some(IdleSession {
            state: IdleState::from_raw(call_i32(idle, resolved.m_get_state)),
            start_time: call_i64(idle, resolved.m_get_start_time),
            end_time: call_i64(idle, resolved.m_get_end_time),
            card_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::IdleState;

    #[test]
    fn playing_state_maps_declaration_order() {
        assert_eq!(IdleState::from_raw(0), IdleState::Idle);
        assert_eq!(IdleState::from_raw(1), IdleState::Playing);
        assert_eq!(IdleState::from_raw(2), IdleState::Finished);
        assert_eq!(IdleState::from_raw(3), IdleState::LogChecked);
    }

    #[test]
    fn unknown_state_is_kept_not_guessed() {
        assert_eq!(IdleState::from_raw(9), IdleState::Unrecognised(9));
        assert_ne!(IdleState::from_raw(9), IdleState::Playing);
    }
}
