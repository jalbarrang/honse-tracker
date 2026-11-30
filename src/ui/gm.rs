//! Grand Masters — the token tree, the goddesses and the guide's advisories.
//!
//! The only panel that speaks to the Venus scenario. Everything it prints comes
//! from [`GmState`]: the packet's own view of the tree, the event log replayed
//! by the `gm-tokens` crate, and the rules of thumb that crate derives from it.
//!
//! # Two trees, and why the observed one wins
//!
//! `GmState::observed` is the tree as the game has it: which bottom slots hold a
//! fragment, and whether the absorbed goddess is in slot 15. `GmState::run.tree`
//! is a *prediction* of the merged slots the bottom row would produce, from the
//! guide's inheritance rules with a fixed seed — useful for "what color does
//! this burst come out as", and wrong to print as fact about slots that are
//! already filled. Slot counts and the absorb gate read the observed tree; only
//! the predicted color falls back to the prediction.
//!
//! # Nothing is invented when the game says nothing
//!
//! An unresolved slot count, a missing master row, or a snapshot taken before
//! the first diff all print as what they are, not as zeros. The training panel
//! holds the same rule for failure rates and for the same reason: an empty
//! number is read as data.

use gm_tokens::domain::{CareerPhase, GoddessColor};

use honse_services::overlay::{theme, Painted};

use super::{egui, with_snapshot, Face};
use crate::memory_reader::{GmState, ScenarioState};

/// Advisories printed before the panel counts the rest. The guide's list is
/// short, but it is not fixed-length.
const MAX_ADVISORIES: usize = 5;

/// Draw the panel. `Painted::Nothing` outside a Grand Masters run, which leaves
/// it off screen entirely.
pub fn draw(ui: &mut egui::Ui) -> Painted {
    let face = super::refreshed_face();
    if !face.visible() {
        return Painted::Nothing;
    }
    with_snapshot(|snapshot| {
        if !snapshot.is_playing {
            return Painted::Nothing;
        }
        let Some(ScenarioState::GrandMasters(gm)) = &snapshot.scenario_state else {
            return Painted::Nothing; // not Grand Masters — nothing to say
        };
        honse_services::overlay::chrome(ui, |ui| body(ui, gm, snapshot.current_turn, face));
        Painted::Body
    })
    .unwrap_or(Painted::Nothing)
}

fn body(ui: &mut egui::Ui, gm: &GmState, turn: i32, face: Face) {
    ui.set_opacity(face.opacity());
    ui.label(
        egui::RichText::new("GRAND MASTERS")
            .font(theme::text::panel_title())
            .color(theme::TEXT_MUTED),
    );
    ui.label(
        egui::RichText::new(format!("{} \u{b7} turn {turn}", phase_label(gm.phase())))
            .font(theme::text::meta())
            .color(theme::TEXT_FAINT),
    );
    ui.add_space(6.0);

    goddesses(ui, gm);
    separator(ui);
    tree(ui, gm);
    separator(ui);
    facilities(ui, gm);
    advisories(ui, gm);
}

/// Insight level per goddess, with the burst counts that produced them.
///
/// A level is capped at 5 by the game, so the number alone would hide a run
/// that has kept bursting the same goddess.
fn goddesses(ui: &mut egui::Ui, gm: &GmState) {
    ui.horizontal(|ui| {
        for color in GoddessColor::ALL {
            let level = gm.run.goddess_levels[color.index()];
            let bursts = gm.run.bursts.iter().filter(|b| b.color == color).count();
            ui.label(
                egui::RichText::new(color_label(color))
                    .font(theme::text::row_label())
                    .color(color_tint(color)),
            );
            ui.label(
                egui::RichText::new(format!("{level}"))
                    .font(theme::text::value())
                    .color(if level > 0 { theme::TEXT } else { theme::TEXT_UNKNOWN }),
            );
            ui.label(
                egui::RichText::new(format!("\u{d7}{bursts}"))
                    .font(theme::text::unit())
                    .color(theme::TEXT_FAINT),
            );
            ui.add_space(10.0);
        }
    });
}

