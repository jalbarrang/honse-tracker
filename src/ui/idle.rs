use std::sync::atomic::{AtomicBool, Ordering};

use honse_services::overlay::{theme, Painted};

use super::egui;
use crate::idle_training::{Countdown, IdleState};

static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
    hlog_info!(target: "training-tracker", "Idle training panel: {}", if enabled { "on" } else { "off" });
}

#[must_use]
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn toggle() {
    set_enabled(!is_enabled());
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Report {
    Running { remaining: i64, progress: f32 },
    Ready,
    Nothing,
}

fn report(countdown: Option<Countdown>) -> Report {
    let Some(c) = countdown else {
        return Report::Nothing;
    };
    match c.state {
        IdleState::Playing if c.remaining > 0 => Report::Running {
            remaining: c.remaining,
            progress: c.progress,
        },
        IdleState::Playing | IdleState::Finished => Report::Ready,
        IdleState::Idle | IdleState::LogChecked | IdleState::Unrecognised(_) => Report::Nothing,
    }
}

pub fn draw(ui: &mut egui::Ui) -> Painted {
    if !is_enabled() {
        return Painted::Nothing;
    }
    match report(crate::idle_training::countdown()) {
        Report::Nothing => Painted::Nothing,
        r => {
            honse_services::overlay::chrome(ui, |ui| body(ui, r));
            Painted::Body
        }
    }
}

fn body(ui: &mut egui::Ui, report: Report) {
    ui.label(
        egui::RichText::new("INDEPENDENT TRAINING")
            .font(theme::text::panel_title())
            .color(theme::TEXT_MUTED),
    );
    ui.add_space(6.0);

    match report {
        Report::Running { remaining, progress } => {
            ui.label(
                egui::RichText::new(clock(remaining))
                    .font(theme::text::value_lead())
                    .color(theme::TEXT),
            );
            ui.add_space(5.0);
            gauge(ui, progress, theme::ACCENT);
            ui.add_space(5.0);
            footer(ui, &lands_at(remaining), theme::TEXT_MUTED);
        }
        Report::Ready => {
            ui.label(
                egui::RichText::new("Ready")
                    .font(theme::text::value_lead())
                    .color(theme::ACCENT_VALUE),
            );
            ui.add_space(5.0);
            gauge(ui, 1.0, theme::ACCENT_BRIGHT);
            ui.add_space(5.0);
            footer(ui, "waiting to be collected", theme::TEXT_SECONDARY);
        }
        Report::Nothing => (),
    }

    if matches!(report, Report::Running { .. }) && !crate::idle_training::is_armed() {
        ui.add_space(2.0);
        footer(ui, "no alert armed \u{2014} see the log", theme::CAUTION);
    }
}

fn gauge(ui: &mut egui::Ui, progress: f32, colour: egui::Color32) {
    let height = 6.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    let radius = egui::CornerRadius::same(3);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, theme::ROW_HIGHLIGHT_EDGE);

    let filled = rect.width() * progress.clamp(0.0, 1.0);
    if filled > 0.5 {
        painter.rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(filled, height)),
            radius,
            colour,
        );
    }
}

fn footer(ui: &mut egui::Ui, text: &str, colour: egui::Color32) {
    ui.label(egui::RichText::new(text).font(theme::text::meta()).color(colour));
}

pub(super) fn clock(secs: i64) -> String {
    let secs = secs.max(0);
    format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
}

fn lands_at(remaining: i64) -> String {
    let Some(at) = chrono::Local::now().checked_add_signed(chrono::TimeDelta::seconds(remaining)) else {
        return "lands \u{2014}".to_string();
    };
    format!("lands {}", at.format("%H:%M"))
}

#[cfg(test)]
mod tests {
    use super::{clock, report, Countdown, IdleState, Report};

    fn countdown(state: IdleState, remaining: i64, progress: f32) -> Option<Countdown> {
        Some(Countdown {
            state,
            remaining,
            progress,
        })
    }

    #[test]
    fn a_running_session_counts_down() {
        assert_eq!(
            report(countdown(IdleState::Playing, 900, 0.75)),
            Report::Running {
                remaining: 900,
                progress: 0.75
            }
        );
    }

    #[test]
    fn a_finished_session_reads_ready_whichever_state_it_reports() {
        assert_eq!(report(countdown(IdleState::Playing, 0, 1.0)), Report::Ready);
        assert_eq!(report(countdown(IdleState::Finished, 0, 1.0)), Report::Ready);
    }

    #[test]
    fn nothing_to_report_draws_nothing() {
        assert_eq!(report(None), Report::Nothing);
        for state in [IdleState::Idle, IdleState::LogChecked, IdleState::Unrecognised(7)] {
            assert_eq!(report(countdown(state, 0, 1.0)), Report::Nothing, "{state:?}");
        }
    }

    #[test]
    fn the_clock_matches_the_games_own_shape() {
        assert_eq!(clock(2777), "0:46:17");
        assert_eq!(clock(3600), "1:00:00");
        assert_eq!(clock(0), "0:00:00");
        assert_eq!(clock(-5), "0:00:00", "an overrun never prints a negative");
    }
}
