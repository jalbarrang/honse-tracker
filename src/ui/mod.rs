use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use honse_memory::{CareerSnapshot, LightRefresh};
use honse_services::overlay::{self, Anchor};

use crate::read_gate::CareerState;

pub mod affordability;
pub mod debug;
pub mod gm;
pub mod idle;
pub mod keys;
pub mod layout;
pub mod menu;
pub mod performance;
pub mod plan;
pub mod training;

static LATEST: Mutex<Option<CareerSnapshot>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Live,
    Holding,
    Away,
    Off,
}

impl Face {
    #[must_use]
    pub const fn of(state: CareerState) -> Self {
        match state {
            CareerState::CommandSelectActive => Self::Live,
            CareerState::CommandInFlight
            | CareerState::AssetTransition
            | CareerState::CareerLoading
            | CareerState::CareerMenu => Self::Holding,
            CareerState::RaceActive | CareerState::CutsceneActive => Self::Away,
            CareerState::Idle => Self::Off,
        }
    }

    #[must_use]
    pub const fn visible(self) -> bool {
        matches!(self, Self::Live | Self::Holding)
    }

    #[must_use]
    pub const fn opacity(self) -> f32 {
        match self {
            Self::Live => 1.0,
            _ => honse_services::overlay::theme::HOLDING_OPACITY,
        }
    }
}

#[must_use]
pub fn face() -> Face {
    Face::of(crate::career_poll::current_lifecycle_state())
}

static REFRESH_LIVE: AtomicBool = AtomicBool::new(false);

#[must_use]
pub fn refreshed_face() -> Face {
    let face = face();
    if face.visible() && REFRESH_LIVE.load(Ordering::Acquire) {
        Face::Live
    } else {
        face
    }
}

pub fn patch_light(refresh: &LightRefresh) {
    if let Ok(mut guard) = LATEST.lock() {
        if let Some(snapshot) = guard.as_mut() {
            snapshot.speed = refresh.speed;
            snapshot.stamina = refresh.stamina;
            snapshot.power = refresh.power;
            snapshot.guts = refresh.guts;
            snapshot.wiz = refresh.wiz;
            snapshot.hp = refresh.hp;
            snapshot.max_hp = refresh.max_hp;
            snapshot.skill_point = refresh.skill_point;
            snapshot.scenario_state = refresh.scenario_state.clone();
            REFRESH_LIVE.store(true, Ordering::Release);
        }
    }
}

pub fn clear_refresh_live() {
    REFRESH_LIVE.store(false, Ordering::Release);
}

pub fn publish(snapshot: &CareerSnapshot) {
    if let Ok(mut guard) = LATEST.lock() {
        *guard = Some(snapshot.clone());
    }
}

pub fn clear() {
    if let Ok(mut guard) = LATEST.lock() {
        *guard = None;
    }
    clear_refresh_live();
}

fn with_snapshot<R>(f: impl FnOnce(&CareerSnapshot) -> R) -> Option<R> {
    let guard = LATEST.lock().ok()?;
    guard.as_ref().map(f)
}

pub fn install() {
    overlay::register_panel(
        "training",
        Anchor::TopRight,
        egui::vec2(overlay::theme::GAP, 96.0),
        overlay::theme::WIDTH_WIDE,
        training::draw,
    );
    overlay::register_panel(
        "performance",
        Anchor::TopLeft,
        egui::vec2(overlay::theme::GAP, 96.0),
        overlay::theme::WIDTH_WIDE,
        performance::draw,
    );
    overlay::register_panel(
        "affordability",
        Anchor::BottomRight,
        egui::vec2(overlay::theme::GAP, overlay::theme::GAP),
        overlay::theme::WIDTH_WIDE,
        affordability::draw,
    );
    overlay::register_panel(
        "debug",
        Anchor::BottomLeft,
        egui::vec2(overlay::theme::GAP, overlay::theme::GAP),
        300.0,
        debug::draw,
    );
    overlay::register_panel(
        "idle",
        Anchor::TopRight,
        egui::vec2(overlay::theme::GAP, 320.0),
        240.0,
        idle::draw,
    );
    overlay::register_panel(
        "gm",
        Anchor::TopLeft,
        egui::vec2(overlay::theme::GAP, 96.0),
        overlay::theme::WIDTH_WIDE,
        gm::draw,
    );
    overlay::register_panel(
        "plan",
        Anchor::TopLeft,
        egui::vec2(overlay::theme::GAP, 300.0),
        overlay::theme::WIDTH_WIDE,
        plan::draw,
    );
    honse_services::set_view_poll_hold(true);
    crate::song_plan::log_loaded();
    layout::load_and_apply();
    honse_services::frame::register_frame_job(Box::new(layout::flush_drag));
    keys::install();
    hlog_info!(
        target: "training-tracker",
        "Overlay: registered panels: {}",
        honse_services::overlay::panel_ids().join(", ")
    );
}

#[must_use]
pub fn owned_songs() -> crate::song_plan::Owned {
    with_snapshot(|snapshot| match &snapshot.scenario_state {
        Some(honse_memory::ScenarioState::GrandLive(perf)) => {
            crate::song_plan::owned_from(perf.owned.iter().filter_map(|s| s.name.as_deref()))
        }
        _ => crate::song_plan::Owned::default(),
    })
    .unwrap_or_default()
}

pub const TOKEN_CODES: [&str; 5] = ["Da", "Pa", "Vo", "Vi", "Co"];

#[must_use]
pub fn token_vector_text(tokens: [i32; 5]) -> String {
    let parts: Vec<String> = tokens
        .iter()
        .enumerate()
        .filter(|(_, &v)| v > 0)
        .map(|(i, v)| format!("{}{v}", TOKEN_CODES[i]))
        .collect();
    if parts.is_empty() {
        "\u{2014}".to_string()
    } else {
        parts.join(" ")
    }
}

pub use honse_services::egui;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lifecycle_state_maps_to_a_face() {
        assert_eq!(Face::of(CareerState::CommandSelectActive), Face::Live);
        for s in [
            CareerState::CommandInFlight,
            CareerState::AssetTransition,
            CareerState::CareerLoading,
        ] {
            assert_eq!(Face::of(s), Face::Holding, "{s:?}");
        }
        for s in [CareerState::RaceActive, CareerState::CutsceneActive] {
            assert_eq!(Face::of(s), Face::Away, "{s:?}");
        }
        assert_eq!(Face::of(CareerState::Idle), Face::Off);
    }

    #[test]
    fn only_live_and_holding_paint() {
        assert!(Face::Live.visible());
        assert!(Face::Holding.visible());
        assert!(!Face::Away.visible());
        assert!(!Face::Off.visible());
    }

    #[test]
    fn holding_is_dimmer_than_live() {
        assert!(Face::Holding.opacity() < Face::Live.opacity());
        assert!((Face::Live.opacity() - 1.0).abs() < f32::EPSILON);
    }
}
