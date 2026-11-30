//! Grand Masters (Venus) live state: the 16-slot tree, the goddess levels, the
//! facility points and the guide's burst advisories.
//!
//! # What is read
//!
//! ```text
//! WorkSingleModeCharaData.ScenarioVenus -> WorkSingleModeScenarioVenus
//!   .SpiritInfoArray                     SingleModeVenusSpiritInfo[]
//!       { spirit_num, spirit_id, effect_group_id }
//!   .VenusSpiritActiveEffectInfoArray    { chara_id, effect_group_id, begin_turn, end_turn }
//!   .VenusCharaInfoArray                 { chara_id, venus_level }
//!   .VenusRaceHistryArray                { race_num, turn, result_rank }
//!
//! Singleton<MasterDataManager>
//!   .get_masterSingleModeVenusSpiritGroup() -> MasterSingleModeVenusSpiritGroup
//!       .Get(spirit_id)                     -> CharaId
//!   .get_masterSingleModeVenusSpiritEffect()
//!       .GetListWithSpiritEffectGroupId(g)  -> rows with EffectType / EffectValue1
//! ```
//!
//! The four array field names are the server packet's own, `Histry` included;
//! the game spells it that way. The same chains are read through
//! Il2CppInterop by `honse-mods`' `Gm/GmReader.cs` and `Gm/GmMasters.cs`, which
//! is the only reason these names are known — verify them against a class dump
//! after a game update, since a renamed field reads as a silent zero here.
//!
//! # The packet is a delta, so the tracker is stateful
//!
//! Nothing on the scenario object says "you gained a fragment"; the game sends
//! a whole `venus_data_set` and the client works the difference out. Two
//! consecutive packets are what make an event, so this module keeps the
//! previous packet per career and diffs against it. That is why the read is not
//! a pure function of the object the way the Grand Live reader is.
//!
//! The diff, the replay and the advisory rules live in the `gm-tokens` crate —
//! the same logic the BepInEx plugin loads as a DLL. This module is only the
//! translation between IL2CPP memory and that crate's input.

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

/// The replay seed. The tree's merge rules have two coin flips (80/20 training
/// inheritance, PK ties); a fixed seed makes the same event list predict the
/// same tree every capture instead of reshuffling in front of the player.
const REPLAY_SEED: u64 = 42;

/// `SingleModeVenusSpiritEffect.EffectType` for a ParamUp row.
const EFFECT_TYPE_PARAM_UP: i32 = 1;

/// Last turn of each year: Junior is 1..=24, Classic 25..=48, Senior 49..=72,
/// everything after is the finale. That is the split the guide's 3-4-4-1 burst
/// plan is counted against, and it decides a label as well as advice — check it
/// if the game ever changes the turn layout.
const TURNS_PER_YEAR: u32 = 24;
const FINALE_AFTER_TURN: u32 = TURNS_PER_YEAR * 3;

/// Everything a Grand Masters panel can show, rebuilt each settled capture.
#[derive(Debug, Clone)]
pub struct GmState {
    /// The event log replayed: phases, bursts, facility points, pending slots.
    pub run: RunSnapshot,
    /// The guide's rules of thumb for `run`.
    pub advisories: Vec<Advisory>,
    /// The tree as the packet reports it. Preferred over `run.tree` for
    /// display: that one is a prediction of slots the game has not filled yet.
    pub observed: TreeSnapshot,
    /// Bottom slots this diff could not resolve to a fragment, so they are on
    /// the tree but not in `run`. Never dropped silently.
    pub unresolved_slots: usize,
}

impl GmState {
    /// Whether the game is showing the absorbed goddess, which is its own gate
    /// for starting a burst.
    #[must_use]
    pub fn ready_to_absorb(&self) -> bool {
        self.observed.is_ready_to_absorb()
    }

    /// The burst color the tree settles on, observed first and predicted second.
    #[must_use]
    pub fn burst_color(&self) -> Option<GoddessColor> {
        self.observed.burst_color().or_else(|| self.run.tree.burst_color())
    }

    /// Career phase the run is in, from the last turn the tracker saw.
    #[must_use]
    pub fn phase(&self) -> CareerPhase {
        self.run.phase
    }
}

/// What the master tables could say about one id.
///
/// The distinction matters: a table that has not loaded yet will answer next
/// turn, while a row that is not there will not. Caching the first as a miss
/// loses a fragment; not caching the second costs a lookup per turn for the
/// rest of the run.
enum Lookup<T> {
    /// The join is known.
    Known(T),
    /// The tables answered, and have no such row.
    Missing,
    /// The tables are not loaded yet.
    NotReady,
}

