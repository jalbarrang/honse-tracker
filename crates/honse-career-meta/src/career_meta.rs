const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const YEARS: [&str; 3] = ["Junior Year", "Classic Year", "Senior Year"];
const FINALE_STAGES: [&str; 3] = ["URA Qualifiers", "URA Semifinals", "URA Finals"];
const LETTER_ORDER: [&str; 8] = ["G", "F", "E", "D", "C", "B", "A", "S"];

const SCENARIO_TRACKBLAZER: i32 = 4;

#[must_use]
pub fn turn_date(turn: i32, scenario_id: i32) -> (&'static str, String) {
    if turn >= 73 {
        if scenario_id == SCENARIO_TRACKBLAZER {
            return ("TS Climax", "Races Underway".to_string());
        }
        let idx = ((turn - 71) / 2).clamp(1, 3) - 1;
        let stage = FINALE_STAGES.get(idx as usize).copied().unwrap_or("URA Finals");
        return ("Finale Season", stage.to_string());
    }
    let t = turn.max(1);
    let year = YEARS[((t - 1) / 24).min(2) as usize];
    let in_year = ((t - 1) % 24) + 1;

    if t <= 12 {
        let half_idx = (in_year + 1) / 2;
        let month = MONTHS[3 + ((half_idx - 1) / 2) as usize];
        let half = if half_idx % 2 == 1 { "Early" } else { "Late" };
        return (year, format!("Pre-Debut · {half} {month}"));
    }
    if t <= 24 {
        let rest = in_year - 12;
        let month = MONTHS[6 + ((rest - 1) / 2) as usize];
        let half = if rest % 2 == 1 { "Early" } else { "Late" };
        return (year, format!("{half} {month}"));
    }
    let month = MONTHS[((in_year + 1) / 2 - 1) as usize];
    let half = if in_year % 2 == 1 { "Early" } else { "Late" };
    (year, format!("{half} {month}"))
}

#[must_use]
pub fn rank_icon_index(x: i32) -> i32 {
    if x > 1200 {
        (18 + ((x - 1200) / 100) * 10 + (x / 10) % 10).min(97)
    } else if x >= 1150 {
        17
    } else if x >= 1100 {
        16
    } else if x >= 400 {
        8 + (x - 400) / 100
    } else {
        (x.max(0) / 50).min(7)
    }
}

#[must_use]
pub fn stat_rank_sprite(value: i32) -> String {
    format!(
        "statusrank/ui_statusrank_{:02}.png",
        rank_icon_index(value).clamp(0, 97)
    )
}

fn rank_label_index(label: &str) -> Option<i32> {
    if label == "SS" {
        return Some(16);
    }
    if label == "SS+" {
        return Some(17);
    }
    if let Some(rest) = label.strip_prefix('U') {
        let mut chars = rest.chars();
        let letter = chars.next()?;
        let li = LETTER_ORDER.iter().position(|&l| l.starts_with(letter))? as i32;
        let digit = match chars.next() {
            None => 0,
            Some(d @ '1'..='9') => d as i32 - '0' as i32,
            Some(_) => return None,
        };
        if chars.next().is_some() {
            return None;
        }
        return Some((18 + li * 10 + digit).min(97));
    }
    let (letter, plus) = label.strip_suffix('+').map_or((label, 0), |l| (l, 1));
    LETTER_ORDER
        .iter()
        .position(|&l| l == letter)
        .map(|li| li as i32 * 2 + plus)
}

#[must_use]
pub fn rank_label_sprite(label: &str) -> Option<String> {
    rank_label_index(label).map(|idx| format!("statusrank/ui_statusrank_{idx:02}.png"))
}

#[must_use]
pub fn chara_id_from_card_id(card_id: i32) -> Option<i64> {
    card_id
        .to_string()
        .get(0..4)
        .and_then(|prefix| prefix.parse::<i64>().ok())
        .filter(|&id| id > 0)
}

#[must_use]
pub fn stat_icon_path(facility: usize) -> String {
    format!("status_0{facility}.png")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_date_matches_dashboard_samples() {
        assert_eq!(turn_date(58, 0), ("Senior Year", "Late May".to_string()));
        assert_eq!(turn_date(1, 0), ("Junior Year", "Pre-Debut · Early Apr".to_string()));
        assert_eq!(turn_date(13, 0), ("Junior Year", "Early Jul".to_string()));
        assert_eq!(turn_date(25, 0), ("Classic Year", "Early Jan".to_string()));
        assert_eq!(turn_date(73, 0), ("Finale Season", "URA Qualifiers".to_string()));
        assert_eq!(turn_date(77, 0), ("Finale Season", "URA Finals".to_string()));
        assert_eq!(turn_date(75, 4), ("TS Climax", "Races Underway".to_string()));
    }

    #[test]
    fn stat_rank_sprite_zero_pads_and_brackets() {
        assert_eq!(rank_icon_index(0), 0);
        assert_eq!(rank_icon_index(399), 7);
        assert_eq!(rank_icon_index(400), 8);
        assert_eq!(rank_icon_index(1100), 16);
        assert_eq!(rank_icon_index(1150), 17);
        assert!(rank_icon_index(2200) <= 97);
        assert_eq!(stat_rank_sprite(400), "statusrank/ui_statusrank_08.png");
    }

    #[test]
    fn rank_label_sprite_parses_letters_plus_and_uladder() {
        assert_eq!(rank_label_index("G"), Some(0));
        assert_eq!(rank_label_index("G+"), Some(1));
        assert_eq!(rank_label_index("B"), Some(10));
        assert_eq!(rank_label_index("B+"), Some(11));
        assert_eq!(rank_label_index("S"), Some(14));
        assert_eq!(rank_label_index("SS"), Some(16));
        assert_eq!(rank_label_index("SS+"), Some(17));
        assert_eq!(rank_label_index("UG"), Some(18));
        assert_eq!(rank_label_index("UA3"), Some(18 + 6 * 10 + 3));
        assert_eq!(rank_label_index("LS15"), None);
        assert_eq!(
            rank_label_sprite("B"),
            Some("statusrank/ui_statusrank_10.png".to_string())
        );
    }

    #[test]
    fn chara_id_comes_off_the_front_of_the_card_id() {
        assert_eq!(chara_id_from_card_id(100_702), Some(1007));
        assert_eq!(chara_id_from_card_id(101_302), Some(1013));
        assert_eq!(chara_id_from_card_id(102), None);
    }

    #[test]
    fn stat_icon_path_indices() {
        assert_eq!(stat_icon_path(0), "status_00.png");
        assert_eq!(stat_icon_path(4), "status_04.png");
    }
}
