use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering as AtomicOrdering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use honse_memory::{EvaluationInfo, FiredEvent};

use crate::compat::Sdk;

use crate::deck_bonuses;
use crate::read_gate::{ApplyEvent, CareerEvent, CareerState};

static PREV_SUPPORT_IDS: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

static LIFECYCLE_STATE: AtomicU8 = AtomicU8::new(CareerState::Idle as u8);

#[must_use]
fn lifecycle_state() -> CareerState {
    CareerState::from_u8(LIFECYCLE_STATE.load(AtomicOrdering::Acquire))
}

fn advance_lifecycle(event: CareerEvent) -> (CareerState, CareerState) {
    let mut raw = LIFECYCLE_STATE.load(AtomicOrdering::Acquire);
    loop {
        let from = CareerState::from_u8(raw);
        let to = crate::read_gate::transition(from, event);
        match LIFECYCLE_STATE.compare_exchange_weak(raw, to as u8, AtomicOrdering::AcqRel, AtomicOrdering::Acquire) {
            Ok(_) => {
                hlog_info!(target: "settle-diag", "lifecycle {from:?} --{event:?}--> {to:?}");
                return (from, to);
            }
            Err(observed) => raw = observed,
        }
    }
}

pub fn note_view_change(view_id: i32) {
    let view = crate::read_gate::View::from_id(view_id);
    advance_lifecycle(CareerEvent::ViewChanged(view));
    request_capture();
}

#[must_use]
pub fn current_lifecycle_state() -> CareerState {
    lifecycle_state()
}

#[must_use]
pub fn reads_currently_unsafe() -> bool {
    reads_unsafe()
}

fn reads_unsafe() -> bool {
    !crate::read_gate::reads_permitted(lifecycle_state())
}

static CAPTURE_REQUESTED: AtomicBool = AtomicBool::new(false);
static CAPTURE_SCHEDULED: AtomicBool = AtomicBool::new(false);
static SCHEDULED_SINCE_MS: AtomicU64 = AtomicU64::new(0);

const SCHEDULE_STALE_MS: u64 = 5000;

pub(crate) fn enter_command() {
    advance_lifecycle(CareerEvent::CommandSubmitted);
}

pub(crate) fn apply_observed(event: ApplyEvent) {
    if matches!(event, ApplyEvent::CareerStart) {
        reset_career_state();
    }
    advance_lifecycle(CareerEvent::Applied(event));
    request_capture();
}

pub(crate) fn command_select_settled() {
    advance_lifecycle(CareerEvent::CommandSelectCompleted);
    request_capture();
}

pub(crate) fn command_view_play_in_completed() {
    advance_lifecycle(CareerEvent::CommandViewPlayInCompleted);
    request_capture();
}

pub(crate) fn request_capture() {
    if SHUTTING_DOWN.load(AtomicOrdering::Acquire) {
        return;
    }
    CAPTURE_REQUESTED.store(true, AtomicOrdering::Release);
}

fn take_schedule_slot(now: u64) -> bool {
    if SHUTTING_DOWN.load(AtomicOrdering::Acquire) {
        return false;
    }
    if !CAPTURE_REQUESTED.load(AtomicOrdering::Acquire) {
        return false;
    }
    if reads_unsafe() {
        return false;
    }
    if CAPTURE_SCHEDULED.swap(true, AtomicOrdering::AcqRel) {
        let since = SCHEDULED_SINCE_MS.load(AtomicOrdering::Relaxed);
        if since == 0 || now.saturating_sub(since) < SCHEDULE_STALE_MS {
            return false;
        }
    }
    SCHEDULED_SINCE_MS.store(now, AtomicOrdering::Relaxed);
    true
}

pub fn tick() {
    let now = now_ms();
    if take_schedule_slot(now) {
        Sdk::get().schedule_on_main_thread(capture_settled_turn_cb);
    }
    if take_scenario_refresh_slot(now) {
        Sdk::get().schedule_on_main_thread(refresh_scenario_cb);
    }
}

const SCENARIO_REFRESH_INTERVAL_MS: u64 = 400;

