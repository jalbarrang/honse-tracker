use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use honse_career_meta::CareerDocument;
use serde_json::Value;

pub struct Entry {
    pub file: String,
    pub when: String,
    pub card_id: i64,
    pub trainee: Option<String>,
    pub chara_grade: i64,
    pub stats: [i64; 5],
}

pub struct Career {
    pub file: String,
    pub when: String,
    pub callback: &'static str,
    pub plugin_version: String,
    pub card_id: i64,
    pub trainee: Option<String>,
    pub chara_grade: i64,
    pub stats: [i64; 5],
    pub skill_points: i64,
    pub races: Vec<Race>,
    pub supports: Vec<Support>,
    pub factors: Vec<FactorYear>,
    pub conditions: Vec<Condition>,
    pub skills: Vec<Skill>,
}

pub struct Race {
    pub turn: i64,
    pub year: &'static str,
    pub date: String,
    pub rank: i64,
    pub program_id: i64,
    pub ground: &'static str,
    pub weather: &'static str,
    pub style: &'static str,
    pub fans: i64,
}

pub struct Support {
    pub card_id: i64,
    pub name: Option<String>,
    pub gains: [i64; 5],
}

pub struct Skill {
    pub id: i64,
    pub level: i64,
    pub name: Option<String>,
    pub icon_id: Option<i64>,
}

pub struct FactorYear {
    pub year: i64,
    pub factors: Vec<Factor>,
}

pub struct Factor {
    pub id: i64,
    pub level: i64,
}

pub struct Condition {
    pub id: i32,
    pub name: String,
    pub good: bool,
    pub active: bool,
}

pub const STAT_KEYS: [&str; 5] = ["speed", "stamina", "power", "guts", "wiz"];
pub const STAT_LABELS: [&str; 5] = ["Speed", "Stamina", "Power", "Guts", "Wit"];

pub fn list(dirs: &[PathBuf], umdb: &crate::umdb::Umdb) -> Vec<Entry> {
    let mut named: BTreeMap<String, PathBuf> = BTreeMap::new();
    for dir in dirs {
        let Ok(read) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in read.flatten() {
            if entry.path().extension().is_none_or(|x| x != "json") {
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            named.entry(name).or_insert_with(|| dir.clone());
        }
    }

    named
        .into_iter()
        .rev()
        .filter_map(|(file, dir)| {
            let doc = read_document(&dir.join(&file))?;
            let chara = chara_info(&doc);
            let card_id = int(chara, "card_id");
            Some(Entry {
                when: when(&doc),
                card_id,
                trainee: umdb.trainee(card_id),
                chara_grade: int(chara, "chara_grade"),
                stats: stats_of(chara),
                file,
            })
        })
        .collect()
}

pub fn resolve(dirs: &[PathBuf], file: &str) -> Option<PathBuf> {
    if !file.ends_with(".json")
        || file.contains("..")
        || file.contains('/')
        || file.contains('\\')
        || file.contains(':')
    {
        return None;
    }
    dirs.iter().find_map(|dir| {
        let path = dir.join(file);
        let (real_dir, real_path) = (dir.canonicalize().ok()?, path.canonicalize().ok()?);
        real_path.starts_with(&real_dir).then_some(path)
    })
}

pub fn read_document(path: &Path) -> Option<CareerDocument> {
    let text = std::fs::read_to_string(path).ok()?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    match CareerDocument::parse(name, &text) {
        Ok(doc) => Some(doc),
        Err(e) => {
            eprintln!("note: skipping {}: {e}", path.display());
            None
        }
    }
}

pub fn parse(file: &str, doc: &CareerDocument, umdb: &crate::umdb::Umdb) -> Career {
    let chara = chara_info(doc);
    let log = doc.response().pointer("/data/progress_log_info");

    Career {
        file: file.to_string(),
        when: when(doc),
        callback: doc.source().callback.as_str(),
        plugin_version: doc.source().plugin_version.clone(),
        card_id: int(chara, "card_id"),
        trainee: umdb.trainee(int(chara, "card_id")),
        chara_grade: int(chara, "chara_grade"),
        stats: stats_of(chara),
        skill_points: int(log, "total_skill_point"),
        races: races(log),
        supports: supports(log, umdb),
        factors: factors(log),
        conditions: conditions(log),
        skills: skills(chara, umdb),
    }
}

fn races(log: Option<&Value>) -> Vec<Race> {
    array(log, "race_history_array")
        .iter()
        .map(|entry| {
            let h = entry.get("race_history");
            let turn = int(h, "turn");
            let (year, date) = honse_career_meta::turn_date(i32::try_from(turn).unwrap_or(0), 0);
            Race {
                turn,
                year,
                date,
                rank: int(h, "result_rank"),
                program_id: int(h, "program_id"),
                ground: ground(int(h, "ground_condition")),
                weather: weather(int(h, "weather")),
                style: running_style(int(h, "running_style")),
                fans: int(entry.get("race_reward_info"), "gained_fans"),
            }
        })
        .collect()
}

fn supports(log: Option<&Value>, umdb: &crate::umdb::Umdb) -> Vec<Support> {
    array(log, "support_card_gain_info_array")
        .iter()
        .map(|entry| {
            let card_id = int(Some(entry), "support_card_id");
            Support {
                card_id,
                name: umdb.support_card(card_id).map(str::to_owned),
                gains: signed_stats(entry.get("gain_info")),
            }
        })
        .collect()
}

fn skills(chara: Option<&Value>, umdb: &crate::umdb::Umdb) -> Vec<Skill> {
    array(chara, "skill_array")
        .iter()
        .map(|entry| {
            let id = int(Some(entry), "skill_id");
            let found = umdb.skill(id);
            Skill {
                id,
                level: int(Some(entry), "level"),
                name: found.map(|s| s.name.clone()),
                icon_id: found.and_then(|s| s.icon_id),
            }
        })
        .collect()
}

fn factors(log: Option<&Value>) -> Vec<FactorYear> {
    array(log, "succession_factor_gain_array")
        .iter()
        .map(|entry| FactorYear {
            year: int(Some(entry), "year"),
            factors: array(Some(entry), "gain_factor_info_array")
                .iter()
                .map(|f| Factor {
                    id: int(Some(f), "factor_id"),
                    level: int(Some(f), "level"),
                })
                .collect(),
        })
        .collect()
}

fn conditions(log: Option<&Value>) -> Vec<Condition> {
    array(log, "chara_effect_log_array")
        .iter()
        .map(|entry| {
            let id = i32::try_from(int(Some(entry), "chara_effect_id")).unwrap_or(0);
            let (name, polarity) = honse_career_meta::lookup(id);
            Condition {
                id,
                name,
                good: polarity == honse_career_meta::Polarity::Positive,
                active: entry.get("is_active").and_then(Value::as_bool).unwrap_or(false),
            }
        })
        .collect()
}

fn chara_info(doc: &CareerDocument) -> Option<&Value> {
    doc.response().pointer("/data/end_info/chara_info")
}

fn when(doc: &CareerDocument) -> String {
    doc.captured_at().format("%Y-%m-%d %H:%M").to_string()
}

fn stats_of(chara: Option<&Value>) -> [i64; 5] {
    STAT_KEYS.map(|key| int(chara, key))
}

fn signed_stats(gain: Option<&Value>) -> [i64; 5] {
    STAT_KEYS.map(|key| {
        let Some(field) = gain.and_then(|g| g.get(key)) else {
            return 0;
        };
        let magnitude = field.as_i64().unwrap_or_else(|| int(Some(field), "value"));
        if int(Some(field), "sign") == 1 {
            -magnitude
        } else {
            magnitude
        }
    })
}

fn int(parent: Option<&Value>, key: &str) -> i64 {
    parent.and_then(|v| v.get(key)).and_then(Value::as_i64).unwrap_or(0)
}

fn array<'a>(parent: Option<&'a Value>, key: &str) -> &'a [Value] {
    parent
        .and_then(|v| v.get(key))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn ground(v: i64) -> &'static str {
    match v {
        1 => "Firm",
        2 => "Good",
        3 => "Soft",
        4 => "Heavy",
        _ => "—",
    }
}