/// Slots filled, what happens next, and whether the game is offering a burst.
fn tree(ui: &mut egui::Ui, gm: &GmState) {
    // The bottom row is slots 0..=7; anything past it is a merge the packet
    // reports but the fragment tables do not describe.
    let filled = gm.observed.next_slot_index();
    let next = match filled {
        0..=7 => format!("{filled}/8 filled \u{b7} next slot {}", filled + 1),
        _ => "8/8 filled".to_string(),
    };
    pair_row(ui, "Slots", next, theme::TEXT_SECONDARY);

    if gm.ready_to_absorb() {
        // The game's own gate: a goddess in slot 15 means a burst is available.
        let color = gm
            .burst_color()
            .map_or(String::new(), |c| format!(" \u{2192} {}", color_label(c)));
        pair_row(ui, "Burst", format!("ready{color}"), theme::ACCENT_VALUE);
    } else {
        let predicted = gm
            .burst_color()
            .map_or_else(|| "\u{2014}".to_string(), |c| format!("{} (predicted)", color_label(c)));
        pair_row(ui, "Burst", predicted, theme::TEXT_FAINT);
    }

    if gm.unresolved_slots > 0 {
        // A slot the master tables could not name is on the tree and not in the
        // run's own totals. Saying so is what keeps the facility numbers honest.
        pair_row(
            ui,
            "Unread",
            format!("{} slot(s) unresolved", gm.unresolved_slots),
            theme::CAUTION,
        );
    }
}

/// Facility points and the level they reach. Two rows of three: six facilities
/// do not fit across one.
fn facilities(ui: &mut egui::Ui, gm: &GmState) {
    ui.add_space(4.0);
    for chunk in [0..3, 3..6] {
        ui.horizontal(|ui| {
            for i in chunk {
                let info = &gm.run.facilities[i];
                ui.label(
                    egui::RichText::new(short_name(i))
                        .font(theme::text::meta())
                        .color(theme::TEXT_MUTED),
                );
                ui.label(
                    egui::RichText::new(format!("{}/{level}", info.points, level = info.level))
                        .font(theme::text::meta())
                        .color(if info.points > 0 {
                            theme::TEXT_SECONDARY
                        } else {
                            theme::TEXT_UNKNOWN
                        }),
                );
                ui.add_space(10.0);
            }
        });
    }
}

/// The guide's rules of thumb. Warnings keep their colour: they are the lines
/// that change what to do next turn.
fn advisories(ui: &mut egui::Ui, gm: &GmState) {
    if gm.advisories.is_empty() {
        return;
    }
    ui.add_space(8.0);
    for advisory in gm.advisories.iter().take(MAX_ADVISORIES) {
        let (colour, prefix) = match advisory.kind {
            gm_tokens::advisories::AdvisoryKind::Warning => (theme::CAUTION, "! "),
            gm_tokens::advisories::AdvisoryKind::Info => (theme::TEXT_FAINT, "\u{b7} "),
        };
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!("{prefix}{}", advisory.message))
                    .font(theme::text::help())
                    .color(colour),
            )
            .wrap(),
        );
    }
    if gm.advisories.len() > MAX_ADVISORIES {
        ui.label(
            egui::RichText::new(format!("+{} more", gm.advisories.len() - MAX_ADVISORIES))
                .font(theme::text::help())
                .color(theme::TEXT_FAINT),
        );
    }
}

fn separator(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        rect.left()..=rect.right(),
        rect.top(),
        egui::Stroke::new(1.0, theme::SEPARATOR),
    );
    ui.add_space(6.0);
}

/// A label on the left and its value on the right.
fn pair_row(ui: &mut egui::Ui, label: &str, value: String, colour: egui::Color32) {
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

fn color_label(color: GoddessColor) -> &'static str {
    match color {
        GoddessColor::Red => "Red",
        GoddessColor::Blue => "Blue",
        GoddessColor::Yellow => "Yellow",
    }
}

/// The goddesses have no theme entry of their own; these are the nearest
/// existing tokens, so a palette change moves them with everything else.
const fn color_tint(color: GoddessColor) -> egui::Color32 {
    match color {
        GoddessColor::Red => theme::NEGATIVE,
        GoddessColor::Blue => theme::STAT_SPEED,
        GoddessColor::Yellow => theme::CAUTION,
    }
}

/// `TrainingType` has no display names in the crate, and its index order is the
/// order the guide's facility rows use.
const fn short_name(index: usize) -> &'static str {
    match index {
        0 => "Spd",
        1 => "Sta",
        2 => "Pow",
        3 => "Gut",
        4 => "Wit",
        _ => "SP",
    }
}

const fn phase_label(phase: CareerPhase) -> &'static str {
    match phase {
        CareerPhase::Junior => "Junior",
        CareerPhase::Classic => "Classic",
        CareerPhase::Senior => "Senior",
        CareerPhase::UraFinale => "Finale",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_facility_has_a_short_name() {
        for i in 0..6 {
            assert!(!short_name(i).is_empty(), "facility {i}");
        }
    }

    #[test]
    fn every_goddess_has_a_label_and_a_tint() {
        for color in GoddessColor::ALL {
            assert!(!color_label(color).is_empty());
            assert_ne!(color_tint(color), egui::Color32::TRANSPARENT);
        }
    }
}
