use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use once_cell::sync::Lazy;
use parking_lot::Mutex;

pub mod theme;

#[cfg(windows)]
mod d3d11_state;
#[cfg(windows)]
mod render;

pub type DrawFn = Box<dyn FnMut(&mut egui::Ui) -> Painted + Send>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Painted {
    Body,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Anchor {
    pub const ALL: [Self; 4] = [Self::TopLeft, Self::TopRight, Self::BottomRight, Self::BottomLeft];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name() == name)
    }

    const fn align(self) -> egui::Align2 {
        match self {
            Self::TopLeft => egui::Align2::LEFT_TOP,
            Self::TopRight => egui::Align2::RIGHT_TOP,
            Self::BottomLeft => egui::Align2::LEFT_BOTTOM,
            Self::BottomRight => egui::Align2::RIGHT_BOTTOM,
        }
    }

    const fn signed(self, offset: egui::Vec2) -> egui::Vec2 {
        match self {
            Self::TopLeft => egui::vec2(offset.x, offset.y),
            Self::TopRight => egui::vec2(-offset.x, offset.y),
            Self::BottomLeft => egui::vec2(offset.x, -offset.y),
            Self::BottomRight => egui::vec2(-offset.x, -offset.y),
        }
    }
}

struct Panel {
    id: &'static str,
    anchor: Anchor,
    offset: egui::Vec2,
    width: f32,
    draw: DrawFn,
    rect: egui::Rect,
    home: (Anchor, egui::Vec2),
    interactive: bool,
}

static PANELS: Lazy<Mutex<Vec<Panel>>> = Lazy::new(|| Mutex::new(Vec::new()));
static ENABLED: AtomicBool = AtomicBool::new(true);

#[derive(Default)]
struct Drag {
    panel: Option<&'static str>,
    finished: Option<&'static str>,
}

static DRAGGING: Lazy<Mutex<Drag>> = Lazy::new(|| Mutex::new(Drag::default()));

static TITLE_HOVER: AtomicBool = AtomicBool::new(false);

#[must_use]
pub fn panel_ids() -> Vec<&'static str> {
    PANELS.lock().iter().map(|p| p.id).collect()
}

#[must_use]
pub fn placement(id: &str) -> Option<(Anchor, egui::Vec2)> {
    PANELS.lock().iter().find(|p| p.id == id).map(|p| (p.anchor, p.offset))
}

pub fn set_placement(id: &str, anchor: Anchor, offset: egui::Vec2) {
    if let Some(panel) = PANELS.lock().iter_mut().find(|p| p.id == id) {
        panel.anchor = anchor;
        panel.offset = inset(offset);
    }
}

fn inset(offset: egui::Vec2) -> egui::Vec2 {
    egui::vec2(offset.x.max(0.0), offset.y.max(0.0))
}

fn clamp_into(rect: egui::Rect, screen: egui::Rect) -> egui::Rect {
    let dx = if rect.left() < screen.left() {
        screen.left() - rect.left()
    } else if rect.right() > screen.right() {
        screen.right() - rect.right()
    } else {
        0.0
    };
    let dy = if rect.top() < screen.top() {
        screen.top() - rect.top()
    } else if rect.bottom() > screen.bottom() {
        screen.bottom() - rect.bottom()
    } else {
        0.0
    };
    rect.translate(egui::vec2(dx, dy))
}

fn placement_from_rect(rect: egui::Rect, screen: egui::Rect) -> (Anchor, egui::Vec2) {
    let rect = clamp_into(rect, screen);
    let centre = rect.center();
    let anchor = match (centre.x < screen.center().x, centre.y < screen.center().y) {
        (true, true) => Anchor::TopLeft,
        (false, true) => Anchor::TopRight,
        (true, false) => Anchor::BottomLeft,
        (false, false) => Anchor::BottomRight,
    };
    let offset = match anchor {
        Anchor::TopLeft => egui::vec2(rect.left() - screen.left(), rect.top() - screen.top()),
        Anchor::TopRight => egui::vec2(screen.right() - rect.right(), rect.top() - screen.top()),
        Anchor::BottomLeft => egui::vec2(rect.left() - screen.left(), screen.bottom() - rect.bottom()),
        Anchor::BottomRight => egui::vec2(screen.right() - rect.right(), screen.bottom() - rect.bottom()),
    };
    (anchor, inset(offset))
}

