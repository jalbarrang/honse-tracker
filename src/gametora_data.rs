#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::compat::Sdk;
use serde::Deserialize;
use serde_json::Value;

fn de_flexible_id_vec<'de, D>(d: D) -> Result<Vec<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum IdOrStr {
        Int(i64),
        Str(String),
    }
    let raw: Vec<IdOrStr> = Vec::deserialize(d)?;
    Ok(raw
        .into_iter()
        .filter_map(|x| match x {
            IdOrStr::Int(i) => Some(i),
            IdOrStr::Str(s) => s.parse::<i64>().ok(),
        })
        .collect())
}

#[derive(Debug, Clone, Deserialize)]
pub struct Skill {
    pub id: i64,
    #[serde(default)]
    pub name_en: Option<String>,
    #[serde(default)]
    pub jpname: Option<String>,
    #[serde(default)]
    pub rarity: Option<i64>,
    #[serde(default)]
    pub iconid: Option<i64>,
    #[serde(default)]
    pub r#type: Vec<String>,
    #[serde(default)]
    pub condition_groups: Value,
    #[serde(default)]
    pub loc: Value,
    #[serde(default)]
    pub gene_version: Option<GeneVersion>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GeneVersion {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub condition_groups: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SupportCard {
    pub support_id: i64,
    #[serde(default)]
    pub char_id: Option<i64>,
    #[serde(default)]
    pub char_name: Option<String>,
    #[serde(default)]
    pub rarity: Option<i64>,
    #[serde(default)]
    pub r#type: Option<String>,
    #[serde(default)]
    pub title_en: Option<String>,
    #[serde(default)]
    pub title_ja: Option<String>,
    #[serde(default)]
    pub url_name: Option<String>,
    #[serde(default)]
    pub release_en: Option<String>,
    #[serde(default, deserialize_with = "de_flexible_id_vec")]
    pub event_skills: Vec<i64>,
    #[serde(default)]
    pub hints: Value,
    #[serde(default)]
    pub effects: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CharacterCard {
    pub card_id: i64,
    #[serde(default)]
    pub char_id: Option<i64>,
    #[serde(default)]
    pub costume: Option<i64>,
    #[serde(default)]
    pub name_en: Option<String>,
    #[serde(default)]
    pub name_jp: Option<String>,
    #[serde(default)]
    pub rarity: Option<i64>,
    #[serde(default)]
    pub title_en_gl: Option<String>,
    #[serde(default)]
    pub title_jp: Option<String>,
    #[serde(default)]
    pub release_en: Option<String>,
    #[serde(default, deserialize_with = "de_flexible_id_vec")]
    pub skills_unique: Vec<i64>,
    #[serde(default, deserialize_with = "de_flexible_id_vec")]
    pub skills_innate: Vec<i64>,
    #[serde(default, deserialize_with = "de_flexible_id_vec")]
    pub skills_event: Vec<i64>,
    #[serde(default, deserialize_with = "de_flexible_id_vec")]
    pub skills_awakening: Vec<i64>,
    #[serde(default, deserialize_with = "de_flexible_id_vec")]
    pub skills_awakening_en: Vec<i64>,
    #[serde(default)]
    pub skills_evo: Vec<SkillEvo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SkillEvo {
    #[serde(default)]
    pub new: i64,
    #[serde(default)]
    pub old: i64,
}

#[derive(Debug, Clone, Copy)]
pub enum EventKind {
    Ssr,
    Sr,
    Shared,
    Friend,
    Group,
}

impl EventKind {
    fn file(self) -> &'static str {
        match self {
            EventKind::Ssr => "training-events-ssr.json",
            EventKind::Sr => "training-events-sr.json",
            EventKind::Shared => "training-events-shared.json",
            EventKind::Friend => "training-events-friend.json",
            EventKind::Group => "training-events-group.json",
        }
    }
}

#[derive(Default)]
struct Catalog {
    skills: HashMap<i64, Skill>,
    support_cards: HashMap<i64, SupportCard>,
    character_cards: HashMap<i64, CharacterCard>,
    friend_steps: HashMap<i64, u32>,
    group_steps: HashMap<i64, u32>,
    stat_event_keys: HashMap<i64, Vec<(i64, i64)>>,
    friend_event_keys: HashMap<i64, Vec<(i64, i64)>>,
    group_event_keys: HashMap<i64, Vec<(i64, i64)>>,
}

fn as_id(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn parse_event_keys(file: &str, last_group: bool) -> HashMap<i64, Vec<(i64, i64)>> {
    let mut map = HashMap::new();
    let Some(value): Option<Value> = load_file(file) else {
        return map;
    };
    let Some(arr) = value.as_array() else {
        return map;
    };
    for entry in arr {
        let Some(e) = entry.as_array() else { continue };
        let Some(key) = e.first().and_then(Value::as_i64) else {
            continue;
        };
        let events = if last_group { e.last() } else { e.get(1) };
        let Some(events) = events.and_then(Value::as_array) else {
            continue;
        };
        let keys: Vec<(i64, i64)> = events
            .iter()
            .filter_map(|ev| ev.as_array())
            .map(|ev| {
                let event_id = ev.first().and_then(as_id).unwrap_or(0);
                let story_id = ev.get(2).and_then(as_id).unwrap_or(0);
                (event_id, story_id)
            })
            .collect();
        map.insert(key, keys);
    }
    map
}

fn parse_chain_steps(file: &str) -> HashMap<i64, u32> {
    let mut map = HashMap::new();
    let Some(value): Option<Value> = load_file(file) else {
        return map;
    };
    let Some(arr) = value.as_array() else {
        return map;
    };
    for entry in arr {
        let Some(e) = entry.as_array() else { continue };
        let Some(key) = e.first().and_then(Value::as_i64) else {
            continue;
        };
        let Some(last) = e.last().and_then(Value::as_array) else {
            continue;
        };
        let n = last.iter().filter(|v| !v.is_null()).count() as u32;
        map.insert(key, n);
    }
    map
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

fn data_dir() -> Option<PathBuf> {
    Sdk::try_get().and_then(|sdk| sdk.gametora_data_dir())
}

fn load_file<T: for<'de> Deserialize<'de>>(file: &str) -> Option<T> {
    let path = data_dir()?.join(file);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            hlog_warn!(target: "training-tracker", "gametora_data: {} unavailable ({e})", path.display());
            return None;
        }
    };
    match serde_json::from_slice::<T>(&bytes) {
        Ok(v) => Some(v),
        Err(e) => {
            hlog_warn!(target: "training-tracker", "gametora_data: failed to parse {} ({e})", file);
            None
        }
    }
}

fn index_by<T: for<'de> Deserialize<'de>, F: Fn(&T) -> i64>(file: &str, key: F) -> HashMap<i64, T> {
    let items: Vec<T> = load_file(file).unwrap_or_default();
    items.into_iter().map(|it| (key(&it), it)).collect()
}

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| {
        if data_dir().is_none() {
            hlog_warn!(
                target: "training-tracker",
                "gametora_data: host does not expose a data path (API < v10 or capability missing); catalog empty"
            );
            return Catalog::default();
        }
        let catalog = Catalog {
            skills: index_by("skills.json", |s: &Skill| s.id),
            support_cards: index_by("support-cards.json", |c: &SupportCard| c.support_id),
            character_cards: index_by("character-cards.json", |c: &CharacterCard| c.card_id),
            friend_steps: parse_chain_steps(EventKind::Friend.file()),
            group_steps: parse_chain_steps(EventKind::Group.file()),
            stat_event_keys: {
                let mut m = parse_event_keys(EventKind::Ssr.file(), false);
                m.extend(parse_event_keys(EventKind::Sr.file(), false));
                m
            },
            friend_event_keys: parse_event_keys(EventKind::Friend.file(), true),
            group_event_keys: parse_event_keys(EventKind::Group.file(), true),
        };
        hlog_info!(
            target: "training-tracker",
            "gametora_data: loaded {} skills, {} support cards, {} character cards",
            catalog.skills.len(),
            catalog.support_cards.len(),
            catalog.character_cards.len()
        );
        catalog
    })
}

#[must_use]
pub fn support_card(id: i64) -> Option<&'static SupportCard> {
    catalog().support_cards.get(&id)
}

