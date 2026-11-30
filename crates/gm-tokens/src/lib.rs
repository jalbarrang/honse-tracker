//! Event-sourced Grand Master token tracker: fragments, the pyramid tree,
//! facilities, goddess levels and bursts. Hosts record [`events::RunEvent`]s;
//! the crate rebuilds all state from them, so an event list is a saved run.
//!
//! # Vendored, and edited here
//!
//! Copied from `github.com/jalbarrang/gm-tokens` at commit `2cd2324`, which stays
//! the C B ABI's home: the BepInEx plugin loads that repo's `gm-tokens-ffi`
//! because it cannot link a Rust crate, while this workspace uses the crate
//! directly. The two copies are independent from here on — a fix in one is not
//! a fix in the other, and `ffi/` was deliberately left behind.
//!
//! The mechanics and their numbers are the community GM guide's (Lehan); every
//! constant lives in [`tables`] so a balance change is a one-file edit.

pub mod advisories;
pub mod domain;
pub mod events;
pub mod mapper;
pub mod state;
pub mod tables;
pub mod tree;
