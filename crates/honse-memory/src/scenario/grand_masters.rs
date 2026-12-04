use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::{LazyLock, Mutex, PoisonError};

use gm_tokens::advisories::{self, Advisory};
use gm_tokens::domain::{CareerPhase, FragmentSource, GoddessColor, TrainingType};
use gm_tokens::events::RunEvent;
use gm_tokens::mapper::{
    events_between, ActiveSpiritEffect, MasterData, VenusCharaInfo, VenusDataSet, VenusRaceHistory,
};
use gm_tokens::state::{replay_seeded, RunSnapshot};
use gm_tokens::tree::{SpiritSlot, TreeSnapshot, SPIRIT_FRAGMENT_MAX, VENUS_CHARA_RED, VENUS_CHARA_YELLOW};

use super::super::il2cpp::{
    call_obj, call_obj_with_i32, read_i32_field_any, read_list_items, read_obj_array, read_ref_field,
    resolve_obj_method,
};
use super::super::master_string::master_data_manager;

const REPLAY_SEED: u64 = 42;

const EFFECT_TYPE_PARAM_UP: i32 = 1;

const TURNS_PER_YEAR: u32 = 24;
const FINALE_AFTER_TURN: u32 = TURNS_PER_YEAR * 3;

#[derive(Debug, Clone)]
pub struct GmState {
    pub run: RunSnapshot,
    pub advisories: Vec<Advisory>,
    pub observed: TreeSnapshot,
    pub unresolved_slots: usize,
}

impl GmState {
    #[must_use]
    pub fn ready_to_absorb(&self) -> bool {
        self.observed.is_ready_to_absorb()
    }

    #[must_use]
    pub fn burst_color(&self) -> Option<GoddessColor> {
        self.observed.burst_color().or_else(|| self.run.tree.burst_color())
    }

    #[must_use]
    pub fn phase(&self) -> CareerPhase {
        self.run.phase
    }
}

enum Lookup<T> {
    Known(T),
    Missing,
    NotReady,
}

struct Tracker {
    prev: Option<VenusDataSet>,
    events: Vec<RunEvent>,
    masters: MasterData,
    spirit_misses: HashSet<u32>,
    effect_misses: HashSet<u32>,
    phase: CareerPhase,
    last_turn: u32,
    unresolved: usize,
}

impl Tracker {
    fn new() -> Self {
        Self {
            prev: None,
            events: Vec::new(),
            masters: MasterData::default(),
            spirit_misses: HashSet::new(),
            effect_misses: HashSet::new(),
            phase: CareerPhase::Junior,
            last_turn: 0,
            unresolved: 0,
        }
    }

    fn join(&mut self, slot: &SpiritSlot) {
        if slot.spirit_num >= SPIRIT_FRAGMENT_MAX {
            return;
        }

        if !self.masters.spirit_color.contains_key(&slot.spirit_id) && !self.spirit_misses.contains(&slot.spirit_id) {
            match unsafe { spirit_group_chara(slot.spirit_id) } {
                Lookup::Known(chara_id) => {
                    self.masters.spirit_color.insert(slot.spirit_id, chara_id);
                }
                Lookup::Missing => {
                    self.spirit_misses.insert(slot.spirit_id);
                }
                Lookup::NotReady => {}
            }
        }

        if !self.masters.effect_attribute.contains_key(&slot.effect_group_id)
            && !self.effect_misses.contains(&slot.effect_group_id)
        {
            match unsafe { effect_attribute(slot.effect_group_id) } {
                Lookup::Known(training) => {
                    self.masters.effect_attribute.insert(slot.effect_group_id, training);
                }
                Lookup::Missing => {
                    self.effect_misses.insert(slot.effect_group_id);
                }
                Lookup::NotReady => {}
            }
        }
    }
}

static TRACKER: LazyLock<Mutex<Tracker>> = LazyLock::new(|| Mutex::new(Tracker::new()));

pub fn reset() {
    *TRACKER.lock().unwrap_or_else(PoisonError::into_inner) = Tracker::new();
}

pub(super) fn observe(chara: *mut c_void, turn: i32) -> Option<GmState> {
    let venus = unsafe { read_ref_field(chara, &["ScenarioVenus", "WorkScenarioVenus"]) };
    if venus.is_null() {
        return None;
    }
    let packet = unsafe { read_packet(venus) };

    let turn = u32::try_from(turn).unwrap_or(0);
    let mut tracker = TRACKER.lock().unwrap_or_else(PoisonError::into_inner);

    for slot in &packet.spirit_info_array {
        tracker.join(slot);
    }

    fold(&mut tracker, &packet, turn);

    let run = replay_seeded(&tracker.events, REPLAY_SEED);
    let advisories = advisories::evaluate(&run);
    let observed = TreeSnapshot::from_packet(&packet.spirit_info_array);

    Some(GmState {
        run,
        advisories,
        observed,
        unresolved_slots: tracker.unresolved,
    })
}