pub fn set_panel_interactive(id: &str, interactive: bool) {
    if let Some(panel) = PANELS.lock().iter_mut().find(|p| p.id == id) {
        panel.interactive = interactive;
    }
}

#[must_use]
pub fn take_moved_panel() -> Option<&'static str> {
    DRAGGING.lock().finished.take()
}

pub fn reset_all_placements() {
    for panel in PANELS.lock().iter_mut() {
        let (anchor, offset) = panel.home;
        panel.anchor = anchor;
        panel.offset = offset;
    }
}

pub fn register_panel(
    id: &'static str,
    anchor: Anchor,
    offset: egui::Vec2,
    width: f32,
    draw: impl FnMut(&mut egui::Ui) -> Painted + Send + 'static,
) {
    PANELS.lock().push(Panel {
        id,
        anchor,
        offset,
        width,
        draw: Box::new(draw),
        rect: egui::Rect::ZERO,
        home: (anchor, offset),
        interactive: false,
    });
}

pub fn chrome(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
        .corner_radius(egui::CornerRadius::same(theme::RADIUS_PANEL))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
}

#[must_use]
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

const FAILURE_LIMIT: u32 = 300;

static CONSECUTIVE_FAILURES: AtomicU32 = AtomicU32::new(0);
static DISABLED_BY_FAILURE: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
static CONTEXT: Lazy<egui::Context> = Lazy::new(|| {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    ctx
});

#[cfg(windows)]
static PAINTER: Lazy<Mutex<Option<render::Painter>>> = Lazy::new(|| Mutex::new(None));

#[cfg(windows)]
pub(crate) fn present(swapchain: *mut c_void) {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::IDXGISwapChain;

    if swapchain.is_null() || !is_enabled() || DISABLED_BY_FAILURE.load(Ordering::Acquire) {
        crate::pointer::set_capturing(false);
        return;
    }
    let Some(swapchain) = (unsafe { IDXGISwapChain::from_raw_borrowed(&swapchain) }) else {
        return;
    };

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| paint_frame(swapchain)));
    match result {
        Ok(Ok(())) => {
            CONSECUTIVE_FAILURES.store(0, Ordering::Release);
        }
        Ok(Err(err)) => note_failure(&format!("{err}")),
        Err(_) => note_failure("panic in overlay paint"),
    }
}

#[cfg(not(windows))]
pub(crate) fn present(_swapchain: *mut c_void) {}

#[cfg(windows)]
fn note_failure(what: &str) {
    let n = CONSECUTIVE_FAILURES.fetch_add(1, Ordering::AcqRel) + 1;
    if n == 1 || n.is_multiple_of(60) {
        log::warn!("honse-services: overlay render failed ({n} in a row): {what}");
    }
    if n >= FAILURE_LIMIT && !DISABLED_BY_FAILURE.swap(true, Ordering::AcqRel) {
        log::error!("honse-services: overlay disabled after {FAILURE_LIMIT} consecutive render failures");
        *PAINTER.lock() = None;
    }
}

#[cfg(windows)]
fn paint_frame(swapchain: &windows::Win32::Graphics::Dxgi::IDXGISwapChain) -> windows::core::Result<()> {
    let mut guard = PAINTER.lock();
    if guard.is_none() {
        *guard = Some(unsafe { render::Painter::new(swapchain) }?);
        log::info!("honse-services: overlay painter created");
        if let Some(hwnd) = unsafe { render::output_window(swapchain) } {
            crate::input_block::note_render_window(hwnd);
        }
    }
    let painter = guard.as_mut().expect("painter created above");

    let (width, height) = unsafe { render::Painter::backbuffer_size(swapchain) }?;
    if width == 0 || height == 0 {
        return Ok(());
    }

    let ctx = &*CONTEXT;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width as f32, height as f32));
    let input = egui::RawInput {
        screen_rect: Some(screen),
        events: pointer_events(screen),
        modifiers: current_modifiers(),
        ..Default::default()
    };

    let full_output = ctx.run(input, |ctx| draw_panels(ctx, screen));

    let capturing =
        ctx.is_pointer_over_area() || DRAGGING.lock().panel.is_some() || TITLE_HOVER.load(Ordering::Acquire);
    crate::pointer::set_capturing(capturing);

    let (output, _platform, _viewports) = egui_directx11::split_output(full_output);

    unsafe { painter.paint(swapchain, ctx, output) }
}

