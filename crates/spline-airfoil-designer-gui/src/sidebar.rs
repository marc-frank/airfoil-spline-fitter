//! The settings column (Logbook, section 7.1): its top row with the state
//! line, the Airfoil block, the sections Goal, Curve and Solver on one
//! grid, and the Fit area pinned under them, whose last control is Fit
//! spline.
//!
//! Every row takes its parts from [`SettingsGrid::row`]: a label column, a
//! control column and a trailing slot. Every control fills the control
//! column, so all of them start and end on the same two edges, and only
//! sweep icons stand in the slot.

use eframe::egui::{self, Align, FontId, Layout, Rect, RichText, Sense, Ui, UiBuilder, Vec2};
use spline_airfoil_designer::analysis::ToleranceSource;
use spline_airfoil_designer::bspline_varpro::KnotPlacement;
use spline_airfoil_designer::formatting::{format_count, number};
use spline_airfoil_designer::geometry::{corners, cut_into_sections, leading_edge, side_of_place, split_into_sections, ChordFrame, Corner, Place, Side, Split};
use spline_airfoil_designer::models::{OptimizationConfig, OptimizerType, Parameterization, SplineConfig, ToleranceMetric};
use spline_airfoil_designer::Vec2 as Point;

use crate::app::App;
use crate::chain::{self, Junction};
use crate::explorer::Row;
use crate::fitting::Progress;
use crate::job::LiveMode;
use crate::settings::{FloatSweep, IntSweep, Settings};
use crate::theme::{size, typeface, Glyph, GridRow, Palette, SettingsGrid, FIT_AREA_CHOICE, SETTINGS_CHOICES, SETTINGS_LABELS};
use crate::widgets::{self, Field, IntOptions};

/// The tooltip of the Airfoil block's Open button: it opens either kind of
/// file the app opens.
const OPEN_TIP: &str = "Open an airfoil coordinate file or a project (Ctrl+O)";

/// The trailing slot of the settings grid: a gap and one icon button.
const SLOT: f32 = size::CONTROL_GAP + size::CONTROL_HEIGHT;

/// Below a section's last row, before the rule under it.
const SECTION_END: f32 = 10.0;

/// Below the Airfoil block's text, before the rule under it.
const BLOCK_END: f32 = 12.0;

/// How long a section takes to open or close.
const SECTION_MOTION: f32 = 0.12;

/// Where Goal's rows point to while Direct LSQ is chosen.
const NEEDS_VARPRO: &str = "A tolerance search needs VarPro LM (Solver)";

/// Why Target and the tolerance are not available with a fixed count.
const ONLY_SEARCHES: &str = "Only a tolerance search has a target and a tolerance: choose Tolerance (Goal)";

/// A field of the settings that differs from the shown run's: the row it
/// ticks, its name in the state line and the value the run used.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub key: &'static str,
    pub name: String,
    pub used: String,
}

/// What the state line says, and the ticks of the rows that differ.
#[derive(Debug, Clone, Default)]
struct State {
    line: String,
    /// (key, tooltip) of every row that differs.
    ticks: Vec<(&'static str, String)>,
    /// The row selected in the log is the run compared, and its settings
    /// are these: Load settings has nothing to load.
    loaded: bool,
}

/// The rows of a column as they are drawn: the palette, the grid, the
/// ticks of the fields that differ and the rows so far.
struct Form {
    p: Palette,
    grid: SettingsGrid,
    /// The column's inset each side of its rows (none where a frame's
    /// margin holds it).
    inset: f32,
    ticks: Vec<(&'static str, String)>,
    /// The rules' adjustments of the latest edit, by row key: a note under
    /// the row.
    adjusted: Vec<(&'static str, String)>,
    rows: Vec<(String, GridRow)>,
}

impl Form {
    /// A row `height` tall across `ui`: its label in the label column, in
    /// the disabled grey unless `enabled`, saying `tip` on hover; the tick
    /// of `key` where the shown run differs. Its label is one of those the
    /// settings grid is measured from, so a new or longer label widens the
    /// grid.
    fn row(&mut self, ui: &mut Ui, label: &str, key: &str, enabled: bool, tip: &str, height: f32) -> GridRow {
        debug_assert!(label.is_empty() || SETTINGS_LABELS.contains(&label), "{label:?} is not in theme::SETTINGS_LABELS");
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let row = self.grid.row(rect.shrink2(Vec2::new(self.inset, 0.0)));
        // The label stands beside the control's first line.
        let band = row.label.with_max_y(row.label.top() + size::CONTROL_HEIGHT);
        let p = &self.p;
        if !label.is_empty() {
            let color = if enabled && ui.is_enabled() { p.ink } else { p.disabled };
            ui.painter().text(band.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(typeface::BASE), color);
            if !tip.is_empty() {
                ui.interact(band, ui.make_persistent_id(("label", label)), Sense::hover()).on_hover_text(tip).on_disabled_hover_text(tip);
            }
        }
        if let Some((_, used)) = self.ticks.iter().find(|(k, _)| *k == key) {
            let [w, h] = size::DIFF_TICK;
            let gap = Rect::from_x_y_ranges(band.right()..=band.right() + size::LABEL_GAP, band.y_range());
            ui.painter().rect_filled(Rect::from_center_size(gap.center(), Vec2::new(w, h)), 0.0, p.ink);
            ui.interact(gap, ui.make_persistent_id(("tick", key)), Sense::hover()).on_hover_text(used).on_disabled_hover_text(used);
        }
        self.rows.push((label.to_string(), row));
        row
    }

    /// The rules' note under the row of `key`, where its latest edit
    /// adjusted it.
    fn adjustment(&mut self, ui: &mut Ui, key: &str) {
        if let Some((_, note)) = self.adjusted.iter().find(|(k, _)| *k == key).cloned() {
            self.note(ui, &note, true);
        }
    }

    /// A note under a row: Micro, from the control column's left edge,
    /// wrapped at its right edge, never cut short; pencil, or the disabled
    /// grey where its row is not available.
    fn note(&mut self, ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
        let width = ui.available_width() - 2.0 * self.inset;
        let control = self.grid.control_width(width);
        let color = if enabled && ui.is_enabled() { self.p.pencil } else { self.p.disabled };
        let galley = ui.painter().layout(text.to_string(), FontId::proportional(typeface::MICRO), color, control);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y), Sense::hover());
        let at = egui::pos2(rect.left() + self.inset + self.grid.label + size::LABEL_GAP, rect.top());
        ui.put(Rect::from_min_size(at, galley.size()), egui::Label::new(galley).selectable(false))
    }
}

/// Runs `add` in `rect` (a part of a row), left to right with no spacing,
/// centred on the row.
fn place<R>(ui: &mut Ui, rect: Rect, salt: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    child.spacing_mut().item_spacing.x = 0.0;
    add(&mut child)
}

/// A segmented choice of the settings column across `width`; not
/// available, it says `why_not` over every cell. Its choices are among
/// those the grid is measured from, so a wider one widens the column (or
/// the Fit area's Live preview, which the grid's test checks fits it).
fn choice<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str, &str)], width: f32, why_not: &str) -> bool {
    let same = |c: &[&str]| c.len() == items.len() && c.iter().zip(items).all(|(a, (_, b, _))| a == b);
    debug_assert!(
        SETTINGS_CHOICES.iter().any(|c| same(c)) || same(&FIT_AREA_CHOICE),
        "{:?} is in neither theme::SETTINGS_CHOICES nor theme::FIT_AREA_CHOICE",
        items.iter().map(|i| i.1).collect::<Vec<_>>()
    );
    widgets::segmented_why(ui, p, value, items, width, why_not)
}

/// The "to" of a sweep pair, in pencil, centred in its gap.
fn sweep_to(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size::SWEEP_TO, size::CONTROL_HEIGHT), Sense::hover());
    let color = if ui.is_enabled() { p.pencil } else { p.disabled };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "to", FontId::proportional(typeface::BASE), color);
}

/// The widths of a sweep pair's ends across `width`: the first end and the
/// last share what the "to" leaves.
fn pair_widths(width: f32) -> (f32, f32) {
    let first = ((width - size::SWEEP_TO) / 2.0).floor();
    (first, width - size::SWEEP_TO - first)
}

/// An integer setting across the control column: one field, or while
/// swept "[start] to [end]".
fn int_sweep(ui: &mut Ui, p: &Palette, id: &str, sweep: &mut IntSweep, width: f32, tooltip: &str) {
    let v = &mut sweep.value;
    if !sweep.active {
        widgets::int_field(ui, p, (id, "value"), &mut v.value, (v.min, v.max), Field::new(width, tooltip), IntOptions::default());
        return;
    }
    let (first, last) = pair_widths(width);
    widgets::int_field(ui, p, (id, "value"), &mut v.value, (v.min, v.max), Field::new(first, tooltip), IntOptions::default());
    sweep_to(ui, p);
    let e = &mut sweep.end;
    widgets::int_field(ui, p, (id, "end"), &mut e.value, (e.min, e.max), Field::new(last, "The last value of the sweep"), IntOptions::default());
}