#[must_use]
pub fn skill(id: i64) -> Option<&'static Skill> {
    catalog().skills.get(&id)
}

#[derive(Debug, Clone)]
pub struct RecoverySkill {
    pub id: i64,
    pub name: String,
    pub heal_bp: i32,
}

fn max_recovery_bp(groups: &Value) -> i32 {
    let mut best = 0;
    if let Some(arr) = groups.as_array() {
        for g in arr {
            let Some(effects) = g.get("effects").and_then(|e| e.as_array()) else {
                continue;
            };
            for e in effects {
                if e.get("type").and_then(serde_json::Value::as_i64) == Some(9) {
                    if let Some(v) = e.get("value").and_then(serde_json::Value::as_i64) {
                        best = best.max(v as i32);
                    }
                }
            }
        }
    }
    best
}

fn skill_recovery_bp(s: &Skill) -> i32 {
    let top = max_recovery_bp(&s.condition_groups);
    let en = s
        .loc
        .get("en")
        .and_then(|en| en.get("condition_groups"))
        .map(max_recovery_bp)
        .unwrap_or(0);
    top.max(en)
}

fn collect_released_ids(chars: &[CharacterCard], support: &[SupportCard]) -> HashSet<i64> {
    let mut set = HashSet::new();
    for c in chars {
        if c.release_en.is_none() {
            continue;
        }
        for id in c
            .skills_unique
            .iter()
            .chain(&c.skills_innate)
            .chain(&c.skills_awakening)
            .chain(&c.skills_awakening_en)
            .chain(&c.skills_event)
        {
            set.insert(*id);
        }
        for evo in &c.skills_evo {
            if evo.new != 0 {
                set.insert(evo.new);
            }
        }
    }
    for c in support {
        if c.release_en.is_none() {
            continue;
        }
        for id in &c.event_skills {
            set.insert(*id);
        }
        if let Some(hint_skills) = c.hints.get("hint_skills").and_then(|h| h.as_array()) {
            for v in hint_skills {
                if let Some(id) = v.as_i64() {
                    set.insert(id);
                }
            }
        }
    }
    set
}

