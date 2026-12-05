use std::sync::Mutex;

use honse_services::PluginConfig;
use serde::{Deserialize, Serialize};

use crate::song_plan::SongPlanFile;
use crate::ui::layout::LayoutSection;

const FILE: &str = "honse-tracker.json";
const LEGACY_SETTINGS: &str = "honseTrackerConfig.json";
const LEGACY_LAYOUT: &str = "overlayLayout.json";
const LEGACY_SONG_PLAN: &str = "songPlan.json";

#[derive(Debug, Default, Deserialize)]
struct LegacySettings {
    #[serde(flatten)]
    settings: Settings,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HonseTrackerFile {
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub layout: LayoutSection,
    #[serde(default)]
    pub song_plan: SongPlanFile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub skip_race_skill_cutins: bool,
    #[serde(default = "default_skill_planner_url")]
    pub skill_planner_url: String,
}

fn default_skill_planner_url() -> String {
    "https://torena-sim.pages.dev/skill-planner".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            skip_race_skill_cutins: false,
            skill_planner_url: default_skill_planner_url(),
        }
    }
}

static CONFIG: Mutex<Option<PluginConfig<HonseTrackerFile>>> = Mutex::new(None);

pub fn load() {
    let fresh = !edge_sdk::Sdk::try_get()
        .and_then(|sdk| sdk.base_dir())
        .is_some_and(|base| base.join(FILE).exists());

    let Some(mut config) = PluginConfig::<HonseTrackerFile>::load(FILE) else {
        hlog_warn!(target: "training-tracker", "Config: no base dir; nothing will persist this session");
        return;
    };

    if fresh {
        if let Some(migrated) = migrate() {
            config.value = migrated;
            if let Err(e) = config.save() {
                hlog_warn!(target: "training-tracker", "Config: could not write the merged {FILE}: {e}");
            } else {
                hlog_info!(
                    target: "training-tracker",
                    "Config: merged the previous settings, layout and song plan into {}",
                    config.path().display()
                );
            }
        }
    }

    hlog_info!(target: "training-tracker", "Config loaded from {}", config.path().display());
    *CONFIG.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(config);
}

fn migrate() -> Option<HonseTrackerFile> {
    let base = edge_sdk::Sdk::try_get()?.base_dir()?;
    let mut found = Vec::new();
    let mut merged = HonseTrackerFile::default();

    fn section<T: Default + serde::de::DeserializeOwned>(
        path: &std::path::Path,
        found: &mut Vec<&'static str>,
        label: &'static str,
    ) -> T {
        if !path.exists() {
            return T::default();
        }
        found.push(label);
        match std::fs::read_to_string(path).map(|text| serde_json::from_str::<T>(&text)) {
            Ok(Ok(value)) => value,
            _ => {
                hlog_warn!(
                    target: "training-tracker",
                    "Config: could not read {} during migration; that section starts fresh",
                    path.display()
                );
                T::default()
            }
        }
    }

    let legacy: LegacySettings = section(&base.join(LEGACY_SETTINGS), &mut found, LEGACY_SETTINGS);
    merged.settings = legacy.settings;
    merged.layout = section(&base.join(LEGACY_LAYOUT), &mut found, LEGACY_LAYOUT);
    merged.song_plan = section(&base.join(LEGACY_SONG_PLAN), &mut found, LEGACY_SONG_PLAN);

    if found.is_empty() {
        return None;
    }
    hlog_info!(target: "training-tracker", "Config: migrating {}", found.join(", "));
    Some(merged)
}

pub fn read<R>(f: impl FnOnce(&HonseTrackerFile) -> R) -> R {
    let guard = CONFIG.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match guard.as_ref() {
        Some(config) => f(&config.value),
        None => f(&HonseTrackerFile::default()),
    }
}

pub fn edit(f: impl FnOnce(&mut HonseTrackerFile)) {
    let mut guard = CONFIG.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(config) = guard.as_mut() else {
        return;
    };
    f(&mut config.value);
    if let Err(e) = config.save() {
        hlog_warn!(target: "training-tracker", "Config: save failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::{HonseTrackerFile, Settings};

    #[test]
    fn the_game_changing_setting_defaults_off() {
        let settings = Settings::default();
        assert!(!settings.skip_race_skill_cutins);
        assert_eq!(settings.skill_planner_url, "https://torena-sim.pages.dev/skill-planner");
    }

    #[test]
    fn a_partial_document_loads() {
        let file: HonseTrackerFile =
            serde_json::from_str(r#"{"settings":{"skip_race_skill_cutins":true}}"#).expect("partial document");
        assert!(file.settings.skip_race_skill_cutins);
        assert!(file.layout.panels.is_empty());
    }

    #[test]
    fn an_empty_document_is_all_defaults() {
        let file: HonseTrackerFile = serde_json::from_str("{}").expect("empty document");
        assert!(!file.settings.skip_race_skill_cutins);
    }

    #[test]
    fn a_retired_uma_moe_block_still_loads_and_is_dropped_on_save() {
        let file: HonseTrackerFile =
            serde_json::from_str(r#"{"uma-moe":{"api-key":"old-key"}}"#).expect("retired section");
        let json = serde_json::to_value(&file).expect("serialise");
        assert!(json.get("uma-moe").is_none());
    }

    #[test]
    fn retired_export_settings_still_load_and_are_dropped_on_save() {
        let file: HonseTrackerFile =
            serde_json::from_str(r#"{"settings":{"save_idle_careers":true,"idle_career_dir":"D:\\runs"}}"#)
                .expect("retired settings");
        let json = serde_json::to_value(&file).expect("serialise");
        let settings = json["settings"].as_object().expect("settings object");
        assert!(settings.get("save_idle_careers").is_none());
        assert!(settings.get("idle_career_dir").is_none());
    }

    #[test]
    fn the_old_settings_file_migrates() {
        let legacy: super::LegacySettings =
            serde_json::from_str(r#"{"hosted_data":{},"skip_race_skill_cutins":true}"#).expect("old file");
        assert!(legacy.settings.skip_race_skill_cutins, "the choice survives");
    }

    #[test]
    fn the_oldest_settings_file_migrates() {
        let legacy: super::LegacySettings = serde_json::from_str("{}").expect("empty old file");
        assert!(!legacy.settings.skip_race_skill_cutins);
    }

    #[test]
    fn a_retired_hosted_data_section_is_dropped_on_save() {
        let file: HonseTrackerFile =
            serde_json::from_str(r#"{"hosted_data":{"tracker_data_url":"https://example.test"},"settings":{}}"#)
                .expect("a file carrying a retired section still loads");
        let json = serde_json::to_string(&file).expect("serialise");
        assert!(
            !json.contains("hosted_data"),
            "the retired section is not written back: {json}"
        );
    }

    #[test]
    fn the_document_round_trips() {
        let mut file = HonseTrackerFile::default();
        file.settings.skip_race_skill_cutins = true;
        file.settings.skill_planner_url = "http://localhost:5173/skill-planner".to_string();
        let json = serde_json::to_string(&file).expect("serialise");
        let back: HonseTrackerFile = serde_json::from_str(&json).expect("deserialise");
        assert!(back.settings.skip_race_skill_cutins);
        assert_eq!(back.settings.skill_planner_url, "http://localhost:5173/skill-planner");
    }
}
