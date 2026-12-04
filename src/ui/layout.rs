use std::collections::BTreeMap;

use honse_services::overlay::{self, Anchor};
use serde::{Deserialize, Serialize};

use super::egui;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Placement {
    pub anchor: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LayoutSection {
    #[serde(default)]
    pub panels: BTreeMap<String, Placement>,
}

pub fn load_and_apply() {
    let mut applied = 0;
    for (id, placement) in crate::config::read(|file| file.layout.panels.clone()) {
        let Some(anchor) = Anchor::from_name(&placement.anchor) else {
            hlog_warn!(target: "training-tracker", "Overlay layout: unknown anchor {:?} for '{id}'", placement.anchor);
            continue;
        };
        overlay::set_placement(&id, anchor, egui::vec2(placement.x, placement.y));
        applied += 1;
    }
    if applied > 0 {
        hlog_info!(target: "training-tracker", "Overlay layout: {applied} saved position(s) applied");
    }
}

pub fn flush_drag() {
    let Some(id) = overlay::take_moved_panel() else {
        return;
    };
    if let Some((anchor, offset)) = overlay::placement(id) {
        save(id, anchor, offset);
        hlog_info!(target: "training-tracker", "Layout: '{id}' dragged to {} +{},{}", anchor.name(), offset.x, offset.y);
    }
}

pub fn reset_all() {
    overlay::reset_all_placements();
    crate::config::edit(|file| file.layout.panels.clear());
    hlog_info!(target: "training-tracker", "Layout: every panel reset to its registered position");
}

fn save(id: &str, anchor: Anchor, offset: egui::Vec2) {
    crate::config::edit(|file| {
        file.layout.panels.insert(
            id.to_owned(),
            Placement {
                anchor: anchor.name().to_owned(),
                x: offset.x,
                y: offset.y,
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_names_round_trip() {
        for anchor in Anchor::ALL {
            assert_eq!(Anchor::from_name(anchor.name()), Some(anchor), "{anchor:?}");
        }
        assert_eq!(Anchor::from_name("middle"), None);
    }

    #[test]
    fn a_saved_layout_round_trips_through_json() {
        let mut file = LayoutSection::default();
        file.panels.insert(
            "training".to_owned(),
            Placement {
                anchor: Anchor::BottomLeft.name().to_owned(),
                x: 24.0,
                y: 96.0,
            },
        );
        let text = serde_json::to_string(&file).expect("serialize");
        let back: LayoutSection = serde_json::from_str(&text).expect("deserialize");
        let stored = back.panels.get("training").expect("panel kept");
        assert_eq!(Anchor::from_name(&stored.anchor), Some(Anchor::BottomLeft));
        assert!((stored.y - 96.0).abs() < f32::EPSILON);
    }

    #[test]
    fn an_empty_file_parses_to_no_placements() {
        let file: LayoutSection = serde_json::from_str("{}").expect("empty object is valid");
        assert!(file.panels.is_empty());
    }
}
