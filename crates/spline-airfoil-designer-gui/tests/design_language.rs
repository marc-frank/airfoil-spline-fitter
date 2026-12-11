//! The rules of the Logbook design language (docs/design-language.md) that
//! the sources can be checked for. What only the running window shows is
//! checked by the GUI tests: every control 26 tall and every button named
//! (`every_control_is_control_height` in src/ui_tests.rs), the digits
//! tabular (`digits_are_tabular` in src/fonts.rs) and the settings grid
//! measured in B612 (`the_settings_grid_follows_b612` in src/theme.rs).

use std::fs;
use std::path::PathBuf;

/// Where a file's module of tests begins: a `#[cfg(test)]` at the start
/// of a line before `mod`. Other `#[cfg(test)]` items (a field, a helper,
/// `mod ui_tests;`) are part of the code and are checked with it.
const TEST_MODULE: &str = "\n#[cfg(test)]\nmod ";

/// Where the module of tests (a `mod` with its body) begins in `text`.
fn test_module(text: &str) -> Option<usize> {
    text.match_indices(TEST_MODULE).map(|(k, _)| k).find(|&k| {
        let line = &text[k + TEST_MODULE.len()..];
        line[..line.find('\n').unwrap_or(line.len())].trim_end().ends_with('{')
    })
}

/// The code of a source: all of it but its modules of tests, which must be
/// the last things in the file, so nothing after them escapes the checks.
fn code_of(name: &str, text: &str) -> String {
    let Some(k) = test_module(text) else { return text.to_string() };
    let mut rest = &text[k..];
    while let Some(m) = test_module(rest).filter(|&m| rest[..m].trim().is_empty()) {
        // A module ends at the first closing brace at the start of a line.
        let module = &rest[m + 1..];
        rest = &module[module.find("\n}").map_or(module.len(), |e| e + 2)..];
    }
    assert!(rest.trim().is_empty(), "{name}: code after its modules of tests is not checked");
    text[..k + 1].to_string()
}

/// Every GUI source file with its name, tests left out.
fn sources() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<(String, String)> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let code = code_of(&name, &fs::read_to_string(&p).unwrap().replace("\r\n", "\n"));
            (name, code)
        })
        .filter(|(name, _)| name != "ui_tests.rs")
        .collect();
    files.sort();
    files
}

/// The checks read the whole of each file but its tests: a `#[cfg(test)]`
/// inside the code (a field, a helper) does not end what they read.
#[test]
fn the_checks_read_all_the_code() {
    for (name, code) in sources() {
        let text = whole(&name).replace("\r\n", "\n");
        let tests = test_module(&text).map_or(0, |k| text.len() - k - 1);
        assert_eq!(code.len() + tests, text.len(), "{name}");
    }
    // plots.rs has a #[cfg(test)] field near its top, and is read past it.
    let plots = sources().into_iter().find(|(n, _)| n == "plots.rs").unwrap().1;
    assert!(plots.contains("pub fn show_plot(") && plots.contains("impl MainPlot"));
}

/// The whole text of one source file, its tests included.
fn whole(name: &str) -> String {
    fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src").join(name)).unwrap()
}

/// The string literals of a source (plain `"..."`, escapes kept).
fn literals(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = code.chars().peekable();
    let mut previous = ' ';
    while let Some(c) = chars.next() {
        if c == '"' && previous != '\'' && previous != '\\' {
            let mut s = String::new();
            let mut escaped = false;
            for d in chars.by_ref() {
                if escaped {
                    s.push(d);
                    escaped = false;
                } else if d == '\\' {
                    s.push(d);
                    escaped = true;
                } else if d == '"' {
                    break;
                } else {
                    s.push(d);
                }
            }
            out.push(s);
        }
        previous = c;
    }
    out
}

/// The body of `fn name` in `code`: from its signature to the next
/// top-level item.
fn body<'a>(code: &'a str, name: &str) -> &'a str {
    let start = code.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no fn {name}"));
    let rest = &code[start..];
    let end = rest.find("\n}\n").map_or(rest.len(), |k| k + 3);
    &rest[..end]
}

/// Colours come from the palette: no other module makes a colour.
#[test]
fn colours_come_from_the_theme() {
    let made = [
        "Color32::from_rgb",
        "Color32::from_rgba",
        "Color32::from_gray",
        "Color32::from_black_alpha",
        "Color32::from_white_alpha",
        "Color32::from_hex",
        "Color32::WHITE",
        "Color32::BLACK",
        "Color32::RED",
        "Color32::GRAY",
        "Color32::DARK_GRAY",
        "Color32::LIGHT_GRAY",
        "Color32::ORANGE",
        "Color32::YELLOW",
        "Color32::BLUE",
        "Color32::GREEN",
    ];
    for (name, code) in sources() {
        if name == "theme.rs" {
            continue;
        }
        for c in made {
            assert!(!code.contains(c), "{name} makes its own colour with {c}");
        }
        for lit in literals(&code) {
            let hex = lit.starts_with('#') && matches!(lit.len(), 4 | 7 | 9) && lit[1..].chars().all(|c| c.is_ascii_hexdigit());
            assert!(!hex, "{name} writes the colour {lit}");
        }
    }
}