fn fold(tracker: &mut Tracker, packet: &VenusDataSet, turn: u32) {
    if turn > 0 && turn < tracker.last_turn {
        *tracker = Tracker::new();
    }
    tracker.last_turn = turn;

    if turn > 0 {
        let phase = phase_for_turn(turn);
        if phase != tracker.phase {
            tracker.phase = phase;
            tracker.events.push(RunEvent::PhaseStarted { turn, phase });
        }
    }

    let Some(prev) = tracker.prev.replace(packet.clone()) else {
        return;
    };

    let source = if packet.venus_race_history_array.len() > prev.venus_race_history_array.len() {
        FragmentSource::TargetRace
    } else {
        FragmentSource::Training
    };

    let diff = events_between(&prev, packet, &tracker.masters, turn, source);
    tracker.events.extend(diff.events);
    tracker.unresolved += diff.unresolved_slots;
}

const fn phase_for_turn(turn: u32) -> CareerPhase {
    if turn > FINALE_AFTER_TURN {
        CareerPhase::UraFinale
    } else if turn > TURNS_PER_YEAR * 2 {
        CareerPhase::Senior
    } else if turn > TURNS_PER_YEAR {
        CareerPhase::Classic
    } else {
        CareerPhase::Junior
    }
}

unsafe fn read_packet(venus: *mut c_void) -> VenusDataSet {
    VenusDataSet {
        spirit_info_array: unsafe { read_spirit_slots(venus) },
        venus_spirit_active_effect_info_array: unsafe { read_active_effects(venus) },
        venus_chara_info_array: unsafe { read_goddesses(venus) },
        venus_race_history_array: unsafe { read_races(venus) },
    }
}

unsafe fn rows(obj: *mut c_void, field: &str) -> Vec<*mut c_void> {
    let array = unsafe { read_ref_field(obj, &[field]) };
    let Some((base, len)) = (unsafe { read_obj_array(array) }) else {
        return Vec::new();
    };
    (0..len)
        .map(|i| unsafe { *base.add(i) })
        .filter(|row| !row.is_null())
        .collect()
}

fn slot_index(raw: i32) -> u8 {
    u8::try_from(raw).unwrap_or(u8::MAX)
}

fn id(raw: i32) -> u32 {
    u32::try_from(raw).unwrap_or(0)
}

unsafe fn read_spirit_slots(venus: *mut c_void) -> Vec<SpiritSlot> {
    unsafe { rows(venus, "SpiritInfoArray") }
        .into_iter()
        .map(|row| unsafe {
            SpiritSlot {
                spirit_num: slot_index(read_i32_field_any(row, &["spirit_num"])),
                spirit_id: id(read_i32_field_any(row, &["spirit_id"])),
                effect_group_id: id(read_i32_field_any(row, &["effect_group_id"])),
            }
        })
        .collect()
}

unsafe fn read_active_effects(venus: *mut c_void) -> Vec<ActiveSpiritEffect> {
    unsafe { rows(venus, "VenusSpiritActiveEffectInfoArray") }
        .into_iter()
        .map(|row| unsafe {
            ActiveSpiritEffect {
                chara_id: id(read_i32_field_any(row, &["chara_id"])),
                effect_group_id: id(read_i32_field_any(row, &["effect_group_id"])),
                begin_turn: id(read_i32_field_any(row, &["begin_turn"])),
                end_turn: id(read_i32_field_any(row, &["end_turn"])),
            }
        })
        .collect()
}

unsafe fn read_goddesses(venus: *mut c_void) -> Vec<VenusCharaInfo> {
    unsafe { rows(venus, "VenusCharaInfoArray") }
        .into_iter()
        .map(|row| unsafe {
            VenusCharaInfo {
                chara_id: id(read_i32_field_any(row, &["chara_id"])),
                venus_level: id(read_i32_field_any(row, &["venus_level"])),
            }
        })
        .collect()
}

unsafe fn read_races(venus: *mut c_void) -> Vec<VenusRaceHistory> {
    unsafe { rows(venus, "VenusRaceHistryArray") }
        .into_iter()
        .map(|row| unsafe {
            VenusRaceHistory {
                race_num: id(read_i32_field_any(row, &["race_num"])),
                turn: id(read_i32_field_any(row, &["turn"])),
                result_rank: id(read_i32_field_any(row, &["result_rank"])),
            }
        })
        .collect()
}

