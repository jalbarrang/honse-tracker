use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

use super::super::il2cpp::{call_i32, call_obj, read_i32_field, read_obj_array, resolve_obj_method};
use super::items::Worth;
use super::{items, master_shop};

#[derive(Debug, Clone, Default)]
pub struct TrackblazerShopItem {
    pub item_id: i32,
    pub name: String,
    pub effect: String,
    pub worth: Option<Worth>,
    pub coin_num: i32,
    pub original_coin_num: i32,
    pub bought: i32,
    pub limit: i32,
    pub turns_left: i32,
}

impl TrackblazerShopItem {
    pub fn discounted(&self) -> bool {
        self.original_coin_num > 0 && self.coin_num < self.original_coin_num
    }

    pub fn sold_out(&self) -> bool {
        self.limit > 0 && self.bought >= self.limit
    }
}

#[derive(Debug, Clone, Default)]
pub struct TrackblazerOwnedItem {
    pub item_id: i32,
    pub name: String,
    pub effect: String,
    pub count: i32,
}

#[derive(Debug, Clone, Default)]
pub struct TrackblazerShop {
    pub coins: i32,
    pub sale_value: i32,
    pub win_points: i32,
    pub items: Vec<TrackblazerShopItem>,
    pub owned: Vec<TrackblazerOwnedItem>,
}

pub(super) unsafe fn read_shop(chara: *mut c_void) -> Option<TrackblazerShop> {
    if chara.is_null() {
        return None;
    }
    unsafe {
        let m_free = resolve_obj_method(chara, "get_WorkScenarioFree", 0)?;
        let work = call_obj(chara, m_free);
        if work.is_null() {
            return None;
        }

        let read = |name: &str| {
            resolve_obj_method(work, name, 0)
                .map(|m| call_i32(work, m))
                .unwrap_or(0)
        };
        let coins = read("get_CoinNum");
        let sale_value = read("get_SaleValue");
        let win_points = read("get_WinPoints");

        let owned_map = read_owned_items(work);
        let mut items = read_lineup(work);

        let mut all_ids: Vec<i32> = items.iter().map(|it| it.item_id).collect();
        all_ids.extend(owned_map.keys().copied());
        enrich_items(&mut items, &all_ids);
        let owned = build_owned(&owned_map, &all_ids);

        log_shop_on_change(coins, sale_value, &items, &owned);
        Some(TrackblazerShop {
            coins,
            sale_value,
            win_points,
            items,
            owned,
        })
    }
}

#[allow(clippy::type_complexity)]
fn log_shop_on_change(coins: i32, sale_value: i32, items: &[TrackblazerShopItem], owned: &[TrackblazerOwnedItem]) {
    static LAST: Mutex<
        Option<(
            i32,
            i32,
            Vec<(i32, String, String, i32, i32, i32)>,
            Vec<(i32, String, i32)>,
        )>,
    > = Mutex::new(None);
    let sig: Vec<(i32, String, String, i32, i32, i32)> = items
        .iter()
        .map(|it| {
            (
                it.item_id,
                it.name.clone(),
                it.effect.clone(),
                it.bought,
                it.limit,
                it.turns_left,
            )
        })
        .collect();
    let owned_sig: Vec<(i32, String, i32)> = owned.iter().map(|o| (o.item_id, o.name.clone(), o.count)).collect();
    let cur = (coins, sale_value, sig, owned_sig);
    if let Ok(mut guard) = LAST.lock() {
        if guard.as_ref() == Some(&cur) {
            return;
        }
        *guard = Some(cur.clone());
    }
    hlog_info!(
        "Trackblazer shop: coins={} sale={} items(item_id,name,effect,bought,limit,turns_left)={:?} owned(item_id,name,count)={:?}",
        cur.0,
        cur.1,
        cur.2,
        cur.3
    );
}

unsafe fn read_owned_items(work: *mut c_void) -> HashMap<i32, i32> {
    let mut owned = HashMap::new();
    unsafe {
        let Some(m_arr) = resolve_obj_method(work, "get_UserItemInfoArray", 0) else {
            return owned;
        };
        let array = call_obj(work, m_arr);
        let Some((base, len)) = read_obj_array(array) else {
            return owned;
        };
        for i in 0..len {
            let elem = *base.add(i);
            if elem.is_null() {
                continue;
            }
            owned.insert(read_i32_field(elem, "item_id"), read_i32_field(elem, "num"));
        }
    }
    owned
}

fn enrich_items(items: &mut [TrackblazerShopItem], all_ids: &[i32]) {
    for item in items.iter_mut() {
        item.name = master_shop::item_name(item.item_id, all_ids).unwrap_or_default();
        match items::lookup(item.item_id) {
            Some(entry) => {
                item.effect = entry.effect.to_string();
                item.worth = Some(entry.worth);
            }
            None => {
                item.effect = master_shop::item_value(item.item_id)
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                item.worth = None;
            }
        }
    }
}

fn build_owned(owned_map: &HashMap<i32, i32>, all_ids: &[i32]) -> Vec<TrackblazerOwnedItem> {
    let mut owned: Vec<TrackblazerOwnedItem> = owned_map
        .iter()
        .filter(|(_, &count)| count > 0)
        .map(|(&item_id, &count)| TrackblazerOwnedItem {
            item_id,
            name: master_shop::item_name(item_id, all_ids).unwrap_or_default(),
            effect: items::lookup(item_id).map(|e| e.effect.to_string()).unwrap_or_default(),
            count,
        })
        .collect();
    owned.sort_by_key(|o| o.item_id);
    owned
}

unsafe fn read_lineup(work: *mut c_void) -> Vec<TrackblazerShopItem> {
    unsafe {
        let Some(m_arr) = resolve_obj_method(work, "get_PickUpItemInfoArray", 0) else {
            return Vec::new();
        };
        let array = call_obj(work, m_arr);
        let Some((base, len)) = read_obj_array(array) else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let elem = *base.add(i);
            if elem.is_null() {
                continue;
            }
            out.push(TrackblazerShopItem {
                item_id: read_i32_field(elem, "item_id"),
                coin_num: read_i32_field(elem, "coin_num"),
                original_coin_num: read_i32_field(elem, "original_coin_num"),
                bought: read_i32_field(elem, "item_buy_num"),
                limit: read_i32_field(elem, "limit_buy_count"),
                turns_left: read_i32_field(elem, "limit_turn"),
                ..Default::default()
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::TrackblazerShopItem;

    fn item(coin: i32, orig: i32, bought: i32, limit: i32) -> TrackblazerShopItem {
        TrackblazerShopItem {
            item_id: 1,
            coin_num: coin,
            original_coin_num: orig,
            bought,
            limit,
            ..Default::default()
        }
    }

    #[test]
    fn discounted_only_when_below_original() {
        assert!(item(80, 100, 0, 0).discounted());
        assert!(!item(100, 100, 0, 0).discounted());
        assert!(!item(100, 0, 0, 0).discounted());
    }

    #[test]
    fn sold_out_respects_unlimited_and_cap() {
        assert!(item(10, 10, 3, 3).sold_out());
        assert!(!item(10, 10, 1, 3).sold_out());
        assert!(!item(10, 10, 99, 0).sold_out());
    }
}
