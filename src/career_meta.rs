use crate::gametora_data;

#[must_use]
#[allow(dead_code)]
pub fn trainee_portrait_path(card_id: i32) -> Option<String> {
    let chara_id = gametora_data::character_card(i64::from(card_id))
        .and_then(|c| c.char_id)
        .filter(|&c| c > 0)
        .or_else(|| honse_career_meta::chara_id_from_card_id(card_id))?;
    Some(format!("chara/chr_icon_{chara_id}.png"))
}