/// One career's worth of tracker state, reset when the career changes.
struct Tracker {
    /// The packet the next diff is against. `None` until the first read, which
    /// becomes the baseline: a fresh career's first packet holds every fragment
    /// already on the tree, and diffing it against nothing would report all of
    /// them as gained this turn.
    prev: Option<VenusDataSet>,
    events: Vec<RunEvent>,
    masters: MasterData,
    /// Ids the master tables have no row for, so they are not asked again.
    spirit_misses: HashSet<u32>,
    effect_misses: HashSet<u32>,
    /// Phase the event log currently ends on.
    phase: CareerPhase,
    /// The turn the last folded packet carried. A turn cannot go backwards
    /// inside one run, so a smaller one means the next packet belongs to a
    /// different run.
    last_turn: u32,
    /// Bottom slots no master row could name, cumulative for the run. Each one
    /// is a fragment on the tree that the run's own totals do not count.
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

    /// Resolve a slot's master joins if they are not already known.
    ///
    /// Merged slots (8 and up) carry ids the fragment master rows do not
    /// describe, so they are not asked about — only the bottom row names a
    /// fragment the guide's tables have an answer for.
    fn join(&mut self, slot: &SpiritSlot) {
        if slot.spirit_num >= SPIRIT_FRAGMENT_MAX {
            return;
        }

        if !self.masters.spirit_color.contains_key(&slot.spirit_id) && !self.spirit_misses.contains(&slot.spirit_id) {
            // SAFETY: master data is a live singleton; the call resolves and
            // guards every object it touches.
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
            // SAFETY: as above.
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

/// The tracker for the career in progress.
static TRACKER: LazyLock<Mutex<Tracker>> = LazyLock::new(|| Mutex::new(Tracker::new()));

/// Forget the run: a new career starts with an empty log and no baseline.
pub(crate) fn reset() {
    *TRACKER.lock().unwrap_or_else(PoisonError::into_inner) = Tracker::new();
}

/// Read the scenario, fold this turn's delta into the event log, and replay it.
///
/// `chara` is the live `WorkSingleModeCharaData`, `turn` its current turn.
/// `None` when the run is not Grand Masters or the scenario object is not built.
pub(super) fn observe(chara: *mut c_void, turn: i32) -> Option<GmState> {
    // SAFETY: `chara` is the WorkSingleModeCharaData the capture path holds.
    let venus = unsafe { read_ref_field(chara, &["ScenarioVenus", "WorkScenarioVenus"]) };
    if venus.is_null() {
        return None;
    }
    // SAFETY: non-null scenario object; every field below is resolved by name
    // from its own klass and every pointer is null-checked before use.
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

/// Fold one packet into the tracker's event log.
///
/// Split out of [`observe`] so the delta handling can be exercised without a
/// game attached: this half touches nothing but the tracker and the packet.
fn fold(tracker: &mut Tracker, packet: &VenusDataSet, turn: u32) {
    // A run that starts while the lifecycle never reported the previous one
    // ending would otherwise be diffed against the old run's last packet, and
    // every event of the new run would be wrong. The turn is the tell: it only
    // grows inside a run.
    if turn > 0 && turn < tracker.last_turn {
        *tracker = Tracker::new();
    }
    tracker.last_turn = turn;

    // A phase starts once. The panel's per-phase advice counts bursts per
    // phase, so the event has to be recorded when the year turns over rather
    // than derived at display time.
    if turn > 0 {
        let phase = phase_for_turn(turn);
        if phase != tracker.phase {
            tracker.phase = phase;
            tracker.events.push(RunEvent::PhaseStarted { turn, phase });
        }
    }

    let Some(prev) = tracker.prev.replace(packet.clone()) else {
        // First packet of the run: the baseline, no events.
        return;
    };

    // Which action produced this packet is not in the packet. A new
    // race-history row is the one case that can be told apart, and a target
    // race is the one source that always double-drops — the difference between
    // 1 and 2 fragments per slot.
    let source = if packet.venus_race_history_array.len() > prev.venus_race_history_array.len() {
        FragmentSource::TargetRace
    } else {
        FragmentSource::Training
    };

    let diff = events_between(&prev, packet, &tracker.masters, turn, source);
    tracker.events.extend(diff.events);
    // Cumulative, not this turn's: a slot that failed to resolve is skipped by
    // every later diff too — the packet that carried it is already the baseline
    // — so its fragment stays missing from the run for the rest of the career.
    // Reporting only the current diff would show zero the next turn while the
    // totals were still short.
    tracker.unresolved += diff.unresolved_slots;
}

/// The guide's phase for a turn number.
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

/// Read the four arrays the crate diffs.
///
/// # Safety
/// `venus` must be a non-null live `WorkSingleModeScenarioVenus`.
unsafe fn read_packet(venus: *mut c_void) -> VenusDataSet {
    VenusDataSet {
        spirit_info_array: unsafe { read_spirit_slots(venus) },
        venus_spirit_active_effect_info_array: unsafe { read_active_effects(venus) },
        venus_chara_info_array: unsafe { read_goddesses(venus) },
        venus_race_history_array: unsafe { read_races(venus) },
    }
}

/// One field's rows, as objects. Empty when the array field or the array is
/// null, which is what an unstarted run looks like.
///
/// # Safety
/// `obj` must be a non-null live IL2CPP object.
unsafe fn rows(obj: *mut c_void, field: &str) -> Vec<*mut c_void> {
    // SAFETY: forwarded contract; `read_obj_array` null-checks and bounds-checks.
    let array = unsafe { read_ref_field(obj, &[field]) };
    // SAFETY: as above.
    let Some((base, len)) = (unsafe { read_obj_array(array) }) else {
        return Vec::new();
    };
    // SAFETY: `i < len` and every slot of a reference-type array holds an
    // object pointer or null.
    (0..len)
        .map(|i| unsafe { *base.add(i) })
        .filter(|row| !row.is_null())
        .collect()
}

/// `spirit_num` as a u8 slot index. A value the slot layout cannot hold is
/// reported as `u8::MAX`, which the crate skips rather than misplaces.
fn slot_index(raw: i32) -> u8 {
    u8::try_from(raw).unwrap_or(u8::MAX)
}

/// A non-negative id, or `0` for a value that is not one.
fn id(raw: i32) -> u32 {
    u32::try_from(raw).unwrap_or(0)
}

/// # Safety
/// `venus` must be a non-null live `WorkSingleModeScenarioVenus`.
unsafe fn read_spirit_slots(venus: *mut c_void) -> Vec<SpiritSlot> {
    // SAFETY: forwarded contract.
    unsafe { rows(venus, "SpiritInfoArray") }
        .into_iter()
        // SAFETY: each row is a live SingleModeVenusSpiritInfo; the reads below
        // resolve their own fields from its klass.
        .map(|row| unsafe {
            SpiritSlot {
                spirit_num: slot_index(read_i32_field_any(row, &["spirit_num"])),
                spirit_id: id(read_i32_field_any(row, &["spirit_id"])),
                effect_group_id: id(read_i32_field_any(row, &["effect_group_id"])),
            }
        })
        .collect()
}

/// # Safety
/// `venus` must be a non-null live `WorkSingleModeScenarioVenus`.
unsafe fn read_active_effects(venus: *mut c_void) -> Vec<ActiveSpiritEffect> {
    // SAFETY: forwarded contract.
    unsafe { rows(venus, "VenusSpiritActiveEffectInfoArray") }
        .into_iter()
        // SAFETY: as above, for SingleModeVenusActiveSpiritEffect rows.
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

/// # Safety
/// `venus` must be a non-null live `WorkSingleModeScenarioVenus`.
unsafe fn read_goddesses(venus: *mut c_void) -> Vec<VenusCharaInfo> {
    // SAFETY: forwarded contract.
    unsafe { rows(venus, "VenusCharaInfoArray") }
        .into_iter()
        // SAFETY: as above, for SingleModeVenusCharaInfo rows.
        .map(|row| unsafe {
            VenusCharaInfo {
                chara_id: id(read_i32_field_any(row, &["chara_id"])),
                venus_level: id(read_i32_field_any(row, &["venus_level"])),
            }
        })
        .collect()
}

/// # Safety
/// `venus` must be a non-null live `WorkSingleModeScenarioVenus`.
unsafe fn read_races(venus: *mut c_void) -> Vec<VenusRaceHistory> {
    // SAFETY: forwarded contract. `Histry` is the game's spelling.
    unsafe { rows(venus, "VenusRaceHistryArray") }
        .into_iter()
        // SAFETY: as above, for SingleModeVenusRaceHistory rows.
        .map(|row| unsafe {
            VenusRaceHistory {
                race_num: id(read_i32_field_any(row, &["race_num"])),
                turn: id(read_i32_field_any(row, &["turn"])),
                result_rank: id(read_i32_field_any(row, &["result_rank"])),
            }
        })
        .collect()
}

/// `single_mode_venus_spirit_group.CharaId` — which goddess owns a fragment.
///
/// # Safety
/// Must be called on the Unity main thread: this calls game code.
unsafe fn spirit_group_chara(spirit_id: u32) -> Lookup<u32> {
    let Some(table) = (unsafe { master_table("get_masterSingleModeVenusSpiritGroup") }) else {
        return Lookup::NotReady;
    };
    // SAFETY: `table` is a live master table; `Get` is its own lookup method.
    let (Some(get), spirit) = (
        unsafe { resolve_obj_method(table, "Get", 1) },
        i32::try_from(spirit_id).unwrap_or(0),
    ) else {
        return Lookup::Missing;
    };
    // SAFETY: resolved 1-arg method on the live table.
    let row = unsafe { call_obj_with_i32(table, get, spirit) };
    if row.is_null() {
        return Lookup::Missing;
    }
    // SAFETY: `row` is a live master row.
    let chara_id = id(unsafe { read_i32_field_any(row, &["CharaId"]) });
    if (VENUS_CHARA_RED..=VENUS_CHARA_YELLOW).contains(&chara_id) {
        Lookup::Known(chara_id)
    } else {
        Lookup::Missing
    }
}

/// The attribute a fragment's effect group raises, from the group's ParamUp row.
///
/// # Safety
/// Must be called on the Unity main thread: this calls game code.
unsafe fn effect_attribute(effect_group_id: u32) -> Lookup<TrainingType> {
    let Some(table) = (unsafe { master_table("get_masterSingleModeVenusSpiritEffect") }) else {
        return Lookup::NotReady;
    };
    let group = i32::try_from(effect_group_id).unwrap_or(0);
    // SAFETY: `table` is a live master table with a per-group list lookup.
    let Some(get_list) = (unsafe { resolve_obj_method(table, "GetListWithSpiritEffectGroupId", 1) }) else {
        return Lookup::Missing;
    };
    // SAFETY: resolved 1-arg method on the live table.
    let list = unsafe { call_obj_with_i32(table, get_list, group) };
    // SAFETY: `list` is a List<SingleModeVenusSpiritEffect> or null.
    let rows = unsafe { read_list_items(list, &["items", "_items"]) };
    if rows.is_empty() {
        // No rows is also what a table that has not finished loading looks
        // like, and the two cannot be told apart here. Not cached: asking again
        // costs one lookup, while caching a miss loses every fragment of this
        // group for the rest of the run.
        return Lookup::NotReady;
    }
    for row in rows {
        // SAFETY: `row` is a live master row.
        unsafe {
            if read_i32_field_any(row, &["EffectType"]) != EFFECT_TYPE_PARAM_UP {
                continue;
            }
            if let Some(training) = attribute(read_i32_field_any(row, &["EffectValue1"])) {
                return Lookup::Known(training);
            }
        }
    }
    // Rows exist and none of them raises a stat, which a later read cannot
    // change.
    Lookup::Missing
}

/// A master table off the singleton, or `None` while master data is loading.
///
/// # Safety
/// Must be called on the Unity main thread.
unsafe fn master_table(getter: &str) -> Option<*mut c_void> {
    let manager = master_data_manager()?;
    // SAFETY: `manager` is the live MasterDataManager singleton and `getter` is
    // one of its 0-arg table getters.
    let method = unsafe { resolve_obj_method(manager, getter, 0) }?;
    // SAFETY: resolved 0-arg getter on the live singleton.
    let table = unsafe { call_obj(manager, method) };
    (!table.is_null()).then_some(table)
}

/// `EffectValue1` of a ParamUp row, as the training it raises.
///
/// The numbers are the master row's, not our ordering: 1..=5 are the five
/// stats and `30` is skill points, which is why this is a match and not a
/// subtraction.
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

    /// A tracker with the master joins already resolved, so `fold` can run
    /// without asking the game anything.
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
        // A mid-run session starts with every fragment already on the tree. If
        // that packet were diffed against nothing, all of them would count as
        // gained this turn and the tree would look three times its size.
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
        // A target race always double-drops, so the source on the fragment is
        // not cosmetic: it is the rate the guide's prediction runs on.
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

        // The rest of the year is the same phase and must not add another.
        fold(&mut tracker, &VenusDataSet::default(), 30);
        assert_eq!(tracker.events.len(), 1);

        let run = replay_seeded(&tracker.events, REPLAY_SEED);
        assert_eq!(run.phase, CareerPhase::Classic);
    }

    #[test]
    fn a_smaller_turn_starts_a_new_run() {
        // The lifecycle normally closes a career, but a run that begins without
        // that edge would diff against the previous run's last packet.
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
        // A slot the joins cannot name is skipped in the diff that first sees
        // it, and every later diff compares against that same packet — so the
        // fragment is gone for the career, and the count must not drop back to
        // zero and read as healthy.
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
        // Fits a u8, so it is passed through — the crate drops anything at or
        // past the 16 slots, which is the same outcome by a different route.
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
