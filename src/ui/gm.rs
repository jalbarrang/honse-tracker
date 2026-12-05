use std::sync::Mutex;

use gm_tokens::domain::{CareerPhase, GoddessColor};
use gm_tokens::tree::VENUS_SPIRIT_INDEX;

use honse_memory::venus_art::Placement;
use honse_memory::{GmState, ScenarioState};
use honse_services::overlay::{theme, Painted};

use super::{egui, with_snapshot, Face};

static ATLASES: Mutex<Vec<Option<egui::TextureHandle>>> = Mutex::new(Vec::new());

const MAX_ADVISORIES: usize = 5;

const TILE: f32 = 21.0;
const TILE_GAP_X: f32 = 4.0;
const TILE_GAP_Y: f32 = 3.0;

const LEVEL_SLOTS: [(usize, usize); 4] = [(0, 8), (8, 12), (12, 14), (14, 15)];

pub fn draw(ui: &mut egui::Ui) -> Painted {
    let live = honse_memory::venus_live();
    let face = super::refreshed_face();
    if !face.visible() {
        return Painted::Nothing;
    }
    with_snapshot(|snapshot| {
        if !snapshot.is_playing {
            return Painted::Nothing;
        }
        let Some(ScenarioState::GrandMasters(gm)) = &snapshot.scenario_state else {
            return Painted::Nothing;
        };
        honse_services::overlay::chrome(ui, |ui| body(ui, gm, live.as_ref(), snapshot.current_turn, face));
        Painted::Body
    })
    .unwrap_or(Painted::Nothing)
}

fn body(ui: &mut egui::Ui, gm: &GmState, live: Option<&honse_memory::LiveVenus>, turn: i32, face: Face) {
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

    goddesses(ui, gm, live);
    separator(ui);
    tree(ui, gm, live);
    separator(ui);
    facilities(ui, gm);
    advisories(ui, gm);
}