#[cfg(windows)]
fn pointer_events(screen: egui::Rect) -> Vec<egui::Event> {
    use crate::pointer::PointerEvent;

    let modifiers = current_modifiers();
    let scale = match crate::input_block::client_size() {
        Some((w, h)) => egui::vec2(screen.width() / w, screen.height() / h),
        None => egui::Vec2::splat(1.0),
    };
    let map = |p: egui::Pos2| egui::pos2(p.x * scale.x, p.y * scale.y);

    crate::pointer::take()
        .into_iter()
        .map(|event| match event {
            PointerEvent::Moved(pos) => egui::Event::PointerMoved(map(pos)),
            PointerEvent::Button { pos, button, pressed } => egui::Event::PointerButton {
                pos: map(pos),
                button,
                pressed,
                modifiers,
            },
            PointerEvent::Wheel(notches) => egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, notches),
                modifiers,
            },
            PointerEvent::Gone => egui::Event::PointerGone,
        })
        .collect()
}

#[cfg(windows)]
fn current_modifiers() -> egui::Modifiers {
    let mods = crate::input_block::held_mods();
    let held = |bit: u8| mods & bit != 0;
    egui::Modifiers {
        alt: held(crate::hotkeys::MOD_ALT),
        ctrl: held(crate::hotkeys::MOD_CTRL),
        shift: held(crate::hotkeys::MOD_SHIFT),
        mac_cmd: false,
        command: held(crate::hotkeys::MOD_CTRL),
    }
}

#[cfg(windows)]
fn drag_step(panels: &mut [Panel], screen: egui::Rect, down: bool, delta: egui::Vec2) {
    let mut drag = DRAGGING.lock();
    let Some(id) = drag.panel else {
        return;
    };
    if !down {
        drag.panel = None;
        drag.finished = Some(id);
        return;
    }
    if let Some(panel) = panels.iter_mut().find(|p| p.id == id) {
        let (anchor, offset) = placement_from_rect(panel.rect.translate(delta), screen);
        panel.anchor = anchor;
        panel.offset = offset;
    }
}

#[cfg(windows)]
fn draw_panels(ctx: &egui::Context, screen: egui::Rect) {
    let (pointer, pressed, down, delta) = ctx.input(|i| {
        (
            i.pointer.interact_pos(),
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.delta(),
        )
    });

    let mut panels = PANELS.lock();
    drag_step(&mut panels, screen, down, delta);
    TITLE_HOVER.store(false, Ordering::Release);

    for panel in panels.iter_mut() {
        let anchor = panel.anchor;
        let width = panel.width;
        let id = panel.id;
        let interactive = panel.interactive;
        let draw = &mut panel.draw;
        let response = egui::Area::new(egui::Id::new(("honse-overlay", id)))
            .anchor(anchor.align(), anchor.signed(panel.offset))
            .interactable(interactive)
            .constrain_to(screen)
            .show(ctx, |ui| {
                ui.set_width(width);
                draw(ui)
            });

        if response.inner == Painted::Nothing {
            panel.rect = egui::Rect::ZERO;
            continue;
        }

        let rect = response.response.rect;
        panel.rect = rect;

        let (anchor, offset) = placement_from_rect(rect, screen);
        panel.anchor = anchor;
        panel.offset = offset;

        let strip = title_strip(rect);
        let hovered = pointer.is_some_and(|pos| strip.contains(pos));
        let dragging = DRAGGING.lock().panel == Some(id);
        if hovered {
            TITLE_HOVER.store(true, Ordering::Release);
            let mut drag = DRAGGING.lock();
            if pressed && drag.panel.is_none() {
                drag.panel = Some(id);
            }
        }
        if hovered || dragging {
            handle_cue(ctx, id, strip, dragging);
        }
    }
}

#[cfg(windows)]
fn title_strip(rect: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), theme::TITLE_BAR_HEIGHT))
}

