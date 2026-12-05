use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, Ordering};

pub mod grand_live;
mod grand_masters;
mod items;
mod master_shop;
mod trackblazer;

pub use grand_live::reset_next_song_observer;
pub use grand_live::{GrandLivePerformance, GrandLiveSquare, NextSongStatus, PerformanceTokens};
pub use grand_masters::reset as reset_grand_masters;
pub use grand_masters::{live as venus_live, poll_live as poll_venus_live, GmState, LiveVenus};
pub use items::Worth;
pub use trackblazer::{TrackblazerOwnedItem, TrackblazerShop, TrackblazerShopItem};

#[derive(Debug, Clone)]
pub enum ScenarioState {
    Trackblazer(TrackblazerShop),
    GrandLive(GrandLivePerformance),
    GrandMasters(Box<GmState>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScenarioKind {
    Ura,
    Aoharu,
    GrandLive,
    Trackblazer,
    GrandMasters,
    Unknown,
}

impl ScenarioKind {
    const fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Self::Ura,
            2 => Self::Aoharu,
            3 => Self::GrandLive,
            4 => Self::Trackblazer,
            5 => Self::GrandMasters,
            _ => Self::Unknown,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Ura => "ura",
            Self::Aoharu => "aoharu",
            Self::GrandLive => "grand_live",
            Self::Trackblazer => "trackblazer",
            Self::GrandMasters => "grand_masters",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScenarioReader {
    GrandLive,
    GrandMasters,
    Trackblazer,
    Unsupported,
}

impl ScenarioReader {
    const fn name(self) -> &'static str {
        match self {
            Self::GrandLive => "grand_live",
            Self::GrandMasters => "grand_masters",
            Self::Trackblazer => "trackblazer",
            Self::Unsupported => "unsupported",
        }
    }
}

const fn reader_for(scenario: ScenarioKind) -> ScenarioReader {
    match scenario {
        ScenarioKind::GrandLive => ScenarioReader::GrandLive,
        ScenarioKind::GrandMasters => ScenarioReader::GrandMasters,
        ScenarioKind::Trackblazer => ScenarioReader::Trackblazer,
        ScenarioKind::Ura | ScenarioKind::Aoharu | ScenarioKind::Unknown => ScenarioReader::Unsupported,
    }
}

fn log_dispatch(raw_scenario_id: i32, scenario: ScenarioKind, reader: ScenarioReader) {
    static LAST_LOGGED_ID: AtomicI32 = AtomicI32::new(i32::MIN);
    if LAST_LOGGED_ID.swap(raw_scenario_id, Ordering::Relaxed) != raw_scenario_id {
        hlog_info!(
            "Scenario dispatch: raw_scenario_id={} scenario={} selected_reader={}",
            raw_scenario_id,
            scenario.name(),
            reader.name()
        );
    }
}

pub(super) fn read_scenario_state(
    chara: *mut c_void,
    wsmd: *mut c_void,
    raw_scenario_id: i32,
    turn: i32,
) -> Option<ScenarioState> {
    let scenario = ScenarioKind::from_raw(raw_scenario_id);
    let reader = reader_for(scenario);
    log_dispatch(raw_scenario_id, scenario, reader);

    match reader {
        ScenarioReader::GrandLive => unsafe { grand_live::read_performance(wsmd) }.map(ScenarioState::GrandLive),
        ScenarioReader::GrandMasters => {
            grand_masters::observe(chara, turn).map(|state| ScenarioState::GrandMasters(Box::new(state)))
        }
        ScenarioReader::Trackblazer => unsafe { trackblazer::read_shop(chara) }.map(ScenarioState::Trackblazer),
        ScenarioReader::Unsupported => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn grand_live_selects_only_the_grand_live_reader() {
        let scenario = ScenarioKind::from_raw(3);
        assert_eq!(scenario, ScenarioKind::GrandLive);
        assert_eq!(reader_for(scenario), ScenarioReader::GrandLive);
        assert_ne!(reader_for(scenario), ScenarioReader::Trackblazer);
    }

    #[test]
    fn trackblazer_selects_only_the_trackblazer_reader() {
        let scenario = ScenarioKind::from_raw(4);
        assert_eq!(scenario, ScenarioKind::Trackblazer);
        assert_eq!(reader_for(scenario), ScenarioReader::Trackblazer);
        assert_ne!(reader_for(scenario), ScenarioReader::GrandLive);
    }

    #[test]
    fn grand_masters_selects_only_the_venus_reader() {
        let scenario = ScenarioKind::from_raw(5);
        assert_eq!(scenario, ScenarioKind::GrandMasters);
        assert_eq!(reader_for(scenario), ScenarioReader::GrandMasters);
        assert_ne!(reader_for(scenario), ScenarioReader::GrandLive);
        assert_ne!(reader_for(scenario), ScenarioReader::Unsupported);
    }

    #[test]
    fn known_but_unsupported_scenarios_do_not_select_a_reader() {
        for raw in [1, 2] {
            assert_eq!(reader_for(ScenarioKind::from_raw(raw)), ScenarioReader::Unsupported);
        }
    }

    proptest! {
        #[test]
        fn every_other_raw_id_fails_closed(raw in any::<i32>().prop_filter(
            "supported reader IDs are covered by unit tests",
            |raw| !matches!(*raw, 3..=5),
        )) {
            let scenario = ScenarioKind::from_raw(raw);
            prop_assert_eq!(reader_for(scenario), ScenarioReader::Unsupported);
            prop_assert!(read_scenario_state(std::ptr::null_mut(), std::ptr::null_mut(), raw, 0).is_none());
        }
    }
}