fn weather(v: i64) -> &'static str {
    match v {
        1 => "Sunny",
        2 => "Cloudy",
        3 => "Rainy",
        4 => "Snowy",
        _ => "—",
    }
}

fn running_style(v: i64) -> &'static str {
    match v {
        1 => "Front",
        2 => "Pace",
        3 => "Late",
        4 => "End",
        _ => "—",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use honse_career_meta::{Callback, Source};
    use serde_json::json;

    fn document(response: Value) -> CareerDocument {
        let at = chrono::DateTime::parse_from_rfc3339("2026-09-01T22:07:52-04:00").expect("stamp");
        CareerDocument::capture(Source::new(Callback::End, "0.4.0"), at, response, Vec::new())
    }

    #[test]
    fn the_header_comes_from_the_envelope() {
        let career = parse("renamed.json", &document(json!({})), &crate::umdb::Umdb::empty());
        assert_eq!(career.when, "2026-09-01 22:07");
        assert_eq!(career.callback, "end");
        assert_eq!(career.plugin_version, "0.4.0");
    }

    #[test]
    fn traversal_is_refused() {
        let dirs = [std::env::temp_dir()];
        for bad in [
            "../secret.json",
            "..\\secret.json",
            "sub/other.json",
            "C:\\windows\\x.json",
            "notjson.txt",
        ] {
            assert!(resolve(&dirs, bad).is_none(), "{bad} should be refused");
        }
    }

    #[test]
    fn stat_gains_unwrap_the_sign_value_pair() {
        let gain = json!({
            "speed": { "sign": 0, "value": 83 },
            "stamina": { "sign": 1, "value": 12 },
            "power": 40
        });
        let stats = signed_stats(Some(&gain));
        assert_eq!(stats[0], 83, "sign 0 is a gain");
        assert_eq!(stats[1], -12, "sign 1 reads as a loss");
        assert_eq!(stats[2], 40, "a bare number is taken as-is");
        assert_eq!(stats[3], 0, "an absent stat is zero, not a failure");
    }

    #[test]
    fn skills_come_from_the_trainee() {
        let doc = document(json!({ "data": {
            "end_info": { "chara_info": { "skill_array": [ { "skill_id": 110071, "level": 4 } ] } },
            "progress_log_info": { "gain_skill_id_array": [] }
        } }));
        let career = parse("x.json", &doc, &crate::umdb::Umdb::empty());
        assert_eq!(career.skills.len(), 1);
        assert_eq!(career.skills[0].id, 110_071);
        assert_eq!(career.skills[0].level, 4);
    }

    #[test]
    fn an_empty_document_parses_to_an_empty_career() {
        let career = parse("x.json", &document(json!({})), &crate::umdb::Umdb::empty());
        assert_eq!(career.card_id, 0);
        assert!(career.races.is_empty());
        assert!(career.supports.is_empty());
        assert!(career.skills.is_empty());
    }
}
