use std::sync::atomic::{AtomicBool, Ordering};

use super::chain::get_skills_chara_ptr;
use super::il2cpp::{read_list_items, read_obscured_int};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillTip {
    pub group_id: i32,
    pub rarity: i32,
    pub level: i32,
}

const TIPS_FIELD: &str = "skillTipsList";

const MAX_TIPS: usize = 512;

pub fn read_skill_tips() -> Option<Vec<SkillTip>> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { read_inner() })) {
        Ok(tips) => tips,
        Err(_) => {
            hlog_error!("read_skill_tips PANICKED");
            None
        }
    }
}

unsafe fn read_inner() -> Option<Vec<SkillTip>> {
    let chara = get_skills_chara_ptr()?;
    let items = unsafe { read_list_items(chara, &[TIPS_FIELD]) };
    if items.is_empty() {
        if unsafe { super::il2cpp::read_ref_field(chara, &[TIPS_FIELD]) }.is_null() {
            warn_once();
            return None;
        }
        return Some(Vec::new());
    }
    if items.len() > MAX_TIPS {
        return None;
    }

    let mut tips = Vec::with_capacity(items.len());
    for item in items {
        let tip = unsafe {
            SkillTip {
                group_id: read_obscured_int(item, "groupId"),
                rarity: read_obscured_int(item, "rarity"),
                level: read_obscured_int(item, "level"),
            }
        };
        if tip.group_id > 0 {
            tips.push(tip);
        }
    }
    log_once(&tips);
    Some(tips)
}

fn log_once(tips: &[SkillTip]) {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if !LOGGED.swap(true, Ordering::Relaxed) {
        hlog_info!(target: "training-tracker", "Skill tips: read {} hint(s)", tips.len());
    }
}

fn warn_once() {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if !LOGGED.swap(true, Ordering::Relaxed) {
        hlog_warn!(
            target: "training-tracker",
            "Skill tips: WorkSingleModeCharaData has no '{TIPS_FIELD}' list. \
             Dump IL2CPP classes and grep il2cpp_classes.txt for SkillTips."
        );
    }
}
