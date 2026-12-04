pub mod config;
pub mod event;
pub mod events;
pub mod frame;
pub mod hosted_data;
pub mod hotkeys;
pub mod init;
#[cfg(windows)]
pub mod input_block;
pub mod overlay;
pub mod pointer;
pub mod scene_views;
#[cfg(windows)]
pub mod shell;
#[cfg(windows)]
pub mod toast;
pub mod view_hook;

pub use egui;

pub use config::{HostedDataUrls, PluginConfig};
pub use event::{EventFn, ViewChangeEvent, FRAME, SHUTDOWN, VIEW_CHANGE};
pub use events::{dispatch, dispatch_shutdown, dispatch_view_change, off, on};
pub use frame::{install_frame_source, register_frame_job, FrameJob};
pub use hosted_data::{gametora_data_dir, host_data_path, sync_all};
pub use hotkeys::{register_hotkey, Chord, MOD_ALT, MOD_CTRL, MOD_OVERLAY, MOD_SHIFT};
pub use init::{init, is_game_ready, register_on_game_ready, GameReadyCallback, InitOptions};
pub use scene_views::view_name;
pub use view_hook::{
    current_view_id, install_view_poll, poll_view_change, set_view_poll_enabled, set_view_poll_hold, view_poll_active,
};

pub fn unregister(handle: u64) -> bool {
    hotkeys::unregister(handle)
}

pub fn sync_all_from_config(urls: &HostedDataUrls, notify: bool) {
    sync_all(urls.as_overrides(), notify);
}

use std::sync::atomic::{AtomicU64, Ordering};

static HANDLE_COUNTER: AtomicU64 = AtomicU64::new(1);

#[must_use]
pub fn next_handle() -> u64 {
    HANDLE_COUNTER.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) static TEST_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