static SCENARIO_REFRESH_SCHEDULED: AtomicBool = AtomicBool::new(false);
static SCENARIO_REFRESH_AT_MS: AtomicU64 = AtomicU64::new(0);

fn scenario_refresh_screen() -> bool {
    matches!(
        crate::read_gate::View::from_id(honse_services::current_view_id()),
        crate::read_gate::View::GrandConcertTechniquesShop
    )
}

fn take_scenario_refresh_slot(now: u64) -> bool {
    if SHUTTING_DOWN.load(AtomicOrdering::Acquire) {
        return false;
    }
    if !scenario_refresh_screen() {
        crate::ui::clear_refresh_live();
        return false;
    }
    if current_lifecycle_state() != CareerState::CareerMenu {
        return false;
    }
    let last = SCENARIO_REFRESH_AT_MS.load(AtomicOrdering::Relaxed);
    if now.saturating_sub(last) < SCENARIO_REFRESH_INTERVAL_MS {
        return false;
    }
    if SCENARIO_REFRESH_SCHEDULED.swap(true, AtomicOrdering::AcqRel) {
        return false;
    }
    SCENARIO_REFRESH_AT_MS.store(now, AtomicOrdering::Relaxed);
    true
}

extern "C" fn refresh_scenario_cb() {
    if scenario_refresh_screen() && !SHUTTING_DOWN.load(AtomicOrdering::Acquire) {
        match honse_memory::read_light_refresh() {
            Some(refresh) => crate::ui::patch_light(&refresh),
            None => crate::ui::clear_refresh_live(),
        }
    }
    SCENARIO_REFRESH_SCHEDULED.store(false, AtomicOrdering::Release);
}

static VIEW_POLL_ARMED: AtomicBool = AtomicBool::new(false);

fn arm_view_poll() {
    if !VIEW_POLL_ARMED.swap(true, AtomicOrdering::AcqRel) {
        honse_services::set_view_poll_enabled(true);
    }
}

fn disarm_view_poll() {
    if VIEW_POLL_ARMED.swap(false, AtomicOrdering::AcqRel) {
        honse_services::set_view_poll_enabled(false);
    }
}

extern "C" fn capture_settled_turn_cb() {
    if SHUTTING_DOWN.load(AtomicOrdering::Acquire) {
        CAPTURE_SCHEDULED.store(false, AtomicOrdering::Release);
        return;
    }
    if reads_unsafe() {
        let state = lifecycle_state();
        hlog_debug!(target: "settle-diag", "capture DEFERRED — lifecycle={state:?}");
        CAPTURE_SCHEDULED.store(false, AtomicOrdering::Release);
        return;
    }
    CAPTURE_REQUESTED.store(false, AtomicOrdering::Release);
    if let Err(e) = std::panic::catch_unwind(capture_settled_turn_inner) {
        let msg = e
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| e.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "<non-string panic>".to_string());
        hlog_error!("capture_settled_turn_cb PANICKED: {msg} \u{2014} capture recovered for next edge");
    }
    CAPTURE_SCHEDULED.store(false, AtomicOrdering::Release);
}

fn career_inactive() {
    advance_lifecycle(CareerEvent::Reset);
    crate::ui::clear();
    reset_career_state();
    disarm_view_poll();
}

fn capture_settled_turn_inner() {
    if !honse_memory::ensure_resolved() {
        return;
    }

    let Some(chara) = honse_memory::get_chara_ptr() else {
        career_inactive();
        return;
    };

    let mut snapshot = honse_memory::read_snapshot();
    let is_playing = snapshot.as_ref().is_some_and(|s| s.is_playing);
    if !is_playing {
        career_inactive();
        return;
    }

    let skills = honse_memory::read_acquired_skills();
    let evaluations = honse_memory::read_evaluations();

    let support_ids = honse_memory::read_equipped_support_ids();
    let deck_changed = PREV_SUPPORT_IDS
        .lock()
        .ok()
        .is_some_and(|prev| !prev.is_empty() && !support_ids.is_empty() && prev.as_slice() != support_ids.as_slice());
    if deck_changed {
        crate::bond_progress::clear();
        deck_bonuses::clear();
        EVAL_DIAG_LOGGED.store(false, AtomicOrdering::Relaxed);
    }
    let fired_events = honse_memory::read_fired_events();
    crate::bond_progress::observe(&support_ids, &fired_events);
    deck_bonuses::try_capture(chara);
    if let Some(s) = snapshot.as_mut() {
        let stats = [s.speed, s.stamina, s.power, s.guts, s.wiz];
        s.evaluation_value = crate::evaluation::compute(stats, &s.aptitudes, s.star, &skills);
    }
    if let Some(s) = snapshot.as_ref() {
        crate::ui::publish(s);
    }
    honse_memory::venus_art::harvest();
    crate::venus_art_hook::flush_report();
    log_career_diagnostic(&evaluations, &support_ids, &fired_events);

    if let Ok(mut prev) = PREV_SUPPORT_IDS.lock() {
        prev.clone_from(&support_ids);
    }

    arm_view_poll();
}

