pub type TokenVector = [i32; 5];

pub const CONCERT_CAPS: [i32; 5] = [200, 250, 300, 350, 400];

pub const LAST_SONG_WINDOW: u8 = 4;

#[must_use]
pub fn has_songs(window: u8) -> bool {
    songs_in_window(window).next().is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Song {
    pub id: &'static str,
    pub name: &'static str,
    pub window: u8,
    pub cost: TokenVector,
    pub planned_by_default: bool,
}

const fn song(id: &'static str, name: &'static str, window: u8, cost: TokenVector, planned_by_default: bool) -> Song {
    Song {
        id,
        name,
        window,
        cost,
        planned_by_default,
    }
}

pub const SONGS: &[Song] = &[
    song("here-comes-our-time", "Here Comes Our Time", 1, [0, 0, 32, 0, 12], true),
    song(
        "full-speed-ahead-umadol-power",
        "Full Speed Ahead! Umadol Power\u{2606}",
        1,
        [32, 0, 0, 12, 0],
        true,
    ),
    song("run-x-run", "Run n' Run!", 1, [14, 0, 0, 16, 14], true),
    song(
        "believe-in-miracles",
        "Believe in Miracles!",
        1,
        [0, 21, 0, 0, 21],
        true,
    ),
    song(
        "zero-center-stands",
        "Zero Is Where the Center Stands!",
        1,
        [21, 0, 0, 21, 0],
        true,
    ),
    song("go-this-way", "Go This Way", 1, [0, 0, 21, 0, 21], false),
    song(
        "run-away-fallin-love",
        "Getaway! Fallin' Love",
        1,
        [21, 0, 0, 21, 0],
        false,
    ),
    song("ring-ring-diary", "Ring Ring Diary", 1, [0, 21, 0, 21, 0], false),
    song("run-for-our-dream", "Run for Our Dream!", 2, [0, 21, 0, 21, 0], true),
    song("our-blue-bird-days", "Our Blue Bird Days", 2, [21, 0, 0, 42, 0], true),
    song("a-no-ne", "Hey, Guess What!", 2, [42, 0, 0, 21, 0], true),
    song("grow-up-and-shine", "Grow Up and Shine!", 3, [21, 0, 21, 0, 21], true),
    song(
        "seven-colors-scenery",
        "Seven Colors Scenery",
        3,
        [0, 0, 21, 0, 42],
        true,
    ),
    song("sunbeam-cheer", "Sunbeam Cheer", 3, [0, 42, 0, 0, 21], true),
    song(
        "hoppity-sunny-days",
        "Hoppity Sunny Days\u{266a}",
        3,
        [0, 42, 21, 0, 0],
        false,
    ),
    song(
        "precious-treasure-box",
        "Precious Treasure Box",
        4,
        [42, 0, 0, 26, 0],
        true,
    ),
    song(
        "fanfare-for-the-future",
        "Fanfare for the Future!",
        4,
        [26, 0, 0, 42, 0],
        true,
    ),
    song("dream-sky", "Dream Sky", 4, [0, 22, 0, 0, 22], true),
    song("present-march", "Present March\u{266a}", 4, [0, 0, 22, 0, 22], true),
    song(
        "worlds-at-our-whim",
        "The World's at Our Whim",
        4,
        [0, 32, 12, 0, 0],
        true,
    ),
    song("sky-blue-spring", "Sky-Blue Spring", 4, [12, 0, 0, 32, 0], true),
];

#[must_use]
pub fn window_for_cap(cap: i32) -> Option<u8> {
    CONCERT_CAPS
        .iter()
        .position(|&c| c == cap)
        .map(|i| u8::try_from(i + 1).unwrap_or(1))
}

#[must_use]
pub fn normalize_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[must_use]
pub fn song_by_name(name: &str) -> Option<&'static Song> {
    let needle = normalize_name(name);
    SONGS.iter().find(|s| normalize_name(s.name) == needle)
}

pub fn songs_in_window(window: u8) -> impl Iterator<Item = &'static Song> {
    SONGS.iter().filter(move |s| s.window == window)
}

#[must_use]
pub fn planned_cost(window: u8) -> TokenVector {
    let mut total = [0; 5];
    for s in songs_in_window(window).filter(|s| s.planned_by_default) {
        for (slot, cost) in total.iter_mut().zip(s.cost) {
            *slot += cost;
        }
    }
    total
}

#[must_use]
pub fn planned_count(window: u8) -> usize {
    songs_in_window(window).filter(|s| s.planned_by_default).count()
}

