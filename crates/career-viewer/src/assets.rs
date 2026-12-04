pub struct Assets {
    base: String,
}

impl Assets {
    pub const DEFAULT_BASE: &'static str = "https://hakuraku.moe";

    pub fn new(base: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn portrait(&self, card_id: i64) -> Option<String> {
        let chara = honse_career_meta::chara_id_from_card_id(i32::try_from(card_id).ok()?)?;
        Some(self.url("character_thumbs", &format!("chara_stand_{chara}_{card_id}")))
    }

    pub fn chara_icon(&self, card_id: i64) -> Option<String> {
        let chara = honse_career_meta::chara_id_from_card_id(i32::try_from(card_id).ok()?)?;
        Some(self.url("umamusume_icons", &format!("chr_icon_{chara}")))
    }

    pub fn support_card(&self, support_card_id: i64) -> String {
        self.url("umamusume_cards", &format!("tex_support_card_{support_card_id}"))
    }

    pub fn skill_icon(&self, icon_id: i64) -> String {
        self.url("skill_icons", &format!("utx_ico_skill_{icon_id}"))
    }

    pub fn stat_rank(&self, value: i64) -> String {
        let index = honse_career_meta::rank_icon_index(i32::try_from(value).unwrap_or(0));
        self.url("textures/uma_ranks", &format!("utx_ico_statusrank_{index:02}"))
    }

    fn url(&self, dir: &str, stem: &str) -> String {
        format!("{}/assets/{dir}/{stem}.webp", self.base)
    }
}

#[cfg(test)]
mod tests {
    use super::Assets;

    #[test]
    fn urls_follow_the_site_layout() {
        let assets = Assets::new("https://hakuraku.moe");
        assert_eq!(
            assets.portrait(100_702).as_deref(),
            Some("https://hakuraku.moe/assets/character_thumbs/chara_stand_1007_100702.webp")
        );
        assert_eq!(
            assets.chara_icon(100_702).as_deref(),
            Some("https://hakuraku.moe/assets/umamusume_icons/chr_icon_1007.webp")
        );
        assert_eq!(
            assets.support_card(30_034),
            "https://hakuraku.moe/assets/umamusume_cards/tex_support_card_30034.webp"
        );
        assert_eq!(
            assets.skill_icon(10_011),
            "https://hakuraku.moe/assets/skill_icons/utx_ico_skill_10011.webp"
        );
        assert_eq!(
            assets.stat_rank(1005),
            "https://hakuraku.moe/assets/textures/uma_ranks/utx_ico_statusrank_14.webp"
        );
    }

    #[test]
    fn a_trailing_slash_is_tolerated() {
        assert_eq!(
            Assets::new("http://localhost:8080/").skill_icon(1),
            "http://localhost:8080/assets/skill_icons/utx_ico_skill_1.webp"
        );
    }

    #[test]
    fn an_unusable_card_id_yields_no_url() {
        let assets = Assets::new(Assets::DEFAULT_BASE);
        assert!(assets.portrait(12).is_none());
        assert!(assets.chara_icon(-1).is_none());
    }
}