/// The smoothing weight across the control column: one field, or while
/// swept "[start] to [end]". One step up from 0 is the sweep's single
/// step, the default weight.
fn float_sweep(ui: &mut Ui, p: &Palette, sweep: &mut FloatSweep, width: f32, tooltip: &str) {
    let step = sweep.single_step;
    if !sweep.active {
        widgets::scientific_field(ui, p, "smoothing", &mut sweep.value, (0.0, f64::INFINITY), step, Field::new(width, tooltip));
        return;
    }
    let (first, last) = pair_widths(width);
    widgets::scientific_field(ui, p, "smoothing", &mut sweep.value, (0.0, f64::INFINITY), step, Field::new(first, tooltip));
    sweep_to(ui, p);
    widgets::scientific_field(ui, p, "smoothing_end", &mut sweep.end, (0.0, f64::INFINITY), step, Field::new(last, "The last value of the sweep"));
}

/// What a junction's continuity asks of the curve there.
pub(crate) fn continuity_tip(order: usize, geometric: bool) -> String {
    let order = order.min(3);
    if order == 0 {
        return format!("{}0: the sections meet, with a corner allowed", if geometric { 'G' } else { 'C' });
    }
    let what = ["", "the tangent direction", "the curvature", "the rate of curvature"][order];
    if geometric {
        format!("G{order}: {what} matches across the junction (what CAD calls G{order})")
    } else {
        let derivatives = ["", "first derivative", "first two derivatives", "first three derivatives"][order];
        format!("C{order}: the {derivatives} match across the junction as those of one curve over the data parameter, stricter than G{order}, and needing more control points")
    }
}

/// Where the junctions of `sections` sections sit on a corner of the
/// outline, as the points show them: the note under the Corners checkbox,
/// and what it says on hover. Empty without any corner. Read from the
/// points alone (rounded to `precision` decimals), no fit.
fn corners_found(coords: &[Point], precision: i32, sections: usize) -> (String, String) {
    let found = corners(coords, Some(precision));
    let junctions = split_into_sections(coords, sections).map(|s| s.1).unwrap_or_default();
    let le = leading_edge(coords).unwrap_or(Place::Point(0));
    // At x/c, along the chord.
    let frame = ChordFrame::of(coords);
    let places = |corners: &[&Corner]| {
        let mut places: Vec<String> = vec![];
        for c in corners {
            let place = if Place::Point(c.index) == le { "the leading edge".to_string() } else { format!("x {}", number(frame.along(coords[c.index]), ".3f")) };
            if !places.contains(&place) {
                places.push(place);
            }
        }
        match places.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => places.concat(),
        }
    };
    let (clear, sparse): (Vec<&Corner>, Vec<&Corner>) = found.iter().partition(|c| !c.sparse);
    let joined: Vec<&Corner> = clear.iter().copied().filter(|c| junctions.contains(&Place::Point(c.index))).collect();
    if !joined.is_empty() {
        return (format!("At {}", places(&joined)), "A junction sits on a point where the points bend sharply, far more than beside it.".into());
    }
    if sparse.iter().any(|c| junctions.contains(&Place::Point(c.index))) {
        return (
            "Unclear, sparse points".into(),
            "The points bend sharply at a junction, but they are more than 1 % of
the chord apart there, and the sides do not meet at the point: too
few to tell a corner from a tight bend. Not joined with G0."
                .into(),
        );
    }
    if clear.is_empty() {
        return (String::new(), String::new());
    }
    (
        "No junction on a corner".into(),
        format!("The points have a corner at {}, where the Sections setting places
no junction: it is fitted like the rest of its side.", places(&clear)),
    )
}

/// For each junction of `sections` sections, whether it sits on a clear
/// corner of `coords`: the junctions a fit with Corners checked joins with
/// G0 (the cut the fit makes, [`cut_into_sections`], of points rounded to
/// `precision` decimals).
fn corner_junctions(coords: &[Point], precision: i32, sections: usize) -> Vec<bool> {
    cut_into_sections(coords, Split::at_corners(sections, 0), Some(precision)).map(|(_, _, seams)| seams.iter().map(|s| s.corner).collect()).unwrap_or_default()
}

/// Where each junction of `sections` sections sits on `coords`: "the
/// nose", "x 0.400, upper side" (x/c, along the chord).
fn junction_places(coords: &[Point], sections: usize) -> Vec<String> {
    let junctions = split_into_sections(coords, sections).map(|s| s.1).unwrap_or_default();
    let frame = ChordFrame::of(coords);
    junctions
        .iter()
        .map(|at| match side_of_place(coords, at) {
            Side::Nose => "the nose".to_string(),
            Side::Upper => format!("x {}, upper side", number(frame.along(at.point(coords)), ".3f")),
            Side::Lower => format!("x {}, lower side", number(frame.along(at.point(coords)), ".3f")),
        })
        .collect()
}

/// The fields of `now` that differ from `then` (the settings of the run
/// compared, applied to a copy of `now`), in the column's order: only those
/// `now` shows as used, as the log compares runs for "same settings". A
/// field that sweeps differs whatever its start: the next fit is a sweep,
/// and a range is not the run's one value.
pub fn differences(now: &Settings, then: &Settings) -> Vec<Difference> {
    let mut found = Vec::new();
    let mut add = |key: &'static str, name: &str, differs: bool, used: String| {
        if differs {
            found.push(Difference { key, name: name.to_string(), used });
        }
    };
    let g = |v: f64| number(v, ".3g");
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs());
    let varpro = now.varpro() && then.varpro();
    add("goal", "goal", now.varpro() && now.tolerance_goal != then.tolerance_goal, if then.tolerance_goal { "Tolerance" } else { "Fixed count" }.into());
    let searching = now.tolerance_mode() && then.tolerance_mode();
    add("target", "target", searching && now.tolerance_metric != then.tolerance_metric, then.tolerance_metric.name().into());
    let tolerance = now.tolerance_metric.name().to_lowercase();
    add("tolerance", &tolerance, searching && !close(now.tolerance, then.tolerance), g(then.tolerance));
    let (degree, then_degree) = (now.degree.value.value, then.degree.value.value);
    add("degree", "degree", now.degree.active || degree != then_degree, then_degree.to_string());
    let count = if now.tolerance_mode() { "start count" } else { "control points" };
    let then_count = then.control_points.value.value;
    add("count", count, now.control_points.active || now.control_points.value.value != then_count, then_count.to_string());
    add("bezier", "Bézier", now.bezier != then.bezier, if then.bezier { "single spans" } else { "several spans" }.into());
    let then_sections = then.sections.value.value;
    add("sections", "sections", now.sections.active || now.sections.value.value != then_sections, then_sections.to_string());
    add("continuity", "continuity", now.has_junctions() && now.continuity_spec() != then.continuity_spec(), then.continuity_spec());
    let overrides = |s: &Settings| s.junction_overrides().contains(&true);
    let junctions_differ = now.junction_specs() != then.junction_specs() && (overrides(now) || overrides(then));
    add("per_junction", "per junction", now.varpro() && now.has_junctions() && junctions_differ, then.junction_specs().join(", "));
    add("corners", "corners", now.corners != then.corners, if then.corners { "G0 at corners" } else { "no G0 at corners" }.into());
    add("optimizer", "optimizer", now.optimizer != then.optimizer, then.optimizer.display_name().into());
    add("knots", "knots", varpro && now.knot_placement != then.knot_placement, placement_name(then.knot_placement).into());
    let lsq = !now.varpro() && !then.varpro();
    add("parameterization", "parameterization", lsq && now.parameterization != then.parameterization, parameterization_name(then.parameterization).into());
    let free = |s: &Settings| s.view(false).free_knots;
    add("knot_gap", "knot spacing", free(now) && free(then) && !close(now.knot_gap, then.knot_gap), number(then.knot_gap, ".3f"));
    add("smoothing", "smoothing", varpro && (now.smoothing.active || !close(now.smoothing.value, then.smoothing.value)), g(then.smoothing.value));
    add(
        "junctions",
        "junctions",
        now.has_junctions() && now.optimize_junctions != then.optimize_junctions,
        if then.optimize_junctions { "optimized positions" } else { "fixed positions" }.into(),
    );
    found
}

/// A step of the settings in words, as Edit > Undo and Redo name it:
/// "control points 25 to 30" for one field, "degree and control points"
/// for two or three, "4 settings" for more; empty when nothing a fit uses
/// changed.
pub fn step_words(from: &Settings, to: &Settings) -> String {
    // The fields as values, without their sweeps: `differences` names a
    // field that sweeps whatever changed (it compares a next fit with a
    // run), where a step names only what it changed. A sweep turned on or
    // off, or its range changed, is a change of its field.
    let values = |s: &Settings| {
        let mut s = s.clone();
        s.stop_sweeps();
        s
    };
    let (plain_from, plain_to) = (values(from), values(to));
    let before = differences(&plain_to, &plain_from);
    let after = differences(&plain_from, &plain_to);
    let mut keys: Vec<&'static str> = after.iter().map(|d| d.key).collect();
    for d in &before {
        if !keys.contains(&d.key) {
            keys.push(d.key);
        }
    }
    let int_sweep = |a: &crate::settings::IntSweep, b: &crate::settings::IntSweep| a.active != b.active || (a.active && a.end.value != b.end.value);
    let float_sweep = |a: &crate::settings::FloatSweep, b: &crate::settings::FloatSweep| a.active != b.active || (a.active && (a.end != b.end || a.step != b.step));
    let swept = [
        ("degree", int_sweep(&from.degree, &to.degree)),
        ("count", int_sweep(&from.control_points, &to.control_points)),
        ("sections", int_sweep(&from.sections, &to.sections)),
        ("smoothing", float_sweep(&from.smoothing, &to.smoothing)),
    ];
    for (key, changed) in swept {
        if changed && !keys.contains(&key) {
            keys.push(key);
        }
    }
    // The names as the settings with their sweeps say them.
    let named = [differences(from, to), differences(to, from)].concat();
    let of = |list: &[Difference], key| list.iter().find(|d| d.key == key).cloned();
    let name = |key| of(&after, key).or_else(|| of(&before, key)).or_else(|| of(&named, key)).map(|d| d.name);
    match keys[..] {
        [] => String::new(),
        [key] => match (of(&before, key), of(&after, key)) {
            (Some(a), Some(b)) if a.used != b.used => format!("{} {} to {}", b.name, a.used, b.used),
            _ => name(key).unwrap_or_default(),
        },
        _ if keys.len() <= 3 => {
            let names: Vec<String> = keys.iter().filter_map(|&k| name(k)).collect();
            match &names[..] {
                [a, b] => format!("{a} and {b}"),
                [a, b, c] => format!("{a}, {b} and {c}"),
                _ => names.join(", "),
            }
        }
        _ => format!("{} settings", keys.len()),
    }
}

