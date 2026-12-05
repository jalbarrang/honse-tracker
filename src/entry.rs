use std::ffi::c_void;

use edge_sdk::declare_plugin;

use crate::compat::Sdk;
use crate::{apply_hooks, command_hooks, hooks, master_data, race_cutin};

declare_plugin! {
    fn init() -> bool {
        plugin_init()
    }
}

fn plugin_init() -> bool {
    hlog_info!(
        target: "training-tracker",
        "Training Tracker (edge plugin) v{} initializing",
        env!("CARGO_PKG_VERSION")
    );

    let sdk = Sdk::get();

    crate::config::load();

    honse_services::init(honse_services::InitOptions);

    crate::ui::install();

    hooks::subscribe_events();

    honse_services::register_on_game_ready(on_game_initialized, std::ptr::null_mut());

    std::thread::spawn(|| {
        if master_data::is_available() {
            hlog_info!(target: "training-tracker", "Master data ready");
        } else {
            hlog_warn!(
                target: "training-tracker",
                "Master data unavailable (master.mdb not found)"
            );
        }
    });

    crate::ui::menu::install();

    hlog_info!(target: "training-tracker", "Training Tracker ready");
    sdk.show_notification("Training Tracker loaded!");
    true
}

unsafe extern "C" fn on_game_initialized(_userdata: *mut c_void) {
    if command_hooks::install() {
        hlog_info!(target: "training-tracker", "Career lifecycle hooks installed");
    }
    if apply_hooks::install() {
        hlog_info!(target: "training-tracker", "Apply response hooks installed");
    }
    if honse_memory::venus_art::resolve() {
        hlog_info!(target: "training-tracker", "Insight-tree slot art resolved");
    }

    let settings = crate::config::read(|file| file.settings.clone());

    if settings.skip_race_skill_cutins {
        race_cutin::set_enabled(true);
    }
}

#[cfg(target_os = "windows")]
#[no_mangle]
pub unsafe extern "system" fn DllMain(_hinst: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    const DLL_PROCESS_DETACH: u32 = 0;
    if reason == DLL_PROCESS_DETACH {
        honse_services::dispatch_shutdown();
    }
    1
}