fn released_skill_ids() -> &'static HashSet<i64> {
    static S: OnceLock<HashSet<i64>> = OnceLock::new();
    S.get_or_init(|| {
        let c = catalog();
        let chars: Vec<CharacterCard> = c.character_cards.values().cloned().collect();
        let support: Vec<SupportCard> = c.support_cards.values().cloned().collect();
        collect_released_ids(&chars, &support)
    })
}

fn skills_by_group() -> &'static HashMap<(i64, i64), Vec<i64>> {
    static S: OnceLock<HashMap<(i64, i64), Vec<i64>>> = OnceLock::new();
    S.get_or_init(|| {
        let mut index: HashMap<(i64, i64), Vec<i64>> = HashMap::new();
        for skill in catalog().skills.values() {
            let Some(rarity) = skill.rarity else { continue };
            index.entry((skill.id / 10, rarity)).or_default().push(skill.id);
        }
        for ids in index.values_mut() {
            ids.sort_unstable();
        }
        index
    })
}

#[must_use]
pub fn hinted_skills(tips: &[honse_memory::SkillTip]) -> Vec<(i32, u8)> {
    hinted_from_index(tips, skills_by_group())
}

fn hinted_from_index(tips: &[honse_memory::SkillTip], index: &HashMap<(i64, i64), Vec<i64>>) -> Vec<(i32, u8)> {
    let mut best: HashMap<i64, u8> = HashMap::new();
    for tip in tips {
        let level = tip.level.clamp(0, 5) as u8;
        let Some(ids) = index.get(&(i64::from(tip.group_id), i64::from(tip.rarity))) else {
            continue;
        };
        for &id in ids {
            let entry = best.entry(id).or_default();
            *entry = (*entry).max(level);
        }
    }
    let mut out: Vec<(i32, u8)> = best.into_iter().map(|(id, level)| (id as i32, level)).collect();
    out.sort_unstable_by_key(|&(id, level)| (std::cmp::Reverse(level), id));
    out
}

