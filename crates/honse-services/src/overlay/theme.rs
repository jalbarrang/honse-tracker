use egui::{Color32, FontFamily, FontId, TextStyle};

pub const PANEL: Color32 = Color32::from_rgba_premultiplied(10, 13, 17, 235);
pub const BORDER: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);
pub const SEPARATOR: Color32 = Color32::from_rgba_premultiplied(18, 18, 18, 18);
pub const ROW_HIGHLIGHT: Color32 = Color32::from_rgba_premultiplied(0, 21, 21, 26);
pub const ROW_HIGHLIGHT_EDGE: Color32 = Color32::from_rgba_premultiplied(0, 50, 50, 61);

pub const TEXT: Color32 = Color32::from_rgb(0xe9, 0xed, 0xf3);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xc0, 0xc9, 0xd4);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x7d, 0x88, 0x95);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x59, 0x63, 0x6f);
pub const TEXT_HOLDING: Color32 = Color32::from_rgb(0xa8, 0xb2, 0xbd);
pub const TEXT_UNKNOWN: Color32 = Color32::from_rgb(0x4d, 0x57, 0x65);

pub const ACCENT: Color32 = Color32::from_rgb(0, 210, 211);
pub const ACCENT_BRIGHT: Color32 = Color32::from_rgb(54, 222, 222);
pub const ACCENT_VALUE: Color32 = Color32::from_rgb(93, 233, 233);
pub const CAUTION: Color32 = Color32::from_rgb(244, 163, 75);
pub const WARN_RATE: Color32 = Color32::from_rgb(255, 155, 127);
pub const NEGATIVE: Color32 = Color32::from_rgb(255, 145, 137);

pub const STAT_SPEED: Color32 = Color32::from_rgb(82, 169, 254);
pub const STAT_STAMINA: Color32 = Color32::from_rgb(243, 121, 134);
pub const STAT_POWER: Color32 = Color32::from_rgb(231, 139, 48);
pub const STAT_GUTS: Color32 = Color32::from_rgb(225, 124, 194);
pub const STAT_WIT: Color32 = Color32::from_rgb(67, 192, 122);

#[must_use]
pub const fn stat_hue(slot: usize) -> Color32 {
    match slot {
        0 => STAT_SPEED,
        1 => STAT_STAMINA,
        2 => STAT_POWER,
        3 => STAT_GUTS,
        _ => STAT_WIT,
    }
}

pub const RADIUS_PANEL: u8 = 7;
pub const RADIUS_ROW: u8 = 4;
pub const WIDTH_NARROW: f32 = 356.0;
pub const WIDTH_WIDE: f32 = 380.0;
pub const GAP: f32 = 24.0;
pub const HOLDING_OPACITY: f32 = 0.62;

pub const TITLE_BAR_HEIGHT: f32 = 26.0;

pub mod text {
    use super::{FontFamily, FontId};

    #[must_use]
    pub fn panel_title() -> FontId {
        FontId::new(10.5, FontFamily::Proportional)
    }
    #[must_use]
    pub fn section() -> FontId {
        FontId::new(9.0, FontFamily::Proportional)
    }
    #[must_use]
    pub fn row_label() -> FontId {
        FontId::new(11.0, FontFamily::Proportional)
    }
    #[must_use]
    pub fn value() -> FontId {
        FontId::new(12.5, FontFamily::Monospace)
    }
    #[must_use]
    pub fn value_lead() -> FontId {
        FontId::new(15.0, FontFamily::Monospace)
    }
    #[must_use]
    pub fn unit() -> FontId {
        FontId::new(10.0, FontFamily::Monospace)
    }
    #[must_use]
    pub fn meta() -> FontId {
        FontId::new(10.5, FontFamily::Monospace)
    }
    #[must_use]
    pub fn help() -> FontId {
        FontId::new(11.5, FontFamily::Proportional)
    }
}

pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    for role in [TextStyle::Body, TextStyle::Button, TextStyle::Small] {
        style
            .text_styles
            .insert(role, FontId::new(12.5, FontFamily::Proportional));
    }

    let v = &mut style.visuals;
    v.dark_mode = true;
    v.override_text_color = Some(TEXT);
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = PANEL;
    v.window_stroke = egui::Stroke::new(1.0, BORDER);
    v.window_corner_radius = egui::CornerRadius::same(RADIUS_PANEL);
    v.window_shadow = egui::Shadow::NONE;
    v.popup_shadow = egui::Shadow::NONE;

    style.spacing.item_spacing = egui::vec2(9.0, 1.0);
    style.spacing.window_margin = egui::Margin::symmetric(14, 10);

    ctx.set_style(style);
}
