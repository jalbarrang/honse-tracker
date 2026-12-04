use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use honse_memory::FiredEvent;

use crate::gametora_data;

#[derive(Default)]
struct Progress {
    seen: HashSet<(i32, i32)>,
    count: HashMap<i64, u32>,
}

static STATE: Mutex<Option<Progress>> = Mutex::new(None);

pub fn clear() {
    if let Ok(mut g) = STATE.lock() {
        *g = None;
    }
}

pub fn observe(deck: &[(i32, i32)], fired: &[FiredEvent]) {
    if fired.is_empty() {
        return;
    }
    let Ok(mut guard) = STATE.lock() else {
        return;
    };
    let p = guard.get_or_insert_with(Progress::default);
    for e in fired {
        if !p.seen.insert((e.event_id, e.story_id)) {
            continue;
        }
        for (_slot, support_id) in deck {
            let sid = *support_id as i64;
            if sid <= 0 {
                continue;
            }
            let matches = gametora_data::chain_event_keys(sid).iter().any(|(eid, stid)| {
                (*eid != 0 && *eid as i32 == e.event_id) || (*stid != 0 && *stid as i32 == e.story_id)
            });
            if matches {
                let max = gametora_data::max_chain_steps(sid).unwrap_or(0);
                let c = p.count.entry(sid).or_insert(0);
                *c = (*c + 1).min(max);
                break;
            }
        }
    }
}

pub fn count(support_id: i64) -> u32 {
    STATE
        .lock()
        .ok()
        .and_then(|g| g.as_ref().and_then(|p| p.count.get(&support_id).copied()))
        .unwrap_or(0)
}

pub fn adjust(support_id: i64, delta: i32, max: u32) {
    let Ok(mut guard) = STATE.lock() else {
        return;
    };
    let p = guard.get_or_insert_with(Progress::default);
    let c = p.count.entry(support_id).or_insert(0);
    *c = (*c as i32 + delta).clamp(0, max as i32) as u32;
}
