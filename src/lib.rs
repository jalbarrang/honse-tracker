#![allow(
    clippy::unwrap_in_result,
    clippy::panic_in_result_fn,
    clippy::as_underscore,
    clippy::fn_to_numeric_cast,
    clippy::fn_to_numeric_cast_any,
    clippy::ptr_as_ptr,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::needless_pass_by_value,
    clippy::missing_transmute_annotations,
    clippy::useless_transmute,
    clippy::transmute_undefined_repr,
    clippy::type_complexity,
    clippy::len_without_is_empty,
    clippy::too_many_lines,
    clippy::cognitive_complexity,
    clippy::module_name_repetitions,
    clippy::too_many_arguments,
    clippy::wildcard_imports,
    clippy::cast_lossless,
    clippy::used_underscore_binding,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::doc_markdown,
    clippy::map_unwrap_or,
    clippy::manual_let_else,
    clippy::unnested_or_patterns,
    clippy::redundant_closure_for_method_calls,
    clippy::nonminimal_bool,
    unexpected_cfgs,
    dead_code,
    unnecessary_transmutes,
    function_casts_as_integer,
    non_snake_case
)]

#[macro_use]
pub mod compat;

mod apply_hooks;
mod command_hooks;
mod entry;
pub mod read_gate;

pub use read_gate::{career_state_for_view, reads_permitted, transition, ApplyEvent, CareerEvent, CareerState, View};

#[allow(dead_code)]
mod bond_progress;
mod career_meta;
mod career_poll;
pub(crate) mod class_dump;
pub(crate) mod config;
mod deck_bonuses;
mod diagnostics;
mod eval_data;
mod evaluation;
mod gametora_data;
mod hooks;
mod idle_training;
pub(crate) mod il2cpp_json;
pub(crate) mod planner_export;
pub(crate) mod race_cutin;
mod song_plan;
mod telemetry;
mod ui;

pub(crate) fn suspend_reads_for_command() {
    career_poll::enter_command();
}

pub(crate) fn resume_reads_on_command_select() {
    career_poll::command_select_settled();
}

pub(crate) fn reads_on_command_view_play_in_completed() {
    career_poll::command_view_play_in_completed();
}