fn recovery_entry(s: &Skill, released: &HashSet<i64>) -> Option<RecoverySkill> {
    if skill_recovery_bp(s) <= 0 {
        return None;
    }
    if !released.contains(&s.id) {
        return None;
    }
    let name = s.name_en.clone().or_else(|| s.jpname.clone())?;
    match &s.gene_version {
        Some(gv) if max_recovery_bp(&gv.condition_groups) > 0 => Some(RecoverySkill {
            id: gv.id,
            name: format!("{name} (inherited)"),
            heal_bp: max_recovery_bp(&gv.condition_groups),
        }),
        _ => Some(RecoverySkill {
            id: s.id,
            name,
            heal_bp: skill_recovery_bp(s),
        }),
    }
}

#[must_use]
pub fn recovery_skills() -> Vec<RecoverySkill> {
    let released = released_skill_ids();
    let mut out: Vec<RecoverySkill> = catalog()
        .skills
        .values()
        .filter_map(|s| recovery_entry(s, released))
        .collect();
    out.sort_by(|a, b| b.heal_bp.cmp(&a.heal_bp).then_with(|| a.name.cmp(&b.name)));
    out
}

#[must_use]
pub fn recovery_heal_bp_total(ids: &[i64]) -> i32 {
    if ids.is_empty() {
        return 0;
    }
    let by_id: HashMap<i64, i32> = recovery_skills().into_iter().map(|r| (r.id, r.heal_bp)).collect();
    ids.iter().filter_map(|id| by_id.get(id)).sum()
}

#[must_use]
pub fn card_recovery_skills(card_id: i64) -> Vec<RecoverySkill> {
    let Some(card) = character_card(card_id) else {
        return Vec::new();
    };
    let mut by_name: HashMap<String, RecoverySkill> = HashMap::new();
    for id in card
        .skills_unique
        .iter()
        .chain(&card.skills_innate)
        .chain(&card.skills_awakening)
        .chain(&card.skills_awakening_en)
    {
        let Some(s) = skill(*id) else { continue };
        let heal_bp = skill_recovery_bp(s);
        if heal_bp <= 0 {
            continue;
        }
        let Some(name) = s.name_en.clone().or_else(|| s.jpname.clone()) else {
            continue;
        };
        let entry = by_name.entry(name.clone()).or_insert(RecoverySkill {
            id: *id,
            name,
            heal_bp: 0,
        });
        if heal_bp > entry.heal_bp {
            entry.heal_bp = heal_bp;
            entry.id = *id;
        }
    }
    let mut out: Vec<RecoverySkill> = by_name.into_values().collect();
    out.sort_by(|a, b| b.heal_bp.cmp(&a.heal_bp).then_with(|| a.name.cmp(&b.name)));
    out
}

#[must_use]
pub fn card_recovery_bp_total(card_id: i64) -> i32 {
    card_recovery_skills(card_id).iter().map(|r| r.heal_bp).sum()
}

#[must_use]
pub fn max_chain_steps(support_id: i64) -> Option<u32> {
    let c = support_card(support_id)?;
    match c.r#type.as_deref()? {
        "speed" | "stamina" | "power" | "guts" | "intelligence" => Some(match c.rarity {
            Some(3) => 3,
            Some(2) => 2,
            _ => 0,
        }),
        "friend" => catalog().friend_steps.get(&c.char_id?).copied(),
        "group" => catalog().group_steps.get(&support_id).copied(),
        _ => None,
    }
}

#[must_use]
pub fn support_card_name(support_id: i64) -> Option<&'static str> {
    support_card(support_id).and_then(|c| c.char_name.as_deref())
}