#[cfg(windows)]
fn handle_cue(ctx: &egui::Context, id: &str, strip: egui::Rect, dragging: bool) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new(("honse-overlay-handle", id)),
    ));
    let colour = if dragging {
        theme::ACCENT_BRIGHT
    } else {
        theme::TEXT_FAINT
    };
    painter.hline(
        strip.left()..=strip.right(),
        strip.bottom() - 1.0,
        egui::Stroke::new(if dragging { 2.0 } else { 1.0 }, colour),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_offsets_point_inward_from_every_corner() {
        let d = egui::vec2(24.0, 16.0);
        assert_eq!(Anchor::TopLeft.signed(d), egui::vec2(24.0, 16.0));
        assert_eq!(Anchor::TopRight.signed(d), egui::vec2(-24.0, 16.0));
        assert_eq!(Anchor::BottomLeft.signed(d), egui::vec2(24.0, -16.0));
        assert_eq!(Anchor::BottomRight.signed(d), egui::vec2(-24.0, -16.0));
    }

    #[test]
    fn overlay_is_enabled_by_default() {
        assert!(is_enabled());
    }

    #[test]
    fn a_screen_delta_becomes_an_inset_delta_for_every_corner() {
        let drag = egui::vec2(10.0, 6.0);
        assert_eq!(Anchor::TopLeft.signed(drag), egui::vec2(10.0, 6.0));
        assert_eq!(Anchor::TopRight.signed(drag), egui::vec2(-10.0, 6.0));
        assert_eq!(Anchor::BottomLeft.signed(drag), egui::vec2(10.0, -6.0));
        assert_eq!(Anchor::BottomRight.signed(drag), egui::vec2(-10.0, -6.0));
    }

    #[test]
    fn insets_never_go_negative() {
        assert_eq!(inset(egui::vec2(-5.0, 12.0)), egui::vec2(0.0, 12.0));
    }

    fn screen() -> egui::Rect {
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0))
    }

    fn anchored_rect(anchor: Anchor, offset: egui::Vec2, size: egui::Vec2, screen: egui::Rect) -> egui::Rect {
        let corner = match anchor {
            Anchor::TopLeft => screen.left_top(),
            Anchor::TopRight => screen.right_top() - egui::vec2(size.x, 0.0),
            Anchor::BottomLeft => screen.left_bottom() - egui::vec2(0.0, size.y),
            Anchor::BottomRight => screen.right_bottom() - size,
        };
        egui::Rect::from_min_size(corner + anchor.signed(offset), size)
    }

    #[test]
    fn every_quadrant_stores_against_its_own_corner() {
        let size = egui::vec2(100.0, 100.0);
        let cases = [
            (egui::pos2(50.0, 50.0), Anchor::TopLeft),
            (egui::pos2(1700.0, 50.0), Anchor::TopRight),
            (egui::pos2(50.0, 900.0), Anchor::BottomLeft),
            (egui::pos2(1700.0, 900.0), Anchor::BottomRight),
        ];
        for (min, expected) in cases {
            let rect = egui::Rect::from_min_size(min, size);
            let (anchor, offset) = placement_from_rect(rect, screen());
            assert_eq!(anchor, expected, "{min:?}");
            assert_eq!(anchored_rect(anchor, offset, size, screen()), rect, "{min:?}");
        }
    }

    #[test]
    fn crossing_the_middle_changes_the_corner_without_moving_the_panel() {
        let size = egui::vec2(200.0, 100.0);
        for x in [855.0, 865.0] {
            let rect = egui::Rect::from_min_size(egui::pos2(x, 450.0), size);
            let (anchor, offset) = placement_from_rect(rect, screen());
            assert_eq!(anchored_rect(anchor, offset, size, screen()), rect, "{anchor:?}");
        }
    }

    #[test]
    fn a_rect_past_an_edge_is_pulled_back_inside() {
        let screen = screen();
        let size = egui::vec2(300.0, 200.0);

        let off = egui::Rect::from_min_size(egui::pos2(1900.0, -40.0), size);
        let inside = clamp_into(off, screen);
        assert_eq!(inside.top(), screen.top());
        assert_eq!(inside.right(), screen.right());
        assert!(screen.contains_rect(inside), "{inside:?}");

        let already = egui::Rect::from_min_size(egui::pos2(24.0, 96.0), size);
        assert_eq!(clamp_into(already, screen), already);
    }

    #[test]
    fn a_placement_derived_from_an_off_screen_rect_still_lands_on_screen() {
        let screen = screen();
        let size = egui::vec2(300.0, 200.0);
        let off = egui::Rect::from_min_size(egui::pos2(5000.0, 5000.0), size);
        let (anchor, offset) = placement_from_rect(off, screen);
        let placed = anchored_rect(anchor, offset, size, screen);
        assert!(screen.contains_rect(placed), "{anchor:?} {placed:?}");
    }
}
