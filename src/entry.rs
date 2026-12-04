use std::ffi::c_void;

use edge_sdk::declare_plugin;

use crate::compat::Sdk;
use crate::{apply_hooks, command_hooks, gametora_data, hooks, race_cutin};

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
    let telem_path = sdk.host_data_path("telemetry.json").or_else(|| {
        let fallback = edge_sdk::Sdk::get().base_dir()?.join("telemetry.json");
        if fallback.exists() {
            hlog_info!(target: "training-tracker", "telemetry.json found via base_dir fallback: {}", fallback.display());
            Some(fallback)
        } else {
            hlog_warn!(target: "training-tracker", "telemetry.json not found at data_path (unavailable) or base_dir ({})", fallback.display());
            None
        }
    });
    hlog_info!(target: "training-tracker", "Telemetry config path: {:?}", telem_path);
    match hachimi_telemetry::init(telem_path) {
        hachimi_telemetry::InitOutcome::Disabled => {
            hlog_info!(target: "training-tracker", "Telemetry disabled (no telemetry.json or enabled=false)");
        }
        hachimi_telemetry::InitOutcome::Enabled { endpoint } => {
            hlog_info!(target: "training-tracker", "Telemetry enabled \u{2192} {endpoint}");
        }
        hachimi_telemetry::InitOutcome::InvalidEndpoint(url) => {
            hlog_error!(
                target: "training-tracker",
                "Telemetry stays OFF: telemetry.json endpoint is unusable: {url}"
            );
        }
        hachimi_telemetry::InitOutcome::MissingToken(tried) => {
            hlog_error!(
                target: "training-tracker",
                "Telemetry stays OFF: no auth token readable at {tried}"
            );
            sdk.show_notification("Training Tracker: telemetry off \u{2014} auth token unavailable");
        }
    }

    crate::config::load();

    honse_services::init(honse_services::InitOptions);

    crate::ui::install();

    hooks::subscribe_events();

    honse_services::register_on_game_ready(on_game_initialized, std::ptr::null_mut());

    std::thread::spawn(|| {
        if gametora_data::is_available() {
            hlog_info!(target: "training-tracker", "GameTora catalog ready");
        } else {
            hlog_warn!(
                target: "training-tracker",
                "GameTora catalog unavailable (no cache yet)"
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

    let settings = crate::config::read(|file| file.settings.clone());

    if settings.skip_race_skill_cutins {
        race_cutin::set_enabled(true);
    }

    let urls = crate::config::read(|file| file.hosted_data.clone());
    std::thread::spawn(move || {
        honse_services::sync_all_from_config(&urls, true);
    });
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
