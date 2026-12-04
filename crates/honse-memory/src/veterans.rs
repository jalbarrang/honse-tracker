use std::collections::{HashMap, HashSet};
use std::ffi::c_void;

use crate::compat::Sdk;

use super::il2cpp::{
    call_obj_with_i32, dict_values, read_i32_field_any, read_il2cpp_string, read_list_field, read_obj_array,
    read_obscured_bool, read_obscured_int, read_obscured_int_array, read_obscured_long, read_obscured_string,
    read_ref_field,
};

mod schema;

pub use schema::{
    jst_timestamp, Factor, FactorExtend, RaceResult, Skill, SuccessionChara, SupportCard, Veteran, SELF_POSITION,
};

pub fn read_veterans() -> Vec<Veteran> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { inner(None) })) {
        Ok(v) => v,
        Err(_) => {
            hlog_error!("read_veterans PANICKED");
            Vec::new()
        }
    }
}

#[must_use]
pub fn read_veterans_by_id(ids: &[i32]) -> Vec<Veteran> {
    if ids.is_empty() {
        return Vec::new();
    }
    let wanted: HashSet<i32> = ids.iter().copied().collect();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { inner(Some(&wanted)) })) {
        Ok(v) => v,
        Err(_) => {
            hlog_error!("read_veterans_by_id PANICKED");
            Vec::new()
        }
    }
}

#[must_use]
pub unsafe fn server_trained_chara_ids(array: *mut c_void) -> Vec<i32> {
    let Some((base, len)) = (unsafe { read_obj_array(array) }) else {
        return Vec::new();
    };
    (0..len)
        .filter_map(|i| {
            let element = unsafe { *base.add(i) };
            (!element.is_null()).then(|| unsafe { read_i32_field_any(element, &["trained_chara_id"]) })
        })
        .filter(|id| *id != 0)
        .collect()
}

#[must_use]
pub unsafe fn server_trained_chara_id(chara: *mut c_void) -> Option<i32> {
    if chara.is_null() {
        return None;
    }
    let id = unsafe { read_i32_field_any(chara, &["trained_chara_id"]) };
    (id != 0).then_some(id)
}

unsafe fn inner(wanted: Option<&HashSet<i32>>) -> Vec<Veteran> {
    let sdk = Sdk::get();
    let Some(image) = sdk.get_assembly_image("umamusume.dll") else {
        hlog_warn!(target: "training-tracker", "veterans: umamusume.dll not found");
        return Vec::new();
    };
    let Some(wdm_klass) = sdk.get_class(image, "Gallop", "WorkDataManager") else {
        hlog_warn!(target: "training-tracker", "veterans: WorkDataManager not found");
        return Vec::new();
    };
    let Some(wdm) = sdk.get_singleton(wdm_klass) else {
        hlog_warn!(target: "training-tracker", "veterans: no live WorkDataManager (is the account loaded?)");
        return Vec::new();
    };
    let wdm = wdm.cast::<c_void>();

    let work = unsafe { read_ref_field(wdm, &["trainedCharaData"]) };
    if work.is_null() {
        hlog_warn!(target: "training-tracker", "veterans: WorkDataManager.trainedCharaData is null");
        return Vec::new();
    }
    let dict = unsafe { read_ref_field(work, &["dataDic"]) };
    if dict.is_null() {
        hlog_warn!(target: "training-tracker", "veterans: WorkTrainedCharaData.dataDic is null");
        return Vec::new();
    }

    let favorites = unsafe { favorite_markers(work) };

    let entries = unsafe { dict_values(dict) };
    hlog_info!(
        target: "training-tracker",
        "veterans: {} entries in dataDic, {} favourite marker(s)",
        entries.len(),
        favorites.len()
    );
    entries
        .into_iter()
        .filter(|obj| match wanted {
            Some(ids) => ids.contains(&unsafe { read_obscured_int(*obj, "id") }),
            None => true,
        })
        .map(|obj| unsafe { veteran(obj, &favorites) })
        .collect()
}