static DIAG_SEQ: AtomicU64 = AtomicU64::new(0);

#[must_use]
fn format_diag_line(
    seq: u64,
    t_ms: u64,
    hook: &str,
    phase: &str,
    reason: &str,
    state: CareerState,
    permitted: bool,
    turn: Option<i32>,
    view_id: Option<i32>,
    thread: &str,
) -> String {
    let turn = turn.map_or_else(|| "na".to_owned(), |t| t.to_string());
    let view_id = view_id.map_or_else(|| "na".to_owned(), |v| v.to_string());
    format!(
        "seq={seq} t_ms={t_ms} hook={hook} phase={phase} reason={reason} state={state:?} permitted={} turn={turn} view_id={view_id} thread={thread}",
        u8::from(permitted)
    )
}

pub(crate) fn diag_settle_edge(
    hook: &'static str,
    phase: &'static str,
    reason: &'static str,
    view_id: Option<i32>,
    try_read_turn: bool,
) {
    let seq = DIAG_SEQ.fetch_add(1, AtomicOrdering::Relaxed);
    let state = lifecycle_state();
    let permitted = crate::read_gate::reads_permitted(state);
    let turn = if try_read_turn && permitted {
        honse_memory::diag_read_current_turn()
    } else {
        None
    };
    let line = format_diag_line(
        seq,
        now_ms(),
        hook,
        phase,
        reason,
        state,
        permitted,
        turn,
        view_id,
        &format!("{:?}", std::thread::current().id()),
    );
    hlog_info!(target: "settle-diag", "{line}");
}

