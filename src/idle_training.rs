use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use honse_memory::IdleSession;

use crate::compat::Sdk;
use crate::read_gate::CareerState;

pub use honse_memory::{IdleState, TraineeGreeting};

const POLL_INTERVAL_SECS: i64 = 15;

const MAX_LEAD_SECS: i64 = 24 * 60 * 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Watch {
    deadline: i64,
    notified: i64,
}

impl Watch {
    const IDLE: Self = Self {
        deadline: 0,
        notified: 0,
    };
}

static WATCH: Mutex<Watch> = Mutex::new(Watch::IDLE);

static DEADLINE: AtomicI64 = AtomicI64::new(0);

static GREETING_FOR: AtomicI64 = AtomicI64::new(0);

static LAST_POLL_SECS: AtomicI64 = AtomicI64::new(0);
static POLL_SCHEDULED: AtomicBool = AtomicBool::new(false);

static LAST_SEEN: Mutex<Option<IdleSession>> = Mutex::new(None);

static GREETING: Mutex<Option<TraineeGreeting>> = Mutex::new(None);

const fn believable(end_time: i64, now: i64) -> bool {
    end_time > now && end_time - now <= MAX_LEAD_SECS
}

fn observe(watch: Watch, session: Option<IdleSession>, now: i64) -> Watch {
    let Some(session) = session else {
        return Watch::IDLE;
    };
    let running = session.state == IdleState::Playing;
    if running && believable(session.end_time, now) && session.end_time != watch.notified {
        return Watch {
            deadline: session.end_time,
            ..watch
        };
    }
    Watch { deadline: 0, ..watch }
}

