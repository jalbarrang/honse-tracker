use std::sync::atomic::{AtomicBool, Ordering};

use honse_services::overlay::{theme, Painted};

use super::{egui, Face};
use crate::read_gate::View;

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
    hlog_info!(target: "training-tracker", "Debug overlay: {}", if enabled { "on" } else { "off" });
}

#[must_use]
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn toggle() {
    set_enabled(!is_enabled());
}

pub fn draw(ui: &mut egui::Ui) -> Painted {
    if !is_enabled() {
        return Painted::Nothing;
    }
    honse_services::overlay::chrome(ui, body);
    Painted::Body
}

fn body(ui: &mut egui::Ui) {
    let view_id = honse_services::current_view_id();
    let view = View::from_id(view_id);
    let state = crate::career_poll::current_lifecycle_state();
    let face = Face::of(state);

    ui.label(
        egui::RichText::new("SCREEN \u{00b7} DEBUG")
            .font(theme::text::panel_title())
            .color(theme::TEXT_MUTED),
    );
    ui.add_space(6.0);

    if view_id < 0 {
        row(ui, "view", "\u{2014} (poll idle)", theme::TEXT_UNKNOWN);
    } else {
        row(ui, "view", &view_id.to_string(), theme::TEXT);
        match view.label() {
            Some(label) => row(ui, "screen", label, theme::TEXT_SECONDARY),
            None => row(ui, "screen", "UNKNOWN - add to scene_views", theme::CAUTION),
        }
    }

    ui.add_space(4.0);
    separator(ui);
    ui.add_space(4.0);

    row(ui, "state", &format!("{state:?}"), theme::TEXT_SECONDARY);

    let (face_text, face_colour) = match face {
        Face::Live => ("Live \u{00b7} panels painting".to_string(), theme::ACCENT_VALUE),
        Face::Holding => ("Holding \u{00b7} panels dimmed".to_string(), theme::TEXT_HOLDING),
        Face::Away | Face::Off => (format!("{face:?} \u{00b7} panels hidden"), theme::NEGATIVE),
    };
    row(ui, "face", &face_text, face_colour);

    match super::with_snapshot(|s| s.current_turn) {
        Some(turn) => row(ui, "snapshot", &format!("turn {turn}"), theme::TEXT_SECONDARY),
        None => row(ui, "snapshot", "none cached", theme::TEXT_UNKNOWN),
    }

    idle_training_row(ui);
    venus_row(ui);
    venus_row_tree(ui);

    let hooked = honse_services::input_block::is_installed();
    row(
        ui,
        "keys",
        if hooked { "consumed" } else { "LEAKING to game" },
        if hooked { theme::TEXT_SECONDARY } else { theme::NEGATIVE },
    );
}

fn venus_row(ui: &mut egui::Ui) {
    let art = honse_memory::venus_art::report();
    let (text, colour) = if !art.available {
        ("atlas path unresolved".to_string(), theme::TEXT_UNKNOWN)
    } else if art.sprites == 0 {
        (format!("{} lookups, no sprite yet", art.calls), theme::TEXT_UNKNOWN)
    } else if art.placements == 0 {
        (
            format!(
                "{} sprites \u{b7} {} unreadable \u{b7} {} unplaced",
                art.sprites, art.unreadable, art.unplaced
            ),
            theme::CAUTION,
        )
    } else {
        (
            format!(
                "{} sprites \u{b7} {} atlas \u{b7} {} placed",
                art.sprites, art.atlases, art.placements
            ),
            theme::TEXT_SECONDARY,
        )
    };
    row(ui, "venus art", &text, colour);
}

fn venus_row_tree(ui: &mut egui::Ui) {
    let counts = super::with_snapshot(|snapshot| match &snapshot.scenario_state {
        Some(honse_memory::ScenarioState::GrandMasters(gm)) => {
            let slots = gm.observed.fragment_slots().len();
            let coloured = gm.tree.iter().flatten().count();
            let tagged = gm.tree.iter().flatten().filter(|slot| slot.training.is_some()).count();
            Some((slots, coloured, tagged))
        }
        _ => None,
    });
    match counts {
        Some(Some((slots, coloured, tagged))) => row(
            ui,
            "venus",
            &format!("{slots} slots \u{b7} {coloured} coloured \u{b7} {tagged} tagged"),
            if coloured == slots {
                theme::TEXT_SECONDARY
            } else {
                theme::CAUTION
            },
        ),
        Some(None) => row(ui, "venus", "not a Grand Masters run", theme::TEXT_UNKNOWN),
        None => row(ui, "venus", "none cached", theme::TEXT_UNKNOWN),
    }
}

fn idle_training_row(ui: &mut egui::Ui) {
    let Some(countdown) = crate::idle_training::countdown() else {
        row(ui, "idle training", "not polled yet", theme::TEXT_UNKNOWN);
        return;
    };
    let running = countdown.remaining > 0;
    let colour = if running && !crate::idle_training::is_armed() {
        theme::CAUTION
    } else {
        theme::TEXT_SECONDARY
    };
    let value = format!(
        "{} \u{00b7} {}",
        countdown.state.label(),
        super::idle::clock(countdown.remaining)
    );
    row(ui, "idle training", &value, colour);
    trainee_row(ui);
}

fn trainee_row(ui: &mut egui::Ui) {
    let (value, colour) = match crate::idle_training::trainee_card_id() {
        Some(card_id) => {
            let value = match honse_career_meta::chara_id_from_card_id(card_id) {
                Some(chara) => format!("{card_id} \u{00b7} chara {chara}"),
                None => card_id.to_string(),
            };
            (value, theme::TEXT_SECONDARY)
        }
        None => ("none".to_owned(), theme::TEXT_UNKNOWN),
    };
    row(ui, "idle trainee", &value, colour);

    let (line, line_colour) = match crate::idle_training::armed_greeting() {
        Some(greeting) => (greeting.line, theme::TEXT_SECONDARY),
        None => ("default text".to_owned(), theme::TEXT_UNKNOWN),
    };
    row(ui, "idle line", &line, line_colour);
}

fn row(ui: &mut egui::Ui, label: &str, value: &str, colour: egui::Color32) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(theme::text::meta())
                .color(theme::TEXT_FAINT),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value).font(theme::text::meta()).color(colour));
        });
    });
}

fn separator(ui: &mut egui::Ui) {
    let r = ui.available_rect_before_wrap();
    ui.painter()
        .hline(r.left()..=r.right(), r.top(), egui::Stroke::new(1.0, theme::SEPARATOR));
}
