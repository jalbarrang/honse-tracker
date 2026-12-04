use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

use honse_memory::song_catalog::{self, Song};
use honse_memory::ScenarioState;
use honse_services::overlay::{theme, Painted};

use super::{egui, with_snapshot};
use crate::song_plan::{self, Scope};

static OPEN: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicU8 = AtomicU8::new(0);
static CURSOR: AtomicUsize = AtomicUsize::new(0);

#[must_use]
pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

pub fn toggle_open() {
    let open = !is_open();
    OPEN.store(open, Ordering::Release);
    honse_services::overlay::set_panel_interactive("plan", open);
    if open {
        WINDOW.store(0, Ordering::Release);
        CURSOR.store(0, Ordering::Release);
    }
    hlog_info!(target: "training-tracker", "Song planner: {}", if open { "open" } else { "closed" });
}

fn live_window() -> u8 {
    with_snapshot(|snapshot| match &snapshot.scenario_state {
        Some(ScenarioState::GrandLive(perf)) => song_catalog::window_for_cap(perf.caps.dance),
        _ => None,
    })
    .flatten()
    .unwrap_or(1)
    .min(song_catalog::LAST_SONG_WINDOW)
}

fn active_window() -> u8 {
    match WINDOW.load(Ordering::Acquire) {
        0 => live_window(),
        w => w,
    }
}

fn songs() -> Vec<&'static Song> {
    song_catalog::songs_in_window(active_window()).collect()
}

fn cursor_in(len: usize) -> usize {
    CURSOR.load(Ordering::Acquire).min(len.saturating_sub(1))
}

pub fn move_cursor(delta: i32) {
    if !is_open() {
        return;
    }
    let len = songs().len();
    if len == 0 {
        return;
    }
    let next = (cursor_in(len) as i32 + delta).rem_euclid(len as i32);
    CURSOR.store(next as usize, Ordering::Release);
}

pub fn change_window(delta: i32) {
    if !is_open() {
        return;
    }
    let next = (i32::from(active_window()) + delta).clamp(1, i32::from(song_catalog::LAST_SONG_WINDOW));
    WINDOW.store(next as u8, Ordering::Release);
    CURSOR.store(0, Ordering::Release);
}

pub fn toggle_selected() {
    if !is_open() {
        return;
    }
    let songs = songs();
    let Some(song) = songs.get(cursor_in(songs.len())) else {
        return;
    };
    song_plan::toggle(song.id);
    hlog_info!(
        target: "training-tracker",
        "Song planner: {} is now {}",
        song.name,
        if song_plan::is_planned(song.id) { "planned" } else { "skipped" }
    );
}

pub fn toggle_bought_selected() {
    if !is_open() {
        return;
    }
    let songs = songs();
    let Some(song) = songs.get(cursor_in(songs.len())) else {
        return;
    };
    song_plan::toggle_bought(song.id);
    hlog_info!(
        target: "training-tracker",
        "Song planner: {} marked {}",
        song.name,
        if song_plan::is_marked_bought(song.id) { "bought" } else { "not bought" }
    );
}

pub fn reset_window() {
    if !is_open() {
        return;
    }
    let window = active_window();
    song_plan::reset_window(window);
    hlog_info!(target: "training-tracker", "Song planner: concert {window} reset to guide defaults");
}

pub fn draw(ui: &mut egui::Ui) -> Painted {
    if !is_open() {
        return Painted::Nothing;
    }
    honse_services::overlay::chrome(ui, body);
    Painted::Body
}

fn body(ui: &mut egui::Ui) {
    let window = active_window();
    let songs = songs();
    let cursor = cursor_in(songs.len());
    let cap = song_catalog::CONCERT_CAPS[usize::from(window - 1)];

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("PLAN \u{00b7} CONCERT {window}"))
                .font(theme::text::panel_title())
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!("cap {cap}"))
                    .font(theme::text::meta())
                    .color(theme::TEXT_FAINT),
            );
        });
    });
    ui.add_space(6.0);

    let owned = super::owned_songs();
    for (i, song) in songs.iter().enumerate() {
        let response = row(ui, song, i == cursor, owned.has(song.id));
        if response.clicked() {
            CURSOR.store(i, Ordering::Release);
            toggle_selected();
        } else if response.secondary_clicked() {
            CURSOR.store(i, Ordering::Release);
            toggle_bought_selected();
        }
    }

    totals(ui, window, cap, &owned);
    help(ui);
}

fn row(ui: &mut egui::Ui, song: &Song, selected: bool, owned: bool) -> egui::Response {
    let planned = song_plan::is_planned(song.id);
    let highlight = ui.painter().add(egui::Shape::Noop);
    let (mark, mark_colour) = if owned {
        ("\u{25cf}", theme::ACCENT_BRIGHT)
    } else if planned {
        ("\u{25cb}", theme::ACCENT)
    } else {
        ("\u{00d7}", theme::TEXT_UNKNOWN)
    };

    let laid_out = ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(if selected { "\u{203a}" } else { " " })
                .font(theme::text::row_label())
                .color(theme::ACCENT_BRIGHT),
        );
        ui.label(egui::RichText::new(mark).font(theme::text::meta()).color(mark_colour));
        ui.label(egui::RichText::new(song.name).font(theme::text::row_label()).color(
            match (owned, planned, selected) {
                (true, _, _) => theme::TEXT_SECONDARY,
                (false, true, _) => theme::TEXT,
                (false, false, true) => theme::TEXT_SECONDARY,
                (false, false, false) => theme::TEXT_MUTED,
            },
        ));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (text, colour) = if owned {
                ("bought".to_string(), theme::TEXT_FAINT)
            } else if planned {
                (super::token_vector_text(song.cost), theme::TEXT_FAINT)
            } else {
                (super::token_vector_text(song.cost), theme::TEXT_UNKNOWN)
            };
            ui.label(egui::RichText::new(text).font(theme::text::meta()).color(colour));
        });
    });

    let rect = laid_out.response.rect.expand2(egui::vec2(4.0, 1.0));
    let response = ui.interact(rect, ui.id().with(song.id), egui::Sense::click());
    if response.hovered() {
        ui.painter().set(
            highlight,
            egui::epaint::RectShape::filled(rect, egui::CornerRadius::same(theme::RADIUS_ROW), theme::ROW_HIGHLIGHT),
        );
    }
    response
}

fn totals(ui: &mut egui::Ui, window: u8, cap: i32, owned: &song_plan::Owned) {
    ui.add_space(6.0);
    let sep = ui.available_rect_before_wrap();
    ui.painter().hline(
        sep.left()..=sep.right(),
        sep.top(),
        egui::Stroke::new(1.0, theme::SEPARATOR),
    );
    ui.add_space(6.0);

    let required = song_plan::remaining_cost(Scope::Concert(window), owned);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!(
                "{}/{} bought \u{00b7} still need",
                song_plan::owned_count(Scope::Concert(window), owned),
                song_plan::planned_count(Scope::Concert(window))
            ))
            .font(theme::text::meta())
            .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(super::token_vector_text(required))
                    .font(theme::text::meta())
                    .color(theme::TEXT),
            );
        });
    });

    if song_catalog::exceeds_cap(required, cap) {
        ui.label(
            egui::RichText::new("this plan exceeds the concert ceiling")
                .font(theme::text::help())
                .color(theme::NEGATIVE),
        );
    }
}

fn help(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("click plan  \u{00b7}  right-click bought  \u{00b7}  Ctrl+Shift arrows, Space, B, R")
            .font(theme::text::help())
            .color(theme::TEXT_FAINT),
    );
}