unsafe fn favorite_markers(work: *mut c_void) -> HashMap<i32, (i32, String)> {
    let dict = unsafe { read_ref_field(work, &["favoriteDataDict"]) };
    if dict.is_null() {
        return HashMap::new();
    }
    unsafe { dict_values(dict) }
        .into_iter()
        .filter_map(|entry| {
            let id = unsafe { read_i32_field_any(entry, &["trainedCharaId"]) };
            if id == 0 {
                return None;
            }
            let icon = unsafe { read_i32_field_any(entry, &["type"]) };
            let memo = unsafe { read_il2cpp_string(read_ref_field(entry, &["memo"])) }.unwrap_or_default();
            Some((id, (icon, memo)))
        })
        .collect()
}

unsafe fn veteran(obj: *mut c_void, favorites: &HashMap<i32, (i32, String)>) -> Veteran {
    let int = |name: &str| unsafe { read_obscured_int(obj, name) };
    let long = |name: &str| unsafe { read_obscured_long(obj, name) };
    let flag = |name: &str| i32::from(unsafe { read_obscured_bool(obj, name) });

    let created = unsafe { read_obscured_string(obj, "createTime") };
    let factors = unsafe { read_ref_field(obj, &["factorDataArray"]) };
    let use_type = unsafe { super::il2cpp::read_i32_field_any(obj, &["useType"]) };
    let trained_chara_id = unsafe { read_obscured_int(obj, "id") };
    let marker = favorites.get(&trained_chara_id).cloned().unwrap_or_else(|| {
        let favorite = unsafe { read_ref_field(obj, &["favoriteData"]) };
        let icon = unsafe { read_i32_field_any(favorite, &["type"]) };
        let memo = unsafe { read_il2cpp_string(read_ref_field(favorite, &["memo"])) }.unwrap_or_default();
        (icon, memo)
    });

    Veteran {
        viewer_id: long("viewerId"),
        trained_chara_id,
        owner_viewer_id: long("ownerViewerId"),
        owner_trained_chara_id: int("ownerTrainedCharaId"),
        single_mode_chara_id: 0,
        chara_seed: 0,
        card_id: int("cardId"),
        succession_trained_chara_id_1: 0,
        succession_trained_chara_id_2: 0,
        use_type,
        speed: int("speed"),
        stamina: int("stamina"),
        power: int("power"),
        wiz: int("wiz"),
        guts: int("guts"),
        fans: int("fans"),
        rank_score: int("rankScore"),
        rank: int("rank"),
        scenario_id: int("scenarioId"),
        route_id: 0,
        arrive_route_race_id: 0,
        proper_ground_turf: int("properGroundTurf"),
        proper_ground_dirt: int("properGroundDirt"),
        proper_running_style_nige: int("properRunningStyleNige"),
        proper_running_style_senko: int("properRunningStyleSenko"),
        proper_running_style_sashi: int("properRunningStyleSashi"),
        proper_running_style_oikomi: int("properRunningStyleOikomi"),
        proper_distance_short: int("properDistanceShort"),
        proper_distance_mile: int("properDistanceMile"),
        proper_distance_middle: int("properDistanceMiddle"),
        proper_distance_long: int("properDistanceLong"),
        succession_num: int("successionCount"),
        rarity: int("rarity"),
        is_saved: flag("isSaved"),
        is_locked: flag("isLock"),
        talent_level: int("talentLevel"),
        race_cloth_id: 0,
        chara_grade: int("charaGrade"),
        running_style: int("runningStyle"),
        nickname_id: int("nickNameId"),
        wins: int("singleWinNum"),
        register_time: created.clone(),
        create_time: created,
        skill_array: unsafe { map_array(obj, "acquiredSkillArray", skill) },
        support_card_list: unsafe { map_array(obj, "supportCardArray", support_card) },
        race_result_list: unsafe { map_array(obj, "singleModeRaceResultArray", race_result) },
        win_saddle_id_array: unsafe { obscured_ints(obj, "winSaddleIdArray") },
        nickname_id_array: unsafe { obscured_ints(obj, "nickNameIdArray") },
        factor_info_array: unsafe { factor_infos(factors) },
        factor_extend_array: unsafe { factor_extends(SELF_POSITION, factors) },
        succession_chara_array: unsafe { succession_charas(obj) },
        icon_type: marker.0,
        memo: marker.1,
    }
}

unsafe fn map_array<T>(obj: *mut c_void, field: &str, decode: unsafe fn(*mut c_void) -> T) -> Vec<T> {
    let array = unsafe { read_ref_field(obj, &[field]) };
    let Some((base, len)) = (unsafe { read_obj_array(array) }) else {
        return Vec::new();
    };
    (0..len)
        .filter_map(|i| unsafe {
            let element = *base.add(i);
            (!element.is_null()).then(|| decode(element))
        })
        .collect()
}

