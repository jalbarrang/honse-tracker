pub use honse_services::scene_views::View;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum CareerState {
    #[default]
    Idle = 0,
    CareerLoading = 1,
    CommandSelectActive = 2,
    CommandInFlight = 3,
    AssetTransition = 4,
    RaceActive = 5,
    CutsceneActive = 6,
    CareerMenu = 7,
}

impl CareerState {
    #[must_use]
    pub const fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::CareerLoading,
            2 => Self::CommandSelectActive,
            3 => Self::CommandInFlight,
            4 => Self::AssetTransition,
            5 => Self::RaceActive,
            6 => Self::CutsceneActive,
            7 => Self::CareerMenu,
            _ => Self::Idle,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyEvent {
    ExecCommand,
    RaceEntry,
    RaceEnd,
    RaceOut,
    CheckEvent,
    Continue,
    CareerStart,
    CareerLoad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CareerEvent {
    CommandSubmitted,
    CommandSelectCompleted,
    CommandViewPlayInCompleted,
    Applied(ApplyEvent),
    ViewChanged(View),
    Reset,
}

#[must_use]
pub const fn career_state_for_view(view: View) -> CareerState {
    match view {
        View::CareerTraining | View::Intermission => CareerState::AssetTransition,

        View::ScreenTransition => CareerState::AssetTransition,

        View::TrackblazerPointsShop
        | View::CareerSkillsShop
        | View::GrandConcertTechniquesShop
        | View::RaceList
        | View::CareerPreComplete
        | View::CareerInspiration
        | View::CareerStoryQuick => CareerState::CareerMenu,

        View::RacePaddock | View::RacePlayback => CareerState::RaceActive,

        View::ConcertPlayback | View::GrandConcertConcertView | View::CareerIndependentTraining => {
            CareerState::CutsceneActive
        }

        View::Launch
        | View::PressStart
        | View::Home
        | View::CareerComplete
        | View::GachaPull
        | View::TeamTrialsHome
        | View::TeamTrialsEditTeam
        | View::TeamTrialsOpponentSelect
        | View::TeamTrialsScheduledBattle
        | View::TeamTrialsBattle
        | View::TeamTrialsResults
        | View::DailyLegendRaceHome
        | View::DailyLegendRaceSingle
        | View::DailyLegendRacePaddock
        | View::ConcertTheaterHome => CareerState::Idle,

        View::Unknown => CareerState::CutsceneActive,
    }
}

#[must_use]
pub const fn transition(state: CareerState, event: CareerEvent) -> CareerState {
    match event {
        CareerEvent::Reset => CareerState::Idle,
        CareerEvent::CommandSubmitted => CareerState::CommandInFlight,
        CareerEvent::CommandSelectCompleted | CareerEvent::CommandViewPlayInCompleted => {
            CareerState::CommandSelectActive
        }
        CareerEvent::Applied(ApplyEvent::CareerStart | ApplyEvent::CareerLoad) => CareerState::CareerLoading,
        CareerEvent::Applied(ApplyEvent::RaceEntry) => CareerState::RaceActive,
        CareerEvent::Applied(
            ApplyEvent::ExecCommand
            | ApplyEvent::RaceEnd
            | ApplyEvent::RaceOut
            | ApplyEvent::CheckEvent
            | ApplyEvent::Continue,
        ) => CareerState::AssetTransition,
        CareerEvent::ViewChanged(View::CareerTraining) if matches!(state, CareerState::CommandSelectActive) => {
            CareerState::CommandSelectActive
        }
        CareerEvent::ViewChanged(view) => career_state_for_view(view),
    }
}

#[must_use]
pub const fn reads_permitted(lifecycle: CareerState) -> bool {
    matches!(lifecycle, CareerState::CommandSelectActive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const STATES: [CareerState; 8] = [
        CareerState::Idle,
        CareerState::CareerLoading,
        CareerState::CommandSelectActive,
        CareerState::CommandInFlight,
        CareerState::AssetTransition,
        CareerState::RaceActive,
        CareerState::CutsceneActive,
        CareerState::CareerMenu,
    ];

    fn all_views() -> impl Iterator<Item = View> {
        View::catalogued().chain(std::iter::once(View::Unknown))
    }

    const APPLIES: [ApplyEvent; 8] = [
        ApplyEvent::ExecCommand,
        ApplyEvent::RaceEntry,
        ApplyEvent::RaceEnd,
        ApplyEvent::RaceOut,
        ApplyEvent::CheckEvent,
        ApplyEvent::Continue,
        ApplyEvent::CareerStart,
        ApplyEvent::CareerLoad,
    ];

    #[test]
    fn exactly_one_state_permits_reads() {
        for state in STATES {
            assert_eq!(
                reads_permitted(state),
                state == CareerState::CommandSelectActive,
                "wrong permission for {state:?}"
            );
        }
    }

    #[test]
    fn no_apply_event_can_permit_reads() {
        for state in STATES {
            for apply in APPLIES {
                let next = transition(state, CareerEvent::Applied(apply));
                assert!(!reads_permitted(next), "{state:?} + {apply:?} reached {next:?}");
            }
        }
    }

    #[test]
    fn career_load_requires_play_in_completion() {
        let loading = transition(CareerState::Idle, CareerEvent::Applied(ApplyEvent::CareerLoad));
        assert_eq!(loading, CareerState::CareerLoading);
        assert!(!reads_permitted(loading));
        let view_seen = transition(loading, CareerEvent::ViewChanged(View::from_id(1101)));
        assert_eq!(view_seen, CareerState::AssetTransition);
        assert!(!reads_permitted(view_seen));
        let ready = transition(view_seen, CareerEvent::CommandViewPlayInCompleted);
        assert_eq!(ready, CareerState::CommandSelectActive);
        assert!(reads_permitted(ready));
    }

    #[test]
    fn race_and_concert_sequences_fail_closed_until_command_select() {
        let race = transition(
            CareerState::CommandInFlight,
            CareerEvent::ViewChanged(View::from_id(400)),
        );
        assert_eq!(race, CareerState::RaceActive);
        let race_applied = transition(race, CareerEvent::Applied(ApplyEvent::RaceEnd));
        assert_eq!(race_applied, CareerState::AssetTransition);
        assert!(!reads_permitted(race_applied));

        let concert = transition(
            CareerState::CommandInFlight,
            CareerEvent::ViewChanged(View::from_id(1621)),
        );
        assert_eq!(concert, CareerState::CutsceneActive);
        assert!(!reads_permitted(concert));

        assert!(reads_permitted(transition(
            race_applied,
            CareerEvent::CommandSelectCompleted
        )));
        assert!(reads_permitted(transition(
            concert,
            CareerEvent::CommandSelectCompleted
        )));
    }

    #[test]
    fn delayed_career_view_observation_does_not_undo_completion() {
        assert_eq!(
            transition(
                CareerState::CommandSelectActive,
                CareerEvent::ViewChanged(View::CareerTraining)
            ),
            CareerState::CommandSelectActive
        );
    }

    #[test]
    fn in_career_shops_are_menus_not_playback() {
        for id in [1620, 1400, 35, 1210, 1300, 3000] {
            let view = View::from_id(id);
            assert_eq!(
                career_state_for_view(view),
                CareerState::CareerMenu,
                "view {id} ({view:?}) should be a menu"
            );
        }

        for id in [1621, 6600] {
            assert_eq!(
                career_state_for_view(View::from_id(id)),
                CareerState::CutsceneActive,
                "view {id} plays itself out; panels would sit on top of it"
            );
        }
    }

    #[test]
    fn a_career_ends_at_complete_not_pre_complete() {
        assert_eq!(career_state_for_view(View::from_id(1300)), CareerState::CareerMenu);
        assert_eq!(career_state_for_view(View::from_id(1301)), CareerState::Idle);
    }

    #[test]
    fn no_screen_ever_grants_read_permission() {
        for view in all_views() {
            assert!(!reads_permitted(career_state_for_view(view)), "{view:?} granted reads");
            for state in STATES {
                let next = transition(state, CareerEvent::ViewChanged(view));

                let preserved = state == CareerState::CommandSelectActive && view == View::CareerTraining;
                assert_eq!(reads_permitted(next), preserved, "{state:?} + {view:?} -> {next:?}");
            }
        }
    }

    #[test]
    fn an_uncatalogued_screen_fails_closed() {
        let unknown = View::from_id(424_242);
        assert_eq!(unknown, View::Unknown);
        assert!(!reads_permitted(career_state_for_view(unknown)));
    }

    proptest! {
        #[test]
        fn arbitrary_event_sequences_obey_single_permit_state(events in prop::collection::vec(0u8..32, 0..256)) {
            let mut state = CareerState::Idle;
            for raw in events {
                let event = match raw % 16 {
                    0 => CareerEvent::CommandSubmitted,
                    1 => CareerEvent::CommandSelectCompleted,
                    2 => CareerEvent::CommandViewPlayInCompleted,
                    3 => CareerEvent::Applied(ApplyEvent::ExecCommand),
                    4 => CareerEvent::Applied(ApplyEvent::RaceEntry),
                    5 => CareerEvent::Applied(ApplyEvent::RaceEnd),
                    6 => CareerEvent::Applied(ApplyEvent::RaceOut),
                    7 => CareerEvent::Applied(ApplyEvent::CheckEvent),
                    8 => CareerEvent::Applied(ApplyEvent::Continue),
                    9 => CareerEvent::Applied(ApplyEvent::CareerStart),
                    10 => CareerEvent::Applied(ApplyEvent::CareerLoad),
                    11 => CareerEvent::ViewChanged(View::CareerTraining),
                    12 => CareerEvent::ViewChanged(View::RacePlayback),
                    13 => CareerEvent::ViewChanged(View::GrandConcertTechniquesShop),
                    14 => CareerEvent::ViewChanged(View::Unknown),
                    _ => CareerEvent::Reset,
                };
                state = transition(state, event);
                prop_assert_eq!(reads_permitted(state), state == CareerState::CommandSelectActive);
            }
        }
    }
}
