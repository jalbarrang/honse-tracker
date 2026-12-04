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

fn read(conn: &Connection) -> rusqlite::Result<Catalog> {
    let (chara_by_card, friends_by_chara) = read_cards(conn)?;
    Ok(Catalog {
        chara_names: read_chara_names(conn)?,
        chains: read_chains(conn, &friends_by_chara)?,
        skills_by_group: read_skills(conn)?,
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
            "loaded {} support cards, {} chains, {} skill groups from {}",
            catalog.chara_by_card.len(),
            catalog.chains.len(),
            catalog.skills_by_group.len(),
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
    }
}
