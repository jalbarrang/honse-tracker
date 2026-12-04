use std::collections::BTreeMap;

use honse_memory::song_catalog::{self, TokenVector};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SongPlanFile {
    #[serde(default)]
    choices: BTreeMap<String, bool>,
    #[serde(default)]
    bought: BTreeMap<String, bool>,
}

impl SongPlanFile {
    #[must_use]
    pub fn is_planned(&self, song_id: &str) -> bool {
        if let Some(&chosen) = self.choices.get(song_id) {
            return chosen;
        }
        song_catalog::SONGS
            .iter()
            .find(|s| s.id == song_id)
            .is_some_and(|s| s.planned_by_default)
    }

    pub fn toggle(&mut self, song_id: &str) {
        let next = !self.is_planned(song_id);
        self.choices.insert(song_id.to_owned(), next);
    }

    #[must_use]
    pub fn is_marked_bought(&self, song_id: &str) -> bool {
        self.bought.get(song_id).copied().unwrap_or(false)
    }

    pub fn toggle_bought(&mut self, song_id: &str) {
        let next = !self.is_marked_bought(song_id);
        self.bought.insert(song_id.to_owned(), next);
    }

    pub fn reset_window(&mut self, window: u8) {
        for song in song_catalog::songs_in_window(window) {
            self.choices.remove(song.id);
        }
    }

    #[must_use]
    pub fn outstanding(&self, scope: Scope, owned: &Owned) -> Vec<&'static song_catalog::Song> {
        scope
            .songs()
            .filter(|s| self.is_planned(s.id) && !owned.has(s.id))
            .collect()
    }

    #[must_use]
    pub fn remaining_cost(&self, scope: Scope, owned: &Owned) -> TokenVector {
        sum_costs(&self.outstanding(scope, owned))
    }

    #[must_use]
    pub fn planned_cost(&self, scope: Scope) -> TokenVector {
        self.remaining_cost(scope, &Owned::default())
    }

    #[must_use]
    pub fn planned_count(&self, scope: Scope) -> usize {
        scope.songs().filter(|s| self.is_planned(s.id)).count()
    }

    #[must_use]
    pub fn owned_count(&self, scope: Scope, owned: &Owned) -> usize {
        scope
            .songs()
            .filter(|s| self.is_planned(s.id) && owned.has(s.id))
            .count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Concert(u8),
    Through(u8),
}

impl Scope {
    fn songs(self) -> impl Iterator<Item = &'static song_catalog::Song> {
        let windows = match self {
            Self::Concert(w) => w..=w,
            Self::Through(w) => 1..=w,
        };
        windows.flat_map(song_catalog::songs_in_window)
    }
}

fn sum_costs(songs: &[&'static song_catalog::Song]) -> TokenVector {
    let mut total = [0; 5];
    for song in songs {
        for (slot, cost) in total.iter_mut().zip(song.cost) {
            *slot += cost;
        }
    }
    total
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Owned {
    ids: Vec<&'static str>,
}

impl Owned {
    #[must_use]
    pub fn from_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut ids: Vec<&'static str> = names
            .into_iter()
            .filter_map(|n| song_catalog::song_by_name(n).map(|s| s.id))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        Self { ids }
    }

    #[must_use]
    fn plus(mut self, ids: impl IntoIterator<Item = &'static str>) -> Self {
        self.ids.extend(ids);
        self.ids.sort_unstable();
        self.ids.dedup();
        self
    }

    #[must_use]
    pub fn has(&self, song_id: &str) -> bool {
        self.ids.contains(&song_id)
    }
}

pub fn log_loaded() {
    let counts: Vec<String> = (1..=4)
        .map(|w| with_plan(|p| p.planned_count(Scope::Concert(w))).to_string())
        .collect();
    hlog_info!(
        target: "training-tracker",
        "Song plan — planned per concert: {}",
        counts.join("/")
    );
}

fn with_plan<R>(f: impl FnOnce(&SongPlanFile) -> R) -> R {
    crate::config::read(|file| f(&file.song_plan))
}

fn edit(f: impl FnOnce(&mut SongPlanFile)) {
    crate::config::edit(|file| f(&mut file.song_plan));
}

#[must_use]
pub fn is_planned(song_id: &str) -> bool {
    with_plan(|p| p.is_planned(song_id))
}

#[must_use]
pub fn is_marked_bought(song_id: &str) -> bool {
    with_plan(|p| p.is_marked_bought(song_id))
}

pub fn toggle_bought(song_id: &str) {
    edit(|p| p.toggle_bought(song_id));
}

#[must_use]
pub fn owned_from<'a>(detected: impl IntoIterator<Item = &'a str>) -> Owned {
    let marked: Vec<&'static str> = with_plan(|p| {
        song_catalog::SONGS
            .iter()
            .filter(|s| p.is_marked_bought(s.id))
            .map(|s| s.id)
            .collect()
    });
    Owned::from_names(detected).plus(marked)
}