fn goddesses(ui: &mut egui::Ui, gm: &GmState, live: Option<&honse_memory::LiveVenus>) {
    ui.horizontal(|ui| {
        for color in GoddessColor::ALL {
            let level = live
                .and_then(|live| live.levels.map(|levels| levels[color.index()]))
                .unwrap_or_else(|| gm.level(color));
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

fn tree(ui: &mut egui::Ui, gm: &GmState, live: Option<&honse_memory::LiveVenus>) {
    let filled = live.map_or_else(|| gm.observed.next_slot_index(), |live| live.filled);
    let next = match filled {
        0..=7 => format!("{filled}/8 filled \u{b7} next slot {}", filled + 1),
        _ => "8/8 filled".to_string(),
    };
    pair_row(ui, "Slots", next, theme::TEXT_SECONDARY);

    pyramid(ui, gm, live);

    let ready = live.map_or_else(
        || gm.ready_to_absorb(),
        |live| live.tree[VENUS_SPIRIT_INDEX as usize].is_some(),
    );
    if ready {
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
        pair_row(
            ui,
            "Unread",
            format!("{} slot(s) unresolved", gm.unresolved_slots),
            theme::CAUTION,
        );
    }
}

fn pyramid(ui: &mut egui::Ui, gm: &GmState, live: Option<&honse_memory::LiveVenus>) {
    let pitch = TILE + TILE_GAP_X;
    let width = 8.0 * TILE + 7.0 * TILE_GAP_X;
    let height = LEVEL_SLOTS.len() as f32 * TILE + (LEVEL_SLOTS.len() - 1) as f32 * TILE_GAP_Y;
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    let placements = honse_memory::venus_art::placements();

    let bottom_left = rect.center().x - width / 2.0;
    let mut centres: [Vec<f32>; 4] = Default::default();
    centres[0] = (0..8).map(|i| bottom_left + i as f32 * pitch + TILE / 2.0).collect();
    for level in 1..4 {
        let below = centres[level - 1].clone();
        centres[level] = below.chunks(2).map(|pair| (pair[0] + pair[1]) / 2.0).collect();
    }

    let painter = ui.painter();
    for (row, level) in (0..LEVEL_SLOTS.len()).rev().enumerate() {
        let (start, end) = LEVEL_SLOTS[level];
        let top = rect.top() + row as f32 * (TILE + TILE_GAP_Y);
        for (column, index) in (start..end).enumerate() {
            let centre = centres[level][column];
            let tile = egui::Rect::from_center_size(egui::pos2(centre, top + TILE / 2.0), egui::vec2(TILE, TILE));
            draw_slot(painter, tile, index, gm, live, &placements);
        }
    }
    ui.add_space(4.0);
}

fn draw_slot(
    painter: &egui::Painter,
    rect: egui::Rect,
    index: usize,
    gm: &GmState,
    live: Option<&honse_memory::LiveVenus>,
    placements: &[Placement],
) {
    let corner = egui::CornerRadius::same(3);
    let observed = live
        .and_then(|live| live.tree.get(index).copied().flatten())
        .or_else(|| gm.tree.get(index).copied().flatten());
    let (fill, stroke) = if let Some(kind) = observed {
        (
            with_alpha(color_tint(kind.color), 235),
            egui::Stroke::new(1.0, color_tint(kind.color)),
        )
    } else if let Some(kind) = gm.run.tree.slot(index) {
        (
            with_alpha(color_tint(kind.color), 60),
            egui::Stroke::new(1.0, with_alpha(color_tint(kind.color), 170)),
        )
    } else {
        (
            with_alpha(theme::TEXT_UNKNOWN, 14),
            egui::Stroke::new(1.0, with_alpha(theme::TEXT_UNKNOWN, 120)),
        )
    };
    painter.rect_filled(rect, corner, fill);
    painter.rect_stroke(rect, corner, stroke, egui::StrokeKind::Inside);

    let Some(placement) = placements.iter().find(|placement| placement.slot as usize == index) else {
        return;
    };
    let Some(texture) = atlas_texture(painter.ctx(), placement.atlas) else {
        return;
    };
    let uv = egui::Rect::from_min_max(
        egui::pos2(placement.uv[0], placement.uv[1]),
        egui::pos2(placement.uv[2], placement.uv[3]),
    );
    painter.image(texture.id(), rect.shrink(2.0), uv, egui::Color32::WHITE);
}

fn atlas_texture(ctx: &egui::Context, index: usize) -> Option<egui::TextureHandle> {
    let mut guard = ATLASES.lock().ok()?;
    if guard.len() <= index {
        guard.resize(index + 1, None);
    }
    if guard[index].is_none() {
        let atlas = honse_memory::venus_art::atlas(index)?;
        guard[index] = Some(upload(ctx, format!("venus-atlas-{index}"), &atlas));
    }
    guard[index].clone()
}

fn upload(ctx: &egui::Context, name: String, atlas: &honse_memory::venus_art::Atlas) -> egui::TextureHandle {
    let image = egui::ColorImage::from_rgba_unmultiplied([atlas.width as usize, atlas.height as usize], &atlas.rgba);
    ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
}

fn with_alpha(color: egui::Color32, alpha: u8) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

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

const fn color_tint(color: GoddessColor) -> egui::Color32 {
    match color {
        GoddessColor::Red => theme::NEGATIVE,
        GoddessColor::Blue => theme::STAT_SPEED,
        GoddessColor::Yellow => theme::CAUTION,
    }
}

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
    fn the_pyramid_covers_each_slot_exactly_once() {
        let mut seen: Vec<usize> = LEVEL_SLOTS.iter().flat_map(|&(start, end)| start..end).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..gm_tokens::tree::SLOT_TOTAL).collect::<Vec<_>>());
        assert_eq!(LEVEL_SLOTS[0], (0, 8), "the bottom row is the eight fragments");
    }

    #[test]
    fn each_parent_sits_between_its_two_children() {
        let pitch = TILE + TILE_GAP_X;
        let bottom: Vec<f32> = (0..8).map(|i| 100.0 + i as f32 * pitch).collect();
        let parents: Vec<f32> = bottom.chunks(2).map(|pair| (pair[0] + pair[1]) / 2.0).collect();
        assert_eq!(parents[0], bottom[0] + pitch / 2.0);
        assert_eq!(parents[3], bottom[6] + pitch / 2.0);
        assert_eq!(
            parents[0] - bottom[0],
            pitch / 2.0,
            "a parent is centred over the gap between its children"
        );
    }

    #[test]
    fn every_goddess_has_a_label_and_a_tint() {
        for color in GoddessColor::ALL {
            assert!(!color_label(color).is_empty());
            assert_ne!(color_tint(color), egui::Color32::TRANSPARENT);
        }
    }

    #[test]
    fn a_captured_atlas_becomes_an_egui_texture() {
        let atlas = honse_memory::venus_art::Atlas {
            width: 2,
            height: 2,
            rgba: vec![255u8; 16],
        };
        let ctx = egui::Context::default();
        let texture = upload(&ctx, "test-atlas".to_string(), &atlas);
        assert_eq!(texture.size(), [2, 2]);
    }
}
