use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::config::{BearerToken, Config, Endpoint};
use crate::transport::{self, PostError};

const QUEUE_CAP: usize = 256;
const BACKOFF: Duration = Duration::from_secs(2);
const CONTENT_TYPE: &str = "application/x-protobuf";

type Job = Vec<u8>;

struct Counters {
    sent: AtomicU64,
    retried: AtomicU64,
    queue_full: AtomicU64,
    disconnected: AtomicU64,
    rejected: AtomicU64,
}

impl Counters {
    const fn new() -> Self {
        Self {
            sent: AtomicU64::new(0),
            retried: AtomicU64::new(0),
            queue_full: AtomicU64::new(0),
            disconnected: AtomicU64::new(0),
            rejected: AtomicU64::new(0),
        }
    }

    fn snapshot(&self) -> Metrics {
        Metrics {
            sent: self.sent.load(Ordering::Relaxed),
            retried: self.retried.load(Ordering::Relaxed),
            dropped_queue_full: self.queue_full.load(Ordering::Relaxed),
            dropped_disconnected: self.disconnected.load(Ordering::Relaxed),
            dropped_rejected: self.rejected.load(Ordering::Relaxed),
        }
    }
}

static COUNTERS: Counters = Counters::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Metrics {
    pub sent: u64,
    pub retried: u64,
    pub dropped_queue_full: u64,
    pub dropped_disconnected: u64,
    pub dropped_rejected: u64,
}

#[derive(Default)]
struct StopSignal {
    stopped: Mutex<bool>,
    cvar: Condvar,
}

impl StopSignal {
    fn stop(&self) {
        let mut stopped = self.stopped.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *stopped = true;
        drop(stopped);
        self.cvar.notify_all();
    }