/// "Same as run 9", "Differs from run 9 in degree and smoothing": up to
/// three fields, then how many more.
fn state_sentence(reference: &str, names: &[String]) -> String {
    let list = match names {
        [] => return format!("Same as {reference}"),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, c, rest @ ..] => format!("{a}, {b}, {c} and {} more", rest.len()),
    };
    format!("Differs from {reference} in {list}")
}

fn placement_name(placement: KnotPlacement) -> &'static str {
    match placement {
        KnotPlacement::Uniform => "Uniform",
        KnotPlacement::Free => "Free",
    }
}

fn parameterization_name(parameterization: Parameterization) -> &'static str {
    match parameterization {
        Parameterization::Centripetal => "Centripetal",
        Parameterization::ArcLength => "Arc length",
    }
}

/// "1st", "2nd", "23rd", "11th".
fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// A value of an integer setting as its closed section names it: "5", or
/// "5 to 7" while swept.
fn range_of(w: &IntSweep) -> String {
    if w.active {
        format!("{} to {}", w.value.value, w.end.value)
    } else {
        w.value.value.to_string()
    }
}

/// What a fit of `c` and `o` fits: "2 × 25 control points, degree 5, G3";
/// with the `counts` each section gets where they are known, as the
/// readout writes them ("25, 12" where a section at a corner takes fewer).
pub(crate) fn fit_words(c: &SplineConfig, o: &OptimizationConfig, counts: Option<&[usize]>) -> String {
    let sections = c.num_sections.max(1);
    let count = count_text(counts.unwrap_or(&vec![c.num_control_points; sections]));
    let letter = if o.optimizer == OptimizerType::VarPro && c.geometric_continuity { 'G' } else { 'C' };
    let joined = if sections > 1 { format!(", {letter}{}", c.continuity.order()) } else { String::new() };
    format!("{count} control points, degree {}{joined}", c.degree)
}

/// What a closed section's head says: its values in full, and in short
/// for a column too narrow for them (the head shows the full ones where
/// they fit, and on hover always).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HeadValues {
    pub full: String,
    pub short: String,
}

/// What Goal's closed head says.
fn goal_values(s: &Settings) -> HeadValues {
    if s.tolerance_mode() {
        let tolerance = format!("Tolerance {}", number(s.tolerance, ".3g"));
        HeadValues { full: format!("{tolerance}, {}", s.tolerance_metric.name().to_lowercase()), short: tolerance }
    } else {
        HeadValues { full: "Fixed count".into(), short: "Fixed count".into() }
    }
}

/// What Curve's closed head says: in short the count as "2 × 25", as the
/// plan line and the log write it.
fn curve_values(s: &Settings) -> HeadValues {
    let from = if s.tolerance_mode() { "from " } else { "" };
    let count = range_of(&s.control_points);
    let sections = if s.sections.active || s.sections.value.value != 1 { format!("{} sections", range_of(&s.sections)) } else { "1 section".into() };
    let together = if s.sections.active || s.sections.value.value != 1 { format!("{} × {count}", range_of(&s.sections)) } else { count.clone() };
    let degree = format!("Degree {}", range_of(&s.degree));
    let mut full = vec![degree.clone(), format!("{from}{count} control points"), sections];
    let mut short = vec![degree, format!("{from}{together}")];
    if s.has_junctions() || s.sections.active {
        full.push(s.continuity_spec());
        short.push(s.continuity_spec());
    }
    if s.bezier {
        full.push("Bézier".into());
        short.push("Bézier".into());
    }
    HeadValues { full: full.join(", "), short: short.join(", ") }
}

/// What Solver's closed head says: in short the knots without the word.
fn solver_values(s: &Settings) -> HeadValues {
    if s.varpro() {
        let smoothing = if s.smoothing.active { format!("{} to {}", number(s.smoothing.value, ".3g"), number(s.smoothing.end, ".3g")) } else { number(s.smoothing.value, ".3g") };
        let knots = placement_name(s.knot_placement).to_lowercase();
        HeadValues { full: format!("VarPro LM, {knots} knots, smoothing {smoothing}"), short: format!("VarPro LM, {knots}, smoothing {smoothing}") }
    } else {
        let full = format!("Direct LSQ, {}", parameterization_name(s.parameterization).to_lowercase());
        HeadValues { full: full.clone(), short: full }
    }
}

