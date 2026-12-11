//! Every key of the window, grouped by where it works: the Keyboard
//! shortcuts window (Help > Keyboard shortcuts, F1; Logbook section 7.7).
//! The menus show their own keys too; a test checks that each of them is
//! listed here, so the two cannot drift apart.

/// A group: where its keys work, and each key with what it does.
pub struct Group {
    pub name: &'static str,
    pub keys: &'static [(&'static str, &'static str)],
}

/// Keys the browser keeps for itself (it opens a window or a tab with
/// them, or closes the page): not the page's.
const BROWSERS_OWN: [&str; 3] = ["Ctrl+N", "Ctrl+Shift+N", "Alt+F4"];

/// The groups, in the order the window lists them.
pub const GROUPS: [Group; 12] = [
    Group {
        name: "Anywhere",
        keys: &[
            ("Open an airfoil or a project", "Ctrl+O"),
            ("Open a project", "Ctrl+Shift+O"),
            ("New NACA airfoil", "Ctrl+N"),
            ("Paste an airfoil", "Ctrl+V"),
            ("Save the project", "Ctrl+S"),
            ("Save the project as a new file", "Ctrl+Shift+S"),
            ("New project", "Ctrl+Shift+N"),
            ("Export CAD", "Ctrl+E"),
            ("Undo a change of the settings", "Ctrl+Z"),
            ("Redo it", "Ctrl+Y or Ctrl+Shift+Z"),
            ("Fit report", "Ctrl+R"),
            ("Show or hide the sidebar", "Ctrl+B"),
            ("Show or hide the project explorer", "Ctrl+Shift+E"),
            ("Give the keys to the profile, then the trace", "F6"),
            ("The next run that needs attention", "F8"),
            ("The previous run that needs attention", "Shift+F8"),
            ("Zoom the profile and the trace to the worst point; again to go back", "Z"),
            ("Once no menu is open and no fit runs: let go of the pinned probe, else stop comparing runs, else give the keys back to the log", "Esc"),
            ("Keyboard shortcuts", "F1"),
            ("Open a menu", "Alt and its underlined letter"),
            ("Exit", "Alt+F4"),
        ],
    },
    Group {
        name: "Fitting",
        keys: &[
            ("Fit spline, also from a field, which keeps the value typed", "Ctrl+Enter"),
            ("Cancel the fit (a sweep, the fits of several airfoils or a tolerance search ask first); an open menu or popover closes first", "Esc"),
        ],
    },
    Group {
        name: "The log",
        keys: &[
            ("The next or the previous run (in Columns, Left and Right)", "Down, Up"),
            ("A page of runs", "Page Down, Page Up"),
            ("The first or the last run", "Ctrl+Home, Ctrl+End"),
            ("Select from the anchor to the run moved to", "Shift with a move"),
            ("Move without selecting", "Ctrl with a move"),
            ("Select or deselect the run moved to", "Ctrl+Space"),
            ("Open or close a search or an airfoil (in Columns, Down and Up)", "Right, Left"),
            ("Load the run's settings", "Enter"),
            ("Select every run the filter leaves", "Ctrl+A"),
            ("Copy the selected runs", "Ctrl+C"),
            ("Delete the selected runs", "Delete"),
            ("Rows, Chart", "R, C"),
            ("Pivot the table: Rows to Columns and back", "P"),
            ("In the Chart view: select the runs inside a box; with Ctrl, add them", "Shift+drag, Ctrl+Shift+drag"),
            ("Filter runs", "Ctrl+F or /"),
            ("Remove the last filter token", "Backspace in the empty filter"),
            ("Remove the focused filter token", "Backspace or Delete"),
            ("Keep the filter and return to the runs", "Enter in the filter"),
            ("Empty the filter; again to return to the runs", "Esc in the filter"),
        ],
    },
    Group {
        name: "Column drop-downs",
        keys: &[
            ("Sort by the focused column head", "Enter or Space"),
            ("Open the drop-down of the focused column head", "Alt+Down"),
            ("Keep matching: uncheck the values the condition does not match", "Enter in the condition"),
            ("Add matching: check the values the condition matches", "Shift+Enter in the condition"),
        ],
    },
    Group {
        name: "The Points table",
        keys: &[("Select every cell", "Ctrl+A"), ("Copy the selected cells", "Ctrl+C")],
    },
    Group {
        name: "The profile",
        keys: &[("Pan", "Arrows"), ("Zoom in or out", "+, -"), ("Show the whole airfoil", "0")],
    },
    Group {
        name: "The trace",
        keys: &[
            ("Move the probe to the next station", "Right, Left"),
            ("The first or the last station", "Home, End"),
            ("The trace's presets", "0 to 3"),
            ("Let go of the probe", "Esc"),
        ],
    },
    Group {
        name: "Fields",
        keys: &[("Step the value", "Up, Down"), ("Commit the value and fit", "Ctrl+Enter")],
    },
    Group {
        name: "Choices and the continuity matrix",
        keys: &[("Move the choice", "Left, Right"), ("Open the focused dropdown", "Alt+Down"), ("Move in the matrix", "Arrows")],
    },
    Group {
        name: "Dialogs",
        keys: &[
            ("Press the default button", "Enter"),
            ("Close without doing anything", "Esc"),
            ("The next or the previous control", "Tab, Shift+Tab"),
            ("Press the focused button, or check the focused box", "Space"),
            ("Copy the mistake shown in the preview", "Ctrl+C"),
        ],
    },
    Group {
        name: "Preferences: the temperature",
        keys: &[
            ("Cooler or warmer", "Left, Right"),
            ("A larger step", "Page Down, Page Up"),
            ("The coolest or the warmest", "Home, End"),
            ("Neutral", "0"),
        ],
    },
    Group {
        name: "The empty window",
        keys: &[("Open a recent file", "1 to 5")],
    },
];

