use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rusqlite::{Connection, OpenFlags};

const MASTER_RELATIVE: &str = r"AppData\LocalLow\Cygames\Umamusume\master\master.mdb";
const CHARACTER_NAME_CATEGORY: i64 = 6;
const FRIEND_CARD_TYPE: i64 = 2;

#[derive(Default)]
struct Catalog {
    chara_by_card: HashMap<i64, i64>,
    chara_names: HashMap<i64, String>,
    chains: HashMap<i64, Vec<i64>>,
    skills_by_group: HashMap<(i64, i64), Vec<i64>>,
    grades: HashMap<i32, SkillGrade>,
}

#[derive(Debug, Clone)]
pub struct SkillGrade {
    pub grade: i32,
    pub role: Option<String>,
    pub unique: bool,
}

const ROLE_ORDER: [&str; 10] = [
    "sprint", "mile", "medium", "long", "front", "pace", "late", "end", "turf", "dirt",
];

fn role_rank(role: &str) -> usize {
    ROLE_ORDER.iter().position(|known| *known == role).unwrap_or(usize::MAX)
}

fn role_of_token(token: &str) -> Option<&'static str> {
    let (key, value) = token.split_once("==")?;
    match (key, value) {
        ("distance_type", "1") => Some("sprint"),
        ("distance_type", "2") => Some("mile"),
        ("distance_type", "3") => Some("medium"),
        ("distance_type", "4") => Some("long"),
        ("running_style", "1") => Some("front"),
        ("running_style", "2") => Some("pace"),
        ("running_style", "3") => Some("late"),
        ("running_style", "4") => Some("end"),
        ("ground_type", "1") => Some("turf"),
        ("ground_type", "2") => Some("dirt"),
        _ => None,
    }
}

fn role_from_conditions(first: &str, second: &str) -> Option<String> {
    let mut roles: Vec<&'static str> = first
        .split(['&', '|'])
        .chain(second.split(['&', '|']))
        .filter_map(role_of_token)
        .collect();
    roles.sort_unstable_by_key(|role| role_rank(role));
    roles.dedup();
    if roles.is_empty() {
        return None;
    }
    Some(roles.join("/"))
}

fn is_unique_rarity(rarity: i64) -> bool {
    (3..=5).contains(&rarity)
}

fn master_path_in(home: &Path) -> PathBuf {
    home.join(MASTER_RELATIVE)
}

fn master_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")?;
    let path = master_path_in(Path::new(&home));
    path.is_file().then_some(path)
}

fn read_cards(conn: &Connection) -> rusqlite::Result<(HashMap<i64, i64>, HashMap<i64, Vec<i64>>)> {
    let mut stmt = conn.prepare("SELECT id, chara_id, support_card_type FROM support_card_data")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))
    })?;
    let mut chara_by_card = HashMap::new();
    let mut friends_by_chara: HashMap<i64, Vec<i64>> = HashMap::new();
    for row in rows {
        let (card_id, chara_id, kind) = row?;
        chara_by_card.insert(card_id, chara_id);
        if kind == FRIEND_CARD_TYPE {
            friends_by_chara.entry(chara_id).or_default().push(card_id);
        }
    }
    Ok((chara_by_card, friends_by_chara))
}

fn read_chara_names(conn: &Connection) -> rusqlite::Result<HashMap<i64, String>> {
    let mut stmt = conn.prepare("SELECT \"index\", text FROM text_data WHERE category = ?1")?;
    let rows = stmt.query_map([CHARACTER_NAME_CATEGORY], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut names = HashMap::new();
    for row in rows {
        let (chara_id, name) = row?;
        names.insert(chara_id, name);
    }
    Ok(names)
}

fn group_chains(rows: &[(i64, i64, i64)], friends_by_chara: &HashMap<i64, Vec<i64>>) -> HashMap<i64, Vec<i64>> {
    let mut chains: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut seen: HashSet<(i64, i64)> = HashSet::new();
    for &(story_id, card_id, chara_id) in rows {
        let owners: &[i64] = if card_id != 0 {
            std::slice::from_ref(&card_id)
        } else {
            friends_by_chara.get(&chara_id).map_or(&[], Vec::as_slice)
        };
        for &owner in owners {
            if seen.insert((owner, story_id)) {
                chains.entry(owner).or_default().push(story_id);
            }
        }
    }
    chains
}

fn read_chains(
    conn: &Connection,
    friends_by_chara: &HashMap<i64, Vec<i64>>,
) -> rusqlite::Result<HashMap<i64, Vec<i64>>> {
    let mut stmt = conn.prepare(
        "SELECT story_id, support_card_id, support_chara_id FROM single_mode_story_data \
         WHERE show_progress_1 > 0 AND (support_card_id <> 0 OR support_chara_id <> 0) ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))
    })?;
    let mut collected = Vec::new();
    for row in rows {
        collected.push(row?);
    }
    Ok(group_chains(&collected, friends_by_chara))
}