unsafe fn spirit_group_chara(spirit_id: u32) -> Lookup<u32> {
    let Some(table) = (unsafe { master_table("get_masterSingleModeVenusSpiritGroup") }) else {
        return Lookup::NotReady;
    };
    let (Some(get), spirit) = (
        unsafe { resolve_obj_method(table, "Get", 1) },
        i32::try_from(spirit_id).unwrap_or(0),
    ) else {
        return Lookup::Missing;
    };
    let row = unsafe { call_obj_with_i32(table, get, spirit) };
    if row.is_null() {
        return Lookup::Missing;
    }
    let chara_id = id(unsafe { read_i32_field_any(row, &["CharaId"]) });
    if (VENUS_CHARA_RED..=VENUS_CHARA_YELLOW).contains(&chara_id) {
        Lookup::Known(chara_id)
    } else {
        Lookup::Missing
    }
}

unsafe fn effect_attribute(effect_group_id: u32) -> Lookup<TrainingType> {
    let Some(table) = (unsafe { master_table("get_masterSingleModeVenusSpiritEffect") }) else {
        return Lookup::NotReady;
    };
    let group = i32::try_from(effect_group_id).unwrap_or(0);
    let Some(get_list) = (unsafe { resolve_obj_method(table, "GetListWithSpiritEffectGroupId", 1) }) else {
        return Lookup::Missing;
    };
    let list = unsafe { call_obj_with_i32(table, get_list, group) };
    let rows = unsafe { read_list_items(list, &["items", "_items"]) };
    if rows.is_empty() {
        return Lookup::NotReady;
    }
    for row in rows {
        unsafe {
            if read_i32_field_any(row, &["EffectType"]) != EFFECT_TYPE_PARAM_UP {
                continue;
            }
            if let Some(training) = attribute(read_i32_field_any(row, &["EffectValue1"])) {
                return Lookup::Known(training);
            }
        }
    }
    Lookup::Missing
}

unsafe fn master_table(getter: &str) -> Option<*mut c_void> {
    let manager = master_data_manager()?;
    let method = unsafe { resolve_obj_method(manager, getter, 0) }?;
    let table = unsafe { call_obj(manager, method) };
    (!table.is_null()).then_some(table)
}

