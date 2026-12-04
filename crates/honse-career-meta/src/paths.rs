use std::path::{Path, PathBuf};

#[must_use]
pub fn honse_tracker_dir(home: &Path) -> PathBuf {
    home.join("Documents").join("honse-tracker")
}

#[must_use]
pub fn idle_careers_dir(home: &Path) -> PathBuf {
    honse_tracker_dir(home).join("idle-careers")
}

#[must_use]
pub fn legacy_saved_careers_dir(home: &Path) -> PathBuf {
    home.join("Documents").join("SavedIdleCareers")
}

#[cfg(test)]
mod tests {
    use super::{honse_tracker_dir, idle_careers_dir, legacy_saved_careers_dir};
    use std::path::Path;

    #[test]
    fn everything_lands_in_one_named_folder() {
        let home = Path::new(r"C:\Users\juan");
        let root = honse_tracker_dir(home);
        assert!(root.ends_with(Path::new("Documents").join("honse-tracker")));
        assert!(root.starts_with(home));
        assert_eq!(idle_careers_dir(home), root.join("idle-careers"));
    }

    #[test]
    fn the_old_folder_is_still_nameable() {
        let dir = legacy_saved_careers_dir(Path::new(r"C:\Users\juan"));
        assert!(dir.ends_with(Path::new("Documents").join("SavedIdleCareers")));
    }
}