#[must_use]
pub fn support_specialty_facility(support_id: i64) -> Option<usize> {
    specialty_facility_of(support_card(support_id)?.r#type.as_deref()?)
}

#[must_use]
pub(crate) fn specialty_facility_of(type_str: &str) -> Option<usize> {
    match type_str {
        "speed" => Some(0),
        "stamina" => Some(1),
        "power" => Some(2),
        "guts" => Some(3),
        "intelligence" => Some(4),
        _ => None,
    }
}

#[must_use]
pub fn chain_event_keys(support_id: i64) -> &'static [(i64, i64)] {
    let empty: &[(i64, i64)] = &[];
    let Some(c) = support_card(support_id) else {
        return empty;
    };
    let keys = match c.r#type.as_deref() {
        Some("speed" | "stamina" | "power" | "guts" | "intelligence") => catalog().stat_event_keys.get(&support_id),
        Some("friend") => c.char_id.and_then(|cid| catalog().friend_event_keys.get(&cid)),
        Some("group") => catalog().group_event_keys.get(&support_id),
        _ => None,
    };
    keys.map_or(empty, Vec::as_slice)
}

#[must_use]
pub fn character_card(card_id: i64) -> Option<&'static CharacterCard> {
    catalog().character_cards.get(&card_id)
}

#[must_use]
pub fn is_available() -> bool {
    let c = catalog();
    !c.skills.is_empty() || !c.support_cards.is_empty() || !c.character_cards.is_empty()
}

#[must_use]
pub fn training_events(kind: EventKind) -> Option<Value> {
    load_file(kind.file())
}