pub(crate) fn reset_career_state() {
    EVAL_DIAG_LOGGED.store(false, AtomicOrdering::Relaxed);
    crate::bond_progress::clear();
    honse_memory::reset_next_song_observer();
    honse_memory::reset_grand_masters();
    deck_bonuses::clear();
    if let Ok(mut guard) = PREV_SUPPORT_IDS.lock() {
        guard.clear();
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

static EVAL_DIAG_LOGGED: AtomicBool = AtomicBool::new(false);

fn log_career_diagnostic(evaluations: &[EvaluationInfo], support_ids: &[(i32, i32)], fired: &[FiredEvent]) {
    if evaluations.is_empty() || EVAL_DIAG_LOGGED.swap(true, AtomicOrdering::Relaxed) {
        return;
    }
    hlog_info!(target: "training-tracker", "Eval diagnostic ({} rows):", evaluations.len());
    for e in evaluations {
        hlog_info!(
            target: "training-tracker",
            "  target_id={} value={} story_step={} guest_chara_id={} is_appear={} name={:?}",
            e.target_id, e.value, e.story_step, e.guest_chara_id, e.is_appear, e.name
        );
    }
    let target_ids: Vec<i32> = evaluations.iter().map(|e| e.target_id).collect();
    honse_memory::probe_eval_master(&target_ids);

    let st_ids: std::collections::HashSet<i32> = fired.iter().map(|e| e.story_id).collect();
    hlog_info!(target: "training-tracker", "Fired events: {} total", fired.len());
    for e in fired.iter().take(12) {
        hlog_info!(target: "training-tracker", "  event_id={} story_id={}", e.event_id, e.story_id);
    }

    hlog_info!(target: "training-tracker", "Deck map ({} slots):", support_ids.len());
    for (slot, support_id) in support_ids {
        let name = crate::master_data::support_card_name(*support_id as i64).unwrap_or("?");
        let max = crate::master_data::max_chain_steps(*support_id as i64);
        let keys = crate::master_data::chain_story_ids(*support_id as i64);
        let matched = keys.iter().filter(|sid| st_ids.contains(&(**sid as i32))).count();
        let sample: Vec<i64> = keys.iter().take(3).copied().collect();
        hlog_info!(
            target: "training-tracker",
            "  slot={} support_id={} name={:?} max={} chain_keys={} matched={} keys_sample={:?}",
            slot, support_id, name, max, keys.len(), matched, sample
        );
    }
}

pub fn shutdown() {
    SHUTTING_DOWN.store(true, AtomicOrdering::Release);
    CAPTURE_REQUESTED.store(false, AtomicOrdering::Release);
    CAPTURE_SCHEDULED.store(false, AtomicOrdering::Release);
    SCHEDULED_SINCE_MS.store(0, AtomicOrdering::Release);
    LIFECYCLE_STATE.store(CareerState::Idle as u8, AtomicOrdering::Release);
    disarm_view_poll();
    reset_career_state();
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_GUARD: Mutex<()> = Mutex::new(());

    fn reset_state() {
        SHUTTING_DOWN.store(false, AtomicOrdering::Release);
        CAPTURE_REQUESTED.store(false, AtomicOrdering::Release);
        CAPTURE_SCHEDULED.store(false, AtomicOrdering::Release);
        SCHEDULED_SINCE_MS.store(0, AtomicOrdering::Release);
        LIFECYCLE_STATE.store(CareerState::Idle as u8, AtomicOrdering::Release);
        VIEW_POLL_ARMED.store(false, AtomicOrdering::Release);
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        let guard = TEST_GUARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        reset_state();
        guard
    }

    #[test]
    fn lifecycle_starts_fail_closed_until_ui_completion() {
        let _guard = lock();
        assert_eq!(current_lifecycle_state(), CareerState::Idle);
        assert!(reads_currently_unsafe());
        command_view_play_in_completed();
        assert_eq!(current_lifecycle_state(), CareerState::CommandSelectActive);
        assert!(!reads_currently_unsafe());
    }

    #[test]
    fn requests_coalesce_into_one_schedule_slot() {
        let _guard = lock();
        LIFECYCLE_STATE.store(CareerState::CommandSelectActive as u8, AtomicOrdering::Release);
        request_capture();
        request_capture();
        assert!(take_schedule_slot(now_ms()), "first pump claims the slot");
        assert!(
            !take_schedule_slot(now_ms()),
            "second pump must coalesce while a callback is in flight"
        );
    }

    #[test]
    fn request_survives_unsafe_window_and_schedules_after_reopen() {
        let _guard = lock();
        LIFECYCLE_STATE.store(CareerState::CommandSelectActive as u8, AtomicOrdering::Release);
        enter_command();
        request_capture();
        assert!(
            !take_schedule_slot(now_ms()),
            "no scheduling outside the readable state"
        );
        assert!(
            CAPTURE_REQUESTED.load(AtomicOrdering::Acquire),
            "the request is retained, not dropped"
        );
        command_select_settled();
        assert!(
            take_schedule_slot(now_ms()),
            "pump schedules once command select is active"
        );
    }

    #[test]
    fn lost_schedule_slot_is_reclaimed_after_staleness_window() {
        let _guard = lock();
        LIFECYCLE_STATE.store(CareerState::CommandSelectActive as u8, AtomicOrdering::Release);
        request_capture();
        let t0 = now_ms();
        assert!(take_schedule_slot(t0));
        assert!(!take_schedule_slot(t0 + SCHEDULE_STALE_MS - 1));
        assert!(take_schedule_slot(t0 + SCHEDULE_STALE_MS));
    }

    #[test]
    fn double_submit_is_idempotent_and_settle_restores_active_state() {
        let _guard = lock();
        command_view_play_in_completed();
        assert!(!reads_currently_unsafe(), "completion enters the readable state");
        enter_command();
        enter_command();
        assert_eq!(current_lifecycle_state(), CareerState::CommandInFlight);
        assert!(reads_currently_unsafe());
        command_select_settled();
        assert!(!reads_currently_unsafe(), "settle returns to the readable state");
        assert!(
            CAPTURE_REQUESTED.load(AtomicOrdering::Acquire),
            "settle holds a request"
        );
    }

    #[test]
    fn shutdown_blocks_scheduling_and_new_requests() {
        let _guard = lock();
        request_capture();
        shutdown();
        assert!(!take_schedule_slot(now_ms()), "no scheduling after shutdown");
        request_capture();
        assert!(
            !CAPTURE_REQUESTED.load(AtomicOrdering::Acquire),
            "requests are refused after shutdown"
        );
    }

    #[test]
    fn view_change_event_moves_to_unsafe_state_and_holds_request() {
        let _guard = lock();
        command_view_play_in_completed();
        CAPTURE_REQUESTED.store(false, AtomicOrdering::Release);
        let _ = crate::hooks::subscribe_events();
        honse_services::dispatch_view_change(1621);
        assert_eq!(current_lifecycle_state(), CareerState::CutsceneActive);
        assert!(!crate::read_gate::reads_permitted(current_lifecycle_state()));
        assert!(
            CAPTURE_REQUESTED.load(AtomicOrdering::Acquire),
            "a view change holds a capture request for the next settled state"
        );
        assert!(!take_schedule_slot(now_ms()));
    }

    #[test]
    fn diag_line_schema_is_stable() {
        let line = format_diag_line(
            7,
            1234,
            "SetupCommandSelectStart",
            "after_original",
            "command_select_settled",
            CareerState::CommandSelectActive,
            true,
            Some(12),
            None,
            "ThreadId(1)",
        );
        assert_eq!(
            line,
            "seq=7 t_ms=1234 hook=SetupCommandSelectStart phase=after_original reason=command_select_settled state=CommandSelectActive permitted=1 turn=12 view_id=na thread=ThreadId(1)"
        );
    }

    #[test]
    fn diag_line_unsafe_window_shows_state_and_no_turn() {
        let line = format_diag_line(
            8,
            1300,
            "SendCommandAsync",
            "before_original",
            "command_submit",
            CareerState::CommandInFlight,
            false,
            None,
            None,
            "ThreadId(1)",
        );
        assert_eq!(
            line,
            "seq=8 t_ms=1300 hook=SendCommandAsync phase=before_original reason=command_submit state=CommandInFlight permitted=0 turn=na view_id=na thread=ThreadId(1)"
        );
    }

    #[test]
    fn diag_line_event_edge_carries_view_id() {
        let line = format_diag_line(
            9,
            1400,
            "ViewChange",
            "event",
            "view_change",
            CareerState::AssetTransition,
            false,
            None,
            Some(1101),
            "ThreadId(2)",
        );
        assert_eq!(
            line,
            "seq=9 t_ms=1400 hook=ViewChange phase=event reason=view_change state=AssetTransition permitted=0 turn=na view_id=1101 thread=ThreadId(2)"
        );
    }

    #[test]
    fn diag_settle_edge_smoke_without_game_runtime() {
        let before = DIAG_SEQ.load(AtomicOrdering::Relaxed);
        diag_settle_edge("SendCommandAsync", "before_original", "command_submit", None, false);
        diag_settle_edge("ViewChange", "event", "view_change", Some(101), false);
        let after = DIAG_SEQ.load(AtomicOrdering::Relaxed);
        assert!(after >= before + 2, "each edge must consume a sequence number");
    }

    #[test]
    fn command_submit_and_settle_round_trip_lifecycle() {
        let _guard = lock();
        crate::reads_on_command_view_play_in_completed();
        assert!(!reads_currently_unsafe());

        crate::suspend_reads_for_command();
        assert_eq!(current_lifecycle_state(), CareerState::CommandInFlight);
        assert!(reads_currently_unsafe());

        crate::resume_reads_on_command_select();
        assert_eq!(current_lifecycle_state(), CareerState::CommandSelectActive);
        assert!(!reads_currently_unsafe());
    }
}
