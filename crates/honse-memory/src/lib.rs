//! Direct memory reader for career state via IL2CPP singleton chain.
//!
//! Reads character stats, turn info, and career state by walking:
//! ```text
//! WorkDataManager (singleton)
//!   → get_SingleMode() → WorkSingleModeData
//!     → get_Character() → WorkSingleModeCharaData
//!       → get_Speed/Stamina/Power/Guts/Wiz/Hp/MaxHp/FanCount/...()
//! ```
//!
//! All property getters return decrypted values (bypassing ObscuredInt).
//!
//! Moved out of the honse-tracker plugin so other Hachimi-Edge plugins can
//! read the same state. IL2CPP access goes through `edge_sdk` (see `compat`).
//!
//! Organized by concern, re-exported flatly so `honse_memory::*` is the
//! surface:
//! - `chain` — lazy IL2CPP resolution, `get_chara_ptr`
//! - `idle_training` — Independent Training slot (its own singleton walk)
//! - `il2cpp` — low-level call/read primitives + `read_list_field`
//! - `snapshot` — `CareerSnapshot` (stats, turns, training levels)
//! - `skills` — acquired skills
//! - `evaluations` — support-card friendship
//! - `presentation` — motivation label/color mapping
//! - `veterans` — trained characters, and the export schema they are read into
//! - `song_catalog` — static Grand Live song data the Grand Live reader checks against
//!
//! The `#![allow(...)]` block is the part of the plugin's lint posture this
//! code still trips; the code moved here unchanged.
#![allow(
    clippy::missing_safety_doc,
    clippy::missing_transmute_annotations,
    clippy::undocumented_unsafe_blocks
)]

#[macro_use]
mod compat;

mod chain;
mod command_info;
mod eval_master;
mod evaluations;
mod idle_training;
mod il2cpp;
mod master_string;
#[allow(dead_code)]
mod presentation;
mod reserve;
mod scenario;
mod skill_points;
mod skill_tips;
mod skills;
mod snapshot;
pub mod song_catalog;
mod story_events;
mod support_deck;
pub mod veterans;

pub use chain::{diag_read_current_turn, ensure_resolved};
pub use chain::{get_chara_ptr, get_skills_chara_ptr};
pub use eval_master::probe as probe_eval_master;
pub use evaluations::{read_evaluations, EvaluationInfo};
pub use idle_training::{read_idle_session, read_trainee_greeting, IdleSession, IdleState, TraineeGreeting};
pub use il2cpp::OBSCURED_FALSE;
pub use presentation::mood_label;
// Only referenced by a unit test now (the Training tab that used it was removed).
pub use presentation::motivation_color;
pub use reserve::{read_reserved_races, ReservedRace};
pub use scenario::{reset_grand_masters, reset_next_song_observer};
pub use scenario::{
    GmState, GrandLivePerformance, GrandLiveSquare, NextSongStatus, PerformanceTokens, ScenarioState,
    TrackblazerOwnedItem, TrackblazerShop, TrackblazerShopItem, Worth,
};
pub use skill_points::{read_skill_points, read_skill_points_of};
pub use skill_tips::{read_skill_tips, SkillTip};
pub use skills::{read_acquired_skill_ids, read_acquired_skill_list, read_acquired_skills, AcquiredSkillInfo};
pub use snapshot::{
    read_light_refresh, read_planner_basics, read_snapshot, Aptitudes, CareerSnapshot, LightRefresh, PlannerBasics,
};
pub use story_events::{read_fired_events, FiredEvent};
pub use support_deck::read_equipped_support_ids;
pub use veterans::{read_veterans, read_veterans_by_id, server_trained_chara_id, server_trained_chara_ids};
