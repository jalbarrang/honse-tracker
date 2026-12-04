use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use edge_sdk::gui::ui;

use crate::{class_dump, race_cutin};

static DUMPING: AtomicBool = AtomicBool::new(false);

pub fn install() {
    if edge_sdk::gui::register_menu_section_raw(draw) {
        return;
    }
    hlog_warn!(
        target: "training-tracker",
        "Host has no menu sections; falling back to plain menu items"
    );
    install_flat_items();
}

fn draw(ui: *mut c_void) {
    ui::heading(ui, "honse-tracker");

    if ui::button(ui, "Open in Skill Planner") {
        crate::planner_export::request();
    }

    let (skip_on, skip_changed) = ui::checkbox(ui, "Skip race cut-ins", race_cutin::is_enabled());
    if skip_changed {
        set_cutin_skip(skip_on);
    }

    ui::separator(ui);
    ui::small(ui, "Debug");
    if ui::button(ui, "Dump IL2CPP classes") {
        start_class_dump();
    }
}

fn set_cutin_skip(enabled: bool) {
    race_cutin::set_enabled(enabled);
    let took = race_cutin::is_enabled();
    crate::config::edit(|file| file.settings.skip_race_skill_cutins = took);
}

fn start_class_dump() {
    if DUMPING.swap(true, Ordering::AcqRel) {
        hlog_info!(target: "training-tracker", "IL2CPP class dump already running");
        return;
    }
    hlog_info!(target: "training-tracker", "IL2CPP class dump requested");
    std::thread::spawn(|| {
        class_dump::dump_all_classes();
        DUMPING.store(false, Ordering::Release);
    });
}

fn install_flat_items() {
    edge_sdk::gui::register_menu_item("honse-tracker: Open in Skill Planner", crate::planner_export::request);
    edge_sdk::gui::register_menu_item("honse-tracker: Toggle race cut-in skip", || {
        set_cutin_skip(!race_cutin::is_enabled());
    });
    edge_sdk::gui::register_menu_item("honse-tracker: Dump IL2CPP classes", start_class_dump);
}
