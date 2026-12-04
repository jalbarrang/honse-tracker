use std::sync::atomic::{AtomicBool, Ordering};

use once_cell::sync::Lazy;
use parking_lot::Mutex;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerEvent {
    Moved(egui::Pos2),
    Button {
        pos: egui::Pos2,
        button: egui::PointerButton,
        pressed: bool,
    },
    Wheel(f32),
    Gone,
}

const MAX_QUEUED: usize = 256;

static QUEUE: Lazy<Mutex<Vec<PointerEvent>>> = Lazy::new(|| Mutex::new(Vec::new()));
static CAPTURING: AtomicBool = AtomicBool::new(false);

pub fn push(event: PointerEvent) {
    push_into(&mut QUEUE.lock(), event);
}

fn push_into(queue: &mut Vec<PointerEvent>, event: PointerEvent) {
    if let (PointerEvent::Moved(_), Some(PointerEvent::Moved(_))) = (&event, queue.last()) {
        queue.pop();
    }
    if queue.len() >= MAX_QUEUED {
        queue.remove(0);
    }
    queue.push(event);
}

#[must_use]
pub fn take() -> Vec<PointerEvent> {
    std::mem::take(&mut *QUEUE.lock())
}

#[must_use]
pub fn is_capturing() -> bool {
    CAPTURING.load(Ordering::Acquire)
}

pub fn set_capturing(capturing: bool) {
    CAPTURING.store(capturing, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32) -> PointerEvent {
        PointerEvent::Moved(egui::pos2(x, 0.0))
    }

    fn queued(events: impl IntoIterator<Item = PointerEvent>) -> Vec<PointerEvent> {
        let mut queue = Vec::new();
        for event in events {
            push_into(&mut queue, event);
        }
        queue
    }

    #[test]
    fn consecutive_moves_collapse_to_the_latest() {
        assert_eq!(
            queued([at(1.0), at(2.0), at(3.0)]),
            vec![at(3.0)],
            "only the final position matters"
        );
    }

    #[test]
    fn a_click_between_moves_keeps_both_moves() {
        let click = PointerEvent::Button {
            pos: egui::pos2(1.0, 1.0),
            button: egui::PointerButton::Primary,
            pressed: true,
        };
        assert_eq!(
            queued([at(1.0), click, at(2.0)]),
            vec![at(1.0), click, at(2.0)],
            "a click is not a move"
        );
    }

    #[test]
    fn the_queue_is_bounded() {
        let flood = (0..(MAX_QUEUED + 50)).map(|i| PointerEvent::Wheel(i as f32));
        let queue = queued(flood);
        assert_eq!(queue.len(), MAX_QUEUED, "oldest events are dropped, not memory");
        assert_eq!(
            queue.first(),
            Some(&PointerEvent::Wheel(50.0)),
            "the oldest go, not the newest"
        );
    }
}