#[must_use]
pub fn shortfall(required: TokenVector, available: TokenVector) -> TokenVector {
    std::array::from_fn(|i| (required[i] - available[i]).max(0))
}

#[must_use]
pub fn exceeds_cap(required: TokenVector, cap: i32) -> bool {
    cap > 0 && required.iter().any(|&v| v > cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_is_the_researched_twenty_one() {
        assert_eq!(SONGS.len(), 21);
        for window in 1..=4 {
            assert!(songs_in_window(window).count() > 0, "window {window} is empty");
        }
        assert_eq!(songs_in_window(1).count(), 8);
        assert_eq!(songs_in_window(2).count(), 3);
        assert_eq!(songs_in_window(3).count(), 4);
        assert_eq!(songs_in_window(4).count(), 6);
    }

    #[test]
    fn song_ids_are_unique() {
        for (i, a) in SONGS.iter().enumerate() {
            for b in &SONGS[i + 1..] {
                assert_ne!(a.id, b.id, "duplicate song id {}", a.id);
            }
        }
    }

    #[test]
    fn every_song_costs_something_in_at_least_one_token() {
        for s in SONGS {
            assert!(s.cost.iter().any(|&v| v > 0), "{} is free", s.id);
        }
    }

    #[test]
    fn window_one_guide_plan_matches_the_transcribed_costs() {
        assert_eq!(planned_count(1), 5);
        assert_eq!(planned_cost(1), [67, 21, 32, 49, 47]);
    }

    #[test]
    fn the_guide_skips_three_of_window_one() {
        let skipped: Vec<&str> = songs_in_window(1)
            .filter(|s| !s.planned_by_default)
            .map(|s| s.id)
            .collect();
        assert_eq!(skipped, ["go-this-way", "run-away-fallin-love", "ring-ring-diary"]);
    }

    #[test]
    fn names_match_across_punctuation_differences() {
        for variant in [
            "Full Speed Ahead! Umadol Power\u{2606}",
            "Full Speed Ahead! Umadol Power",
            "full speed ahead umadol power",
        ] {
            assert_eq!(
                song_by_name(variant).map(|s| s.id),
                Some("full-speed-ahead-umadol-power"),
                "{variant:?} did not match"
            );
        }
        assert_eq!(song_by_name("Run n\u{2019} Run!").map(|s| s.id), Some("run-x-run"));
        assert_eq!(song_by_name("Run n' Run!").map(|s| s.id), Some("run-x-run"));
    }

    #[test]
    fn normalizing_still_tells_every_song_apart() {
        let mut seen: Vec<String> = SONGS.iter().map(|s| normalize_name(s.name)).collect();
        seen.sort();
        let before = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), before, "two songs normalize to the same name");
    }

    #[test]
    fn an_unknown_name_matches_nothing() {
        assert!(song_by_name("Never Gonna Give You Up").is_none());
        assert!(song_by_name("").is_none());
    }

    #[test]
    fn caps_identify_their_window() {
        assert_eq!(window_for_cap(200), Some(1));
        assert_eq!(window_for_cap(250), Some(2));
        assert_eq!(window_for_cap(300), Some(3));
        assert_eq!(window_for_cap(350), Some(4));
        assert_eq!(window_for_cap(400), Some(5), "the closing Grand Concert");
    }

    #[test]
    fn only_the_closing_concert_has_no_songs_of_its_own() {
        for window in 1..=LAST_SONG_WINDOW {
            assert!(has_songs(window), "concert {window} should offer songs");
        }
        assert!(!has_songs(5), "the closing Grand Concert offers none");
    }

    #[test]
    fn an_unknown_cap_identifies_no_window() {
        assert_eq!(window_for_cap(0), None);
        assert_eq!(window_for_cap(275), None);
    }

    #[test]
    fn shortfall_counts_only_what_is_missing() {
        assert_eq!(shortfall([67, 21, 32, 49, 47], [17, 4, 10, 8, 7]), [50, 17, 22, 41, 40]);
        assert_eq!(shortfall([10, 10, 10, 10, 10], [99, 99, 99, 99, 99]), [0; 5]);
    }

    #[test]
    fn a_plan_within_the_ceiling_does_not_flag() {
        assert!(!exceeds_cap(planned_cost(1), CONCERT_CAPS[0]));
        assert!(exceeds_cap([201, 0, 0, 0, 0], 200));
        assert!(!exceeds_cap([999; 5], 0));
    }
}