impl App {
    /// The settings column: its top row and state line, the settings of
    /// the next fit (they scroll), and the Fit area pinned under them,
    /// whose last control is Fit spline.
    pub fn sidebar(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let frame = egui::Frame::new().fill(p.frame);
        let grid = SettingsGrid::of(ui.ctx());
        // Room for the settings grid as B612 lays it out: its least width,
        // which is also its default.
        let least = grid.sidebar_min();
        let mut panel = egui::Panel::left("sidebar")
            .resizable(true)
            .default_size((self.store.float("panels/sidebar_width", f64::from(least)) as f32).clamp(least, size::SIDEBAR_MAX_WIDTH))
            .min_size(least)
            .max_size(size::SIDEBAR_MAX_WIDTH)
            .frame(frame);
        if std::mem::take(&mut self.reset_sidebar) {
            panel = panel.exact_size(least);
        }
        let state = self.state();
        let mut rows = Vec::new();
        let shown = panel.show(ui, |ui| {
            // The top row, the state line under it, and their rule.
            let head = size::BAR_HEIGHT + size::CONTROL_GAP + size::STATE_LINES as f32 * typeface::MICRO_LINE + 2.0;
            let head = egui::Panel::top("settings_head")
                .exact_size(head)
                .frame(egui::Frame::new().fill(p.frame).inner_margin(egui::Margin::symmetric(size::INSET as i8, 0)))
                .show(ui, |ui| self.settings_head(ui, &state));
            let r = head.response.rect;
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
            let margin = egui::Margin { left: 12, right: 12, top: 9, bottom: 8 };
            let area = egui::Panel::bottom("fit_area").frame(egui::Frame::new().fill(p.frame).inner_margin(margin)).show(ui, |ui| {
                self.fit_area(ui, &mut rows);
                ui.min_rect().height()
            });
            // The area takes the height of its content (a plan line grown
            // to two lines, a job's three) on the frame it changes, not on
            // the next: that frame is laid out again.
            let content = egui::Id::unique("fit_area_content");
            let last = ui.ctx().data(|d| d.get_temp::<f32>(content));
            if last.is_some_and(|h| (h - area.inner).abs() > 0.5) {
                ui.ctx().request_discard("the Fit area's height changed");
            }
            ui.ctx().data_mut(|d| d.insert_temp(content, area.inner));
            let top = area.response.rect;
            ui.painter().hline(top.x_range(), top.top(), egui::Stroke::new(1.0, p.rule));
            // The form's scroll bar floats in the column's right inset, at
            // the place a solid one takes, so the form keeps its width
            // whether it scrolls or not: its controls end on the Fit
            // area's right edge either way.
            ui.spacing_mut().scroll = egui::style::ScrollStyle {
                floating: true,
                floating_width: ui.spacing().scroll.bar_width,
                floating_allocated_width: 0.0,
                dormant_background_opacity: 1.0,
                active_background_opacity: 1.0,
                interact_background_opacity: 1.0,
                dormant_handle_opacity: 1.0,
                active_handle_opacity: 1.0,
                interact_handle_opacity: 1.0,
                ..ui.spacing().scroll
            };
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                // Blocks, sections and their rules follow without gaps.
                ui.spacing_mut().item_spacing.y = 0.0;
                let ticks = if self.fitting() { Vec::new() } else { state.ticks.clone() };
                let mut form = Form { p: p.clone(), grid, inset: size::INSET, ticks, adjusted: self.adjusted.clone(), rows: Vec::new() };
                self.airfoil_block(ui, &form);
                widgets::rule(ui, &p);
                self.settings_section(ui, &mut form, "Goal", goal_values(&self.settings), Self::goal_rows);
                widgets::rule(ui, &p);
                self.settings_section(ui, &mut form, "Curve", curve_values(&self.settings), Self::curve_rows);
                widgets::rule(ui, &p);
                self.settings_section(ui, &mut form, "Solver", solver_values(&self.settings), Self::solver_rows);
                rows.extend(form.rows);
                widgets::keys_into_view(ui);
            });
        });
        self.settings_rows = rows;
        let rect = shown.response.rect;
        // egui's grab on the column's edge takes the keys too: it shows
        // them as the app's rules do, the edge line in the edge grey.
        let grab = ui.ctx().memory(|m| m.focused()).and_then(|id| ui.ctx().read_response(id)).filter(|r| {
            r.sense.senses_drag() && r.rect.width() <= 2.0 * size::GRAB && r.rect.x_range().contains(rect.right()) && r.rect.y_range().contains(rect.center().y)
        });
        if grab.is_some() {
            ui.painter().vline(rect.right() - 0.5, rect.y_range(), egui::Stroke::new(crate::theme::Line::Thin.width(), p.edge));
        }
        self.sidebar_rect = rect;
        self.remember_width(ui.ctx(), "panels/sidebar_width", rect.width());
        // Double-clicking the edge puts the default width back.
        if widgets::edge_double_clicked(ui.ctx(), rect, rect.right()) {
            self.reset_sidebar = true;
            ui.ctx().request_repaint();
        }
    }

    /// The settings of a row of the log: a run's, or the settings a search
    /// ran with (what Load settings loads from its row).
    fn row_settings(&self, row: Row) -> Option<(&SplineConfig, &OptimizationConfig)> {
        match row {
            Row::Run(n) => self.projects.run(n).map(|r| (&r.spline_config, &r.optimization_config)),
            Row::Search(n) => self.projects.search(n).map(|s| (&s.spline_config, &s.optimization_config)),
            // An airfoil's row: its best run's, which a click on it shows.
            Row::Airfoil(key) => self.projects.best_run_of(key).map(|r| (&r.spline_config, &r.optimization_config)),
        }
    }

    /// The row the fields are compared with: the shown run, or where it is
    /// a fit of a tolerance search, that search (the fields hold a search's
    /// settings, not one of its fits'), whichever row is selected. Its
    /// name and its row.
    fn compared_row(&self) -> Option<(String, Row)> {
        let shown = self.projects.shown()?;
        match shown.search.filter(|&n| self.projects.search(n).is_some()) {
            Some(n) => Some((format!("search {n}"), Row::Search(n))),
            None => Some((format!("run {}", shown.number), Row::Run(shown.number))),
        }
    }

    /// The fields that differ from the settings of `row`.
    fn differences_from(&self, row: Row) -> Option<Vec<Difference>> {
        let (c, o) = self.row_settings(row)?;
        let mut then = self.settings.clone();
        then.apply_configs(c, o);
        Some(differences(&self.settings, &then))
    }

    /// The state line and the ticks: how these settings stand to the row
    /// compared.
    fn state(&self) -> State {
        if self.fitting() {
            return State { line: "Fitting with these settings. Esc cancels.".into(), ..State::default() };
        }
        let Some((found, name, row)) = self.compared_row().and_then(|(name, row)| Some((self.differences_from(row)?, name, row))) else {
            return State { line: "No run shown".into(), ..State::default() };
        };
        let mut named = name.clone();
        named[..1].make_ascii_uppercase();
        let names: Vec<String> = found.iter().map(|d| d.name.clone()).collect();
        // Load settings has nothing to load where the fields hold the
        // settings of the row selected, compared or not.
        let selected = self.projects.selected.iter().next().copied().filter(|_| self.projects.selected.len() == 1);
        let loaded = match selected {
            Some(s) if s == row => found.is_empty(),
            Some(s) => self.differences_from(s).is_some_and(|d| d.is_empty()),
            None => false,
        };
        State { line: state_sentence(&name, &names), ticks: found.iter().map(|d| (d.key, format!("{named} used {}", d.used))).collect(), loaded }
    }

    /// The column's top row: its name, Restore default settings and Load
    /// settings ending on the control column's edge and in the trailing
    /// slot the button that hides the column; under it the state line.
    fn settings_head(&mut self, ui: &mut Ui, state: &State) {
        let p = self.palette.clone();
        let grid = SettingsGrid::of(ui.ctx());
        ui.spacing_mut().item_spacing.y = 0.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let row = grid.row(rect);
        ui.painter().text(row.label.left_center(), egui::Align2::LEFT_CENTER, "Fit settings", crate::fonts::bold_id(typeface::BASE), p.ink);
        let load = Rect::from_x_y_ranges(row.control.right() - size::CONTROL_HEIGHT..=row.control.right(), rect.y_range());
        let k = self.projects.selected.len();
        // An airfoil's row loads its best run's settings: that run's.
        let selected = self.projects.selected.iter().next().copied().filter(|_| k == 1).and_then(|row| match row {
            Row::Airfoil(key) => self.projects.best_run_of(key).map(|r| Row::Run(r.number)),
            row => Some(row),
        });
        let tip = match selected {
            Some(Row::Run(n)) if state.loaded => format!("These fields hold the settings of run {n}"),
            Some(Row::Search(n)) if state.loaded => format!("These fields hold the settings of search {n}"),
            Some(Row::Run(n)) => format!("Load the settings of run {n} into these fields (Enter in the log)"),
            Some(Row::Search(n)) => format!("Load the settings of search {n} into these fields (Enter in the log)"),
            _ => "Load the settings of the selected run into these fields: select one run".to_string(),
        };
        let enabled = selected.is_some() && !self.fitting() && !state.loaded;
        // Restore default settings just left of it, the same kind of icon.
        let restore = load.translate(Vec2::new(-(size::CONTROL_HEIGHT + size::CONTROL_GAP), 0.0));
        let why_not = self.restore_defaults_why_not();
        let restore_tip = why_not.unwrap_or(crate::app::RESTORE_DEFAULTS_TIP);
        if place(ui, restore, "restore_defaults", |ui| widgets::named_icon_button(ui, &p, Glyph::Reset, why_not.is_none(), "Restore default settings", restore_tip)).clicked() {
            self.restore_default_settings();
        }
        if place(ui, load, "load_settings", |ui| widgets::named_icon_button(ui, &p, Glyph::LoadSettings, enabled, "Load settings", &tip)).clicked() {
            if let Some(row) = selected {
                self.load_settings(row);
            }
        }
        if place(ui, row.slot, "hide_sidebar", |ui| widgets::flat_icon_button(ui, &p, Glyph::ChevronLeft, "Hide the sidebar (Ctrl+B)")).clicked() {
            self.set_sidebar_visible(false);
        }
        // The state line, as wide as the controls: at most two lines.
        ui.add_space(size::CONTROL_GAP);
        let reach = row.control.right() - row.label.left();
        let galley = wrapped(ui, &state.line, reach, size::STATE_LINES, p.pencil);
        ui.add(egui::Label::new(galley).selectable(false)).on_hover_text(&state.line);
    }

    /// The hidden sidebar: a rail with the button that shows it.
    pub fn sidebar_rail(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        egui::Panel::left("sidebar_rail")
            .resizable(false)
            .exact_size(size::RAIL)
            .frame(egui::Frame::new().fill(p.frame).inner_margin(egui::Margin { left: 1, right: 1, top: 2, bottom: 2 }))
            .show(ui, |ui| {
                if widgets::flat_icon_button(ui, &p, Glyph::ChevronRight, "Show the sidebar (Ctrl+B)").clicked() {
                    self.set_sidebar_visible(true);
                }
            });
    }

    /// The Airfoil block: its head with Open in the slot, the airfoil's
    /// name, the first line of its file and its points.
    fn airfoil_block(&mut self, ui: &mut Ui, form: &Form) {
        let p = &form.p;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let row = form.grid.row(rect.shrink2(Vec2::new(form.inset, 0.0)));
        ui.painter().text(row.label.left_center(), egui::Align2::LEFT_CENTER, "Airfoil", crate::fonts::bold_id(typeface::BASE), p.ink);
        let fitting = self.fitting();
        if place(ui, row.slot, "open", |ui| widgets::named_icon_button(ui, p, Glyph::Open, !fitting, "Open...", OPEN_TIP)).clicked() {
            self.on_open();
        }
        let (name, said, detail) = match &self.airfoil {
            Some(a) => (
                a.display_name().to_string(),
                a.description().map(str::to_string),
                format!("{}, {}", format_count(a.coordinates.len(), "point"), format_count(a.precision.max(0) as usize, "decimal")),
            ),
            // The empty state invites its one action, with its key.
            None => ("No airfoil loaded".to_string(), None, "Open a .dat file or a project (Ctrl+O)".to_string()),
        };
        // On hover: what the file says of its airfoil in its first line,
        // and where the file is.
        let source = self.airfoil_source();
        let tip = [said.as_deref().unwrap_or(""), crate::store::shown_path(&source)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        // Each line on its type's line height: the name a Title line, the
        // others Base lines, from the label column's left edge to the
        // control column's right one.
        let mut lines = vec![(RichText::new(name).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink), typeface::TITLE_LINE)];
        if let Some(said) = said {
            lines.push((RichText::new(said).size(typeface::BASE).color(p.pencil), typeface::BASE_LINE));
        }
        lines.push((RichText::new(detail).size(typeface::BASE).color(p.pencil), typeface::BASE_LINE));
        for (text, height) in lines {
            let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
            let at = Rect::from_x_y_ranges(row.label.left()..=row.control.right(), line.y_range());
            let shown = ui.scope_builder(UiBuilder::new().max_rect(at).layout(Layout::left_to_right(Align::Center)), |ui| ui.add(egui::Label::new(text).truncate())).inner;
            if !tip.is_empty() {
                shown.on_hover_text(&tip);
            }
        }
        ui.add_space(BLOCK_END);
    }

    /// A section of the settings that opens and closes: its head, and its
    /// rows under it unless closed, opening and closing in 120 ms. Its
    /// rows are locked while a fit runs; its head is not.
    fn settings_section(&mut self, ui: &mut Ui, form: &mut Form, title: &'static str, values: HeadValues, rows: fn(&mut Self, &mut Form, &mut Ui)) {
        let key = format!("settings/open/{title}");
        let was = self.store.bool(&key, true);
        let mut open = was;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let values_from = form.grid.row(rect.shrink2(Vec2::new(form.inset, 0.0))).control.left();
        widgets::section_head(ui, &form.p, rect, title, &mut open, values_from, (&values.full, &values.short));
        if open != was {
            self.store.set_bool(&key, open);
        }
        let id = ui.make_persistent_id(("section_body", title));
        // At once where the browser asks for reduced motion.
        let motion = if self.reduced_motion { 0.0 } else { SECTION_MOTION };
        let t = ui.ctx().animate_bool_with_time(id, open, motion);
        if t <= 0.0 {
            return;
        }
        let shown = egui::emath::easing::cubic_out(t);
        let width = ui.available_width();
        let top = ui.cursor().min;
        let full_id = id.with("height");
        let known = ui.ctx().data(|d| d.get_temp::<f32>(full_id));
        let room = Rect::from_min_size(top, Vec2::new(width, f32::INFINITY));
        let mut body = ui.new_child(UiBuilder::new().id_salt(("section", title)).max_rect(room).layout(Layout::top_down(Align::Min)));
        body.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        if t < 1.0 {
            let clip = Rect::from_min_size(top, Vec2::new(width, known.unwrap_or(0.0) * shown));
            body.set_clip_rect(clip.intersect(ui.clip_rect()));
        }
        let fitting = self.fitting();
        widgets::lock_form(&mut body, fitting, |ui| rows(self, form, ui));
        let full = body.min_rect().height() + SECTION_END;
        ui.ctx().data_mut(|d| d.insert_temp(full_id, full));
        ui.allocate_exact_size(Vec2::new(width, full * shown), Sense::hover());
    }

    /// Goal: the fixed count or the tolerance search, and the tolerance.
    fn goal_rows(&mut self, form: &mut Form, ui: &mut Ui) {
        let p = form.p.clone();
        let s = &mut self.settings;
        let varpro = s.varpro();
        let view = s.view(false);
        let why = if varpro { "" } else { NEEDS_VARPRO };
        let row = form.row(ui, "Goal", "goal", varpro, why, size::CONTROL_HEIGHT);
        place(ui, row.control, "goal", |ui| {
            ui.add_enabled_ui(varpro, |ui| {
                // With Direct LSQ the goal in effect: a fixed count.
                let mut shown = s.tolerance_goal && varpro;
                let goal = if varpro { &mut s.tolerance_goal } else { &mut shown };
                choice(
                    ui,
                    &p,
                    goal,
                    &[
                        (false, "Fixed count", "Fit the given number of control points per section."),
                        (true, "Tolerance", "Find the fewest control points that keep\nevery data point within the tolerance."),
                    ],
                    row.control.width(),
                    why,
                );
            });
        });
        // Target is a tolerance search's: with Direct LSQ where to change
        // that, else that a fixed count has none.
        let target_why = if !varpro { NEEDS_VARPRO } else if view.tolerance_mode { "" } else { ONLY_SEARCHES };
        let row = form.row(ui, "Target", "target", view.tolerance_mode, target_why, size::CONTROL_HEIGHT);
        place(ui, row.control, "target", |ui| {
            ui.add_enabled_ui(view.tolerance_mode, |ui| {
                choice(
                    ui,
                    &p,
                    &mut s.tolerance_metric,
                    &[
                        (ToleranceMetric::MaxDeviation, ToleranceMetric::MaxDeviation.name(), "Every data point within the tolerance of the curve."),
                        (
                            ToleranceMetric::RmsDeviation,
                            ToleranceMetric::RmsDeviation.name(),
                            "The root mean square of the points' distances to the\ncurve within the tolerance: single points may lie farther.",
                        ),
                    ],
                    row.control.width(),
                    target_why,
                );
            });
        });
        // Named for what it limits.
        let tolerance_tip = match s.tolerance_metric {
            ToleranceMetric::MaxDeviation => "Maximum orthogonal distance of any data point to the curve,
in chords of the airfoil.",
            ToleranceMetric::RmsDeviation => "Root mean square of the orthogonal distances of the data points
to the curve, in chords of the airfoil.",
        };
        let row = form.row(ui, s.tolerance_metric.name(), "tolerance", view.tolerance_mode && !s.auto_tolerance, target_why, size::CONTROL_HEIGHT);
        let has_airfoil = self.airfoil.is_some();
        place(ui, row.control, "tolerance", |ui| {
            ui.add_enabled_ui(view.tolerance_mode, |ui| {
                if s.auto_tolerance {
                    // Set by the rule, not typed: the value in pencil.
                    let text = if has_airfoil { number(s.tolerance, ".3g") } else { "From the airfoil".into() };
                    let tip = if target_why.is_empty() { "Derived from the airfoil: uncheck Auto to type a tolerance" } else { target_why };
                    widgets::derived_value(ui, &p, &text, row.control.width(), tip);
                } else {
                    widgets::scientific_field(ui, &p, "tolerance", &mut s.tolerance, (1e-9, f64::INFINITY), 1e-6, Field::new(row.control.width(), tolerance_tip));
                }
            });
        });
        // Auto has a row of its own under the field it sets; its label
        // column stays empty.
        let row = form.row(ui, "", "auto", view.tolerance_mode, target_why, size::CONTROL_HEIGHT);
        let was = s.auto_tolerance;
        place(ui, row.control, "auto", |ui| {
            ui.add_enabled_ui(view.tolerance_mode, |ui| {
                widgets::checkbox(ui, &p, &mut s.auto_tolerance, "Auto").on_hover_text(
                    "Derive the tolerance from the decimal precision of the file and\nthe estimated noise of the points.",
                );
            });
        });
        let auto = s.auto_tolerance;
        if auto && !was {
            self.update_auto_tolerance();
        }
        if let (true, Some(source)) = (auto && has_airfoil, self.tolerance_source) {
            let note = match source {
                ToleranceSource::Decimals => "One unit of the file's last decimal",
                ToleranceSource::Noise => "Set by the noise of the points",
                ToleranceSource::Size => "One millionth of the chord",
            };
            form.note(ui, note, view.tolerance_mode);
        }
    }

    /// Curve: degree, control points, Bézier, sections, how they join and
    /// the corners.
    fn curve_rows(&mut self, form: &mut Form, ui: &mut Ui) {
        let p = form.p.clone();
        let fitting = self.fitting();
        let places = self.airfoil.as_ref().map(|a| junction_places(&a.coordinates, self.settings.sections.value.value.max(1)));
        let corners = self.airfoil.as_ref().map(|a| corners_found(&a.coordinates, a.precision, self.settings.sections.value.value.max(1)));
        // Which junctions the next fit joins with G0: those on a clear
        // corner of the data while Corners is checked, by the cut the fit
        // makes.
        let on_corner = match &self.airfoil {
            Some(a) if self.settings.corners => corner_junctions(&a.coordinates, a.precision, self.settings.sections.value.value.max(1)),
            _ => Vec::new(),
        };
        let s = &mut self.settings;
        let view = s.view(false);
        let sweep_row = |form: &mut Form, ui: &mut Ui, label: &str, key: &'static str, sweep: &mut IntSweep, why_not: &str, tooltip: &str| {
            let row = form.row(ui, label, key, true, "", size::CONTROL_HEIGHT);
            place(ui, row.control, key, |ui| int_sweep(ui, &p, key, sweep, row.control.width(), tooltip));
            place(ui, row.slot, (key, "sweep"), |ui| {
                let mut active = sweep.active;
                if widgets::sweep_toggle(ui, &p, &mut active, sweep.allowed, why_not) {
                    sweep.toggle(active);
                }
            });
            form.adjustment(ui, key);
        };
        let degree_why = "With Bézier a tolerance search sets the degree with the count";
        sweep_row(form, ui, "Degree", "degree", &mut s.degree, degree_why, "Polynomial degree of B-spline basis functions.\nTypical: 3 (cubic), 4, or 5 (quintic).");
        let count_label = if view.tolerance_mode { "Start count" } else { "Control points" };
        let count_why = "A tolerance search sets the count itself";
        sweep_row(form, ui, count_label, "count", &mut s.control_points, count_why, "Control points per section.\nMore = more flexibility but more variables.");
        let row = form.row(ui, "Bézier", "bezier", true, "", size::CONTROL_HEIGHT);
        place(ui, row.control, "bezier", |ui| {
            widgets::checkbox(ui, &p, &mut s.bezier, "Single span").on_hover_text(
                "On: every section is one Bézier curve, a single span whose control\npoints are one more than its degree. Setting the degree sets the\ncontrol points and the other way round, a sweep of one sweeps both,\nand a tolerance search raises and lowers the degree with the count.\nOff: degree and control points are set apart, and a section can have\nseveral spans.",
            );
        });
        sweep_row(form, ui, "Sections", "sections", &mut s.sections, "", "Number of sections, each its own spline, joined at junctions.\n2 (default) splits upper and lower surface at the leading edge.");
        // The continuity matrix: a cell sets the order and the kind.
        let none = "One section has no junctions";
        let tip = if view.has_junctions { "" } else { none };
        let row = form.row(ui, "Continuity", "continuity", view.has_junctions, tip, 2.0 * size::CONTROL_HEIGHT);
        let varpro = s.varpro();
        let cell_tip = |order: usize, geometric: bool| {
            if !view.has_junctions {
                none.to_string()
            } else if geometric && !varpro {
                "Direct LSQ joins sections parametrically".to_string()
            } else {
                continuity_tip(order, geometric)
            }
        };
        let chosen = (s.continuity, s.geometric && varpro);
        let picked = place(ui, row.control, "continuity", |ui| {
            ui.add_enabled_ui(view.has_junctions, |ui| {
                widgets::continuity_matrix(ui, &p, ui.make_persistent_id("continuity_matrix"), chosen, [varpro, true], row.control.width(), &cell_tip)
            })
            .inner
        });
        if let Some((order, geometric)) = picked {
            s.continuity = order;
            if varpro {
                s.geometric = geometric;
            }
        }
        form.adjustment(ui, "continuity");
        // The junction chain: one chip a junction (VarPro LM only, as the
        // Per junction text was).
        if varpro {
            let overrides = s.junction_overrides();
            let corner = format!("{}0", s.continuity_letter());
            let junctions: Vec<Junction> = s
                .junction_specs()
                .into_iter()
                .enumerate()
                .map(|(i, spec)| Junction {
                    spec,
                    overridden: overrides.get(i).copied().unwrap_or(false),
                    corner: on_corner.get(i).copied().unwrap_or(false).then(|| corner.clone()),
                    place: places.as_ref().and_then(|p| p.get(i)).cloned().unwrap_or_default(),
                })
                .collect();
            let tip = if view.has_junctions { "The continuity of each junction: a chip sets one apart from Continuity" } else { none };
            let row = form.row(ui, "Per junction", "per_junction", view.has_junctions, tip, chain::chain_height());
            let continuity = s.continuity_spec();
            let edit = place(ui, row.control, "per_junction", |ui| chain::chain(ui, &p, row.control.width(), &junctions, view.has_junctions, &continuity));
            // Nothing in the column changes while a fit runs.
            if let Some((i, spec)) = edit.filter(|_| !fitting) {
                s.set_junction(i, spec.as_deref());
            }
        }
        // Corners: whether a junction on a corner of the data is joined
        // with G0, and where the open airfoil has such junctions.
        let row = form.row(ui, "Corners", "corners", true, "", size::CONTROL_HEIGHT);
        let tip = "Join the sections with G0 (C0 with parametric continuity) at a junction