    fn is_stopped(&self) -> bool {
        *self.stopped.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn wait_backoff(&self, dur: Duration) -> bool {
        let stopped = self.stopped.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (stopped, _) = self
            .cvar
            .wait_timeout_while(stopped, dur, |stopped| !*stopped)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *stopped
    }
}

struct Inner {
    tx: SyncSender<Job>,
    handle: Option<JoinHandle<()>>,
    stop: Arc<StopSignal>,
}

static PUBLISHER: Mutex<Option<Inner>> = Mutex::new(None);

pub fn start(endpoint: Endpoint, token: Option<BearerToken>) {
    let (tx, rx) = sync_channel::<Job>(QUEUE_CAP);
    let stop = Arc::new(StopSignal::default());
    let stop_for_thread = Arc::clone(&stop);
    let handle = std::thread::Builder::new()
        .name("hachimi-telemetry".to_string())
        .spawn(move || {
            let mut post = |body: &[u8]| transport::post(&endpoint, token.as_ref(), CONTENT_TYPE, body);
            run_sender(&rx, &mut post, BACKOFF, &stop_for_thread, &COUNTERS);
        })
        .ok();
    let mut guard = PUBLISHER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = Some(Inner { tx, handle, stop });
}

pub fn enqueue(body: Job) {
    let guard = PUBLISHER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match guard.as_ref() {
        Some(inner) => try_enqueue(&inner.tx, body, &COUNTERS),
        None => {
            COUNTERS.disconnected.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn try_enqueue(tx: &SyncSender<Job>, body: Job, counters: &Counters) {
    match tx.try_send(body) {
        Ok(()) => {}
        Err(TrySendError::Full(_)) => {
            counters.queue_full.fetch_add(1, Ordering::Relaxed);
        }
        Err(TrySendError::Disconnected(_)) => {
            counters.disconnected.fetch_add(1, Ordering::Relaxed);
        }
    }
}

pub fn stop() {
    let inner = {
        let mut guard = PUBLISHER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.take()
    };
    if let Some(mut inner) = inner {
        inner.stop.stop();
        drop(std::mem::replace(&mut inner.tx, sync_channel::<Job>(1).0));
        if let Some(h) = inner.handle.take() {
            let _ = h.join();
        }
    }
}

#[must_use]
pub fn metrics() -> Metrics {
    COUNTERS.snapshot()
}

#[must_use]
pub fn dropped_count() -> u64 {
    let m = COUNTERS.snapshot();
    m.dropped_queue_full + m.dropped_disconnected
}

fn run_sender(
    rx: &Receiver<Job>,
    post: &mut dyn FnMut(&[u8]) -> Result<(), PostError>,
    backoff: Duration,
    stop: &StopSignal,
    counters: &Counters,
) {
    while let Ok(body) = rx.recv() {
        if stop.is_stopped() {
            return;
        }
        loop {
            match post(&body) {
                Ok(()) => {
                    counters.sent.fetch_add(1, Ordering::Relaxed);
                    break;
                }
                Err(PostError::Rejected(_)) => {
                    counters.rejected.fetch_add(1, Ordering::Relaxed);
                    break;
                }
                Err(PostError::Transient(_)) => {
                    counters.retried.fetch_add(1, Ordering::Relaxed);
                    if stop.wait_backoff(backoff) {
                        return;
                    }
                }
            }
        }
    }
}

#[must_use]
pub fn endpoint_from(cfg: &Config) -> Option<Endpoint> {
    Endpoint::parse(&cfg.endpoint)
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    #[test]
    fn retry_resends_identical_body_then_preserves_fifo_order() {
        let (tx, rx) = sync_channel::<Job>(8);
        tx.send(vec![1]).expect("send");
        tx.send(vec![2]).expect("send");
        tx.send(vec![3]).expect("send");
        drop(tx);

        let mut outcomes: VecDeque<Result<(), PostError>> = VecDeque::from([
            Err(PostError::Transient("down".to_string())),
            Err(PostError::Transient("still down".to_string())),
            Ok(()),
            Ok(()),
            Ok(()),
        ]);
        let mut posted: Vec<Job> = Vec::new();
        let mut post = |body: &[u8]| {
            posted.push(body.to_vec());
            outcomes.pop_front().unwrap_or(Ok(()))
        };
        let counters = Counters::new();
        run_sender(&rx, &mut post, Duration::ZERO, &StopSignal::default(), &counters);

        assert_eq!(posted, vec![vec![1], vec![1], vec![1], vec![2], vec![3]]);
        let m = counters.snapshot();
        assert_eq!(m.sent, 3);
        assert_eq!(m.retried, 2);
        assert_eq!(m.dropped_queue_full, 0);
        assert_eq!(m.dropped_disconnected, 0);
        assert_eq!(m.dropped_rejected, 0);
    }

    #[test]
    fn rejected_body_is_dropped_not_retried() {
        let (tx, rx) = sync_channel::<Job>(8);
        tx.send(vec![1]).expect("send");
        tx.send(vec![2]).expect("send");
        drop(tx);

        let mut outcomes: VecDeque<Result<(), PostError>> = VecDeque::from([Err(PostError::Rejected(401)), Ok(())]);
        let mut posted: Vec<Job> = Vec::new();
        let mut post = |body: &[u8]| {
            posted.push(body.to_vec());
            outcomes.pop_front().unwrap_or(Ok(()))
        };
        let counters = Counters::new();
        run_sender(&rx, &mut post, Duration::ZERO, &StopSignal::default(), &counters);

        assert_eq!(posted, vec![vec![1], vec![2]]);
        let m = counters.snapshot();
        assert_eq!(m.sent, 1);
        assert_eq!(m.retried, 0);
        assert_eq!(m.dropped_rejected, 1);
    }

    #[test]
    fn enqueue_on_full_queue_drops_and_counts() {
        let (tx, rx) = sync_channel::<Job>(1);
        let counters = Counters::new();
        try_enqueue(&tx, vec![1], &counters);
        try_enqueue(&tx, vec![2], &counters);
        let m = counters.snapshot();
        assert_eq!(m.dropped_queue_full, 1);
        assert_eq!(m.dropped_disconnected, 0);
        assert_eq!(rx.try_recv().expect("buffered job"), vec![1]);
        assert!(rx.try_recv().is_err(), "dropped job must not be queued");
    }

    #[test]
    fn enqueue_after_disconnect_counts_disconnected() {
        let (tx, rx) = sync_channel::<Job>(1);
        drop(rx);
        let counters = Counters::new();
        try_enqueue(&tx, vec![1], &counters);
        let m = counters.snapshot();
        assert_eq!(m.dropped_disconnected, 1);
        assert_eq!(m.dropped_queue_full, 0);
    }

    #[test]
    fn shutdown_interrupts_backoff_within_deadline() {
        let (tx, rx) = sync_channel::<Job>(8);
        tx.send(vec![1]).expect("send");
        tx.send(vec![2]).expect("send");

        let stop = Arc::new(StopSignal::default());
        let stop_for_thread = Arc::clone(&stop);
        let (attempted_tx, attempted_rx) = std::sync::mpsc::channel::<Job>();
        let handle = std::thread::spawn(move || {
            let counters = Counters::new();
            let mut post = |body: &[u8]| {
                attempted_tx.send(body.to_vec()).expect("signal attempt");
                Err(PostError::Transient("backend down".to_string()))
            };
            run_sender(&rx, &mut post, Duration::from_secs(60), &stop_for_thread, &counters);
        });

        assert_eq!(attempted_rx.recv().expect("first attempt"), vec![1]);

        let started = std::time::Instant::now();
        stop.stop();
        drop(tx);
        handle.join().expect("sender thread exits");
        assert!(
            started.elapsed() < Duration::from_millis(900),
            "shutdown took {:?}, expected sub-second",
            started.elapsed()
        );
        assert!(attempted_rx.try_recv().is_err(), "no attempt after stop");
    }

    #[test]
    fn enqueue_without_start_is_noop() {
        stop();
        enqueue(vec![1, 2, 3]);
    }
}