const fn attribute(effect_value: i32) -> Option<TrainingType> {
    match effect_value {
        1 => Some(TrainingType::Speed),
        2 => Some(TrainingType::Stamina),
        3 => Some(TrainingType::Power),
        4 => Some(TrainingType::Guts),
        5 => Some(TrainingType::Wit),
        30 => Some(TrainingType::SkillPoints),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use gm_tokens::tree::VENUS_CHARA_BLUE;

    use super::*;

    fn joinable_masters() -> MasterData {
        let mut masters = MasterData::default();
        masters.spirit_color.insert(501, VENUS_CHARA_RED);
        masters.effect_attribute.insert(10, TrainingType::Speed);
        masters
    }

    fn joined() -> Tracker {
        let mut tracker = Tracker::new();
        tracker.masters = joinable_masters();
        tracker
    }

    const fn slot(spirit_num: u8, spirit_id: u32, effect_group_id: u32) -> SpiritSlot {
        SpiritSlot {
            spirit_num,
            spirit_id,
            effect_group_id,
        }
    }

    #[test]
    fn years_turn_over_at_the_end_of_each_junior_and_classic_year() {
        assert_eq!(phase_for_turn(1), CareerPhase::Junior);
        assert_eq!(phase_for_turn(24), CareerPhase::Junior);
        assert_eq!(phase_for_turn(25), CareerPhase::Classic);
        assert_eq!(phase_for_turn(48), CareerPhase::Classic);
        assert_eq!(phase_for_turn(49), CareerPhase::Senior);
        assert_eq!(phase_for_turn(72), CareerPhase::Senior);
        assert_eq!(phase_for_turn(73), CareerPhase::UraFinale);
    }

    #[test]
    fn the_first_packet_of_a_run_is_the_baseline() {
        let mut tracker = joined();
        let packet = VenusDataSet {
            spirit_info_array: vec![slot(0, 501, 10), slot(1, 501, 10), slot(2, 501, 10)],
            ..VenusDataSet::default()
        };

        fold(&mut tracker, &packet, 20);

        assert!(tracker.events.is_empty(), "events: {:?}", tracker.events);
        assert!(tracker.prev.is_some());
    }

    #[test]
    fn a_new_bottom_slot_becomes_one_fragment() {
        let mut tracker = joined();
        fold(&mut tracker, &VenusDataSet::default(), 5);

        let next = VenusDataSet {
            spirit_info_array: vec![slot(0, 501, 10)],
            ..VenusDataSet::default()
        };
        fold(&mut tracker, &next, 6);

        let run = replay_seeded(&tracker.events, REPLAY_SEED);
        assert_eq!(run.pending_slots.len(), 1);
        assert_eq!(run.pending_slots[0].color, GoddessColor::Red);
        assert_eq!(run.pending_slots[0].training, TrainingType::Speed);
        assert_eq!(run.pending_slots[0].source, FragmentSource::Training);
    }

    #[test]
    fn a_new_race_row_marks_that_turn_as_a_target_race() {
        let mut tracker = joined();
        fold(&mut tracker, &VenusDataSet::default(), 11);

        let next = VenusDataSet {
            spirit_info_array: vec![slot(0, 501, 10)],
            venus_race_history_array: vec![VenusRaceHistory {
                race_num: 1,
                turn: 11,
                result_rank: 1,
            }],
            ..VenusDataSet::default()
        };
        fold(&mut tracker, &next, 11);

        let run = replay_seeded(&tracker.events, REPLAY_SEED);
        assert_eq!(run.pending_slots[0].source, FragmentSource::TargetRace);
        assert_eq!(run.races_won, 1);
        assert_eq!(run.races_lost, 0);
    }

    #[test]
    fn a_burst_levels_the_goddess_it_belongs_to() {
        let mut tracker = joined();
        fold(&mut tracker, &VenusDataSet::default(), 40);

        let next = VenusDataSet {
            venus_spirit_active_effect_info_array: vec![ActiveSpiritEffect {
                chara_id: VENUS_CHARA_BLUE,
                effect_group_id: 10,
                begin_turn: 40,
                end_turn: 42,
            }],
            ..VenusDataSet::default()
        };
        fold(&mut tracker, &next, 40);

        let run = replay_seeded(&tracker.events, REPLAY_SEED);
        assert_eq!(run.goddess_levels[gm_tokens::domain::GoddessColor::Blue.index()], 1);
        assert_eq!(run.goddess_levels[gm_tokens::domain::GoddessColor::Red.index()], 0);
    }

    #[test]
    fn a_year_boundary_is_recorded_once() {
        let mut tracker = joined();
        fold(&mut tracker, &VenusDataSet::default(), 24);
        assert!(tracker.events.is_empty());

        fold(&mut tracker, &VenusDataSet::default(), 25);
        assert_eq!(tracker.events.len(), 1);

        fold(&mut tracker, &VenusDataSet::default(), 30);
        assert_eq!(tracker.events.len(), 1);

        let run = replay_seeded(&tracker.events, REPLAY_SEED);
        assert_eq!(run.phase, CareerPhase::Classic);
    }

    #[test]
    fn a_smaller_turn_starts_a_new_run() {
        let mut tracker = joined();
        fold(&mut tracker, &VenusDataSet::default(), 40);
        fold(&mut tracker, &VenusDataSet::default(), 41);

        let second_run = VenusDataSet {
            spirit_info_array: vec![slot(0, 501, 10)],
            ..VenusDataSet::default()
        };
        fold(&mut tracker, &second_run, 1);

        assert!(tracker.events.is_empty(), "events: {:?}", tracker.events);
        assert_eq!(tracker.phase, CareerPhase::Junior);
    }

    #[test]
    fn unresolved_slots_stay_counted_after_the_turn_they_were_lost() {
        let mut tracker = Tracker::new();
        let packet = VenusDataSet {
            spirit_info_array: vec![slot(0, 501, 10)],
            ..VenusDataSet::default()
        };

        fold(&mut tracker, &packet, 5);
        assert!(tracker.events.is_empty());

        fold(&mut tracker, &packet, 6);
        assert_eq!(tracker.unresolved, 0, "the baseline packet is not a diff");

        let with_slot = VenusDataSet {
            spirit_info_array: vec![slot(0, 501, 10), slot(1, 999, 10)],
            ..VenusDataSet::default()
        };
        fold(&mut tracker, &with_slot, 7);
        assert_eq!(tracker.unresolved, 1);

        fold(&mut tracker, &with_slot, 8);
        assert_eq!(tracker.unresolved, 1, "still missing from the run");
    }

    #[test]
    fn slot_indexes_the_layout_cannot_hold_are_rejected() {
        assert_eq!(slot_index(0), 0);
        assert_eq!(slot_index(15), 15);
        assert_eq!(slot_index(-1), u8::MAX);
        assert_eq!(slot_index(200), 200);
        assert_eq!(slot_index(300), u8::MAX);
    }

    #[test]
    fn ids_never_go_negative() {
        assert_eq!(id(9041), 9041);
        assert_eq!(id(-5), 0);
    }

    #[test]
    fn param_up_values_map_to_the_stats_they_raise() {
        assert_eq!(attribute(1), Some(TrainingType::Speed));
        assert_eq!(attribute(5), Some(TrainingType::Wit));
        assert_eq!(attribute(30), Some(TrainingType::SkillPoints));
        assert_eq!(attribute(6), None);
        assert_eq!(attribute(0), None);
    }
}