that sits on a corner of the data, whatever Continuity is set for it:
one smooth curve squeezes a corner into a curvature spike. With two
sections that is a sharp nose. The Sections setting alone places the
junctions; a corner without a junction on it is fitted like the rest
of its side. Per junction in the run table says what each run had.
Off: every junction has the Continuity set.";
        place(ui, row.control, "corners", |ui| {
            widgets::checkbox(ui, &p, &mut s.corners, "Join with G0").on_hover_text(tip);
        });
        if let Some((found, found_tip)) = corners.filter(|c| !c.0.is_empty()) {
            form.note(ui, &found, true).on_hover_text(found_tip);
        }
    }

    /// Solver: the optimizer and its own settings.
    fn solver_rows(&mut self, form: &mut Form, ui: &mut Ui) {
        let p = form.p.clone();
        let s = &mut self.settings;
        let row = form.row(ui, "Optimizer", "optimizer", true, "", size::CONTROL_HEIGHT);
        place(ui, row.control, "optimizer", |ui| {
            choice(
                ui,
                &p,
                &mut s.optimizer,
                &[
                    (OptimizerType::VarPro, "VarPro LM", OptimizerType::VarPro.tooltip()),
                    (OptimizerType::DirectLsq, "Direct LSQ", OptimizerType::DirectLsq.tooltip()),
                ],
                row.control.width(),
                "",
            );
        });
        let view = s.view(false);
        if view.varpro {
            let row = form.row(ui, "Knots", "knots", true, "", size::CONTROL_HEIGHT);
            place(ui, row.control, "knots", |ui| {
                choice(
                    ui,
                    &p,
                    &mut s.knot_placement,
                    &[
                        (KnotPlacement::Uniform, "Uniform", "Knots stay evenly spaced in the curve parameter."),
                        (KnotPlacement::Free, "Free", "Knots move to where they reduce the error most."),
                    ],
                    row.control.width(),
                    "",
                );
            });
            let view = s.view(false);
            let tip = if view.free_knots { "" } else { "Free knots only: uniform knots are evenly spaced" };
            let row = form.row(ui, "Knot spacing", "knot_gap", view.free_knots, tip, size::CONTROL_HEIGHT);
            place(ui, row.control, "knot_gap", |ui| {
                ui.add_enabled_ui(view.knot_gap_enabled, |ui| knot_gap_field(ui, &p, &mut s.knot_gap, row.control.width()));
            });
            let row = form.row(ui, "Smoothing", "smoothing", true, "", size::CONTROL_HEIGHT);
            let default = OptimizationConfig::default().smoothing_weight;
            let tip = format!("Weight of the curve's bending for VarPro LM (0 turns it off; default {}).", number(default, ".6g"));
            place(ui, row.control, "smoothing", |ui| float_sweep(ui, &p, &mut s.smoothing, row.control.width(), &tip));
            place(ui, row.slot, ("smoothing", "sweep"), |ui| {
                let mut active = s.smoothing.active;
                if widgets::sweep_toggle(ui, &p, &mut active, true, "") {
                    s.smoothing.toggle(active);
                }
            });
            // The step of the sweep, while it sweeps (its slot empty).
            if s.smoothing.active {
                let row = form.row(ui, "Step", "smoothing_step", true, "", size::CONTROL_HEIGHT);
                let sm = &mut s.smoothing;
                let min = sm.single_step / 1000.0;
                place(ui, row.control, "smoothing_step", |ui| {
                    widgets::scientific_field(ui, &p, "smoothing_step", &mut sm.step, (min, f64::INFINITY), sm.single_step, Field::new(row.control.width(), "Distance between the swept values"));
                });
            }
        } else {
            let row = form.row(ui, "Parameterization", "parameterization", true, "", size::CONTROL_HEIGHT);
            place(ui, row.control, "parameterization", |ui| {
                choice(ui, &p, &mut s.parameterization, &[
                    (Parameterization::Centripetal, "Centripetal", "Space the data parameters by the square root of the point distances.\nFollows tight curvature, such as the leading edge, more closely."),
                    (Parameterization::ArcLength, "Arc length", "Space the data parameters by the distance along the data."),
                ], row.control.width(), "");
            });
        }
        let tip = if view.has_junctions { "" } else { "One section has no junctions" };
        let row = form.row(ui, "Junctions", "junctions", view.has_junctions, tip, size::CONTROL_HEIGHT);
        place(ui, row.control, "junctions", |ui| {
            ui.add_enabled_ui(view.has_junctions, |ui| {
                widgets::checkbox(ui, &p, &mut s.optimize_junctions, "Optimize positions").on_hover_text("Fit every junction to the point its two sections share, instead of\npassing through it. Each point stays on its section, the shared point\non both.");
            });
        });
    }

    /// Cancel (the busy button, Esc, Fit > Cancel): a single fit stops at
    /// once; a job of several fits (a sweep, the fits of several airfoils,
    /// a tolerance search) asks first ("Cancel fitting"), and goes on while
    /// it asks.
    pub fn on_cancel(&mut self) {
        let asks = self.running.as_ref().is_some_and(|r| r.cancel_question().is_some() && !r.live().cancelled());
        if asks {
            // Behind another dialog (which keeps the keys and the pointer
            // from the window) nothing is asked, and nothing cancelled.
            if self.dialog.is_none() {
                self.dialog = Some(crate::dialogs::Dialog::CancelJob);
            }
            return;
        }
        self.cancel_now();
    }

    /// Stops the running fit (or the one about to start) without asking.
    pub fn cancel_now(&mut self) {
        // The Fit area says "Cancelling..." until the job has stopped; its
        // end is said in the status line.
        if let Some(r) = &self.running {
            r.cancel();
        } else if self.preparing.take().is_some() {
            // Not started yet: nothing to wait for.
            self.set_status("Cancelled");
        }
    }

    /// The Fit area, pinned under the settings: the plan line, Live
    /// preview, then Fit spline, the column's last control (Cancel takes
    /// its place while a fit runs). Both end on the control column's edge.
    /// Fit spline is split: its chevron part opens Fit all airfoils and
    /// Fit the selected airfoils.
    fn fit_area(&mut self, ui: &mut Ui, rows: &mut Vec<(String, GridRow)>) {
        let p = self.palette.clone();
        let mut form = Form { p: p.clone(), grid: SettingsGrid::of(ui.ctx()), inset: 0.0, ticks: Vec::new(), adjusted: Vec::new(), rows: Vec::new() };
        ui.spacing_mut().item_spacing.y = 0.0;
        let reach = ui.available_width() - SLOT;
        let plan = self.plan_line();
        let galley = wrapped(ui, &plan, reach, size::PLAN_LINES, p.pencil);
        ui.add(egui::Label::new(galley).selectable(false)).on_hover_text(&plan);
        ui.add_space(size::CELL_PADDING);
        // About the fit in progress: live while it runs.
        let row = form.row(ui, "Live preview", "live_preview", true, "", size::CONTROL_HEIGHT);
        place(ui, row.control, "live_preview", |ui| {
            let mut mode = self.live_mode;
            let [minimal, moderate, detailed] = LiveMode::LABELS;
            let items = [
                (LiveMode::Minimal, minimal, "Update the plots only when the fit ends"),
                (LiveMode::Moderate, moderate, "Update the plots once a second while fitting"),
                (LiveMode::Detailed, detailed, "Update the plots at every iteration while fitting (slower)"),
            ];
            if choice(ui, &p, &mut mode, &items, row.control.width(), "") {
                self.set_live_mode(mode);
            }
        });
        ui.add_space(size::CONTROL_GAP);
        if self.fitting() {
            // Busy: Cancel in its place, with how far the job is.
            let (progress, share) = match self.running.as_ref().map(|r| r.progress()) {
                Some(Progress::Fit { evaluations }) => (format!("{evaluations} evaluation{}", if evaluations == 1 { "" } else { "s" }), None),
                Some(Progress::Search { fit }) => (format!("searching, fit {fit}"), None),
                Some(Progress::Steps { done, of }) => (format!("{} of {of}", (done + 1).min(of)), Some(done as f32 / of.max(1) as f32)),
                None => (String::new(), None),
            };
            let cancelling = self.running.as_ref().is_some_and(|r| r.live().cancelled());
            // Named for the job: a sweep, several airfoils or a search asks
            // first.
            let tip = match self.running.as_ref().and_then(|r| r.cancel_question()).map(|(title, _)| title) {
                Some("Cancel sweep") => "Stop the sweep (Esc)",
                Some(crate::fitting::CANCEL_FITTING) => "Stop fitting the airfoils (Esc)",
                Some("Cancel search") => "Stop the search (Esc)",
                _ => "Stop the fit (Esc)",
            };
            if widgets::busy_button(ui, &p, reach, &progress, share, cancelling).on_hover_text(tip).clicked() {
                self.on_cancel();
            }
        } else {
            // Without an airfoil there is nothing to fit: the plan line
            // says how to start.
            let ready = self.airfoil.is_some();
            let tip = if ready { "Fit the spline (Ctrl+Enter)" } else { "Open an airfoil to fit it (Ctrl+O)" };
            // The chevron opens the fits of several airfoils, each item
            // with why it is not available; with no project there are none.
            let more_ready = !self.projects.airfoils().is_empty();
            let more_tip = if more_ready { FIT_MORE } else { "Fit all or the selected airfoils: open an airfoil first (Ctrl+O)" };
            let (all, selected) = (self.fit_all_label(), self.fit_selected_label());
            let entries = [(all.as_str(), ""), (selected.as_str(), "")];
            let (fit, more) = widgets::split_primary_button(ui, &p, "Fit spline", "Ctrl+Enter", reach, ready, FIT_MORE, more_ready, FIT_MORE_PLACE, |ui, more| {
                widgets::alt_down_opens(ui, more);
                egui::Popup::menu(more)
                    .style(crate::app::menu_items_style(&p))
                    .align(FIT_MORE_PLACE.align)
                    .align_alternatives(FIT_MORE_PLACE.alternatives.unwrap_or_default())
                    .show(|ui| {
                        let m = crate::app::MenuLayout::of(ui, &entries);
                        self.fit_airfoils_items(ui, &p, &m, (entries[0], entries[1]));
                    });
            });
            if fit.on_hover_text(tip).clicked() {
                self.on_fit();
            }
            more.on_hover_text(more_tip);
        }
        rows.extend(form.rows);
    }

    /// What Fit spline will do, in a sentence, or what the running fit is
    /// doing.
    pub(crate) fn plan_line(&self) -> String {
        if let Some(running) = &self.running {
            return running.doing();
        }
        if self.fitting() {
            return "Starting the fit.".into();
        }
        if self.airfoil.is_none() {
            return "Open an airfoil to fit it (Ctrl+O)".into();
        }
        let s = &self.settings;
        let sections = s.sections.value.value.max(1);
        let joined = if sections > 1 { format!(", {}", s.continuity_spec()) } else { String::new() };
        let degree = s.degree.value.value;
        if s.sweeping() {
            let axes = crate::settings::sweep_axes(s);
            // The sweep's own count and rule of what it leaves out.
            let (fits, left_out) = match (s.spline_config(), s.optimization_config()) {
                (Ok(c), Ok(o)) => {
                    let (fits, left_out) = crate::settings::sweep_fits(&c, &o, &axes);
                    (fits.len(), left_out.len())
                }
                _ => (crate::settings::combinations(&axes).len(), 0),
            };
            return sweep_plan(s, fits, left_out);
        }
        if s.tolerance_mode() {
            let within = match s.tolerance_metric {
                ToleranceMetric::MaxDeviation => "keep every point within",
                ToleranceMetric::RmsDeviation => "keep the RMS deviation within",
            };
            let start = s.control_points.value.value;
            return format!("Tolerance search: the fewest control points, from {start}, that {within} {}.", number(s.tolerance, ".3g"));
        }
        let count = s.control_points.value.value;
        let count = if sections > 1 { format!("{sections} × {count}") } else { count.to_string() };
        format!("Fit {count} control points, degree {degree}{joined}.")
    }
}

