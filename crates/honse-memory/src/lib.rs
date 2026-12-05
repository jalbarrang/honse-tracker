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
pub mod venus_art;
pub mod veterans;

pub use chain::{diag_read_current_turn, ensure_resolved};
pub use chain::{get_chara_ptr, get_skills_chara_ptr};
pub use eval_master::probe as probe_eval_master;
pub use evaluations::{read_evaluations, EvaluationInfo};
pub use idle_training::{read_idle_session, read_trainee_greeting, IdleSession, IdleState, TraineeGreeting};
pub use il2cpp::OBSCURED_FALSE;
pub use presentation::mood_label;
pub use presentation::motivation_color;
pub use reserve::{read_reserved_races, ReservedRace};
pub use scenario::{poll_venus_live, venus_live};
pub use scenario::{reset_grand_masters, reset_next_song_observer};
pub use scenario::{
    GmState, GrandLivePerformance, GrandLiveSquare, LiveVenus, NextSongStatus, PerformanceTokens, ScenarioState,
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
