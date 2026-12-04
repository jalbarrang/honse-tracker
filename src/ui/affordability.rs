use honse_memory::{GrandLivePerformance, GrandLiveSquare, PerformanceTokens, ScenarioState};
use honse_services::overlay::{theme, Painted};

use super::{egui, with_snapshot, Face};

const MAX_ROWS: usize = 8;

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
        if perf.squares.is_empty() {
            return Painted::Nothing;
        }
        honse_services::overlay::chrome(ui, |ui| body(ui, perf, face));
        Painted::Body
    })
    .unwrap_or(Painted::Nothing)
}

fn body(ui: &mut egui::Ui, perf: &GrandLivePerformance, face: Face) {
    ui.set_opacity(face.opacity());

    let affordable = perf.squares.iter().filter(|s| s.affordable).count();
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("LESSONS")
                .font(theme::text::panel_title())
                .color(theme::TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!("{affordable}/{} affordable", perf.squares.len()))
                    .font(theme::text::meta())
                    .color(if affordable > 0 {
                        theme::ACCENT
                    } else {
                        theme::TEXT_FAINT
                    }),
            );
        });
    });
    ui.add_space(6.0);

    for square in perf.squares.iter().take(MAX_ROWS) {
        row(ui, square, &perf.tokens);
    }
    if perf.squares.len() > MAX_ROWS {
        ui.add_space(3.0);
        ui.label(
            egui::RichText::new(format!("+{} more", perf.squares.len() - MAX_ROWS))
                .font(theme::text::help())
                .color(theme::TEXT_FAINT),
        );
    }
}

fn row(ui: &mut egui::Ui, square: &GrandLiveSquare, tokens: &PerformanceTokens) {
    let name = square.name.as_deref().unwrap_or("(unnamed square)");
    let title = if square.is_music {
        format!("\u{266a} {name}")
    } else {
        name.to_string()
    };

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(theme::text::row_label())
                .color(if square.affordable {
                    theme::TEXT
                } else {
                    theme::TEXT_MUTED
                }),
        );
    });

    let (text, colour) = if square.affordable {
        (cost_text(&square.cost), theme::ACCENT_VALUE)
    } else {
        let missing = tokens.shortfall(&square.cost);
        if missing.is_zero() {
            ("locked".to_string(), theme::TEXT_UNKNOWN)
        } else {
            (format!("need {}", cost_text(&missing)), theme::CAUTION)
        }
    };
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(egui::RichText::new(text).font(theme::text::meta()).color(colour));
    });
    ui.add_space(4.0);
}

fn cost_text(tokens: &PerformanceTokens) -> String {
    super::token_vector_text(tokens.to_vector())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(d: i32, p: i32, vo: i32, vi: i32, m: i32) -> PerformanceTokens {
        PerformanceTokens {
            dance: d,
            passion: p,
            vocal: vo,
            visual: vi,
            mental: m,
        }
    }

    #[test]
    fn cost_lists_only_non_zero_tokens() {
        assert_eq!(cost_text(&tokens(32, 0, 0, 12, 0)), "Da32 Vi12");
        assert_eq!(cost_text(&tokens(0, 0, 32, 0, 12)), "Vo32 Co12");
    }

    #[test]
    fn an_empty_cost_is_a_dash_not_a_blank() {
        assert_eq!(cost_text(&tokens(0, 0, 0, 0, 0)), "\u{2014}");
    }

    #[test]
    fn shortfall_counts_only_what_is_missing() {
        let have = tokens(10, 10, 10, 10, 10);
        let cost = tokens(32, 0, 0, 12, 0);
        assert_eq!(have.shortfall(&cost), tokens(22, 0, 0, 2, 0));
    }

    #[test]
    fn covered_costs_leave_nothing_missing() {
        let have = tokens(50, 50, 50, 50, 50);
        assert!(have.shortfall(&tokens(32, 0, 0, 12, 0)).is_zero());
    }
}