impl crate::fitting::Running {
    /// What the running job is doing, for the plan line.
    pub fn doing(&self) -> String {
        use crate::fitting::Running;
        let (config, options) = self.configs();
        match (self, self.progress()) {
            (Running::Fit(_), Progress::Search { fit }) => {
                let refits = self.live().refits();
                let sections = config.num_sections.max(1);
                match refits.last() {
                    // As the readout writes them: "2 × 13", or "13, 12" where
                    // a section at a corner takes fewer.
                    Some(last) => format!(
                        "Tolerance search: fit {fit}; the last fitted {} control points with a {} of {}.",
                        count_text(&last.counts),
                        options.tolerance_metric.name().to_lowercase(),
                        number(last.error, ".2e")
                    ),
                    None => format!("Tolerance search: fit {fit}, from {} control points.", count_text(&vec![config.num_control_points; sections])),
                }
            }
            (Running::Fit(job), _) => format!("Fitting {}.", fit_words(config, options, job.counts.as_deref())),
            (Running::Sweep(..), Progress::Steps { done, of }) => {
                let step = self.step_label().map(|l| format!(": {l}")).unwrap_or_default();
                let lowest = self.lowest_so_far().map(|rms| format!(" Lowest RMS deviation so far {}.", number(rms, ".2e"))).unwrap_or_default();
                format!("Fitting the {} of {of}{step}.{lowest}", ordinal(done + 1))
            }
            (Running::Airfoils(..), _) => {
                let (name, place, of) = self.airfoil_label().unwrap_or_default();
                let step = self.step_label().map(|l| format!(": {l}")).unwrap_or_default();
                match of {
                    // The selection's one airfoil.
                    1 => format!("Fitting {name}{step}."),
                    _ => format!("Fitting {name}, the {} of {of} airfoils{step}.", ordinal(place)),
                }
            }
            _ => format!("Fitting {}.", fit_words(config, options, None)),
        }
    }
}

