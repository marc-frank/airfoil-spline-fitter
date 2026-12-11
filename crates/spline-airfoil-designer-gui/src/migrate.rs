//! The files the app kept between sessions under its earlier name, Airfoil
//! Spline Fitter (0.2.1 and before), carried over at the first start under
//! its name: its settings (crate::store) and the state eframe keeps itself
//! (`app.ron`, egui's memory), each in a folder named by the app id. A file
//! is copied only where the app has none of its own yet, and the earlier
//! one stays as it is, for a copy of the earlier version that still runs.
//!
//! The folders, by system (the settings, then eframe's state):
//! Windows `%APPDATA%\AirfoilSplineFitter\settings.json` and
//! `%APPDATA%\AirfoilSplineFitter\data\app.ron`; macOS both in
//! `~/Library/Application Support/AirfoilSplineFitter/`; Linux
//! `~/.config/AirfoilSplineFitter/settings.json` and
//! `~/.local/share/airfoilsplinefitter/app.ron` (or under `XDG_CONFIG_HOME`
//! and `XDG_DATA_HOME`). The app's own are the same with its id.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::store::{settings_file, APP_ID};

/// The app id up to 0.2.1, which named the folders of its files.
const EARLIER_ID: &str = "AirfoilSplineFitter";

/// The name of eframe's file in its folder (`eframe::storage_dir`).
const EFRAME_FILE: &str = "app.ron";

/// Each file the app keeps between sessions: where the earlier app kept
/// it, and where the app keeps it.
pub fn files() -> Vec<(PathBuf, PathBuf)> {
    let mut files = Vec::new();
    if let (Some(earlier), Some(now)) = (settings_file(EARLIER_ID), settings_file(APP_ID)) {
        files.push((earlier, now));
    }
    if let (Some(earlier), Some(now)) = (eframe::storage_dir(EARLIER_ID), eframe::storage_dir(APP_ID)) {
        files.push((earlier.join(EFRAME_FILE), now.join(EFRAME_FILE)));
    }
    files
}

/// Copies each earlier file to its new place where that has no file yet;
/// the files it copied. What cannot be copied is left: the app starts
/// without it, as it would without the earlier version.
pub fn carry_over(files: &[(PathBuf, PathBuf)]) -> Vec<PathBuf> {
    files.iter().filter(|(earlier, now)| copy_if_missing(earlier, now).unwrap_or(false)).map(|(_, now)| now.clone()).collect()
}

/// Copies `earlier` to `now` when `earlier` is a file and nothing is at
/// `now`: whole or not at all, as a file beside it that is then renamed.
fn copy_if_missing(earlier: &Path, now: &Path) -> std::io::Result<bool> {
    if fs::symlink_metadata(now).is_ok() || !earlier.is_file() {
        return Ok(false);
    }
    let (Some(folder), Some(name)) = (now.parent(), now.file_name()) else { return Ok(false) };
    fs::create_dir_all(folder)?;
    let mut part = OsString::from(name);
    part.push(".part");
    let part = folder.join(part);
    let copied = fs::copy(earlier, &part).and_then(|_| fs::rename(&part, now));
    if copied.is_err() {
        let _ = fs::remove_file(&part);
    }
    copied.map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An earlier and a new place under a folder of its own.
    fn places(root: &Path) -> (PathBuf, PathBuf) {
        (root.join(EARLIER_ID).join("settings.json"), root.join(APP_ID).join("settings.json"))
    }

    #[test]
    fn an_earlier_file_is_copied_where_the_app_has_none() {
        let root = tempfile::tempdir().unwrap();
        let (earlier, now) = places(root.path());
        fs::create_dir_all(earlier.parent().unwrap()).unwrap();
        fs::write(&earlier, "{\"theme\":\"dark\"}").unwrap();
        // eframe's state, one folder deeper (Windows: `data\app.ron`).
        let earlier_state = root.path().join(EARLIER_ID).join("data").join(EFRAME_FILE);
        let now_state = root.path().join(APP_ID).join("data").join(EFRAME_FILE);
        fs::create_dir_all(earlier_state.parent().unwrap()).unwrap();
        fs::write(&earlier_state, "(egui: ())").unwrap();

        let copied = carry_over(&[(earlier.clone(), now.clone()), (earlier_state.clone(), now_state.clone())]);
        assert_eq!(copied, vec![now.clone(), now_state.clone()]);
        assert_eq!(fs::read_to_string(&now).unwrap(), "{\"theme\":\"dark\"}");
        assert_eq!(fs::read_to_string(&now_state).unwrap(), "(egui: ())");
        // The earlier files stay, and nothing else is left beside the new.
        assert_eq!(fs::read_to_string(&earlier).unwrap(), "{\"theme\":\"dark\"}");
        assert!(earlier_state.is_file());
        assert_eq!(fs::read_dir(now.parent().unwrap()).unwrap().count(), 2, "settings.json and data");
    }

    #[test]
    fn the_apps_own_file_is_kept() {
        let root = tempfile::tempdir().unwrap();
        let (earlier, now) = places(root.path());
        for (path, text) in [(&earlier, "earlier"), (&now, "own")] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        assert!(carry_over(&[(earlier, now.clone())]).is_empty());
        assert_eq!(fs::read_to_string(&now).unwrap(), "own");
        // Once copied, a later start copies nothing again.
        let (earlier, now) = (root.path().join("a"), root.path().join("b"));
        fs::write(&earlier, "1").unwrap();
        assert_eq!(carry_over(&[(earlier.clone(), now.clone())]).len(), 1);
        fs::write(&now, "2").unwrap();
        assert!(carry_over(&[(earlier, now.clone())]).is_empty());
        assert_eq!(fs::read_to_string(&now).unwrap(), "2");
    }

    #[test]
    fn without_an_earlier_file_nothing_is_made() {
        let root = tempfile::tempdir().unwrap();
        let (earlier, now) = places(root.path());
        assert!(carry_over(&[(earlier.clone(), now.clone())]).is_empty());
        assert!(!now.parent().unwrap().exists(), "no folder is made for nothing");
        // A folder where the file was is no file.
        fs::create_dir_all(&earlier).unwrap();
        assert!(carry_over(&[(earlier, now.clone())]).is_empty());
        assert!(!now.exists());
    }

    #[test]
    fn the_places_are_the_earlier_and_the_apps() {
        let files = files();
        // Both have a place on every desktop system the app is built for.
        assert_eq!(files.len(), 2);
        for (earlier, now) in &files {
            assert_ne!(earlier, now);
            assert_eq!(earlier.file_name(), now.file_name());
        }
        assert_eq!(files[0].0, dirs::config_dir().unwrap().join("AirfoilSplineFitter").join("settings.json"));
        assert_eq!(files[0].1, dirs::config_dir().unwrap().join("SplineAirfoilDesigner").join("settings.json"));
        assert_eq!(files[1].1, eframe::storage_dir("SplineAirfoilDesigner").unwrap().join("app.ron"));
        if cfg!(windows) {
            // Beside the settings, in `data`: where 0.2.1 kept it.
            let appdata = dirs::config_dir().unwrap();
            assert_eq!(files[1].0, appdata.join("AirfoilSplineFitter").join("data").join("app.ron"));
        }
    }
}