#[must_use]
pub fn raw_dict(file: &str) -> Option<Value> {
    load_file(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Value {
        serde_json::from_str(s).expect("valid test json")
    }

    #[test]
    fn specialty_facility_maps_stat_types_and_excludes_pals() {
        assert_eq!(specialty_facility_of("speed"), Some(0));
        assert_eq!(specialty_facility_of("stamina"), Some(1));
        assert_eq!(specialty_facility_of("power"), Some(2));
        assert_eq!(specialty_facility_of("guts"), Some(3));
        assert_eq!(specialty_facility_of("intelligence"), Some(4));
        assert_eq!(specialty_facility_of("friend"), None);
        assert_eq!(specialty_facility_of("group"), None);
        assert_eq!(specialty_facility_of(""), None);
    }

    #[test]
    fn max_recovery_bp_reads_type9_value() {
        let groups = parse(r#"[{ "condition": "phase==1&corner!=0", "effects": [ { "type": 9, "value": 150 } ] }]"#);
        assert_eq!(max_recovery_bp(&groups), 150);
    }

    #[test]
    fn max_recovery_bp_ignores_non_recovery_and_drains() {
        let groups = parse(
            r#"[{ "effects": [ { "type": 1, "value": 9999 }, { "type": 9, "value": -300 } ] }, { "effects": [ { "type": 9, "value": 550 } ] }]"#,
        );
        assert_eq!(max_recovery_bp(&groups), 550);
    }

    #[test]
    fn max_recovery_bp_zero_when_absent() {
        let groups = parse(r#"[{ "effects": [ { "type": 2, "value": 100 } ] }]"#);
        assert_eq!(max_recovery_bp(&groups), 0);
        assert_eq!(max_recovery_bp(&serde_json::Value::Null), 0);
    }

    fn char_card(json: &str) -> CharacterCard {
        serde_json::from_str(json).expect("character card json")
    }
    fn sup_card(json: &str) -> SupportCard {
        serde_json::from_str(json).expect("support card json")
    }
    fn mk_skill(json: &str) -> Skill {
        serde_json::from_str(json).expect("skill json")
    }

    #[test]
    fn collect_released_ids_only_counts_released_cards() {
        let chars = vec![
            char_card(
                r#"{ "card_id": 1, "release_en": "2025-06-26", "skills_unique": [10451],
                     "skills_evo": [{ "new": 700, "old": 600 }] }"#,
            ),
            char_card(r#"{ "card_id": 2, "skills_unique": [99999] }"#),
        ];
        let support = vec![sup_card(
            r#"{ "support_id": 5, "release_en": "2025-06-26", "event_skills": [200762],
                 "hints": { "hint_skills": [200162, 200232] } }"#,
        )];
        let set = collect_released_ids(&chars, &support);
        assert!(set.contains(&10451));
        assert!(set.contains(&700));
        assert!(set.contains(&200762));
        assert!(set.contains(&200162));
        assert!(!set.contains(&99999));
    }

    #[test]
    fn recovery_entry_uses_inherited_value_for_uniques() {
        let s = mk_skill(
            r#"{ "id": 10451, "name_en": "Clear Heart",
                 "condition_groups": [{ "effects": [{ "type": 9, "value": 550 }] }],
                 "gene_version": { "id": 900451,
                     "condition_groups": [{ "effects": [{ "type": 9, "value": 350 }] }] } }"#,
        );
        let released: HashSet<i64> = [10451].into_iter().collect();
        let entry = recovery_entry(&s, &released).expect("released unique recovery");
        assert_eq!(entry.id, 900451, "uses the inherited gene_version id");
        assert_eq!(entry.heal_bp, 350, "uses the reduced inherited heal");
        assert!(entry.name.contains("(inherited)"));
    }

    #[test]
    fn recovery_entry_generic_and_release_gating() {
        let generic = mk_skill(
            r#"{ "id": 200352, "name_en": "Corner Recovery",
                 "condition_groups": [{ "effects": [{ "type": 9, "value": 150 }] }] }"#,
        );
        let released: HashSet<i64> = [200352].into_iter().collect();
        let entry = recovery_entry(&generic, &released).expect("released generic recovery");
        assert_eq!(entry.id, 200352);
        assert_eq!(entry.heal_bp, 150);

        assert!(recovery_entry(&generic, &HashSet::new()).is_none());

        let non = mk_skill(
            r#"{ "id": 1, "name_en": "Speedster",
            "condition_groups": [{ "effects": [{ "type": 1, "value": 500 }] }] }"#,
        );
        assert!(recovery_entry(&non, &[1].into_iter().collect()).is_none());
    }

    fn tip(group_id: i32, rarity: i32, level: i32) -> honse_memory::SkillTip {
        honse_memory::SkillTip {
            group_id,
            rarity,
            level,
        }
    }

    fn kyoto_index() -> HashMap<(i64, i64), Vec<i64>> {
        HashMap::from([
            ((20006, 1), vec![200_061, 200_062, 200_063]),
            ((20006, 2), vec![200_064]),
            ((20143, 1), vec![201_431, 201_432]),
        ])
    }

    #[test]
    fn a_hint_reaches_every_skill_in_its_group_at_that_rarity() {
        let hinted = hinted_from_index(&[tip(20006, 1, 3)], &kyoto_index());
        assert_eq!(hinted, vec![(200_061, 3), (200_062, 3), (200_063, 3)]);
    }

    #[test]
    fn rarity_separates_the_gold_from_the_whites() {
        let hinted = hinted_from_index(&[tip(20006, 2, 5)], &kyoto_index());
        assert_eq!(hinted, vec![(200_064, 5)]);
    }

    #[test]
    fn the_best_hint_wins_when_two_reach_the_same_skill() {
        let hinted = hinted_from_index(&[tip(20006, 1, 2), tip(20006, 1, 4)], &kyoto_index());
        assert!(hinted.iter().all(|&(_, level)| level == 4));
    }

    #[test]
    fn the_biggest_discounts_come_first() {
        let hinted = hinted_from_index(&[tip(20006, 1, 1), tip(20143, 1, 4)], &kyoto_index());
        assert_eq!(
            hinted,
            vec![(201_431, 4), (201_432, 4), (200_061, 1), (200_062, 1), (200_063, 1)]
        );
    }

    #[test]
    fn levels_are_clamped_and_unknown_groups_are_dropped() {
        let hinted = hinted_from_index(&[tip(20143, 1, 9), tip(99999, 1, 3)], &kyoto_index());
        assert_eq!(hinted, vec![(201_431, 5), (201_432, 5)]);
    }
}