/// Where Fit spline's chevron opens its menu: above it, over the
/// settings, its right edge on the button's; below where the window
/// leaves no room above.
const FIT_MORE_PLACE: widgets::MenuPlace = widgets::MenuPlace {
    align: egui::RectAlign::TOP_END,
    alternatives: Some(&[egui::RectAlign::BOTTOM_END]),
    estimate: widgets::MenuPlace::menu_rows(2),
};

/// The tooltip of Fit spline's chevron, and its name for assistive tools.
pub(crate) const FIT_MORE: &str = "Fit all the airfoils or the selected ones";

/// What a sweep of `s` will do: `fits` steps, each a fit or a tolerance
/// search, and every setting they use, the swept ones as ranges and the
/// others as their values; then how many combinations it leaves out.
/// "23 fits: control points 8 to 30, degree 5, G3."
fn sweep_plan(s: &Settings, fits: usize, left_out: usize) -> String {
    let ends = |values: Vec<usize>| format!("{} to {}", values.first().copied().unwrap_or(0), values.last().copied().unwrap_or(0));
    let searching = s.tolerance_mode();
    let sections = s.sections.value.value.max(1);
    let count = s.control_points.value.value;
    let mut parts = Vec::new();
    // The count, with the sections where they are one value: "2 × 25".
    parts.push(if searching {
        format!("from {count} control points")
    } else if s.control_points.active {
        format!("control points {}", ends(s.control_points.values()))
    } else if s.sections.active {
        format!("{count} control points a section")
    } else if sections > 1 {
        format!("{sections} × {count} control points")
    } else {
        format!("{count} control points")
    });
    parts.push(if s.degree.active { format!("degree {}", ends(s.degree.values())) } else { format!("degree {}", s.degree.value.value) });
    if s.sections.active {
        parts.push(format!("sections {}", ends(s.sections.values())));
    } else if sections > 1 && (searching || s.control_points.active) {
        parts.push(format!("{sections} sections"));
    }
    // How they join, wherever a step has junctions.
    let most_sections = if s.sections.active { s.sections.values().into_iter().max().unwrap_or(1) } else { sections };
    if most_sections > 1 {
        parts.push(s.continuity_spec());
    }
    if s.smoothing.active && s.varpro() {
        let values = s.smoothing.values();
        let label = |v: Option<&f64>| v.map(|v| crate::settings::AxisValue::Float(*v).label()).unwrap_or_default();
        parts.push(format!("smoothing {} to {}", label(values.first()), label(values.last())));
    }
    if searching {
        let within = match s.tolerance_metric {
            ToleranceMetric::MaxDeviation => "every point within",
            ToleranceMetric::RmsDeviation => "the RMS deviation within",
        };
        parts.push(format!("{within} {}", number(s.tolerance, ".3g")));
    }
    let what = match (searching, fits) {
        (true, 1) => "tolerance search",
        (true, _) => "tolerance searches",
        (false, 1) => "fit",
        (false, _) => "fits",
    };
    let left = match left_out {
        0 => String::new(),
        1 => " 1 is left out, with too few control points for its degree and junctions.".into(),
        k => format!(" {k} are left out, with too few control points for their degree and junctions."),
    };
    format!("{fits} {what}: {}.{left}", parts.join(", "))
}

