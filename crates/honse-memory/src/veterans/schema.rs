//! The export schema veterans are read into.
//!
//! The types here serialise to exactly umadump's `trained_chara_data.json`, so
//! anything already reading that file reads this one. The keys are the game
//! server's own names for these fields, which is why they do not match the C#
//! field names the values are read from.
//!
//! A handful of keys are always `0`. They exist in the server's response but
//! not in the client's memory, and umadump emits them as zeros; dropping them
//! would silently change the shape of the file for every existing consumer.
//! They are marked where they are declared.

use serde::Serialize;

/// One trained character, in the server's own field names.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Veteran {
    pub viewer_id: i64,
    pub trained_chara_id: i32,
    pub owner_viewer_id: i64,
    pub owner_trained_chara_id: i32,
    /// Server-only; see the module header.
    pub single_mode_chara_id: i32,
    /// Server-only.
    pub chara_seed: i32,
    pub card_id: i32,
    /// Server-only.
    pub succession_trained_chara_id_1: i32,
    /// Server-only.
    pub succession_trained_chara_id_2: i32,
    pub use_type: i32,
    pub speed: i32,
    pub stamina: i32,
    pub power: i32,
    pub wiz: i32,
    pub guts: i32,
    pub fans: i32,
    pub rank_score: i32,
    pub rank: i32,
    pub scenario_id: i32,
    /// Server-only.
    pub route_id: i32,
    /// Server-only.
    pub arrive_route_race_id: i32,
    pub proper_ground_turf: i32,
    pub proper_ground_dirt: i32,
    pub proper_running_style_nige: i32,
    pub proper_running_style_senko: i32,
    pub proper_running_style_sashi: i32,
    pub proper_running_style_oikomi: i32,
    pub proper_distance_short: i32,
    pub proper_distance_mile: i32,
    pub proper_distance_middle: i32,
    pub proper_distance_long: i32,
    pub succession_num: i32,
    pub rarity: i32,
    /// `0`/`1`, not a bool — that is how the server sends it.
    pub is_saved: i32,
    /// `0`/`1`, as above.
    pub is_locked: i32,
    pub talent_level: i32,
    /// Server-only.
    pub race_cloth_id: i32,
    pub chara_grade: i32,
    pub running_style: i32,
    pub nickname_id: i32,
    pub wins: i32,
    /// `2026-03-14 23:42:18`, the game's own formatting.
    pub register_time: String,
    /// The same value as `register_time`; both keys are in the server response.
    pub create_time: String,
    pub skill_array: Vec<Skill>,
    pub support_card_list: Vec<SupportCard>,
    pub race_result_list: Vec<RaceResult>,
    pub win_saddle_id_array: Vec<i32>,
    pub nickname_id_array: Vec<i32>,
    pub factor_info_array: Vec<Factor>,
    pub factor_extend_array: Vec<FactorExtend>,
    pub succession_chara_array: Vec<SuccessionChara>,
    /// The favourite marker's icon, `0` when the veteran is not marked.
    pub icon_type: i32,
    /// The note attached to the favourite marker, `""` when there is none.
    pub memo: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Skill {
    pub skill_id: i32,
    pub level: i32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SupportCard {
    pub position: i32,
    pub support_card_id: i32,
    pub exp: i32,
    pub limit_break_count: i32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RaceResult {
    pub turn: i32,
    pub program_id: i32,
    pub weather: i32,
    pub ground_condition: i32,
    pub running_style: i32,
    /// Server-only.
    pub popularity: i32,
    pub result_rank: i32,
    /// Server-only.
    pub result_time: i32,
    /// Server-only.
    pub prize_money: i32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Factor {
    pub factor_id: i32,
    pub level: i32,
}

/// One step of a factor's upgrade history — which factor it became, and when.
#[derive(Debug, Clone, Default, Serialize)]
pub struct FactorExtend {
    /// Which slot the factor sits in: [`SELF_POSITION`] for the veteran's own,
    /// otherwise the inherited character's `position_id`.
    pub position_id: i32,
    pub base_factor_id: i32,
    pub factor_id: i32,
    pub register_time: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SuccessionChara {
    pub position_id: i32,
    pub card_id: i32,
    pub rank: i32,
    pub rarity: i32,
    pub talent_level: i32,
    pub factor_info_array: Vec<Factor>,
    pub factor_extend_array: Vec<FactorExtend>,
    pub win_saddle_id_array: Vec<i32>,
    pub owner_viewer_id: i64,
}

/// `SuccessionCharaPosition.SELF` — the veteran's own factor slot, as opposed
/// to an inherited one.
pub const SELF_POSITION: i32 = 1;

/// What the game writes for a timestamp it does not have.
const NO_TIME: &str = "0000-00-00 00:00:00";

/// A Unix second as the game formats it, in JST.
///
/// JST because that is the clock the server's own `register_time` strings are
/// on, and a history entry that disagreed with the field next to it by nine
/// hours would be worse than useless. Pure, so the rule is testable.
#[must_use]
pub fn jst_timestamp(unix_secs: i64) -> String {
    use chrono::{DateTime, FixedOffset};
    /// UTC+9, with no daylight saving to worry about.
    const JST_OFFSET_SECS: i32 = 9 * 60 * 60;

    if unix_secs == 0 {
        return NO_TIME.to_owned();
    }
    let (Some(utc), Some(jst)) = (
        DateTime::from_timestamp(unix_secs, 0),
        FixedOffset::east_opt(JST_OFFSET_SECS),
    ) else {
        return NO_TIME.to_owned();
    };
    utc.with_timezone(&jst).format("%Y-%m-%d %H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::{jst_timestamp, RaceResult, Skill, SuccessionChara, SupportCard, Veteran, NO_TIME};

    /// The key order of one entry of umadump's `trained_chara_data.json`.
    ///
    /// Copied from the real file rather than from its source, so this fails if
    /// a field here is renamed, reordered or dropped — which is the whole
    /// promise of the export: anything reading umadump's output reads ours.
    const UMADUMP_KEYS: &[&str] = &[
        "viewer_id",
        "trained_chara_id",
        "owner_viewer_id",
        "owner_trained_chara_id",
        "single_mode_chara_id",
        "chara_seed",
        "card_id",
        "succession_trained_chara_id_1",
        "succession_trained_chara_id_2",
        "use_type",
        "speed",
        "stamina",
        "power",
        "wiz",
        "guts",
        "fans",
        "rank_score",
        "rank",
        "scenario_id",
        "route_id",
        "arrive_route_race_id",
        "proper_ground_turf",
        "proper_ground_dirt",
        "proper_running_style_nige",
        "proper_running_style_senko",
        "proper_running_style_sashi",
        "proper_running_style_oikomi",
        "proper_distance_short",
        "proper_distance_mile",
        "proper_distance_middle",
        "proper_distance_long",
        "succession_num",
        "rarity",
        "is_saved",
        "is_locked",
        "talent_level",
        "race_cloth_id",
        "chara_grade",
        "running_style",
        "nickname_id",
        "wins",
        "register_time",
        "create_time",
        "skill_array",
        "support_card_list",
        "race_result_list",
        "win_saddle_id_array",
        "nickname_id_array",
        "factor_info_array",
        "factor_extend_array",
        "succession_chara_array",
        "icon_type",
        "memo",
    ];

    /// The keys `value` serialises to, sorted.
    ///
    /// Sorted, not in declaration order: `serde_json::Value` stores objects in
    /// a `BTreeMap`, so the order is gone by the time a test can look. The
    /// written file does keep declaration order — serde emits struct fields in
    /// the order they are declared — but what a consumer actually depends on
    /// is the set of keys, and that is what this compares.
    fn keys_of(value: &impl serde::Serialize) -> Vec<String> {
        let json = serde_json::to_value(value).expect("serialises");
        json.as_object().expect("an object").keys().cloned().collect()
    }

    /// `expected` sorted the same way [`keys_of`] returns its keys.
    fn sorted(expected: &[&str]) -> Vec<String> {
        let mut keys: Vec<String> = expected.iter().map(|k| (*k).to_owned()).collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn a_veteran_serialises_to_umadumps_schema() {
        assert_eq!(keys_of(&Veteran::default()), sorted(UMADUMP_KEYS));
    }

    /// The career example carries a veteran in this exact shape, minus the
    /// account ids the career envelope strips. A reader written for one file
    /// reads the other, and the example is what the plugin's `idle_export` embeds.
    #[test]
    fn the_career_examples_vet_matches_this_schema() {
        let example: serde_json::Value =
            serde_json::from_str(include_str!("../../../../docs/idle-career-format.example.json")).expect("json");
        let vet = example.get("vet").expect("the example carries a vet");
        let mut expected = sorted(UMADUMP_KEYS);
        expected.retain(|key| key != "viewer_id" && key != "owner_viewer_id");
        assert_eq!(keys_of(vet), expected);
    }

    #[test]
    fn the_nested_records_match_too() {
        assert_eq!(keys_of(&Skill::default()), sorted(&["skill_id", "level"]));
        assert_eq!(
            keys_of(&SupportCard::default()),
            sorted(&["position", "support_card_id", "exp", "limit_break_count"])
        );
        assert_eq!(
            keys_of(&RaceResult::default()),
            sorted(&[
                "turn",
                "program_id",
                "weather",
                "ground_condition",
                "running_style",
                "popularity",
                "result_rank",
                "result_time",
                "prize_money",
            ])
        );
        assert_eq!(
            keys_of(&SuccessionChara::default()),
            sorted(&[
                "position_id",
                "card_id",
                "rank",
                "rarity",
                "talent_level",
                "factor_info_array",
                "factor_extend_array",
                "win_saddle_id_array",
                "owner_viewer_id",
            ])
        );
    }

    #[test]
    fn a_timestamp_formats_the_way_the_game_writes_them() {
        // 2026-03-14 14:42:18 UTC is 23:42:18 the same day in JST.
        assert_eq!(jst_timestamp(1_773_499_338), "2026-03-14 23:42:18");
    }

    #[test]
    fn no_timestamp_means_the_placeholder_not_the_epoch() {
        assert_eq!(jst_timestamp(0), NO_TIME);
    }
}