fn read_skills(conn: &Connection) -> rusqlite::Result<HashMap<(i64, i64), Vec<i64>>> {
    let mut stmt = conn.prepare("SELECT id, group_id, rarity FROM skill_data ORDER BY id")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))
    })?;
    let mut by_group: HashMap<(i64, i64), Vec<i64>> = HashMap::new();
    for row in rows {
        let (skill_id, group_id, rarity) = row?;
        by_group.entry((group_id, rarity)).or_default().push(skill_id);
    }
    Ok(by_group)
}

fn read_grades(conn: &Connection) -> rusqlite::Result<HashMap<i32, SkillGrade>> {
    let mut stmt = conn.prepare("SELECT id, rarity, grade_value, condition_1, condition_2 FROM skill_data")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    let mut grades = HashMap::new();
    for row in rows {
        let (id, rarity, grade_value, condition_1, condition_2) = row?;
        let Ok(id) = i32::try_from(id) else {
            continue;
        };
        grades.insert(
            id,
            SkillGrade {
                grade: i32::try_from(grade_value).unwrap_or(0),
                role: role_from_conditions(&condition_1, &condition_2),
                unique: is_unique_rarity(rarity),
            },
        );
    }
    Ok(grades)
}

fn read(conn: &Connection) -> rusqlite::Result<Catalog> {
    let (chara_by_card, friends_by_chara) = read_cards(conn)?;
    Ok(Catalog {
        chara_names: read_chara_names(conn)?,
        chains: read_chains(conn, &friends_by_chara)?,
        skills_by_group: read_skills(conn)?,
        grades: read_grades(conn)?,
        chara_by_card,
    })
}

fn load(path: &Path) -> Option<Catalog> {
    let conn = match Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(conn) => conn,
        Err(e) => {
            hlog_warn!(target: "master_data", "{}: {e}", path.display());
            return None;
        }
    };
    match read(&conn) {
        Ok(catalog) => Some(catalog),
        Err(e) => {
            hlog_warn!(target: "master_data", "{}: {e}", path.display());
            None
        }
    }
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let Some(path) = master_path() else {
            hlog_warn!(
                target: "master_data",
                "master.mdb not found; support-card chains and skill hints stay empty"
            );
            return Catalog::default();
        };
        let catalog = load(&path).unwrap_or_default();
        hlog_info!(
            target: "master_data",
            "loaded {} support cards, {} chains, {} skill groups, {} skill grades from {}",
            catalog.chara_by_card.len(),
            catalog.chains.len(),
            catalog.skills_by_group.len(),
            catalog.grades.len(),
            path.display()
        );
        catalog
    })
}

#[must_use]
pub fn is_available() -> bool {
    !catalog().chara_by_card.is_empty()
}

#[must_use]
pub fn skill_grades() -> &'static HashMap<i32, SkillGrade> {
    &catalog().grades
}

#[must_use]
pub fn support_card_name(support_id: i64) -> Option<&'static str> {
    let catalog = catalog();
    let chara_id = catalog.chara_by_card.get(&support_id)?;
    catalog.chara_names.get(chara_id).map(String::as_str)
}

#[must_use]
pub fn chain_story_ids(support_id: i64) -> &'static [i64] {
    catalog().chains.get(&support_id).map_or(&[], Vec::as_slice)
}

#[must_use]
pub fn max_chain_steps(support_id: i64) -> u32 {
    chain_story_ids(support_id).len() as u32
}

#[must_use]
pub fn hinted_skills(tips: &[honse_memory::SkillTip]) -> Vec<(i32, u8)> {
    hinted_from_index(tips, &catalog().skills_by_group)
}