/// `text` in Micro, wrapped at `width`, at most `lines` lines (the last
/// cut short with an ellipsis).
fn wrapped(ui: &Ui, text: &str, width: f32, lines: usize, color: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), FontId::proportional(typeface::MICRO), color, width);
    job.wrap.max_rows = lines;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

/// The Knot spacing field: three decimals, 0 to 0.5 in steps of 0.01.
fn knot_gap_field(ui: &mut Ui, p: &Palette, value: &mut f64, width: f32) {
    let format = |v: f64| spline_airfoil_designer::formatting::number(v, ".3f");
    let parse = |t: &str| widgets::parse_scientific(t).map(|v| (v * 1000.0).round() / 1000.0);
    let step = |v: f64, k: i32| ((v + 0.01 * k as f64) * 1000.0).round() / 1000.0;
    let fmt = widgets::NumberFormat { format: &format, parse: &parse, step: &step };
    let tooltip = "Smallest spacing of free knots, as a fraction of a section.\nCloser knots follow the data more tightly but can bend the\ncurve sharply between the points, and fits take longer.";
    widgets::number_field(ui, p, "knot_gap", value, (0.0, 0.5), Field::new(width, tooltip), &fmt);
}

/// Control points per section as one readout: "25", "2 × 10" for equal
/// sections, else each section's from the start of the outline on, "13,
/// 12" (a section at a corner takes of the count what its points
/// determine).
pub(crate) fn count_text(counts: &[usize]) -> String {
    match counts {
        [_, _, ..] if counts.iter().all(|c| *c == counts[0]) => format!("{} × {}", counts.len(), counts[0]),
        _ => spline_airfoil_designer::formatting::section_counts(counts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step names what it changed: a field that sweeps on both sides of
    /// the step is not named unless its values or its range changed.
    #[test]
    fn a_step_names_only_what_it_changed() {
        let mut from = Settings::default();
        from.degree.toggle(true);
        let mut to = from.clone();
        to.control_points.value.set(30);
        assert_eq!(step_words(&from, &to), "control points 10 to 30");
        let mut swept = to.clone();
        swept.degree.end.set(swept.degree.end.value - 1);
        assert_eq!(step_words(&to, &swept), "degree");
        let mut off = to.clone();
        off.degree.toggle(false);
        assert_eq!(step_words(&to, &off), "degree");
        assert_eq!(step_words(&to, &to.clone()), "");
    }

    /// Control points as one readout: one section's count, "2 × 10" for
    /// equal sections, else each section's, in order.
    #[test]
    fn a_count_reads_as_its_sections() {
        assert_eq!(count_text(&[25]), "25");
        assert_eq!(count_text(&[10, 10]), "2 × 10");
        assert_eq!(count_text(&[13, 12]), "13, 12");
        assert_eq!(count_text(&[12, 13, 12]), "12, 13, 12");
    }

    #[test]
    fn the_state_line_names_up_to_three_fields() {
        let names = |k: usize| ["degree", "control points", "sections", "smoothing", "knots"][..k].iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(state_sentence("run 9", &names(0)), "Same as run 9");
        assert_eq!(state_sentence("run 9", &names(2)), "Differs from run 9 in degree and control points");
        assert_eq!(state_sentence("run 9", &names(3)), "Differs from run 9 in degree, control points and sections");
        assert_eq!(state_sentence("run 9", &names(5)), "Differs from run 9 in degree, control points, sections and 2 more");
    }

    #[test]
    fn ordinals() {
        let said: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 101, 111].into_iter().map(ordinal).collect();
        assert_eq!(said, ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd", "101st", "111th"]);
    }

    /// Only the fields the settings show as used differ: a target or a
    /// tolerance not searched for does not, nor the smoothing of Direct
    /// LSQ.
    #[test]
    fn the_differences_follow_what_is_used() {
        let now = Settings::default();
        let mut then = now.clone();
        then.tolerance_metric = ToleranceMetric::RmsDeviation;
        then.tolerance = 1.0;
        then.degree.value.set(4);
        let keys: Vec<&str> = differences(&now, &then).iter().map(|d| d.key).collect();
        assert_eq!(keys, ["degree"]);
        let mut lsq = now.clone();
        lsq.optimizer = OptimizerType::DirectLsq;
        let mut then = lsq.clone();
        then.smoothing.value = 0.5;
        then.knot_placement = KnotPlacement::Free;
        assert!(differences(&lsq, &then).is_empty());
        // Direct LSQ joins parametrically: its run's C3 is not G3.
        let found = differences(&now, &lsq);
        let said: Vec<(&str, &str)> = found.iter().map(|d| (d.key, d.used.as_str())).collect();
        assert_eq!(said, [("continuity", "C3"), ("optimizer", "Direct LSQ")]);
        // A field that sweeps differs, even from its own start: the next
        // fit is a sweep.
        let mut swept = now.clone();
        swept.degree.toggle(true);
        swept.smoothing.toggle(true);
        let mut then = swept.clone();
        then.degree.value.set(swept.degree.value.value);
        let found = differences(&swept, &then);
        let said: Vec<(&str, &str)> = found.iter().map(|d| (d.key, d.used.as_str())).collect();
        assert_eq!(said, [("degree", "5"), ("smoothing", "5e-12")]);
        let mut swept = now.clone();
        swept.control_points.toggle(true);
        assert_eq!(differences(&swept, &swept.clone()).iter().map(|d| d.key).collect::<Vec<_>>(), ["count"]);
        let mut swept = now.clone();
        swept.sections.toggle(true);
        assert_eq!(differences(&swept, &swept.clone()).iter().map(|d| d.key).collect::<Vec<_>>(), ["sections"]);
    }

    /// The plan line of a sweep names every setting its fits use, the
    /// swept ones as ranges and the others as values, and says when each
    /// step is a tolerance search.
    #[test]
    fn the_sweep_plan_names_every_setting() {
        let mut s = Settings::default();
        s.degree.toggle(true);
        s.degree.end.set(9);
        assert_eq!(sweep_plan(&s, 5, 0), "5 fits: 2 × 10 control points, degree 5 to 9, G3.");
        let mut count = Settings::default();
        count.control_points.toggle(true);
        count.control_points.value.set(8);
        count.control_points.end.set(30);
        assert_eq!(sweep_plan(&count, 23, 0), "23 fits: control points 8 to 30, degree 5, 2 sections, G3.");
        // Each step a tolerance search.
        let mut search = s.clone();
        search.tolerance_goal = true;
        search.tolerance = 1e-6;
        assert_eq!(sweep_plan(&search, 5, 0), "5 tolerance searches: from 10 control points, degree 5 to 9, 2 sections, G3, every point within 1e-06.");
        search.tolerance_metric = ToleranceMetric::RmsDeviation;
        assert!(sweep_plan(&search, 1, 0).starts_with("1 tolerance search: "), "{}", sweep_plan(&search, 1, 0));
        assert!(sweep_plan(&search, 1, 0).ends_with("the RMS deviation within 1e-06."));
        // Sections swept from 1: the continuity of the steps with junctions.
        let mut sections = Settings::default();
        sections.sections.value.set(1);
        sections.sections.toggle(true);
        sections.sections.end.set(3);
        assert_eq!(sweep_plan(&sections, 3, 1), "3 fits: 10 control points a section, degree 5, sections 1 to 3, G3. 1 is left out, with too few control points for its degree and junctions.");
        // Smoothing alone: the count and the sections as they are.
        let mut smoothing = Settings::default();
        smoothing.smoothing.toggle(true);
        let plan = sweep_plan(&smoothing, 10, 0);
        assert!(plan.starts_with("10 fits: 2 × 10 control points, degree 5, G3, smoothing 5e-12 to 5e-11"), "{plan}");
    }

    /// A closed head's values in full and in short: the short ones keep
    /// every value.
    #[test]
    fn closed_heads_say_every_value_in_short() {
        let s = Settings::default();
        assert_eq!(curve_values(&s), HeadValues { full: "Degree 5, 10 control points, 2 sections, G3".into(), short: "Degree 5, 2 × 10, G3".into() });
        assert_eq!(solver_values(&s).short, "VarPro LM, uniform, smoothing 5e-12");
        let mut t = s.clone();
        t.tolerance_goal = true;
        t.tolerance = 2e-6;
        assert_eq!(goal_values(&t), HeadValues { full: "Tolerance 2e-06, max deviation".into(), short: "Tolerance 2e-06".into() });
        assert_eq!(curve_values(&t).short, "Degree 5, from 2 × 10, G3");
    }

    #[test]
    fn continuity_tips_say_what_matches() {
        assert!(continuity_tip(2, true).starts_with("G2: the curvature matches"));
        assert!(continuity_tip(3, false).starts_with("C3: the first three derivatives match"));
        assert!(continuity_tip(0, true).starts_with("G0"));
    }
}