fn settle(watch: Watch, now: i64) -> (Watch, bool) {
    if watch.deadline == 0 || now < watch.deadline {
        return (watch, false);
    }
    (
        Watch {
            deadline: 0,
            notified: watch.deadline,
        },
        true,
    )
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

pub fn tick() {
    let now = now_secs();
    fire_if_due(now);

    if now - LAST_POLL_SECS.load(Ordering::Acquire) < POLL_INTERVAL_SECS {
        return;
    }
    if !honse_services::is_game_ready() {
        return;
    }
    if POLL_SCHEDULED.swap(true, Ordering::AcqRel) {
        return;
    }
    LAST_POLL_SECS.store(now, Ordering::Release);
    Sdk::get().schedule_on_main_thread(poll_cb);
}

fn fire_if_due(now: i64) {
    let deadline = DEADLINE.load(Ordering::Acquire);
    if deadline == 0 || now < deadline {
        return;
    }
    let fire = {
        let mut watch = WATCH.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (next, fire) = settle(*watch, now);
        *watch = next;
        DEADLINE.store(next.deadline, Ordering::Release);
        fire
    };
    if fire {
        announce();
    }
}

extern "C" fn poll_cb() {
    let now = now_secs();
    fire_if_due(now);

    let session = honse_memory::read_idle_session();
    *LAST_SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = session;

    let armed = {
        let mut watch = WATCH.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let before = *watch;
        *watch = observe(*watch, session, now);
        DEADLINE.store(watch.deadline, Ordering::Release);
        (watch.deadline != 0 && watch.deadline != before.deadline).then_some(watch.deadline)
    };

    if let Some(deadline) = armed {
        hlog_info!(
            target: "training-tracker",
            "Independent Training lands in {}s ({})",
            deadline - now,
            describe_trainee(session)
        );
        *GREETING.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        #[cfg(windows)]
        honse_services::toast::prepare();
    }

    resolve_greeting_if_safe();

    POLL_SCHEDULED.store(false, Ordering::Release);
}

fn resolve_greeting_if_safe() {
    let deadline = DEADLINE.load(Ordering::Acquire);
    if deadline == 0 || GREETING_FOR.load(Ordering::Acquire) == deadline {
        return;
    }
    if crate::career_poll::current_lifecycle_state() != CareerState::Idle {
        return;
    }
    let Some(chara) = trainee_card_id()
        .and_then(honse_career_meta::chara_id_from_card_id)
        .and_then(|chara| i32::try_from(chara).ok())
    else {
        return;
    };

    let greeting = honse_memory::read_trainee_greeting(chara);
    match &greeting {
        Some(g) => hlog_info!(target: "training-tracker", "Trainee will say: {}", g.line),
        None => hlog_info!(target: "training-tracker", "No line for chara {chara}; using the default"),
    }
    *GREETING.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = greeting;
    GREETING_FOR.store(deadline, Ordering::Release);
}

fn describe_trainee(session: Option<IdleSession>) -> String {
    session.and_then(|s| s.card_id).map_or_else(
        || "trainee unknown".to_owned(),
        |card_id| match honse_career_meta::chara_id_from_card_id(card_id) {
            Some(chara) => format!("card {card_id}, chara {chara}"),
            None => format!("card {card_id}"),
        },
    )
}

fn notification_text(greeting: Option<&TraineeGreeting>) -> (String, String) {
    match greeting {
        Some(TraineeGreeting { name: Some(name), line }) => (name.clone(), line.clone()),
        Some(TraineeGreeting { name: None, line }) => ("Independent Training".to_owned(), line.clone()),
        None => (
            "Independent Training".to_owned(),
            "Your trainee is back \u{2014} the run is ready to collect.".to_owned(),
        ),
    }
}

fn announce() {
    hlog_info!(target: "training-tracker", "Independent Training complete");
    let (title, body) = {
        let greeting = GREETING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        notification_text(greeting.as_ref())
    };

    Sdk::get().show_notification(&format!("{title}: {body}"));
    #[cfg(windows)]
    {
        honse_services::input_block::flash_window();
        honse_services::toast::show(&title, &body);
    }
}

#[must_use]
pub fn is_armed() -> bool {
    DEADLINE.load(Ordering::Acquire) != 0
}

#[must_use]
pub fn armed_greeting() -> Option<TraineeGreeting> {
    GREETING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

#[must_use]
pub fn trainee_card_id() -> Option<i32> {
    (*LAST_SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner))?.card_id
}

#[must_use]
pub fn countdown() -> Option<Countdown> {
    let session = *LAST_SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    Some(countdown_at(session?, now_secs()))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Countdown {
    pub state: IdleState,
    pub remaining: i64,
    pub progress: f32,
}

fn countdown_at(session: IdleSession, now: i64) -> Countdown {
    let remaining = (session.end_time - now).max(0);
    let total = session.end_time - session.start_time;
    let progress = if total <= 0 {
        1.0
    } else {
        #[allow(clippy::cast_precision_loss)]
        let done = (total - remaining) as f32 / total as f32;
        done.clamp(0.0, 1.0)
    };
    Countdown {
        state: session.state,
        remaining,
        progress,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        countdown_at, notification_text, observe, settle, IdleSession, IdleState, TraineeGreeting, Watch, MAX_LEAD_SECS,
    };

    const NOW: i64 = 1_700_000_000;

    fn session(state: IdleState, end_time: i64) -> Option<IdleSession> {
        Some(IdleSession {
            state,
            start_time: end_time - 2700,
            end_time,
            card_id: None,
        })
    }

    #[test]
    fn the_trainee_speaks_for_themselves_when_the_game_has_a_line() {
        let greeting = TraineeGreeting {
            name: Some("Narita Brian".to_owned()),
            line: "Solo training has sharpened my fangs.".to_owned(),
        };
        let (title, body) = notification_text(Some(&greeting));
        assert_eq!(title, "Narita Brian");
        assert_eq!(body, "Solo training has sharpened my fangs.");
    }

    #[test]
    fn a_line_without_a_name_keeps_the_line() {
        let greeting = TraineeGreeting {
            name: None,
            line: "All done with training!".to_owned(),
        };
        let (title, body) = notification_text(Some(&greeting));
        assert_eq!(title, "Independent Training");
        assert_eq!(body, "All done with training!");
    }

    #[test]
    fn no_line_falls_back_to_the_plugins_own_words() {
        let (title, body) = notification_text(None);
        assert_eq!(title, "Independent Training");
        assert!(body.contains("ready to collect"), "{body}");
    }

    #[test]
    fn a_running_session_arms_its_end_time() {
        let watch = observe(Watch::IDLE, session(IdleState::Playing, NOW + 2700), NOW);
        assert_eq!(watch.deadline, NOW + 2700);
    }

    #[test]
    fn the_deadline_notifies_once() {
        let armed = observe(Watch::IDLE, session(IdleState::Playing, NOW + 60), NOW);

        let (waiting, fire) = settle(armed, NOW + 59);
        assert!(!fire, "not due yet");
        assert_eq!(waiting, armed);

        let (settled, fire) = settle(waiting, NOW + 60);
        assert!(fire, "due");
        assert_eq!(settled.deadline, 0);

        let (_, again) = settle(settled, NOW + 600);
        assert!(!again, "a settled watch never fires again");
    }

    #[test]
    fn a_notified_session_does_not_re_arm() {
        let armed = observe(Watch::IDLE, session(IdleState::Playing, NOW + 60), NOW);
        let (settled, _) = settle(armed, NOW + 60);

        let after = observe(settled, session(IdleState::Playing, NOW + 60), NOW + 90);
        assert_eq!(after.deadline, 0);
        assert_eq!(after.notified, NOW + 60);

        let next = observe(after, session(IdleState::Playing, NOW + 4000), NOW + 90);
        assert_eq!(next.deadline, NOW + 4000);
    }

    #[test]
    fn only_a_running_session_arms() {
        for state in [
            IdleState::Idle,
            IdleState::Finished,
            IdleState::LogChecked,
            IdleState::Unrecognised(7),
        ] {
            let watch = observe(Watch::IDLE, session(state, NOW + 2700), NOW);
            assert_eq!(watch.deadline, 0, "{state:?} must not arm");
        }
        assert_eq!(observe(Watch::IDLE, None, NOW), Watch::IDLE);
    }

    #[test]
    fn a_session_already_over_never_arms() {
        let watch = observe(Watch::IDLE, session(IdleState::Playing, NOW - 1), NOW);
        assert_eq!(watch.deadline, 0);
    }

    #[test]
    fn an_implausible_end_time_is_refused() {
        let watch = observe(Watch::IDLE, session(IdleState::Playing, NOW + MAX_LEAD_SECS + 1), NOW);
        assert_eq!(watch.deadline, 0);
    }

    #[test]
    fn the_countdown_measures_the_span_the_game_gave_us() {
        let hour = IdleSession {
            state: IdleState::Playing,
            start_time: NOW,
            end_time: NOW + 3600,
            card_id: None,
        };
        let halfway = countdown_at(hour, NOW + 1800);
        assert_eq!(halfway.remaining, 1800);
        assert!((halfway.progress - 0.5).abs() < 0.001, "{}", halfway.progress);

        let landed = countdown_at(hour, NOW + 3600);
        assert_eq!(landed.remaining, 0);
        assert!((landed.progress - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn an_overrun_countdown_stops_at_zero() {
        let session = session(IdleState::Playing, NOW).expect("session");
        let over = countdown_at(session, NOW + 600);
        assert_eq!(over.remaining, 0);
        assert!((over.progress - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_session_with_no_span_reads_as_finished() {
        let instant = IdleSession {
            state: IdleState::Finished,
            start_time: NOW,
            end_time: NOW,
            card_id: None,
        };
        let c = countdown_at(instant, NOW);
        assert_eq!(c.remaining, 0);
        assert!((c.progress - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_deadline_reached_while_frames_stopped_still_fires() {
        let armed = observe(Watch::IDLE, session(IdleState::Playing, NOW + 60), NOW);
        let (settled, fire) = settle(armed, NOW + 600);
        assert!(fire);
        let after = observe(settled, session(IdleState::Playing, NOW + 60), NOW + 600);
        assert_eq!(after.deadline, 0);
    }
}
