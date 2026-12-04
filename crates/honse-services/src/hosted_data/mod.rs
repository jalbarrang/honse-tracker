mod cache;
mod client;
mod updater;

pub use cache::{is_safe_filename, is_safe_relpath, CacheManifest};
pub use client::{Fetcher, HostedManifest, UreqFetcher};
pub use updater::{files_needing_fetch, Updater};

use std::path::PathBuf;

use edge_sdk::Sdk;

pub struct DataSet {
    pub log_target: &'static str,
    pub subdir: &'static str,
    pub cache_filename: &'static str,
    pub default_url: &'static str,
    pub binary: bool,
    pub allow_subdirs: bool,
}

pub static TRACKER: DataSet = DataSet {
    log_target: "tracker_data",
    subdir: "",
    cache_filename: ".tracker_cache.json",
    default_url: "https://raw.githubusercontent.com/jalbarrang/hachimi-redux/main/data",
    binary: false,
    allow_subdirs: false,
};

#[must_use]
pub fn host_data_path(rel: &str) -> Option<PathBuf> {
    let sdk = Sdk::try_get()?;
    let path = sdk.data_path(rel)?;
    path.exists().then_some(path)
}

pub fn sync_all(tracker_url_override: Option<String>, notify: bool) {
    let updater = std::sync::Arc::new(Updater::new(&TRACKER, tracker_url_override));
    updater.sync(notify);
}

#[cfg(test)]
mod tests {
    use super::TRACKER;

    #[test]
    fn json_sets_are_flat_text() {
        let set = &TRACKER;
        assert!(!set.binary, "{} must fetch as text/JSON", set.log_target);
        assert!(!set.allow_subdirs, "{} must stay flat", set.log_target);
    }

    #[test]
    fn default_urls_point_at_hachimi_redux() {
        assert!(TRACKER.default_url.ends_with("/main/data"));
    }
}