/// Colour is information: sky and earth mean the two sides, so only the
/// plots and the junction chain (a diagram of the sections) draw in them.
#[test]
fn sky_and_earth_only_on_plots() {
    for (name, code) in sources() {
        // The junction chain is a diagram of the curve's sections, drawn
        // in their sides' colours as the plots draw them; the trace is a
        // plot of the outline unrolled.
        if ["theme.rs", "plots.rs", "chain.rs", "trace.rs"].contains(&name.as_str()) {
            continue;
        }
        // A palette's sky or earth, whatever the palette is called.
        for token in [".sky", ".earth", ".section(", ".tooth("] {
            assert!(!code.contains(token), "{name} draws in {token}");
        }
    }
}

/// One family, B612: no text is set in a monospace face. Numbers line up
/// because B612's digits are tabular.
#[test]
fn no_monospace_family() {
    for (name, code) in sources() {
        if ["theme.rs", "fonts.rs"].contains(&name.as_str()) {
            continue;
        }
        for bad in ["FontFamily::Monospace", "FontId::monospace", ".monospace()", "TextStyle::Monospace", ".code("] {
            assert!(!code.contains(bad), "{name} sets text in a monospace face with {bad}");
        }
    }
    assert!(whole("fonts.rs").contains("fn digits_are_tabular()"), "the digit test is in fonts.rs");
    assert!(whole("theme.rs").contains("fn the_settings_grid_follows_b612()"), "the grid test is in theme.rs");
}

/// Labels: sentence case, spelled out, no trailing colons, no emoji and no
/// bullets. Captions are not set in capitals: only a character is ever
/// made upper case (an access key, the first letter of a sentence).
#[test]
fn labels_follow_the_copy_rules() {
    let abbreviations = [" pts", "Ctrl pts", " num ", " cfg", " opt "];
    for (name, code) in sources() {
        for lit in literals(&code) {
            if lit.contains('{') || lit.len() < 2 || lit.starts_with('/') || lit.contains("://") {
                continue;
            }
            let label = lit.trim_end_matches("\\n");
            let looks_like_text = label.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && label.contains(char::is_whitespace);
            if looks_like_text {
                assert!(!label.ends_with(':'), "{name}: label with a trailing colon: {lit:?}");
                for a in abbreviations {
                    assert!(!label.contains(a), "{name}: abbreviation in {lit:?}");
                }
                // Sentence case: a label of several words is not all capitals.
                let letters: Vec<char> = label.chars().filter(|c| c.is_alphabetic()).collect();
                assert!(letters.len() < 4 || letters.iter().any(|c| c.is_lowercase()), "{name}: a label in capitals: {lit:?}");
            }
            assert!(!lit.chars().any(|c| matches!(c as u32, 0x1F300..=0x1FAFF | 0x2600..=0x27BF)), "{name}: emoji in {lit:?}");
            assert!(!lit.contains('·') && !lit.contains('•'), "{name}: bullet or middle dot in {lit:?}");
        }
        for (k, _) in code.match_indices(".to_uppercase()") {
            let before = &code[code[..k].rfind(|c: char| !(c.is_alphanumeric() || c == '_')).map_or(0, |i| i + 1)..k];
            assert!(before == "c" || before == "first", "{name}: text set in capitals ({before}.to_uppercase())");
        }
    }
}

/// One control height: heights of controls come from the token, never a
/// number.
#[test]
fn every_control_height_is_the_token() {
    for (name, code) in sources() {
        for bad in ["min_size(egui::vec2(0.0, 2", "interact_size.y = 2", "interact_size = egui::vec2("] {
            assert!(!code.contains(bad), "{name} sets a control height by number");
        }
        for (k, _) in code.match_indices("add_sized([") {
            let size = &code[k + "add_sized([".len()..];
            let height = size[..size.find(']').unwrap()].rsplit(',').next().unwrap().trim();
            assert!(!height.starts_with(|c: char| c.is_ascii_digit()), "{name} sizes a control {height} tall");
        }
    }
}

/// The line grammar: every pattern is drawn by `theme::Line`, and the
/// patterned lines (construction, reference, limit, level, provisional)
/// are drawn only on plots.
#[test]
fn dashes_follow_the_line_grammar() {
    for (name, code) in sources() {
        if name != "theme.rs" {
            assert!(!code.contains("dashed_line"), "{name} draws its own dashes");
        }
        if !["theme.rs", "plots.rs", "trace.rs", "dialogs.rs"].contains(&name.as_str()) {
            for pattern in ["Line::Dotted", "Line::Dashed", "Line::LongDashed", "Line::Chain", "Line::Phantom"] {
                assert!(!code.contains(pattern), "{name} draws a {pattern} line off a plot");
            }
        }
    }
}

