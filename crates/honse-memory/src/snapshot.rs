use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use crate::compat::Sdk;

use super::chain::{ResolvedChain, CHAIN};
use super::command_info::{read_command_infos, CommandInfo};
use super::il2cpp::{
    call_bool, call_i32, call_i32_with_i32, call_obj, read_obscured_int, read_obscured_int_array,
    read_obscured_int_field,
};
use super::scenario::{read_scenario_state, ScenarioState};

#[derive(Debug, Clone, Default)]
pub struct Aptitudes {
    pub dist_short: i32,
    pub dist_mile: i32,
    pub dist_middle: i32,
    pub dist_long: i32,
    pub style_nige: i32,
    pub style_senko: i32,
    pub style_sashi: i32,
    pub style_oikomi: i32,
    pub ground_turf: i32,
    pub ground_dirt: i32,
}

#[derive(Debug, Clone, Default)]
pub struct CareerSnapshot {
    pub is_playing: bool,
    pub current_turn: i32,
    pub month: i32,

    pub speed: i32,
    pub stamina: i32,
    pub power: i32,
    pub guts: i32,
    pub wiz: i32,
    pub total_stats: i32,

    pub hp: i32,
    pub max_hp: i32,
    pub motivation: i32,
    #[allow(dead_code)]
    pub fan_count: i32,
    pub card_id: i32,
    pub skill_point: i32,

    #[allow(dead_code)]
    pub total_races: i32,
    #[allow(dead_code)]
    pub win_count: i32,

    pub training_levels: [i32; 5],

    pub stat_caps: [i32; 5],

    pub aptitudes: Aptitudes,
    pub star: i32,

    pub evaluation_value: Option<i32>,

    pub failure_rates: [i32; 5],

    pub stat_gains: [i32; 5],

    pub per_stat_gains: [[i32; 5]; 5],

    pub per_facility_bond_pressure: [f32; 5],

    pub partner_placements: HashMap<i32, (usize, f32)>,

    pub scenario_command_base: i32,

    pub scenario_id: i32,

    pub scenario_state: Option<ScenarioState>,

    pub chara_effect_ids: Vec<i32>,
}

pub fn read_snapshot() -> Option<CareerSnapshot> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(read_snapshot_inner)) {
        Ok(result) => result,
        Err(_) => {
            hlog_error!("read_snapshot PANICKED — IL2CPP call likely hit a bad pointer");
            None
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LightRefresh {
    pub speed: i32,
    pub stamina: i32,
    pub power: i32,
    pub guts: i32,
    pub wiz: i32,
    pub hp: i32,
    pub max_hp: i32,
    pub skill_point: i32,
    pub scenario_state: Option<ScenarioState>,
}

pub fn read_light_refresh() -> Option<LightRefresh> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(read_light_refresh_inner)) {
        Ok(result) => result,
        Err(_) => {
            hlog_error!("read_light_refresh PANICKED — IL2CPP call likely hit a bad pointer");
            None
        }
    }
}

