//! Settings kept between sessions: recent files, dialog choices, theme,
//! motion, the panels, the plot display choices, the sidebar's fit settings
//! (sweeps start off) and the explorer's column order.

use std::path::PathBuf;

use serde_json::{json, Map, Value};

/// The app's id: the folder of its settings and of eframe's own state
/// (crate::migrate), and the window's (Wayland's app_id, the name of the
/// Linux .desktop file).
#[cfg(not(target_arch = "wasm32"))]
pub const APP_ID: &str = "SplineAirfoilDesigner";

/// The settings of the app whose id is `app_id`: a file in the user's
/// configuration folder.
#[cfg(not(target_arch = "wasm32"))]
pub fn settings_file(app_id: &str) -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(app_id).join("settings.json"))
}

/// The local storage key of the browser version's settings. It keeps the
/// app's earlier name (Airfoil Spline Fitter, up to 0.2.1): local storage
/// belongs to the site, which the new address shares
/// (marc-frank.github.io), so the page finds the settings kept under the
/// old one, and nobody sees the key.
#[cfg(target_arch = "wasm32")]
const WEB_KEY: &str = "AirfoilSplineFitter.settings";

/// How many recent files are kept.
const RECENT_FILES: usize = 10;

/// A small JSON file in the user's configuration folder (the page's local
/// storage in the browser).
pub struct Store {
    path: Option<PathBuf>,
    values: Map<String, Value>,
    /// Inside `set_many`: the values are written once, at its end.
    holding: bool,
    /// How many times the values were written (under test, would have
    /// been): each write is the whole file, in the frame.
    pub writes: usize,
}

/// A path as the user knows it: a file the browser keeps
/// (`fsa/<id>/<name>`, crate::web) by its name.
pub fn shown_path(path: &str) -> &str {
    match path.strip_prefix("fsa/") {
        Some(rest) => rest.split_once('/').map_or(rest, |(_, name)| name),
        None => path,
    }
}

impl Store {
    pub fn open() -> Self {
        if cfg!(test) {
            return Store { path: None, values: Map::new(), holding: false, writes: 0 };
        }
        #[cfg(not(target_arch = "wasm32"))]
        let (path, text) = {
            let path = settings_file(APP_ID);
            let text = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
            (path, text)
        };
        #[cfg(target_arch = "wasm32")]
        let (path, text) = (Some(PathBuf::from(WEB_KEY)), crate::web::load_settings(WEB_KEY));
        let values = text.and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        Store { path, values, holding: false, writes: 0 }
    }

    fn save(&mut self) {
        if self.holding {
            return;
        }
        self.writes += 1;
        let Some(path) = &self.path else { return };
        let text = Value::Object(self.values.clone()).to_string();
        #[cfg(target_arch = "wasm32")]
        crate::web::save_settings(&path.to_string_lossy(), &text);
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, text);
        }
    }

    /// Sets several values with one write of the file, not one each.
    pub fn set_many(&mut self, set: impl FnOnce(&mut Store)) {
        let held = std::mem::replace(&mut self.holding, true);
        set(self);
        self.holding = held;
        self.save();
    }

    fn set(&mut self, key: &str, value: Value) {
        self.values.insert(key.into(), value);
        self.save();
    }

    pub fn string(&self, key: &str, default: &str) -> String {
        self.values.get(key).and_then(Value::as_str).unwrap_or(default).to_string()
    }

    pub fn set_string(&mut self, key: &str, value: &str) {
        self.set(key, json!(value));
    }

    pub fn int(&self, key: &str, default: i64) -> i64 {
        self.values.get(key).and_then(Value::as_i64).unwrap_or(default)
    }

    pub fn set_int(&mut self, key: &str, value: i64) {
        self.set(key, json!(value));
    }

    pub fn float(&self, key: &str, default: f64) -> f64 {
        self.values.get(key).and_then(Value::as_f64).unwrap_or(default)
    }

    pub fn set_float(&mut self, key: &str, value: f64) {
        self.set(key, json!(value));
    }

    /// A stored JSON value as it is.
    pub fn value(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    pub fn set_value(&mut self, key: &str, value: Value) {
        self.set(key, value);
    }

    pub fn bool(&self, key: &str, default: bool) -> bool {
        self.values.get(key).and_then(Value::as_bool).unwrap_or(default)
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.set(key, json!(value));
    }

    /// Forgets a value (a key a newer one replaced).
    pub fn remove(&mut self, key: &str) {
        if self.values.remove(key).is_some() {
            self.save();
        }
    }

    /// The recent files, newest first ([`RECENT_FILES`] at most).
    pub fn recent_files(&self) -> Vec<String> {
        match self.values.get("recent_files") {
            Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            Some(Value::String(s)) => vec![s.clone()],
            _ => vec![],
        }
    }

    pub fn set_recent_files(&mut self, files: &[String]) {
        self.set("recent_files", json!(files));
    }

    /// Puts a path at the top of the recent files (at most ten).
    pub fn add_recent(&mut self, path: &std::path::Path) {
        self.add_recents([path]);
    }

    /// Puts files at the top of the recent files, the first on top, as
    /// [`Self::add_recent`] of each from the last to the first would: the
    /// ten files listed are worked out once.
    pub fn add_recents<'a>(&mut self, paths: impl IntoIterator<Item = &'a std::path::Path>) {
        let mut files: Vec<String> = Vec::new();
        let mut keys = std::collections::HashSet::new();
        // The browser can reopen only files it was allowed to keep.
        let kept = paths.into_iter().filter(|path| !cfg!(target_arch = "wasm32") || path.starts_with("fsa/"));
        let new = kept.map(|path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()).to_string_lossy().into_owned());
        let mut new = new.peekable();
        if new.peek().is_none() {
            return;
        }
        for full in new.chain(self.recent_files()) {
            if files.len() == RECENT_FILES {
                break;
            }
            if keys.insert(full.to_lowercase()) {
                files.push(full);
            }
        }
        self.set_recent_files(&files);
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn remove_recent(&mut self, path: &str) {
        let key = path.to_lowercase();
        let files: Vec<String> = self.recent_files().into_iter().filter(|f| f.to_lowercase() != key).collect();
        self.set_recent_files(&files);
    }
}