/// Radii say what a surface is: only the theme names them.
#[test]
fn radii_come_from_the_tokens() {
    for (name, code) in sources() {
        if name == "theme.rs" {
            continue;
        }
        for (k, _) in code.match_indices("CornerRadius::same(") {
            let arg = &code[k + "CornerRadius::same(".len()..];
            assert!(!arg.starts_with(|c: char| c.is_ascii_digit()), "{name} writes a radius by number");
        }
    }
}

/// The settings grid is computed from the sidebar's labels and choices,
/// and every row of the settings column takes its parts from it: the
/// sidebar lays its rows out only through `Form::row`, which checks that
/// the label is among those the grid is measured from and places the row
/// by `SettingsGrid::row`, and its choices only through `choice`. Only
/// sweep toggles stand in a row's trailing slot. The window tests check
/// the edges themselves: every settings control ends on one right edge,
/// and Fit spline is the last control, under Live preview.
#[test]
fn the_settings_grid_measures_the_sidebar() {
    let sidebar = sources().into_iter().find(|(n, _)| n == "sidebar.rs").unwrap().1;
    // `choice` draws with `segmented_why` (a choice that says why it is
    // not available); nothing else draws one.
    assert_eq!(sidebar.matches("segmented(").count() + sidebar.matches("segmented_why(").count(), 1, "sidebar.rs draws a choice outside `choice`");
    for gone in ["form_row(", "check_row(", "add_sized(", "ui.horizontal("] {
        assert!(!sidebar.contains(gone), "sidebar.rs lays a row out by hand with {gone}");
    }
    assert!(sidebar.contains("fn row(") && sidebar.contains("SETTINGS_LABELS.contains(&label)") && sidebar.contains("self.grid.row("));
    assert!(sidebar.contains("fn choice<") && sidebar.contains("SETTINGS_CHOICES.iter().any("));
    // What stands in a row's slot: sweep toggles (the top rows also hold
    // the button that hides the column and Open).
    for (k, _) in sidebar.match_indices("place(ui, row.slot,") {
        let call = &sidebar[k..];
        let call = &call[..call.find("});").or_else(|| call.find(".clicked()")).unwrap()];
        assert!(["sweep_toggle(", "Glyph::ChevronLeft", "Glyph::Open"].iter().any(|f| call.contains(f)), "sidebar.rs puts more than a sweep icon in a slot: {call}");
    }
    let tests = whole("ui_tests.rs");
    for test in ["fn every_settings_control_ends_on_one_right_edge()", "fn fit_spline_is_the_last_control_under_live_preview()"] {
        assert!(tests.contains(test), "the window test {test} is in ui_tests.rs");
    }
}

/// The focus is shown as a field shows it: the control's own border, 1
/// point, on its edge and inside it, never a ring that reaches over its
/// content or beside it. No focus ring is left, and the one border every
/// control without one of its own takes is the field's: the edge grey,
/// thin, inside, neither moved in nor out.
#[test]
fn the_focus_is_shown_as_a_fields() {
    let widgets = sources().into_iter().find(|(n, _)| n == "widgets.rs").unwrap().1;
    for (name, code) in sources() {
        for gone in ["focus_ring", "choice_ring", "FOCUS_GAP"] {
            assert!(!code.contains(gone), "{name}: {gone} draws a ring; the focus is the control's border, as a field's");
        }
        for (k, _) in code.match_indices("focus_border(") {
            let call = &code[k..];
            let call = &call[..call.find(')').map_or(call.len(), |e| e + 1)];
            assert!(!call.contains(".shrink") && !call.contains(".expand"), "{name}: {call} moves the border off the control's edge");
        }
    }
    let border = body(&widgets, "focus_border");
    assert!(border.contains("p.edge") && border.contains("Line::Thin") && border.contains("StrokeKind::Inside"), "{border}");
    assert!(!border.contains("expand(") && !border.contains("shrink("), "{border}");
    // The field's own: the edge grey all round with the keys.
    assert!(body(&widgets, "field_frame").contains("if hovered || focused { p.edge }"));
}

/// Every icon button has a tooltip and a name a screen reader can say.
#[test]
fn icon_buttons_are_named() {
    let widgets = sources().into_iter().find(|(n, _)| n == "widgets.rs").unwrap().1;
    for f in ["icon_button", "flat_icon_button", "named_icon_button", "copy_button", "round_icon_button"] {
        let b = body(&widgets, f);
        assert!(b.contains("tooltip: &str"), "{f} takes a tooltip");
        assert!(b.contains("on_hover_text"), "{f} shows its tooltip");
        assert!(b.contains("widget_info") || b.contains("Button::"), "{f} is named for a screen reader");
    }
    for (name, code) in sources() {
        for f in ["widgets::icon_button(", "widgets::flat_icon_button(", "widgets::named_icon_button(", "widgets::copy_button(", "widgets::round_icon_button("] {
            for (k, _) in code.match_indices(f) {
                let call = &code[k..];
                let call = &call[..call.find(");").or_else(|| call.find(")\n")).unwrap_or(call.len())];
                assert!(!call.contains("\"\""), "{name}: {f} with an empty tooltip");
            }
        }
    }
}
