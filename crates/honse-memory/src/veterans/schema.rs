use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Veteran {
    pub viewer_id: i64,
    pub trained_chara_id: i32,
    pub owner_viewer_id: i64,
    pub owner_trained_chara_id: i32,
    pub single_mode_chara_id: i32,
    pub chara_seed: i32,
    pub card_id: i32,
    pub succession_trained_chara_id_1: i32,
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
    pub route_id: i32,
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
    pub is_saved: i32,
    pub is_locked: i32,
    pub talent_level: i32,
    pub race_cloth_id: i32,
    pub chara_grade: i32,
    pub running_style: i32,
    pub nickname_id: i32,
    pub wins: i32,
    pub register_time: String,
    pub create_time: String,
    pub skill_array: Vec<Skill>,
    pub support_card_list: Vec<SupportCard>,
    pub race_result_list: Vec<RaceResult>,
    pub win_saddle_id_array: Vec<i32>,
    pub nickname_id_array: Vec<i32>,
    pub factor_info_array: Vec<Factor>,
    pub factor_extend_array: Vec<FactorExtend>,
    pub succession_chara_array: Vec<SuccessionChara>,
    pub icon_type: i32,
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
    pub popularity: i32,
    pub result_rank: i32,
    pub result_time: i32,
    pub prize_money: i32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Factor {
    pub factor_id: i32,
    pub level: i32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FactorExtend {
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

pub const SELF_POSITION: i32 = 1;

const NO_TIME: &str = "0000-00-00 00:00:00";

#[must_use]
pub fn jst_timestamp(unix_secs: i64) -> String {
    use chrono::{DateTime, FixedOffset};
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

    fn keys_of(value: &impl serde::Serialize) -> Vec<String> {
        let json = serde_json::to_value(value).expect("serialises");
        json.as_object().expect("an object").keys().cloned().collect()
    }

    fn sorted(expected: &[&str]) -> Vec<String> {
        let mut keys: Vec<String> = expected.iter().map(|k| (*k).to_owned()).collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn a_veteran_serialises_to_umadumps_schema() {
        assert_eq!(keys_of(&Veteran::default()), sorted(UMADUMP_KEYS));
    }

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
        assert_eq!(jst_timestamp(1_773_499_338), "2026-03-14 23:42:18");
    }

    #[test]
    fn no_timestamp_means_the_placeholder_not_the_epoch() {
        assert_eq!(jst_timestamp(0), NO_TIME);
    }
}