fn hinted_from_index(tips: &[honse_memory::SkillTip], index: &HashMap<(i64, i64), Vec<i64>>) -> Vec<(i32, u8)> {
    let mut best: HashMap<i64, u8> = HashMap::new();
    for tip in tips {
        let Some(ids) = index.get(&(i64::from(tip.group_id), i64::from(tip.rarity))) else {
            continue;
        };
        let level = tip.level.clamp(0, 5) as u8;
        for &id in ids {
            let entry = best.entry(id).or_default();
            *entry = (*entry).max(level);
        }
    }
    let mut out: Vec<(i32, u8)> = best.into_iter().map(|(id, level)| (id as i32, level)).collect();
    out.sort_unstable_by_key(|&(id, level)| (std::cmp::Reverse(level), id));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_master_database_sits_below_the_users_local_low_folder() {
        let path = master_path_in(Path::new(r"C:\Users\juan"));
        assert!(path
            .to_string_lossy()
            .ends_with(r"AppData\LocalLow\Cygames\Umamusume\master\master.mdb"));
    }

    #[test]
    fn stat_cards_answer_on_their_own_id_and_friends_on_every_card_of_the_character() {
        let friends = HashMap::from([(9001, vec![10021, 20021, 30021])]);
        let rows = [
            (830001001, 30001, 0),
            (830001002, 30001, 0),
            (809001005, 0, 9001),
            (809001005, 0, 9001),
            (809001006, 0, 9001),
        ];
        let chains = group_chains(&rows, &friends);
        assert_eq!(chains.get(&30001), Some(&vec![830001001, 830001002]));
        assert_eq!(chains.get(&10021), Some(&vec![809001005, 809001006]));
        assert_eq!(chains.get(&20021), Some(&vec![809001005, 809001006]));
        assert_eq!(chains.get(&30021), Some(&vec![809001005, 809001006]));
        assert_eq!(chains.get(&9001), None);
    }

    #[test]
    fn a_chain_keeps_its_story_ids_once_each_in_step_order() {
        let rows = [(830081001, 30081, 0), (830081002, 30081, 0), (830081001, 30081, 0)];
        let chains = group_chains(&rows, &HashMap::new());
        assert_eq!(chains.get(&30081), Some(&vec![830081001, 830081002]));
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

    #[test]
    fn the_installed_master_answers_when_present() {
        let Some(path) = master_path() else {
            return;
        };
        let catalog = load(&path).expect("the installed master.mdb opens");
        assert!(!catalog.skills_by_group.is_empty());
        assert!(!catalog.chains.is_empty());
        assert!(!catalog.chara_by_card.is_empty());
        assert!(!catalog.grades.is_empty());
    }

    #[derive(serde::Deserialize)]
    struct Published {
        g: i32,
        #[serde(default)]
        r: Option<String>,
        #[serde(default)]
        u: Option<u8>,
    }

    const ROLE_EXCEPTIONS: [i32; 11] = [
        100_131, 200_421, 200_732, 201_021, 201_081, 201_131, 201_212, 201_291, 201_502, 202_091, 900_131,
    ];

    fn published_table() -> HashMap<i32, Published> {
        let path = format!("{}/assets/skill_grades.json", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(path).expect("the published table is the oracle");
        let raw: HashMap<String, Published> = serde_json::from_slice(&bytes).expect("the oracle parses");
        raw.into_iter()
            .filter_map(|(k, v)| k.parse::<i32>().ok().map(|id| (id, v)))
            .collect()
    }

    #[test]
    fn the_condition_carries_the_aptitude_role_the_table_publishes() {
        assert_eq!(
            role_from_conditions("running_style==3&phase_random==1", "").as_deref(),
            Some("late")
        );
        assert_eq!(
            role_from_conditions("distance_type==3&phase==1", "").as_deref(),
            Some("medium")
        );
        assert_eq!(
            role_from_conditions("ground_type==2&phase==2", "").as_deref(),
            Some("dirt")
        );
        assert_eq!(role_from_conditions("track_id==10008", "").as_deref(), None);
        assert_eq!(role_from_conditions("", "").as_deref(), None);
    }

    #[test]
    fn a_second_condition_contributes_and_the_order_is_fixed() {
        assert_eq!(
            role_from_conditions("distance_type==4", "distance_type==3").as_deref(),
            Some("medium/long")
        );
        assert_eq!(
            role_from_conditions("running_style==1&distance_type==3", "").as_deref(),
            Some("medium/front")
        );
        assert_eq!(
            role_from_conditions("running_style_count_same_rate>=3", "").as_deref(),
            None
        );
    }

    #[test]
    fn only_the_flagship_rarities_are_unique() {
        for rarity in 3..=5 {
            assert!(is_unique_rarity(rarity), "rarity {rarity}");
        }
        for rarity in [0, 1, 2, 6] {
            assert!(!is_unique_rarity(rarity), "rarity {rarity}");
        }
    }

    #[test]
    fn the_installed_master_reproduces_the_published_skill_table() {
        let Some(path) = master_path() else {
            return;
        };
        let catalog = load(&path).expect("the installed master.mdb opens");
        let published = published_table();
        assert!(catalog.grades.len() > published.len());

        let mut role_differences = Vec::new();
        for (id, entry) in &published {
            let derived = catalog.grades.get(id).unwrap_or_else(|| panic!("{id} is missing"));
            assert_eq!(derived.grade, entry.g, "grade value for {id}");
            assert_eq!(derived.unique, entry.u == Some(1), "unique flag for {id}");
            if derived.role != entry.r {
                role_differences.push(*id);
            }
        }
        role_differences.sort_unstable();
        assert_eq!(
            role_differences, ROLE_EXCEPTIONS,
            "the activation condition decides the role; these are the ids where the published table disagrees"
        );
    }

    #[test]
    fn evolution_skills_are_scored_rather_than_skipped() {
        let Some(path) = master_path() else {
            return;
        };
        let catalog = load(&path).expect("the installed master.mdb opens");
        let evolutions: Vec<&SkillGrade> = catalog
            .grades
            .values()
            .filter(|g| !g.unique && g.grade >= 461)
            .collect();
        assert!(
            !evolutions.is_empty(),
            "evolution skills carry a grade value above the ordinary skills"
        );
    }
}
