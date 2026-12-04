use honse_memory::{song_catalog, GrandLivePerformance, NextSongStatus, ScenarioState};
use honse_services::overlay::{theme, Painted};

use super::{egui, with_snapshot, Face};
use crate::song_plan::Scope;

pub fn draw(ui: &mut egui::Ui) -> Painted {
    let face = super::refreshed_face();
    if !face.visible() {
        return Painted::Nothing;
    }
    with_snapshot(|snapshot| {
        if !snapshot.is_playing {
            return Painted::Nothing;
        }
        let Some(ScenarioState::GrandLive(perf)) = &snapshot.scenario_state else {
            return Painted::Nothing;
        };
        honse_services::overlay::chrome(ui, |ui| body(ui, perf, face));
        Painted::Body
    })
    .unwrap_or(Painted::Nothing)
}

fn body(ui: &mut egui::Ui, perf: &GrandLivePerformance, face: Face) {
    ui.set_opacity(face.opacity());
    ui.label(
        egui::RichText::new("PERFORMANCE")
            .font(theme::text::panel_title())
            .color(theme::TEXT_MUTED),
    );
    ui.add_space(6.0);

    let caps = perf.caps.labelled();
    for (i, (label, value)) in perf.tokens.labelled().into_iter().enumerate() {
        row(ui, label, value, caps[i].1);
    }

    next_song_row(ui, perf.next_song);
    concert_plan(ui, perf);
}

fn next_song_row(ui: &mut egui::Ui, status: NextSongStatus) {
    let (value, colour) = match status {
        NextSongStatus::Available => ("available now".to_string(), theme::ACCENT_VALUE),
        NextSongStatus::Techniques { bought, required } => {
            (format!("{bought}/{required} techniques"), theme::TEXT_SECONDARY)
        }
        NextSongStatus::Unknown => ("tracking after next song".to_string(), theme::TEXT_FAINT),
        NextSongStatus::Complete => ("all songs bought".to_string(), theme::ACCENT_VALUE),
    };
    ui.add_space(4.0);
    summary_row(ui, "Next song", value, colour);
}

fn concert_plan(ui: &mut egui::Ui, perf: &GrandLivePerformance) {
    let Some(window) = song_catalog::window_for_cap(perf.caps.dance) else {
        return;
    };
    let owned = crate::song_plan::owned_from(perf.owned.iter().filter_map(|s| s.name.as_deref()));

    ui.add_space(8.0);
    let sep = ui.available_rect_before_wrap();
    ui.painter().hline(
        sep.left()..=sep.right(),
        sep.top(),
        egui::Stroke::new(1.0, theme::SEPARATOR),
    );
    ui.add_space(7.0);

    let tokens = perf.tokens.to_vector();
    let settled = plan_block(ui, &concert_name(window), window, &owned, tokens);

    if settled {
        let next = window + 1;
        if song_catalog::has_songs(next) {
            ui.add_space(6.0);
            plan_block(ui, &format!("SAVING FOR {}", concert_name(next)), next, &owned, tokens);
        }
    }
}

fn concert_name(window: u8) -> String {
    if song_catalog::has_songs(window) {
        format!("CONCERT {window}")
    } else {
        "GRAND CONCERT".to_string()
    }
}

fn plan_block(
    ui: &mut egui::Ui,
    title: &str,
    window: u8,
    owned: &crate::song_plan::Owned,
    tokens: song_catalog::TokenVector,
) -> bool {
    let scope = Scope::Through(window);
    let outstanding = crate::song_plan::outstanding(scope, owned);
    let required = crate::song_plan::remaining_cost(scope, owned);
    let missing = song_catalog::shortfall(required, tokens);

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(theme::text::section())
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{}/{} bought",
                    crate::song_plan::owned_count(scope, owned),
                    crate::song_plan::planned_count(scope)
                ))
                .font(theme::text::meta())
                .color(theme::TEXT_FAINT),
            );
        });
    });

    if outstanding.is_empty() {
        summary_row(ui, "", "all bought".to_string(), theme::ACCENT_VALUE);
        return true;
    }

    for song in outstanding.iter().take(MAX_OUTSTANDING) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(song.name)
                    .font(theme::text::meta())
                    .color(theme::TEXT_SECONDARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(super::token_vector_text(song.cost))
                        .font(theme::text::meta())
                        .color(theme::TEXT_FAINT),
                );
            });
        });
    }
    if outstanding.len() > MAX_OUTSTANDING {
        ui.label(
            egui::RichText::new(format!("+{} more", outstanding.len() - MAX_OUTSTANDING))
                .font(theme::text::help())
                .color(theme::TEXT_FAINT),
        );
    }

    if outstanding.len() > 1 {
        summary_row(ui, "total", super::token_vector_text(required), theme::TEXT);
    }

    if missing.iter().all(|&v| v == 0) {
        summary_row(ui, "", "affordable now".to_string(), theme::ACCENT_VALUE);
    } else {
        summary_row(ui, "short", super::token_vector_text(missing), theme::CAUTION);
    }

    if song_catalog::exceeds_cap(required, song_catalog::CONCERT_CAPS[usize::from(window - 1)]) {
        ui.label(
            egui::RichText::new("exceeds that concert's ceiling")
                .font(theme::text::help())
                .color(theme::NEGATIVE),
        );
    }
    false
}

const MAX_OUTSTANDING: usize = 5;

fn summary_row(ui: &mut egui::Ui, label: &str, value: String, colour: egui::Color32) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(theme::text::meta())
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value).font(theme::text::meta()).color(colour));
        });
    });
}

fn row(ui: &mut egui::Ui, label: &str, value: i32, cap: i32) {
    let capped = cap > 0 && value >= cap;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(theme::text::row_label())
                .color(if capped { theme::TEXT } else { theme::TEXT_SECONDARY }),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if cap > 0 {
                ui.label(
                    egui::RichText::new(format!("/{cap}"))
                        .font(theme::text::unit())
                        .color(theme::TEXT_FAINT),
                );
            }
            ui.label(
                egui::RichText::new(value.to_string())
                    .font(theme::text::value())
                    .color(if capped { theme::CAUTION } else { theme::TEXT }),
            );
        });
    });
}