#[must_use]
pub fn remaining_cost(scope: Scope, owned: &Owned) -> TokenVector {
    with_plan(|p| p.remaining_cost(scope, owned))
}

#[must_use]
pub fn planned_count(scope: Scope) -> usize {
    with_plan(|p| p.planned_count(scope))
}

#[must_use]
pub fn owned_count(scope: Scope, owned: &Owned) -> usize {
    with_plan(|p| p.owned_count(scope, owned))
}

#[must_use]
pub fn outstanding(scope: Scope, owned: &Owned) -> Vec<&'static song_catalog::Song> {
    with_plan(|p| p.outstanding(scope, owned))
}

pub fn toggle(song_id: &str) {
    edit(|p| p.toggle(song_id));
}

pub fn reset_window(window: u8) {
    edit(|p| p.reset_window(window));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_untouched_plan_is_the_guide_plan() {
        let plan = SongPlanFile::default();
        assert_eq!(plan.planned_count(Scope::Concert(1)), song_catalog::planned_count(1));
        assert_eq!(plan.planned_cost(Scope::Concert(1)), song_catalog::planned_cost(1));
        assert!(plan.is_planned("here-comes-our-time"));
        assert!(!plan.is_planned("go-this-way"));
    }

    #[test]
    fn toggling_overrides_the_default_in_both_directions() {
        let mut plan = SongPlanFile::default();
        plan.toggle("go-this-way");
        assert!(plan.is_planned("go-this-way"));
        plan.toggle("here-comes-our-time");
        assert!(!plan.is_planned("here-comes-our-time"));
    }

    #[test]
    fn planning_a_skipped_song_adds_its_cost() {
        let mut plan = SongPlanFile::default();
        let before = plan.planned_cost(Scope::Concert(1));
        plan.toggle("go-this-way");
        let after = plan.planned_cost(Scope::Concert(1));
        assert_eq!(after[2], before[2] + 21);
        assert_eq!(after[4], before[4] + 21);
    }

    #[test]
    fn reset_forgets_choices_in_that_window_only() {
        let mut plan = SongPlanFile::default();
        plan.toggle("go-this-way");
        plan.toggle("dream-sky");
        plan.reset_window(1);
        assert!(!plan.is_planned("go-this-way"), "window 1 back to guide default");
        assert!(!plan.is_planned("dream-sky"), "window 4 choice survives");
    }

    #[test]
    fn owning_a_planned_song_removes_its_cost() {
        let plan = SongPlanFile::default();
        let full = plan.planned_cost(Scope::Concert(1));
        let owned = Owned::from_names(["Here Comes Our Time"]);
        let remaining = plan.remaining_cost(Scope::Concert(1), &owned);
        assert_eq!(remaining[2], full[2] - 32);
        assert_eq!(remaining[4], full[4] - 12);
        assert_eq!(plan.owned_count(Scope::Concert(1), &owned), 1);
    }

    #[test]
    fn outstanding_lists_exactly_what_remaining_cost_sums() {
        let plan = SongPlanFile::default();
        let owned = Owned::from_names(["Here Comes Our Time"]);
        let outstanding = plan.outstanding(Scope::Concert(1), &owned);

        assert!(
            !outstanding.iter().any(|s| s.id == "here-comes-our-time"),
            "a bought song is not outstanding"
        );
        assert!(
            !outstanding.iter().any(|s| s.id == "go-this-way"),
            "a skipped song is not outstanding"
        );

        let mut summed = [0; 5];
        for song in &outstanding {
            for (slot, cost) in summed.iter_mut().zip(song.cost) {
                *slot += cost;
            }
        }
        assert_eq!(
            summed,
            plan.remaining_cost(Scope::Concert(1), &owned),
            "list and total must agree"
        );
    }

    #[test]
    fn unbought_songs_carry_over_into_later_concerts() {
        let plan = SongPlanFile::default();
        let nothing_owned = Owned::default();

        let concert_2_only = plan.remaining_cost(Scope::Concert(2), &nothing_owned);
        let through_2 = plan.remaining_cost(Scope::Through(2), &nothing_owned);
        let concert_1 = plan.remaining_cost(Scope::Concert(1), &nothing_owned);

        assert_eq!(
            through_2,
            std::array::from_fn(|i| concert_1[i] + concert_2_only[i]),
            "through 2 must be concerts 1 and 2 combined"
        );
        assert!(
            plan.outstanding(Scope::Through(2), &nothing_owned)
                .iter()
                .any(|s| s.window == 1),
            "a concert-1 song is still outstanding during concert 2"
        );
    }

    #[test]
    fn buying_a_carried_over_song_clears_it() {
        let plan = SongPlanFile::default();
        let owned = Owned::from_names(["Here Comes Our Time"]);
        let before = plan.remaining_cost(Scope::Through(3), &Owned::default());
        let after = plan.remaining_cost(Scope::Through(3), &owned);
        assert_eq!(after[2], before[2] - 32);
        assert_eq!(after[4], before[4] - 12);
    }

    #[test]
    fn the_first_concert_is_the_same_either_way() {
        let plan = SongPlanFile::default();
        let owned = Owned::default();
        assert_eq!(
            plan.remaining_cost(Scope::Concert(1), &owned),
            plan.remaining_cost(Scope::Through(1), &owned)
        );
    }

    #[test]
    fn owning_a_song_you_skipped_changes_nothing() {
        let plan = SongPlanFile::default();
        let owned = Owned::from_names(["Go This Way"]);
        assert_eq!(
            plan.remaining_cost(Scope::Concert(1), &owned),
            plan.planned_cost(Scope::Concert(1))
        );
        assert_eq!(plan.owned_count(Scope::Concert(1), &owned), 0);
    }

    #[test]
    fn owning_everything_leaves_nothing_to_save_for() {
        let plan = SongPlanFile::default();
        let names: Vec<&str> = song_catalog::songs_in_window(1).map(|s| s.name).collect();
        let owned = Owned::from_names(names);
        assert_eq!(plan.remaining_cost(Scope::Concert(1), &owned), [0; 5]);
    }

    #[test]
    fn unrecognised_song_names_are_dropped_not_guessed() {
        let with_junk = Owned::from_names(["Here Comes Our Time", "Some Unreleased Song"]);
        assert_eq!(with_junk, Owned::from_names(["Here Comes Our Time"]));
        assert!(with_junk.has("here-comes-our-time"));
    }

    #[test]
    fn a_hand_marked_song_counts_as_bought() {
        let mut plan = SongPlanFile::default();
        assert!(!plan.is_marked_bought("here-comes-our-time"));
        plan.toggle_bought("here-comes-our-time");
        assert!(plan.is_marked_bought("here-comes-our-time"));
        plan.toggle_bought("here-comes-our-time");
        assert!(!plan.is_marked_bought("here-comes-our-time"), "toggles back off");
    }

    #[test]
    fn resetting_a_window_does_not_un_buy_anything() {
        let mut plan = SongPlanFile::default();
        plan.toggle_bought("go-this-way");
        plan.toggle("go-this-way");
        plan.reset_window(1);
        assert!(!plan.is_planned("go-this-way"), "plan is back to the guide default");
        assert!(plan.is_marked_bought("go-this-way"), "the purchase survives");
    }

    #[test]
    fn an_unknown_song_is_never_planned() {
        assert!(!SongPlanFile::default().is_planned("not-a-song"));
    }

    #[test]
    fn songs_missing_from_the_file_follow_the_guide() {
        let plan: SongPlanFile = serde_json::from_str(r#"{"choices":{"go-this-way":true}}"#).expect("valid");
        assert!(plan.is_planned("go-this-way"), "stored choice honoured");
        assert!(plan.is_planned("here-comes-our-time"), "unmentioned song uses default");
        assert!(!plan.is_planned("ring-ring-diary"), "unmentioned skip uses default");
    }

    #[test]
    fn choices_round_trip_through_json() {
        let mut plan = SongPlanFile::default();
        plan.toggle("go-this-way");
        let text = serde_json::to_string(&plan).expect("serialize");
        let back: SongPlanFile = serde_json::from_str(&text).expect("deserialize");
        assert!(back.is_planned("go-this-way"));
    }
}
