use std::sync::atomic::{AtomicI32, Ordering};

use super::super::il2cpp::{call_obj, call_obj_with_i32, read_i32_field, resolve_obj_method};
use super::super::master_string::{self, master_data_manager};

const CATEGORY_PROBE_MAX: i32 = 600;
static NAME_CATEGORY: AtomicI32 = AtomicI32::new(-2);

fn name_category(item_ids: &[i32]) -> Option<i32> {
    let cached = NAME_CATEGORY.load(Ordering::Relaxed);
    if cached >= 0 {
        return Some(cached);
    }
    if cached == -1 || item_ids.is_empty() {
        return None;
    }

    let mut best: Option<(i32, usize)> = None;
    for category in 0..CATEGORY_PROBE_MAX {
        let hits = item_ids
            .iter()
            .filter(|&&id| master_string::text(category, id).is_some())
            .count();
        if hits == item_ids.len() {
            best = Some((category, hits));
            break;
        }
        if hits > 0 && best.is_none_or(|(_, b)| hits > b) {
            best = Some((category, hits));
        }
    }

    match best {
        Some((category, hits)) => {
            NAME_CATEGORY.store(category, Ordering::Relaxed);
            hlog_info!(
                "Trackblazer name category discovered: {} ({}/{} items resolved)",
                category,
                hits,
                item_ids.len()
            );
            Some(category)
        }
        None => {
            NAME_CATEGORY.store(-1, Ordering::Relaxed);
            hlog_warn!("Trackblazer name category not found (probed 0..{})", CATEGORY_PROBE_MAX);
            None
        }
    }
}

pub(super) fn item_name(item_id: i32, lineup_ids: &[i32]) -> Option<String> {
    let category = name_category(lineup_ids)?;
    master_string::text(category, item_id)
}

pub(super) fn item_value(item_id: i32) -> Option<i32> {
    let mdm = master_data_manager()?;
    unsafe {
        let m_item_tbl = resolve_obj_method(mdm, "get_masterSingleModeFreeShopItem", 0)?;
        let item_tbl = call_obj(mdm, m_item_tbl);
        let m_get_item = resolve_obj_method(item_tbl, "GetWithItemId", 1)?;
        let shop_item = call_obj_with_i32(item_tbl, m_get_item, item_id);
        if shop_item.is_null() {
            return None;
        }
        let group_id = read_i32_field(shop_item, "EffectGroupId");
        if group_id == 0 {
            return None;
        }

        let m_eff_tbl = resolve_obj_method(mdm, "get_masterSingleModeFreeShopEffect", 0)?;
        let eff_tbl = call_obj(mdm, m_eff_tbl);
        let m_get_eff = resolve_obj_method(eff_tbl, "GetWithEffectGroupId", 1)?;
        let effect = call_obj_with_i32(eff_tbl, m_get_eff, group_id);
        if effect.is_null() {
            return None;
        }
        Some(read_i32_field(effect, "EffectValue1"))
    }
}
