use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

pub fn default_cache() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("honse-tracker")
        .join("umdb.json")
}

pub struct Umdb {
    charas: HashMap<i64, String>,
    cards: HashMap<i64, String>,
    support_cards: HashMap<i64, String>,
    skills: HashMap<i64, Skill>,
}

pub struct Skill {
    pub name: String,
    pub icon_id: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    #[serde(default)]
    chara: Vec<Named>,
    #[serde(default)]
    card: Vec<Named>,
    #[serde(default)]
    support_card: Vec<Named>,
    #[serde(default)]
    skill: Vec<RawSkill>,
}

#[derive(Deserialize)]
struct Named {
    id: Option<i64>,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSkill {
    id: Option<i64>,
    name: Option<String>,
    icon_id: Option<i64>,
}

fn is_fresh(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < MAX_AGE)
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let response = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(60))
        .build()
        .get(url)
        .call()
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn index(rows: Vec<Named>) -> HashMap<i64, String> {
    rows.into_iter().filter_map(|row| Some((row.id?, row.name?))).collect()
}

impl Umdb {
    pub fn fetch(base: &str, cache: &Path) -> Option<Self> {
        if !is_fresh(cache) {
            match download(&format!("{}/data/umdb.json", base.trim_end_matches('/'))) {
                Ok(bytes) => {
                    if let Some(dir) = cache.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    if let Err(e) = std::fs::write(cache, bytes) {
                        eprintln!("note: could not cache umdb at {}: {e}", cache.display());
                    }
                }
                Err(e) => eprintln!("note: could not download umdb ({e}); using the cached copy if any"),
            }
        }
        Self::load(cache)
    }

    pub fn load(path: &Path) -> Option<Self> {
        Self::parse(&std::fs::read_to_string(path).ok()?)
    }

    fn parse(text: &str) -> Option<Self> {
        let file: File = serde_json::from_str(text).ok()?;
        Some(Self {
            charas: index(file.chara),
            cards: index(file.card),
            support_cards: index(file.support_card),
            skills: file
                .skill
                .into_iter()
                .filter_map(|s| {
                    Some((
                        s.id?,
                        Skill {
                            name: s.name?,
                            icon_id: s.icon_id,
                        },
                    ))
                })
                .collect(),
        })
    }

    pub fn empty() -> Self {
        Self {
            charas: HashMap::new(),
            cards: HashMap::new(),
            support_cards: HashMap::new(),
            skills: HashMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.charas.is_empty() && self.cards.is_empty() && self.support_cards.is_empty()
    }

    pub fn trainee(&self, card_id: i64) -> Option<String> {
        let outfit = self.cards.get(&card_id);
        let chara = i32::try_from(card_id)
            .ok()
            .and_then(honse_career_meta::chara_id_from_card_id)
            .and_then(|id| self.charas.get(&id));
        match (outfit, chara) {
            (Some(outfit), Some(chara)) => Some(format!("{outfit} {chara}")),
            (Some(one), None) | (None, Some(one)) => Some(one.clone()),
            (None, None) => None,
        }
    }

    pub fn support_card(&self, id: i64) -> Option<&str> {
        self.support_cards.get(&id).map(String::as_str)
    }

    pub fn skill(&self, id: i64) -> Option<&Skill> {
        self.skills.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::Umdb;

    fn sample() -> Umdb {
        Umdb::parse(
            r#"{
            "chara": [{"id": 1007, "name": "Gold Ship"}],
            "card": [{"id": 100702, "name": "[RUN! RUIN! LAUNCHER!]"}],
            "supportCard": [{"id": 30034, "name": "[Happiness] Rice Shower"}],
            "skill": [{"id": 10071, "name": "Warning Shot!", "iconId": 20013}]
        }"#,
        )
        .expect("parse sample")
    }

    #[test]
    fn the_trainee_joins_outfit_and_character() {
        assert_eq!(
            sample().trainee(100_702).as_deref(),
            Some("[RUN! RUIN! LAUNCHER!] Gold Ship")
        );
    }

    #[test]
    fn half_a_name_is_better_than_none() {
        let db = sample();
        assert_eq!(db.trainee(100_799).as_deref(), Some("Gold Ship"));
        assert_eq!(db.trainee(999_999), None);
    }

    #[test]
    fn skills_carry_a_separate_icon_id() {
        let db = sample();
        let skill = db.skill(10071).expect("known skill");
        assert_eq!(skill.name, "Warning Shot!");
        assert_eq!(skill.icon_id, Some(20013));
        assert_ne!(skill.icon_id, Some(10071));
    }

    #[test]
    fn freshness_decides_whether_to_ask_the_site() {
        let path = std::env::temp_dir().join("honse-umdb-fresh-test.json");
        std::fs::write(&path, "{}").expect("write");
        assert!(super::is_fresh(&path));
        assert!(!super::is_fresh(std::path::Path::new("no-such-umdb.json")));
    }

    #[test]
    fn a_missing_file_yields_no_database() {
        assert!(Umdb::load(std::path::Path::new("no-such-umdb.json")).is_none());
        let empty = Umdb::empty();
        assert!(empty.is_empty());
        assert_eq!(empty.trainee(100_702), None);
        assert_eq!(empty.support_card(30_034), None);
    }
}
