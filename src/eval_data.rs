use std::collections::HashMap;
use std::sync::OnceLock;

use crate::compat::Sdk;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct SkillGrade {
    pub g: i32,
    #[serde(default)]
    pub r: Option<String>,
    #[serde(default)]
    pub u: Option<u8>,
}

impl SkillGrade {
    pub fn is_unique(&self) -> bool {
        self.u == Some(1)
    }
}

static TABLE: OnceLock<Option<HashMap<i32, SkillGrade>>> = OnceLock::new();

fn resource_path() -> std::path::PathBuf {
    if let Some(p) = Sdk::try_get().and_then(|sdk| sdk.host_data_path("skill_grades.json")) {
        if p.is_file() {
            return p;
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("skill_grades.json")))
        .unwrap_or_else(|| std::path::PathBuf::from("skill_grades.json"))
}

fn load() -> Option<HashMap<i32, SkillGrade>> {
    let path = resource_path();
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            hlog_warn!(target: "training-tracker", "eval_data: {} not found ({e})", path.display());
            return None;
        }
    };
    let raw: HashMap<String, SkillGrade> = match serde_json::from_slice(&bytes) {
        Ok(m) => m,
        Err(e) => {
            hlog_error!(target: "training-tracker", "eval_data: parse failed: {e}");
            return None;
        }
    };
    let map: HashMap<i32, SkillGrade> = raw
        .into_iter()
        .filter_map(|(k, v)| k.parse::<i32>().ok().map(|id| (id, v)))
        .collect();
    hlog_info!(target: "training-tracker", "eval_data: loaded {} skill grades", map.len());
    Some(map)
}

pub fn table() -> Option<&'static HashMap<i32, SkillGrade>> {
    TABLE.get_or_init(load).as_ref()
}