fn read_light_refresh_inner() -> Option<LightRefresh> {
    let chain = CHAIN.get()?;
    let sdk = Sdk::get();
    let singleton = sdk.get_singleton(chain.wdm_klass.cast())?.cast::<c_void>();
    let wsmd = unsafe { call_obj(singleton, chain.m_get_single_mode) };
    if wsmd.is_null() {
        return None;
    }
    if !unsafe { call_bool(wsmd, chain.m_get_is_playing) } {
        return None;
    }
    let chara = unsafe { call_obj(wsmd, chain.m_get_character) };
    if chara.is_null() {
        return None;
    }
    unsafe {
        let scenario_id = call_i32(chara, chain.m_get_scenario_id);
        let current_turn = read_obscured_int_field(wsmd, chain.f_total_turn_num);
        Some(LightRefresh {
            speed: call_i32(chara, chain.m_get_speed),
            stamina: call_i32(chara, chain.m_get_stamina),
            power: call_i32(chara, chain.m_get_power),
            guts: call_i32(chara, chain.m_get_guts),
            wiz: call_i32(chara, chain.m_get_wiz),
            hp: call_i32(chara, chain.m_get_hp),
            max_hp: call_i32(chara, chain.m_get_max_hp),
            skill_point: super::read_skill_points().unwrap_or(0),
            scenario_state: read_scenario_state(chara, wsmd, scenario_id, current_turn),
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct PlannerBasics {
    pub card_id: i32,
    pub speed: i32,
    pub stamina: i32,
    pub power: i32,
    pub guts: i32,
    pub wiz: i32,
    pub motivation: i32,
    pub aptitudes: Aptitudes,
    pub skill_point: i32,
}

pub fn read_planner_basics() -> Option<PlannerBasics> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(read_planner_basics_inner)) {
        Ok(basics) => basics,
        Err(_) => {
            hlog_error!("read_planner_basics PANICKED");
            None
        }
    }
}

fn read_planner_basics_inner() -> Option<PlannerBasics> {
    let chara = super::chain::get_skills_chara_ptr()?;
    unsafe {
        let apt = |name: &str| read_obscured_int(chara, name);
        Some(PlannerBasics {
            card_id: read_obscured_int(chara, "cardId"),
            speed: read_obscured_int(chara, "speed"),
            stamina: read_obscured_int(chara, "stamina"),
            power: read_obscured_int(chara, "power"),
            guts: read_obscured_int(chara, "guts"),
            wiz: read_obscured_int(chara, "wiz"),
            motivation: read_obscured_int(chara, "motivation"),
            aptitudes: Aptitudes {
                dist_short: apt("properDistanceShort"),
                dist_mile: apt("properDistanceMile"),
                dist_middle: apt("properDistanceMiddle"),
                dist_long: apt("properDistanceLong"),
                style_nige: apt("properRunningStyleNige"),
                style_senko: apt("properRunningStyleSenko"),
                style_sashi: apt("properRunningStyleSashi"),
                style_oikomi: apt("properRunningStyleOikomi"),
                ground_turf: apt("properGroundTurf"),
                ground_dirt: apt("properGroundDirt"),
            },
            skill_point: super::read_skill_points_of(chara).unwrap_or(0),
        })
    }
}

fn read_snapshot_inner() -> Option<CareerSnapshot> {
    let chain = CHAIN.get()?;
    let sdk = Sdk::get();

    hlog_trace!("snapshot: step 1 — get singleton");
    let singleton = sdk.get_singleton(chain.wdm_klass.cast())?.cast::<c_void>();
    hlog_trace!("snapshot: step 2 — get_SingleMode (singleton={:?})", singleton);
    let wsmd = unsafe { call_obj(singleton, chain.m_get_single_mode) };
    if wsmd.is_null() {
        return Some(CareerSnapshot::default());
    }

    hlog_trace!("snapshot: step 3 — get_IsPlaying (wsmd={:?})", wsmd);
    let is_playing = unsafe { call_bool(wsmd, chain.m_get_is_playing) };

    if !is_playing {
        return Some(CareerSnapshot {
            is_playing: false,
            ..Default::default()
        });
    }

    hlog_trace!("snapshot: step 4 — turn/career info");
    let month = unsafe { call_i32(wsmd, chain.m_get_month) };
    let current_turn = unsafe { read_obscured_int_field(wsmd, chain.f_total_turn_num) };
    let total_races = unsafe { call_i32(wsmd, chain.m_get_total_races) };
    let win_count = unsafe { call_i32(wsmd, chain.m_get_win_count) };

    hlog_trace!("snapshot: step 5 — get_Character");
    let chara = unsafe { call_obj(wsmd, chain.m_get_character) };
    if chara.is_null() {
        hlog_warn!("read_snapshot: get_Character returned null");
        return Some(CareerSnapshot {
            is_playing: true,
            current_turn,
            month,
            total_races,
            win_count,
            ..Default::default()
        });
    }

    hlog_trace!("snapshot: step 6 — stats (chara={:?})", chara);
    let speed = unsafe { call_i32(chara, chain.m_get_speed) };
    let stamina = unsafe { call_i32(chara, chain.m_get_stamina) };
    let power = unsafe { call_i32(chara, chain.m_get_power) };
    let guts = unsafe { call_i32(chara, chain.m_get_guts) };
    let wiz = unsafe { call_i32(chara, chain.m_get_wiz) };
    let total_stats = unsafe { call_i32(chara, chain.m_get_all_total) };
    hlog_trace!("snapshot: step 6b — hp/motivation/fans");
    let hp = unsafe { call_i32(chara, chain.m_get_hp) };
    let max_hp = unsafe { call_i32(chara, chain.m_get_max_hp) };
    let motivation = unsafe { call_i32(chara, chain.m_get_motivation) };
    let fan_count = unsafe { call_i32(chara, chain.m_get_fan_count) };
    let card_id = unsafe { call_i32(chara, chain.m_get_card_id) };

    hlog_trace!("snapshot: step 7 — training levels");
    let training_levels = read_training_levels(chara, chain);

    hlog_trace!("snapshot: step 8 — aptitudes/star");
    let aptitudes = read_aptitudes(chara, chain);
    let star = read_star(chara, chain);

    hlog_trace!("snapshot: step 9 — stat caps");
    let stat_caps = read_stat_caps(chara);

    hlog_trace!("snapshot: step 10 — command info");
    let command_infos = read_command_infos(wsmd);
    let partner_placements = partner_placements_from(&command_infos);
    {
        static LAST_PLACEMENT_TURN: AtomicI32 = AtomicI32::new(-1);
        if LAST_PLACEMENT_TURN.swap(current_turn, Ordering::Relaxed) != current_turn {
            for info in &command_infos {
                let facility = facility_index_of(info.command_id);
                let ids: Vec<i32> = info.partners.iter().map(|&(id, _, _)| id).collect();
                hlog_info!(
                    "placements turn={current_turn} command_id={} facility={facility:?} partners={ids:?}",
                    info.command_id
                );
            }
        }
    }
    let (failure_rates, stat_gains, per_stat_gains, per_facility_bond_pressure, scenario_command_base) =
        align_command_infos(&command_infos);

    let scenario_id = unsafe { call_i32(chara, chain.m_get_scenario_id) };

    let effect_array = unsafe { call_obj(chara, chain.m_get_chara_effect_id_array) };
    let chara_effect_ids = unsafe { read_obscured_int_array(effect_array) };
    {
        static EFFECTS_LOGGED: AtomicBool = AtomicBool::new(false);
        if !chara_effect_ids.is_empty() && !EFFECTS_LOGGED.swap(true, Ordering::Relaxed) {
            hlog_info!("Active chara effect ids (状態): {:?}", chara_effect_ids);
            let unknown: Vec<i32> = chara_effect_ids
                .iter()
                .copied()
                .filter(|&id| !honse_career_meta::is_known(id))
                .collect();
            if !unknown.is_empty() {
                hlog_warn!("Unmapped chara effect ids (add to chara_effects table): {:?}", unknown);
            }
        }
    }
    {
        static CMD_LOGGED: AtomicBool = AtomicBool::new(false);
        if !CMD_LOGGED.swap(true, Ordering::Relaxed) {
            hlog_info!(
                "Command info: scenario_id={} failure_rates={:?} stat_gains={:?} per_stat_gains={:?} bond_pressure={:?}",
                scenario_id,
                failure_rates,
                stat_gains,
                per_stat_gains,
                per_facility_bond_pressure
            );
        }
    }

    hlog_trace!("snapshot: complete (turn={}, total={})", current_turn, total_stats);
    Some(CareerSnapshot {
        is_playing: true,
        current_turn,
        month,
        speed,
        stamina,
        power,
        guts,
        wiz,
        total_stats,
        hp,
        max_hp,
        motivation,
        fan_count,
        card_id,
        skill_point: super::read_skill_points().unwrap_or(0),
        total_races,
        win_count,
        training_levels,
        stat_caps,
        aptitudes,
        star,
        evaluation_value: None,
        failure_rates,
        stat_gains,
        per_stat_gains,
        per_facility_bond_pressure,
        partner_placements,
        scenario_command_base,
        scenario_id,
        scenario_state: read_scenario_state(chara, wsmd, scenario_id, current_turn),
        chara_effect_ids,
    })
}

fn partner_placements_from(infos: &[CommandInfo]) -> HashMap<i32, (usize, f32)> {
    let mut map = HashMap::new();
    for info in infos {
        let Some(facility) = facility_index_of(info.command_id) else {
            continue;
        };
        for &(target_id, pressure, _is_guest) in &info.partners {
            map.insert(target_id, (facility, pressure));
        }
    }
    map
}

#[allow(clippy::type_complexity)]
fn align_command_infos(infos: &[CommandInfo]) -> ([i32; 5], [i32; 5], [[i32; 5]; 5], [f32; 5], i32) {
    let mut failure = [-1i32; 5];
    let mut gain = [0i32; 5];
    let mut per_stat = [[0i32; 5]; 5];
    let mut bond = [0f32; 5];
    let mut base = 0;
    for info in infos {
        if let Some(idx) = facility_index_of(info.command_id) {
            failure[idx] = info.failure_rate;
            gain[idx] = info.stat_gain;
            per_stat[idx] = info.per_stat;
            bond[idx] = info.bond_pressure;
            if idx == 0 {
                base = info.command_id;
            }
        }
    }
    (failure, gain, per_stat, bond, base)
}

fn facility_index_of(command_id: i32) -> Option<usize> {
    COMMAND_ID_SETS
        .iter()
        .find_map(|set| set.iter().position(|&c| c == command_id))
}

fn read_stat_caps(chara: *mut c_void) -> [i32; 5] {
    let sdk = Sdk::get();
    let klass = unsafe { *(chara as *const *mut c_void) };
    let names = [
        "<MaxSpeed>k__BackingField",
        "<MaxStamina>k__BackingField",
        "<MaxPower>k__BackingField",
        "<MaxGuts>k__BackingField",
        "<MaxWiz>k__BackingField",
    ];
    let mut caps = [0i32; 5];
    for (i, name) in names.iter().enumerate() {
        if let Some(field) = sdk.get_field_from_name(klass.cast(), name) {
            caps[i] = unsafe { read_obscured_int_field(chara, field.cast()) };
        }
    }
    caps
}

fn read_aptitudes(chara: *mut c_void, chain: &ResolvedChain) -> Aptitudes {
    unsafe {
        Aptitudes {
            dist_short: call_i32(chara, chain.m_apt_dist_short),
            dist_mile: call_i32(chara, chain.m_apt_dist_mile),
            dist_middle: call_i32(chara, chain.m_apt_dist_middle),
            dist_long: call_i32(chara, chain.m_apt_dist_long),
            style_nige: call_i32(chara, chain.m_apt_style_nige),
            style_senko: call_i32(chara, chain.m_apt_style_senko),
            style_sashi: call_i32(chara, chain.m_apt_style_sashi),
            style_oikomi: call_i32(chara, chain.m_apt_style_oikomi),
            ground_turf: call_i32(chara, chain.m_apt_ground_turf),
            ground_dirt: call_i32(chara, chain.m_apt_ground_dirt),
        }
    }
}

fn read_star(chara: *mut c_void, chain: &ResolvedChain) -> i32 {
    let rarity_obj = unsafe { call_obj(chara, chain.m_get_card_rarity_data) };
    if rarity_obj.is_null() {
        return 0;
    }
    let sdk = Sdk::get();
    let klass = unsafe { *(rarity_obj as *const *mut c_void) };
    let Some(field) = sdk.get_field_from_name(klass.cast(), "Rarity") else {
        return 0;
    };
    let mut rarity: i32 = 0;
    unsafe {
        sdk.get_field_value(rarity_obj.cast(), field, &mut rarity as *mut _ as *mut c_void);
    }
    rarity
}

const COMMAND_ID_SETS: &[[i32; 5]] = &[
    [101, 105, 102, 103, 106],
    [601, 602, 603, 604, 605],
    [1101, 1102, 1103, 1104, 1105],
    [2101, 2102, 2103, 2104, 2105],
    [2201, 2202, 2203, 2204, 2205],
    [2301, 2302, 2303, 2304, 2305],
    [901, 902, 903, 904, 906],
];

fn read_training_levels(chara: *mut c_void, chain: &ResolvedChain) -> [i32; 5] {
    let sdk = Sdk::get();
    hlog_trace!("training_levels: checking _trainingLevelDic field");
    let chara_klass = unsafe { *(chara as *const *mut c_void) };
    let Some(field) = sdk.get_field_from_name(chara_klass.cast(), "_trainingLevelDic") else {
        hlog_trace!("training_levels: _trainingLevelDic field not found");
        return [0; 5];
    };

    let mut dict_ptr: *mut c_void = std::ptr::null_mut();
    unsafe {
        sdk.get_field_value(chara.cast(), field, &mut dict_ptr as *mut _ as *mut c_void);
    }
    if dict_ptr.is_null() {
        hlog_trace!("training_levels: dictionary is null, skipping");
        return [0; 5];
    }

    hlog_trace!("training_levels: probing command ID sets (dict={:?})", dict_ptr);
    for set in COMMAND_ID_SETS {
        let mut levels = [0i32; 5];
        let mut any_positive = false;

        for (i, &cmd_id) in set.iter().enumerate() {
            let level = unsafe { call_i32_with_i32(chara, chain.m_get_training_level, cmd_id) };
            levels[i] = level;
            if level > 0 {
                any_positive = true;
            }
        }

        if any_positive {
            static LEVELS_LOGGED: AtomicBool = AtomicBool::new(false);
            if !LEVELS_LOGGED.swap(true, Ordering::Relaxed) {
                hlog_info!("Training levels matched set {:?} → {:?}", set, levels);
            }
            return levels;
        }
    }

    hlog_trace!("training_levels: no matching command ID set found");
    [0; 5]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facility_index_maps_known_command_ids() {
        assert_eq!(facility_index_of(101), Some(0));
        assert_eq!(facility_index_of(105), Some(1));
        assert_eq!(facility_index_of(106), Some(4));
        assert_eq!(facility_index_of(603), Some(2));
        assert_eq!(facility_index_of(9999), None);
    }

    #[test]
    fn align_command_infos_places_by_facility() {
        let infos = [
            CommandInfo {
                command_id: 101,
                failure_rate: 3,
                stat_gain: 12,
                per_stat: [10, 0, 2, 0, 0],
                bond_pressure: 0.6,
                partners: vec![],
            },
            CommandInfo {
                command_id: 103,
                failure_rate: 28,
                stat_gain: 9,
                per_stat: [0, 0, 3, 6, 0],
                bond_pressure: 0.0,
                partners: vec![],
            },
        ];
        let (failure, gain, per_stat, bond, base) = align_command_infos(&infos);
        assert_eq!(failure, [3, -1, -1, 28, -1]);
        assert_eq!(gain, [12, 0, 0, 9, 0]);
        assert_eq!(per_stat[0], [10, 0, 2, 0, 0]);
        assert_eq!(per_stat[3], [0, 0, 3, 6, 0]);
        assert_eq!(per_stat[1], [0; 5]);
        assert_eq!(bond[0], 0.6);
        assert_eq!(bond[3], 0.0);
        assert_eq!(base, 101);
    }

    #[test]
    fn align_command_infos_ignores_unknown_ids() {
        let infos = [CommandInfo {
            command_id: 9999,
            failure_rate: 50,
            stat_gain: 20,
            per_stat: [4, 4, 4, 4, 4],
            bond_pressure: 0.9,
            partners: vec![],
        }];
        let (failure, gain, per_stat, bond, base) = align_command_infos(&infos);
        assert_eq!(failure, [-1; 5]);
        assert_eq!(gain, [0; 5]);
        assert_eq!(per_stat, [[0; 5]; 5]);
        assert_eq!(bond, [0.0; 5]);
        assert_eq!(base, 0);
    }
}