/// Whether this copy of the app has the key: the browser leaves out the
/// keys it keeps for itself.
pub fn available(key: &str) -> bool {
    !(cfg!(target_arch = "wasm32") && BROWSERS_OWN.contains(&key))
}

/// The groups' keys that this copy has and that match `filter` (in the
/// action or the key, case ignored), group by group; groups with none
/// left out.
pub fn matching(filter: &str) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    let filter = filter.trim().to_lowercase();
    GROUPS
        .iter()
        .map(|g| {
            let keys = g
                .keys
                .iter()
                .copied()
                .filter(|(action, key)| available(key) && (filter.is_empty() || action.to_lowercase().contains(&filter) || key.to_lowercase().contains(&filter)))
                .collect::<Vec<_>>();
            (g.name, keys)
        })
        .filter(|(_, keys)| !keys.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key a menu shows is listed in the window, so the two say the
    /// same: the menus' entries are pairs of a text and its key in app.rs.
    #[test]
    fn every_menu_key_is_listed() {
        let menus = include_str!("app.rs");
        let listed: Vec<&str> = GROUPS.iter().flat_map(|g| g.keys.iter().map(|(_, k)| *k)).collect();
        let is_listed = |key: &str| listed.iter().any(|k| k.split(" or ").chain(k.split(", ")).any(|part| part == key));
        let mut seen = 0;
        for (k, _) in menus.match_indices("\", \"") {
            let rest = &menus[k + 4..];
            let key = &rest[..rest.find('"').unwrap()];
            // Only what reads as a key: with a modifier, a function key or
            // a named key (the other pairs are texts and their tooltips).
            let function = key.len() > 1 && key.starts_with('F') && key[1..].chars().all(|c| c.is_ascii_digit());
            let modified = ["Ctrl+", "Shift+", "Alt+"].iter().any(|m| key.starts_with(m));
            if !(function || modified || ["Delete", "Esc", "Enter", "Backspace"].contains(&key)) {
                continue;
            }
            seen += 1;
            assert!(is_listed(key), "the menus' key {key:?} is not in the Keyboard shortcuts window");
        }
        for wrapped in menus.match_indices("browsers_own(\"") {
            let rest = &menus[wrapped.0 + "browsers_own(\"".len()..];
            let key = &rest[..rest.find('"').unwrap()];
            seen += 1;
            assert!(is_listed(key), "{key}");
        }
        assert!(seen >= 15, "the menus' keys were found ({seen})");
    }

    /// Every key a tooltip names in brackets ("Add matching (Shift+Enter)")
    /// is listed in the window too.
    #[test]
    fn every_key_a_tooltip_names_is_listed() {
        let listed: Vec<&str> = GROUPS.iter().flat_map(|g| g.keys.iter().map(|(_, k)| *k)).collect();
        // A listed key, alone or as one of several ("Ctrl+Y or Ctrl+Shift+Z"),
        // or where it works ("Shift+Enter in the condition").
        let is_listed = |key: &str| {
            listed.iter().any(|k| k.split(" or ").chain(k.split(", ")).any(|part| part == key || part.strip_prefix(key).is_some_and(|rest| rest.starts_with(" in "))))
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut seen = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for (k, _) in text.match_indices('(') {
                let Some(end) = text[k + 1..].find(')') else { continue };
                let key = &text[k + 1..k + 1 + end];
                let function = key.len() > 1 && key.starts_with('F') && key[1..].chars().all(|c| c.is_ascii_digit());
                let modified = ["Ctrl+", "Shift+", "Alt+"].iter().any(|m| key.starts_with(m)) && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '+');
                if !(function || modified || ["Delete", "Esc", "Enter"].contains(&key)) {
                    continue;
                }
                seen += 1;
                assert!(is_listed(key), "{} names {key:?}, which the Keyboard shortcuts window does not list", path.display());
            }
        }
        assert!(seen >= 30, "the tooltips' keys were found ({seen})");
    }

    /// The function keys the window lists that a browser acts on by itself
    /// (F1 its help, F6 the address bar, F3 and F5 find and reload, F7
    /// caret browsing) are claimed by the page, so they reach the app.
    #[test]
    fn the_page_claims_the_function_keys_browsers_take() {
        let page = include_str!("../web/fs.js");
        let browsers = ["F1", "F3", "F5", "F6", "F7"];
        let listed: Vec<&str> = GROUPS.iter().flat_map(|g| g.keys.iter().map(|(_, k)| *k)).flat_map(|k| k.split(", ").chain(k.split(" or "))).collect();
        let mut seen = 0;
        for key in browsers.iter().filter(|k| listed.contains(k)) {
            seen += 1;
            assert!(page.contains(&format!("event.key === \"{key}\"")), "web/fs.js leaves {key} to the browser");
        }
        assert!(seen >= 2, "F1 and F6 are listed ({seen})");
    }

    /// The filter matches actions and keys, case ignored.
    #[test]
    fn the_filter_matches_actions_and_keys() {
        let found = matching("ctrl+shift+e");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, vec![("Show or hide the project explorer", "Ctrl+Shift+E")]);
        assert!(matching("cancel").iter().any(|(g, _)| *g == "Fitting"));
        assert!(matching("no such key").is_empty());
        assert_eq!(matching("").len(), GROUPS.len());
    }
}