unsafe fn obscured_ints(obj: *mut c_void, field: &str) -> Vec<i32> {
    let array = unsafe { read_ref_field(obj, &[field]) };
    unsafe { read_obscured_int_array(array) }
}

unsafe fn skill(obj: *mut c_void) -> Skill {
    Skill {
        skill_id: unsafe { read_obscured_int(obj, "masterId") },
        level: unsafe { read_obscured_int(obj, "level") },
    }
}

unsafe fn support_card(obj: *mut c_void) -> SupportCard {
    let int = |name: &str| unsafe { read_obscured_int(obj, name) };
    SupportCard {
        position: int("position"),
        support_card_id: int("supportCardId"),
        exp: int("exp"),
        limit_break_count: int("limitBreakCount"),
    }
}

unsafe fn race_result(obj: *mut c_void) -> RaceResult {
    let int = |name: &str| unsafe { read_obscured_int(obj, name) };
    RaceResult {
        turn: int("turn"),
        program_id: int("programId"),
        weather: int("weather"),
        ground_condition: int("groundCondition"),
        running_style: int("runningStyle"),
        popularity: 0,
        result_rank: int("resultRank"),
        result_time: 0,
        prize_money: 0,
    }
}

unsafe fn factor_infos(array: *mut c_void) -> Vec<Factor> {
    let Some((base, len)) = (unsafe { read_obj_array(array) }) else {
        return Vec::new();
    };
    (0..len)
        .filter_map(|i| unsafe {
            let factor = *base.add(i);
            (!factor.is_null()).then(|| Factor {
                factor_id: read_obscured_int(factor, "factorId"),
                level: read_obscured_int(factor, "factorLv"),
            })
        })
        .collect()
}

unsafe fn factor_extends(position_id: i32, array: *mut c_void) -> Vec<FactorExtend> {
    let Some((base, len)) = (unsafe { read_obj_array(array) }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in 0..len {
        let factor = unsafe { *base.add(i) };
        if factor.is_null() {
            continue;
        }
        let base_factor_id = unsafe { read_obscured_int(factor, "baseFactorId") };
        let Some((list, count, item)) = (unsafe { read_list_field(factor, "upgradeHistoryList") }) else {
            continue;
        };
        if !plausible(count, "upgradeHistoryList") {
            continue;
        }
        for index in 0..count {
            let history = unsafe { call_obj_with_i32(list, item, index) };
            if history.is_null() {
                continue;
            }
            out.push(FactorExtend {
                position_id,
                base_factor_id,
                factor_id: unsafe { read_obscured_int(history, "factorId") },
                register_time: jst_timestamp(unsafe { read_obscured_long(history, "upgradeDate") }),
            });
        }
    }
    out
}

fn plausible(count: i32, list: &str) -> bool {
    const MAX: i32 = 256;
    if (0..=MAX).contains(&count) {
        return true;
    }
    hlog_warn!(target: "training-tracker", "veterans: {list} reports {count} entries; skipped");
    false
}

unsafe fn succession_charas(obj: *mut c_void) -> Vec<SuccessionChara> {
    let Some((list, count, item)) = (unsafe { read_list_field(obj, "successionCharaList") }) else {
        return Vec::new();
    };
    if !plausible(count, "successionCharaList") {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count as usize);
    for index in 0..count {
        let chara = unsafe { call_obj_with_i32(list, item, index) };
        if chara.is_null() {
            continue;
        }
        let int = |name: &str| unsafe { read_obscured_int(chara, name) };
        let position_id = int("positionId");
        let factors = unsafe { read_ref_field(chara, &["factorDataArray"]) };
        out.push(SuccessionChara {
            position_id,
            card_id: int("cardId"),
            rank: int("rank"),
            rarity: int("rarity"),
            talent_level: int("level"),
            factor_info_array: unsafe { factor_infos(factors) },
            factor_extend_array: unsafe { factor_extends(position_id, factors) },
            win_saddle_id_array: unsafe { obscured_ints(chara, "winSaddleIdArray") },
            owner_viewer_id: unsafe { read_obscured_long(chara, "ownerViewerId") },
        });
    }
    out
}
