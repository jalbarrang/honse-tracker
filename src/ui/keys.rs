use honse_services::MOD_OVERLAY;

mod vk {
    pub const SPACE: u16 = 0x20;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const B: u16 = 0x42;
    pub const D: u16 = 0x44;
    pub const I: u16 = 0x49;
    pub const L: u16 = 0x4C;
    pub const O: u16 = 0x4F;
    pub const P: u16 = 0x50;
    pub const R: u16 = 0x52;
}

struct Binding {
    id: &'static str,
    label: &'static str,
    vk: u16,
    action: extern "C" fn(*mut std::ffi::c_void),
}

extern "C" fn toggle_debug(_: *mut std::ffi::c_void) {
    super::debug::toggle();
}

extern "C" fn toggle_idle(_: *mut std::ffi::c_void) {
    super::idle::toggle();
}

extern "C" fn toggle_overlay(_: *mut std::ffi::c_void) {
    let on = !honse_services::overlay::is_enabled();
    honse_services::overlay::set_enabled(on);
    hlog_info!(target: "training-tracker", "Overlay: {}", if on { "shown" } else { "hidden" });
}

extern "C" fn nav_up(_: *mut std::ffi::c_void) {
    super::plan::move_cursor(-1);
}
extern "C" fn nav_down(_: *mut std::ffi::c_void) {
    super::plan::move_cursor(1);
}
extern "C" fn nav_left(_: *mut std::ffi::c_void) {
    super::plan::change_window(-1);
}
extern "C" fn nav_right(_: *mut std::ffi::c_void) {
    super::plan::change_window(1);
}
extern "C" fn reset(_: *mut std::ffi::c_void) {
    super::plan::reset_window();
}

extern "C" fn plan_toggle_open(_: *mut std::ffi::c_void) {
    super::plan::toggle_open();
}
extern "C" fn plan_toggle_song(_: *mut std::ffi::c_void) {
    super::plan::toggle_selected();
}
extern "C" fn plan_toggle_bought(_: *mut std::ffi::c_void) {
    super::plan::toggle_bought_selected();
}

extern "C" fn layout_reset(_: *mut std::ffi::c_void) {
    super::layout::reset_all();
}

const BINDINGS: &[Binding] = &[
    Binding {
        id: "overlay.toggle",
        label: "Show/hide the overlay",
        vk: vk::O,
        action: toggle_overlay,
    },
    Binding {
        id: "overlay.debug",
        label: "Show/hide the screen debug readout",
        vk: vk::D,
        action: toggle_debug,
    },
    Binding {
        id: "overlay.idle",
        label: "Show/hide the Independent Training timer",
        vk: vk::I,
        action: toggle_idle,
    },
    Binding {
        id: "layout.reset",
        label: "Put every panel back in its default position",
        vk: vk::L,
        action: layout_reset,
    },
    Binding {
        id: "plan.open",
        label: "Open/close the song planner",
        vk: vk::P,
        action: plan_toggle_open,
    },
    Binding {
        id: "nav.up",
        label: "Previous song",
        vk: vk::UP,
        action: nav_up,
    },
    Binding {
        id: "nav.down",
        label: "Next song",
        vk: vk::DOWN,
        action: nav_down,
    },
    Binding {
        id: "nav.left",
        label: "Previous concert",
        vk: vk::LEFT,
        action: nav_left,
    },
    Binding {
        id: "nav.right",
        label: "Next concert",
        vk: vk::RIGHT,
        action: nav_right,
    },
    Binding {
        id: "plan.toggle_song",
        label: "Plan/skip the selected song",
        vk: vk::SPACE,
        action: plan_toggle_song,
    },
    Binding {
        id: "plan.toggle_bought",
        label: "Mark the selected song bought / not bought",
        vk: vk::B,
        action: plan_toggle_bought,
    },
    Binding {
        id: "nav.reset",
        label: "Reset this concert to the default plan",
        vk: vk::R,
        action: reset,
    },
];

const REPEATING: &[&str] = &["nav.up", "nav.down", "nav.left", "nav.right"];

pub fn install() {
    let mut bound = 0;
    for b in BINDINGS {
        let handle = honse_services::register_hotkey(b.id, b.label, MOD_OVERLAY, b.vk, b.action, std::ptr::null_mut());
        if handle == 0 {
            hlog_warn!(target: "training-tracker", "Hotkey '{}' was refused", b.id);
        } else {
            bound += 1;
            if REPEATING.contains(&b.id) {
                honse_services::hotkeys::set_repeat(handle, true);
            }
        }
    }
    hlog_info!(
        target: "training-tracker",
        "Hotkeys: {bound}/{} bound \u{2014} Ctrl+Shift: O overlay, D debug, I idle timer, L reset panels, P planner, arrows nav, Space plan, B bought",
        BINDINGS.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_binding_uses_the_overlay_leader() {
        assert!(!honse_services::hotkeys::mods_are_typable(MOD_OVERLAY));
    }

    #[test]
    fn binding_ids_and_keys_are_unique() {
        for (i, a) in BINDINGS.iter().enumerate() {
            for b in &BINDINGS[i + 1..] {
                assert_ne!(a.id, b.id, "duplicate binding id {}", a.id);
                assert_ne!(a.vk, b.vk, "'{}' and '{}' share a key", a.id, b.id);
            }
        }
    }

    #[test]
    fn every_repeating_id_is_a_real_binding() {
        for id in REPEATING {
            assert!(BINDINGS.iter().any(|b| b.id == *id), "'{id}' repeats but is unbound");
        }
    }
}
