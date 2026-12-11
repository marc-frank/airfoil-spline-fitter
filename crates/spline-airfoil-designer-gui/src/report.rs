//! The report column: the report of the shown run (its verdict, its groups
//! of facts with the shape chart and the convergence chart) and the Points
//! tab. It stands beside the profile in wide windows; in narrow ones its
//! tabs fold into the sheet's title row (crate::sheet).

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Ui};
use spline_airfoil_designer::analysis::Report;
use spline_airfoil_designer::bspline_varpro::airfoil::Shape;
use spline_airfoil_designer::formatting::{format_count, format_duration, format_error, number};
use spline_airfoil_designer::geometry::{AirfoilData, Chord, Place, Side};
use spline_airfoil_designer::models::ToleranceMetric;
use spline_airfoil_designer::project::Run;

use crate::app::App;
use crate::explorer::Row;
use crate::plots::{shape_plot, View};
use crate::runs::tolerance_met;
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets;

/// The report of the shown fit; `key` tells the fit it belongs to.
pub struct ReportPanel {
    pub key: u64,
    pub title: String,
    pub report: Report,
    /// The shape for its chart, measured when the chart is first drawn
    /// (`None` until then): the report keeps its maxima alone, and
    /// measuring it is the slow part of a report.
    pub shape: Option<Option<Shape>>,
    pub view: View,
    /// The chord of the fit's curve ([`Chord::of_curves`]), measured once
    /// with the panel: what its Normalize and align notice says.
    pub chord: Option<Chord>,
}

/// The report column's tabs.
pub const REPORT_TABS: [&str; 2] = ["Report", "Points"];

/// The Points tab's choice: the airfoil's points or the fit's control points.
pub const POINT_KINDS: [&str; 2] = ["Data", "Control points"];

/// What the convergence chart's choices offer.
const LOSS_X: [&str; 2] = ["Iterations", "Time"];
const LOSS_LOG: [&str; 4] = ["None", "X", "Y", "Both"];

/// The groups of the Report tab, in order, and whether each starts open:
/// Deviation and Solver do (the convergence chart is the first thing in
/// Solver, so it shows after every fit with no click).
pub const GROUPS: [(&str, bool); 6] =
    [("Deviation", true), ("Fairness", false), ("Junctions", false), ("Curve", false), ("Shape", false), ("Solver", true)];

/// The label column of a group's facts.
const LABEL_WIDTH: f32 = 112.0;

/// The verdict of the shown run: a lamp when it needs attention, its short
/// form for the sheet's title row, and the sentence the report heads with.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub lamp: Option<Glyph>,
    pub short: String,
    pub full: String,
}

/// What a notice's action does: each is a fix known to work.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NoticeAction {
    /// Shows data point `i` (the worst) on the profile, selected.
    ShowPoint(usize),
    /// Sets the tolerance to a value the fit already meets.
    UseTolerance(f64),
    /// Sets Auto tolerance, which is never below the data's rounding.
    UseAutoTolerance,
    /// Fits the cancelled run's settings again: a search's, where the run
    /// was one fit of a search.
    FitAgain(Row),
    /// Normalizes and aligns the shown run on its own curve's chord
    /// ([`App::normalize_and_align`]).
    NormalizeAndAlign,
    /// Clears the shown run's transform ([`App::revert_transform`]).
    RevertTransform,
}

impl NoticeAction {
    /// What its button does, on hover, where its label does not say it
    /// all.
    pub fn tooltip(&self) -> Option<&'static str> {
        match self {
            NoticeAction::NormalizeAndAlign => Some(NORMALIZE_AND_ALIGN_TIP),
            NoticeAction::RevertTransform => Some(REVERT_TIP),
            _ => None,
        }
    }
}

/// The button of the Normalize and align notice.
pub const NORMALIZE_AND_ALIGN: &str = "Normalize and align to curve";

/// Its tooltip.
pub const NORMALIZE_AND_ALIGN_TIP: &str = "Transform this run, its curve and its data together, so the fitted curve's nose lands on (0, 0) and its trailing edge on (1, 0). Other runs and the airfoil's points stay as they are.";

/// What the report of a transformed run says of it, where the notice was.
pub const SHOWN_TRANSFORMED: &str = "Normalized and aligned to its fitted curve. The airfoil's points are unchanged; this run shows them moved with it.";

/// The button under it, which clears the transform, and its tooltip.
pub const REVERT: &str = "Revert";
pub const REVERT_TIP: &str = "Show this run as fitted, on the airfoil's points as they are.";

/// A notice of the shown run (Logbook 7.3 item 5): a problem in Reading
/// text after an alert bar, and its actions as secondary buttons. It
/// belongs to the run and cannot be closed.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub text: String,
    pub actions: Vec<(String, NoticeAction)>,
}

/// The next value of the 1-2-5 series at or above `v`: 8.24e-06 gives
/// 1e-05, 1.2e-06 gives 2e-06.
pub fn next_125(v: f64) -> f64 {
    if !(v.is_finite() && v > 0.0) {
        return v;
    }
    let decade = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * decade).find(|c| *c >= v * (1.0 - 1e-12)).unwrap_or(10.0 * decade)
}

/// Which fit a report panel is of: its control points and its error.
fn fit_key(fit: &spline_airfoil_designer::models::FitResult) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for c in fit.section_control_points.iter().flatten() {
        (c.x.to_bits(), c.y.to_bits()).hash(&mut h);
    }
    fit.final_error.to_bits().hash(&mut h);
    h.finish()
}

/// What the Normalize and align notice says of a curve whose chord is off
/// (0, 0) to (1, 0) by more than `rounding`, in the units of its points:
/// where its nose lies, how far its chord is off level (its trailing edge
/// above or below its nose by more than that) and how long it is, each
/// where it is off by more than that, as one sentence naming the fitted
/// curve first, then the scope; `None` where none is, as the data cannot
/// tell.
pub fn chord_off(chord: &Chord, rounding: f64) -> Option<String> {
    let (le, te) = (chord.leading, chord.trailing);
    let mut chord_parts = Vec::new();
    if (te.y - le.y).abs() > rounding {
        chord_parts.push(format!("{} degrees off level", number(chord_angle(chord), ".3g")));
    }
    if (chord.length() - 1.0).abs() > rounding {
        chord_parts.push(format!("{} long", number(chord.length(), ".6g")));
    }
    let nose = (le.norm() > rounding).then(|| format!("the nose is {} from (0, 0)", number(le.norm(), ".3g")));
    let chord_text = (!chord_parts.is_empty()).then(|| format!("the chord is {}", chord_parts.join(" and ")));
    // The clauses joined with commas and a final "and": the chord's two
    // parts share theirs.
    let text = match (nose, chord_text) {
        (Some(n), Some(c)) if chord_parts.len() > 1 => format!("{n}, {c}"),
        (Some(n), Some(c)) => format!("{n} and {c}"),
        (Some(t), None) | (None, Some(t)) => t,
        (None, None) => return None,
    };
    Some(format!("On the fitted curve, {text}. This moves this run only."))
}

/// How far `chord` is off level, in degrees, whichever way.
fn chord_angle(chord: &Chord) -> f64 {
    let d = chord.trailing - chord.leading;
    d.y.atan2(d.x).to_degrees().abs()
}

/// What the message log says of a run normalized and aligned on `chord`,
/// the chord of its curve before.
pub fn transformed_words(run: u32, chord: &Chord) -> String {
    format!(
        "Run {run} normalized and aligned to its fitted curve (nose {} from (0, 0), chord {} degrees off level and {} long before).",
        number(chord.leading.norm(), ".3g"),
        number(chord_angle(chord), ".3g"),
        number(chord.length(), ".6g")
    )
}

/// Whether `points` lie at unit chord: their chord (the farthest point
/// from the trailing-edge midpoint to that midpoint) within the load
/// window's tolerance, 5e-3, of (0, 0) to (1, 0), as Normalize and Align
/// leave them or a file is written so. Only then does the fitted curve's
/// chord tell something the data do not: of points in their own units,
/// the numbers would only say the outline is not normalized.
fn data_at_unit_chord(points: &[spline_airfoil_designer::Vec2]) -> bool {
    Chord::of(points).is_some_and(|c| c.leading.norm() <= 5e-3 && (c.trailing - spline_airfoil_designer::Vec2::new(1.0, 0.0)).norm() <= 5e-3)
}

/// A search's message in plain words, as a sentence: what stopped it.
/// "Tolerance not reached: 11 control points are as many as the points of
/// a section allow; the closest fit, ..." gives "11 control points are as
/// many as the points of a section allow."
fn search_reason(message: &str) -> Option<String> {
    let rest = message.strip_prefix("Tolerance not reached")?.trim_start_matches(':').trim();
    let rest = rest.split("; the closest fit").next().unwrap_or(rest).trim_end_matches('.').trim();
    if rest.is_empty() {
        return None;
    }
    let sentence = match rest.strip_prefix("in ") {
        Some(fits) => format!("The search stopped after {fits}"),
        None => {
            let mut chars = rest.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
        }
    };
    Some(format!("{sentence}."))
}

/// A fact of a group: its label, value, a note under the value, and whether
/// the value needs attention. A head (a junction's) is a line of its own
/// over the facts that follow it, its label across the whole width.
struct Fact {
    label: String,
    value: String,
    note: Option<String>,
    alert: bool,
    tip: &'static str,
    head: bool,
    /// A head's caution: the hollow-triangle lamp before it, and this
    /// sentence on hover.
    caution: Option<String>,
}

/// A junction of the shown fit, as the profile's and the trace's chips
/// and the report's blocks say it ([`App::junction_facts`]).
pub(crate) struct JunctionFact {
    /// Where it is ("at the nose", "at x 0.300, upper side"), or its
    /// number where the airfoil on screen is cut otherwise.
    pub at: String,
    /// The continuity it was fitted with ("G3", "C2"), where the run says.
    pub fitted: Option<String>,
    /// Corners joined it with G0.
    pub corner: bool,
    /// What the report measured there: its row of the junction table.
    pub measured: Option<[String; 5]>,
    /// A jump measured there that the continuity fitted rules out, said:
    /// "Fitted G2, but the curvature jumps by 0.42 here."
    pub caution: Option<String>,
}

pub(crate) use spline_airfoil_designer::analysis::order_of;

fn fact(label: impl Into<String>, value: impl Into<String>) -> Fact {
    Fact { label: label.into(), value: value.into(), note: None, alert: false, tip: "", head: false, caution: None }
}

/// Where a place on an airfoil is (a point, or a junction inserted between
/// two): "at x 0.570, lower side" (x/c, along the chord from the leading
/// edge, [`spline_airfoil_designer::geometry::ChordFrame`]), or "at the nose", beside
/// the nose as the airfoil is cut ([`AirfoilData::side_of`]), so that a run
/// is described on the cut it was fitted on.
fn place_of(airfoil: &AirfoilData, at: &Place) -> String {
    let x = airfoil.chord_frame().along(at.point(&airfoil.coordinates));
    match airfoil.side_of(at) {
        Side::Upper => format!("at x {}, upper side", number(x, ".3f")),
        Side::Lower => format!("at x {}, lower side", number(x, ".3f")),
        Side::Nose => "at the nose".into(),
    }
}

/// What a group shows beside its facts.
#[derive(Clone, Copy, PartialEq)]
enum Chart {
    None,
    Shape,
    Convergence,
}

struct Group {
    name: &'static str,
    summary: String,
    facts: Vec<Fact>,
    chart: Chart,
    /// A sentence over the facts.
    lead: Option<String>,
    /// A caution among its facts: closed, its head begins its values with
    /// the hollow-triangle lamp in alert, and says this on hover.
    caution: Option<String>,
}

/// The Report tab's content, gathered before it is drawn.
#[derive(Default)]
struct Content {
    /// With several rows selected, what is selected and what the plots
    /// draw of it ([`App::selection_line`]), over the title.
    selection: Option<String>,
    title: String,
    sub: Vec<String>,
    what: Option<String>,
    verdict: Option<Verdict>,
    /// Of a transformed run: that it is shown so ([`SHOWN_TRANSFORMED`]),
    /// with Revert.
    transformed: bool,
    notices: Vec<Notice>,
    groups: Vec<Group>,
}

/// A tolerance in its short form: "2e-06".
fn short(v: f64) -> String {
    number(v, ".3g")
}

fn yes_no(b: bool) -> &'static str {
    if b {
        "yes"
    } else {
        "no"
    }
}

impl App {
    /// The report column in `rect`: its tab row (Report and Points, the
    /// copy icon and the button that hides the column), then the tab.
    pub fn report_side(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        let tabs = Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::BAR_HEIGHT));
        ui.painter().rect_filled(tabs, 0.0, p.frame);
        ui.painter().hline(tabs.x_range(), tabs.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        let mut row = ui.new_child(
            egui::UiBuilder::new().max_rect(tabs.shrink2(egui::vec2(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)),
        );
        let mut tab = self.report_tab;
        if widgets::caption_tabs(&mut row, &p, &mut tab, &REPORT_TABS) {
            self.set_report_tab(tab);
        }
        row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            if widgets::flat_icon_button(ui, &p, Glyph::ChevronRight, "Hide the report column").clicked() {
                self.set_report_column(false);
            }
            self.copy_icon(ui);
        });
        let content = rect.with_min_y(tabs.bottom());
        self.report_tab_content(ui, content);
    }

    /// The current tab of the report in `rect`: the report or the points.
    pub fn report_tab_content(&mut self, ui: &mut Ui, rect: Rect) {
        if rect.height() <= 1.0 {
            return;
        }
        let p = self.palette.clone();
        ui.painter().rect_filled(rect, 0.0, p.sheet);
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
        inside.set_clip_rect(rect.intersect(ui.clip_rect()));
        if self.report_tab == 0 {
            let c = self.report_content();
            // The header (the run, what it is, its verdict) is the first
            // part of the content: it scrolls away with the groups.
            crate::theme::scroll_handles(&mut inside, &p);
            let mut action = None;
            egui::ScrollArea::vertical().id_salt("report_tab").auto_shrink([false, false]).show(&mut inside, |ui| {
                egui::Frame::new().inner_margin(egui::Margin::same(size::INSET as i8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    action = report_header(ui, &p, &c);
                    self.report_groups(ui, &c);
                });
                widgets::keys_into_view(ui);
            });
            if let Some(action) = action {
                self.notice_action(action);
            }
        } else {
            egui::Frame::new().inner_margin(egui::Margin::same(size::INSET as i8)).show(&mut inside, |ui| {
                ui.set_min_size(ui.available_size());
                self.points_view(ui);
            });
        }
    }

    /// The copy icon of the report: it copies the current tab, the report
    /// as tab-separated lines or the table of points.
    pub fn copy_icon(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        if self.report_tab == 0 {
            let enabled = !self.fitting() && self.ensure_report_panel();
            let tip = "Copy the report as text: a line per value, tab separated, so it\npastes into a spreadsheet as cells";
            let copy = widgets::copy_button(ui, &p, enabled, tip);
            if copy.clicked() && self.copy_report(ui.ctx()) {
                widgets::mark_copied(ui.ctx(), &copy);
            }
        } else {
            let table = self.point_table(self.point_kind + 1);
            let tip = "Copy the table as text: a line per point, tab separated, so it\npastes into a spreadsheet as cells";
            let copy = widgets::copy_button(ui, &p, table.len() > 0, tip);
            if copy.clicked() && self.copy_points(ui.ctx(), &table) {
                widgets::mark_copied(ui.ctx(), &copy);
            }
        }
    }

    /// Chooses the report's tab, kept between sessions.
    pub fn set_report_tab(&mut self, tab: usize) {
        self.report_tab = tab.min(REPORT_TABS.len() - 1);
        self.store.set_int("report/tab", self.report_tab as i64);
    }

    /// Chooses the Points tab's table, kept between sessions.
    pub fn set_point_kind(&mut self, kind: usize) {
        self.point_kind = kind.min(POINT_KINDS.len() - 1);
        self.store.set_int("report/points", self.point_kind as i64);
    }

    /// Shows or hides the report column (View > Report column); kept
    /// between sessions. Hidden, its tabs are in the sheet's title row.
    pub fn set_report_column(&mut self, shown: bool) {
        self.report_column = shown;
        self.store.set_bool("panels/report", shown);
    }

    /// Whether a group of the report is open (kept between sessions).
    pub fn group_open(&self, name: &str) -> bool {
        let default = GROUPS.iter().find(|(n, _)| *n == name).is_some_and(|(_, open)| *open);
        self.store.bool(&format!("report/open/{name}"), default)
    }

    fn set_group_open(&mut self, name: &str, open: bool) {
        self.store.set_bool(&format!("report/open/{name}"), open);
    }

    /// Copies the shown report to the clipboard as text. True when it is
    /// copied.
    pub fn copy_report(&mut self, ctx: &egui::Context) -> bool {
        let Some(panel) = &self.report_panel else { return false };
        let text = panel.report.text(&panel.title);
        match crate::parent::copy_text(ctx, text) {
            Ok(()) => self.set_status("Copied the fit report"),
            Err(e) => {
                self.fail(format!("Could not copy the fit report: {}", crate::messages::lower_first(&e)));
                return false;
            }
        }
        true
    }

    /// The report panel of the shown fit, made when the fit changed; false
    /// without a fit.
    pub fn ensure_report_panel(&mut self) -> bool {
        let (Some(fit), Some(airfoil)) = (self.fit.as_mut(), &self.airfoil) else {
            self.report_panel = None;
            return false;
        };
        let key = fit_key(fit);
        // Current while it is of this fit and its report is the fit's. A run
        // shown again brings a fresh copy of its stored report, which an
        // older project's may lack measures in: completed below, so the
        // verdict and the groups read the same report.
        if fit.report.as_ref().is_some_and(|r| self.report_panel.as_ref().is_some_and(|panel| panel.key == key && panel.report.same(r))) {
            return true;
        }
        let (curves, degree) = (fit.curves(), fit.degree);
        let shape = if let Some(report) = &mut fit.report {
            // A stored report is shown as it was measured, at once; only
            // what it lacks (a report of a file written before that was
            // measured, or of the import of formats 1 and 2) is measured
            // now, the worst point on the airfoil's own points whatever cut
            // is on screen. The project gets those measures from the
            // background measuring ([`crate::measuring`]).
            let lacks = report.lacks_curvature() || report.lacks_shape() || report.worst_point.is_none();
            lacks.then(|| report.complete(&airfoil.coordinates, &curves, degree, true)).flatten().map(Some)
        } else {
            fit.report = Some(spline_airfoil_designer::analysis::fit_report(&airfoil.sections, fit, Some(airfoil.precision), None));
            None
        };
        let title = [&airfoil.filename, &airfoil.name].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_else(|| "Fit report".into());
        let report = fit.report.clone().expect("made above");
        let chord = Chord::of_curves(&curves);
        self.report_panel = Some(ReportPanel { key, title, report, shape, view: View::default(), chord });
        true
    }

    /// The run the report is of: the shown run, or a search's as a run of
    /// its own when its row is the one selected.
    pub(crate) fn reported_run(&self) -> Option<(Option<u32>, Run)> {
        let mut selected = self.projects.selected.iter();
        if let (Some(Row::Search(s)), None) = (selected.next(), selected.next()) {
            let search = self.projects.search(*s)?;
            let run = self.projects.search_result(search)?.clone();
            return Some((Some(*s), run));
        }
        self.projects.shown().map(|r| (None, r.clone()))
    }

    /// The tolerance the shown fit is measured against, with what it
    /// limits: its own, or its search's.
    pub(crate) fn tolerance_of(&self, report: &Report, run: Option<&Run>) -> Option<(f64, ToleranceMetric)> {
        if let Some(t) = report.tolerance.filter(|t| *t > 0.0) {
            return Some((t, report.tolerance_metric));
        }
        let search = run.and_then(|r| r.search).and_then(|s| self.projects.search(s))?;
        let t = search.tolerance();
        (t.is_finite() && t > 0.0).then_some((t, search.optimization_config.tolerance_metric))
    }

    /// Where the worst point is: "at x 0.570, lower side".
    fn worst_place(&self, report: &Report) -> Option<String> {
        let airfoil = self.airfoil.as_ref()?;
        let i = report.worst_point.filter(|&i| i < airfoil.coordinates.len())?;
        Some(place_of(airfoil, &Place::Point(i)))
    }

    /// Each junction of `fit`, the shown fit, of `run`, the run it is of:
    /// where it is on the run's own cut, the continuity it was fitted
    /// with ([`Run::curve_continuity`]), whether Corners joined it, what
    /// the report measured there, and a jump that contradicts the
    /// continuity fitted ([`spline_airfoil_designer::analysis::JunctionReport::contradicts`]).
    pub(crate) fn junction_facts(&self, fit: &spline_airfoil_designer::models::FitResult, run: Option<&Run>) -> Vec<JunctionFact> {
        use spline_airfoil_designer::analysis::Jump;
        let sections = fit.section_control_points.len();
        let fitted = run.and_then(|r| r.curve_continuity()).unwrap_or_default();
        let report = fit.report.as_ref();
        let rows = report.map(|r| r.junction_rows()).unwrap_or_default();
        let measures = report.and_then(|r| r.fairness.as_ref()).map(|f| f.junctions.as_slice()).unwrap_or_default();
        // The outline's chord, whatever cut is on screen: it is of the
        // outline. The report gives the jumps in it.
        let chord = self.airfoil.as_ref().map_or(1.0, |a| a.chord_frame().length);
        let airfoil = self.airfoil.as_ref().filter(|a| a.num_sections() == sections);
        // What the jumps are measured against, κ and dκ/ds where they are,
        // as the report keeps them; measured here only where it lacks them.
        let sizes = if measures.iter().any(|m| m.size.is_none()) { spline_airfoil_designer::analysis::junction_sizes(&fit.curves(), chord) } else { Vec::new() };
        (0..sections.saturating_sub(1))
            .map(|k| {
                let label = fitted.get(k).cloned();
                let caution = label.as_ref().zip(measures.get(k)).and_then(|(label, m)| {
                    let m = spline_airfoil_designer::analysis::JunctionReport { size: m.size.or(sizes.get(k).copied()), ..*m };
                    // In the readout's own form, as the measures under it.
                    let (what, by) = match m.contradicts(order_of(label))? {
                        Jump::Curvature(v) => ("the curvature", v),
                        Jump::CurvatureSlope(v) => ("the slope of the curvature, dκ/ds,", v),
                    };
                    Some(format!("Fitted {label}, but {what} jumps by {} here.", number(by, ".2e")))
                });
                JunctionFact {
                    at: self.junction_place(sections, k).unwrap_or_else(|| (k + 1).to_string()),
                    fitted: label,
                    corner: airfoil.is_some_and(|a| a.seams.get(k).is_some_and(|s| s.corner)),
                    measured: rows.get(k).cloned(),
                    caution,
                }
            })
            .collect()
    }

    /// Where junction `k` of the shown fit is ("at the nose", "at x 0.300,
    /// upper side"), when the airfoil on screen is cut as the fit is.
    pub(crate) fn junction_place(&self, sections: usize, k: usize) -> Option<String> {
        let airfoil = self.airfoil.as_ref()?;
        if airfoil.num_sections() != sections {
            return None;
        }
        // On a point of the outline, or inserted between two.
        let at = airfoil.junctions.get(k).filter(|_| airfoil.junction_point(k).is_some())?;
        Some(place_of(airfoil, at))
    }

    /// The notices of the shown fit (Logbook 7.3 item 5), each with the
    /// fixes known to work: a tolerance below the data's rounding (Use
    /// Auto tolerance), a tolerance missed (Show the point, Use the next
    /// 1-2-5 step the fit meets as the tolerance), a cancelled fit (Fit
    /// again), the curve of a run whose chord does not run from (0, 0) to
    /// (1, 0) (Normalize and align, that run alone).
    pub fn notices(&self) -> Vec<Notice> {
        let mut notices = Vec::new();
        if self.fitting() || self.fit_failed().is_some() {
            return notices;
        }
        let (Some(fit), Some(airfoil)) = (self.fit.as_ref(), self.airfoil.as_ref()) else { return notices };
        let Some(report) = fit.report.as_ref() else { return notices };
        let reported = self.reported_run();
        let run = reported.as_ref().map(|(_, r)| r);
        if fit.cancelled {
            let row = |r: &Run| r.search.map(Row::Search).unwrap_or(Row::Run(r.number));
            let actions = run.map(|r| vec![("Fit again".to_string(), NoticeAction::FitAgain(row(r)))]).unwrap_or_default();
            notices.push(Notice {
                text: "Fit again runs these settings from the start.".into(),
                actions,
            });
            return notices;
        }
        let tolerance = self.tolerance_of(report, run);
        let floor = report.precision_floor.filter(|f| *f > 0.0);
        if let (Some((t, _)), Some(floor)) = (tolerance, floor) {
            if t < floor {
                notices.push(Notice {
                    text: format!(
                        "The tolerance {} is below the rounding of the file's {} decimals ({}): a curve that close follows the rounding, not the airfoil.",
                        short(t),
                        airfoil.precision,
                        number(floor, ".2e")
                    ),
                    actions: vec![("Use Auto tolerance".into(), NoticeAction::UseAutoTolerance)],
                });
            }
        }
        if let Some((t, metric)) = tolerance.filter(|(t, m)| !tolerance_met(report, *t, *m)) {
            let counts = crate::sidebar::count_text(&fit.section_counts());
            let worst = report.worst_point.filter(|&i| i < airfoil.coordinates.len());
            let place = worst.and_then(|_| self.worst_place(report)).map(|w| format!(" near {}", w.trim_start_matches("at "))).unwrap_or_default();
            let off = match metric {
                ToleranceMetric::MaxDeviation => format!("is {} off{place}", number(report.max_deviation, ".2e")),
                ToleranceMetric::RmsDeviation => format!("has an RMS deviation of {}", number(report.rms_deviation, ".2e")),
            };
            let search = run.and_then(|r| r.search).and_then(|s| self.projects.search(s));
            let mut text = match search {
                Some(s) => format!("Search {} did not reach {}. The fit it ended on, {counts} control points, {off}.", s.number, short(t)),
                None => format!("This fit did not reach {}: with {counts} control points it {off}.", short(t)),
            };
            if let Some(reason) = search.and_then(|s| search_reason(&s.outcome.message)) {
                text = format!("{text} {reason}");
            }
            let mut actions = Vec::new();
            if let Some(i) = worst {
                actions.push(("Show the point".to_string(), NoticeAction::ShowPoint(i)));
            }
            let reached = if metric == ToleranceMetric::RmsDeviation { report.rms_deviation } else { report.max_deviation };
            let next = next_125(reached);
            // Only where the fit meets it and it is above the rounding.
            if next > t && next >= reached && floor.is_none_or(|f| next >= f) {
                actions.push((format!("Use {} as the tolerance", short(next)), NoticeAction::UseTolerance(next)));
            }
            notices.push(Notice { text, actions });
        }
        // The shown run's curve's chord off (0, 0) to (1, 0) by more than
        // the data's rounding (half a unit of their last decimal; the data
        // cannot tell less, and 1e-12 is the map's own rounding), where the
        // data lie at unit chord. A run already transformed says so in the
        // report instead.
        if self.projects.shown().is_some_and(|r| r.transform.is_none()) && data_at_unit_chord(&airfoil.coordinates) {
            let key = fit_key(fit);
            let chord = match self.report_panel.as_ref().filter(|p| p.key == key) {
                Some(panel) => panel.chord,
                None => Chord::of_curves(&fit.curves()),
            };
            let rounding = (0.5 * 10f64.powi(-airfoil.precision)).max(1e-12);
            if let Some(text) = chord.as_ref().and_then(|c| chord_off(c, rounding)) {
                notices.push(Notice { text, actions: vec![(NORMALIZE_AND_ALIGN.into(), NoticeAction::NormalizeAndAlign)] });
            }
        }
        notices
    }

    /// The settings of the run the notices are of, as Load settings loads
    /// them: a fit of a search's, its search's.
    fn notice_settings(&self) -> Option<Run> {
        let (search, run) = self.reported_run()?;
        match search.or(run.search).and_then(|s| self.projects.search(s)) {
            Some(search) => self.projects.search_as_run(search, false),
            None => Some(run),
        }
    }

    /// Does what a notice's action says.
    pub fn notice_action(&mut self, action: NoticeAction) {
        match action {
            NoticeAction::ShowPoint(i) => {
                self.pick_point(i, false);
                self.main_plot.show_place(i, 0.1);
                self.set_sheet_tab(crate::sheet::TAB_PROFILE);
            }
            // A tolerance for the shown run: its settings (its search's, for
            // a fit of a search) with that tolerance, as one undo step, so
            // that the next fit is that run again within it.
            NoticeAction::UseTolerance(t) => {
                let settings = self.notice_settings();
                self.as_one_step(|app| {
                    if let Some(run) = &settings {
                        app.settings.apply_run(run);
                    }
                    app.settings.tolerance_goal = true;
                    app.settings.auto_tolerance = false;
                    app.settings.tolerance = t;
                });
                self.set_status(format!("The tolerance is {}: fit again (Ctrl+Enter) for the run within it", short(t)));
            }
            NoticeAction::UseAutoTolerance => {
                let settings = self.notice_settings();
                self.as_one_step(|app| {
                    if let Some(run) = &settings {
                        app.settings.apply_run(run);
                    }
                    app.settings.tolerance_goal = true;
                    app.settings.auto_tolerance = true;
                    app.update_auto_tolerance();
                });
                self.set_status(format!("The tolerance is Auto, {}: fit again (Ctrl+Enter) for the run within it", short(self.settings.tolerance)));
            }
            NoticeAction::FitAgain(row) => {
                self.load_settings(row);
                if !self.fitting() {
                    self.fit_requested = true;
                }
            }
            NoticeAction::NormalizeAndAlign => self.normalize_and_align(),
            NoticeAction::RevertTransform => self.revert_transform(),
        }
    }

    /// The verdict of the shown fit; none without one or while fitting.
    pub fn verdict(&self) -> Option<Verdict> {
        if self.fitting() {
            return None;
        }
        if let Some(e) = self.fit_failed() {
            return Some(Verdict { lamp: Some(Glyph::Cross), short: "Failed".into(), full: format!("The fit failed: {}.", e.trim_end_matches('.')) });
        }
        let fit = self.fit.as_ref()?;
        let report = fit.report.as_ref()?;
        let run = self.reported_run().map(|(_, r)| r);
        let md = number(report.max_deviation, ".2e");
        let at = self.worst_place(report).map(|w| format!(" {w}")).unwrap_or_default();
        if fit.cancelled {
            return Some(Verdict {
                lamp: Some(Glyph::LampCancelled),
                short: "Cancelled".into(),
                full: format!("Cancelled after {}: the last step, not a finished fit.", format_count(fit.num_evaluations, "evaluation")),
            });
        }
        if let Some((t, metric)) = self.tolerance_of(report, run.as_ref()) {
            let met = tolerance_met(report, t, metric);
            let (rms, value) = match metric {
                ToleranceMetric::MaxDeviation => ("", format!("max deviation {md}{at}")),
                ToleranceMetric::RmsDeviation => ("RMS ", format!("RMS deviation {}", number(report.rms_deviation, ".2e"))),
            };
            let target = number(if metric == ToleranceMetric::RmsDeviation { report.rms_deviation } else { report.max_deviation }, ".2e");
            return Some(if met {
                Verdict { lamp: None, short: format!("Within {}", short(t)), full: format!("Within {rms}tolerance {}: {value}.", short(t)) }
            } else {
                Verdict {
                    lamp: Some(Glyph::LampMissed),
                    short: format!("Missed {}: {target}", short(t)),
                    full: format!("Missed {rms}tolerance {}: {value}.", short(t)),
                }
            });
        }
        if !fit.converged {
            return Some(Verdict {
                lamp: Some(Glyph::LampNotConverged),
                short: "Not converged".into(),
                full: format!("The solver stopped before converging: max deviation {md}."),
            });
        }
        let rounded = report
            .precision_floor
            .filter(|f| *f > 0.0)
            .map(|f| format!("; the points are rounded to {}", number(f, ".2e")))
            .unwrap_or_default();
        Some(Verdict { lamp: None, short: format!("Max deviation {md}"), full: format!("Max deviation {md}{at}{rounded}.") })
    }

    /// The Report tab's "what this run is" line.
    #[cfg(test)]
    pub fn report_what(&mut self) -> Option<String> {
        self.report_content().what
    }

    /// The Report tab's selection line and title.
    #[cfg(test)]
    pub fn report_head(&mut self) -> (Option<String>, String) {
        let c = self.report_content();
        (c.selection, c.title)
    }

    /// What the Report tab says, gathered from the shown fit and its run.
    fn report_content(&mut self) -> Content {
        // Several rows selected: the report stays the shown run's, the
        // run the plots show, under a line that names the selection and
        // the runs compared with it.
        let selection = self.selection_line();
        let mut c = self.report_of_shown();
        c.selection = selection;
        c
    }

    /// The report of the shown fit and its run.
    fn report_of_shown(&mut self) -> Content {
        if self.fitting() {
            let last = self.loss.last();
            let mut facts = vec![fact("Evaluations", self.loss.len().to_string())];
            if let Some((_, seconds, error)) = last {
                facts.push(fact("RMS error", number(error, ".3e")));
                facts.push(fact("Time", format_duration(seconds)));
            }
            return Content {
                title: "Fitting".into(),
                what: Some("The report of this fit shows when it is done.".into()),
                groups: vec![Group { name: "Solver", summary: String::new(), facts, chart: Chart::Convergence, lead: None, caution: None }],
                ..Default::default()
            };
        }
        // A failed fit made no run to title: its verdict alone.
        if self.fit_failed().is_some() {
            return Content { verdict: self.verdict(), ..Default::default() };
        }
        if !self.ensure_report_panel() {
            // With nothing loaded the sheet's invitation is the one action
            // offered (section 11): the column only says what it is for.
            let what = "The report of the shown fit appears here: how close it keeps to the points, how fair it is, and its shape.";
            let next = if self.airfoil.is_some() { " Fit the airfoil (Ctrl+Enter) or pick a run." } else { "" };
            return Content {
                what: Some(format!("{what}{next}")),
                ..Default::default()
            };
        }
        let fit = self.fit.clone().expect("a report has a fit");
        let report = self.report_panel.as_ref().expect("made above").report.clone();
        // An airfoil's shape has its chart.
        let shape_drawn = report.shape.is_some();
        let reported = self.reported_run();
        let (search_row, run) = match &reported {
            Some((s, r)) => (*s, Some(r)),
            None => (None, None),
        };
        let title = match (search_row, run) {
            (Some(s), _) => format!("Search {s}"),
            (None, Some(r)) => format!("Run {}", r.number),
            _ => "Fit".into(),
        };
        let mut c = Content { title, ..Default::default() };
        // The airfoil and the date, then what its file says of it.
        let info = self.info();
        let (name, description) = info.airfoil.clone().unwrap_or_default();
        let date = run.map(|r| r.timestamp.chars().take(16).collect::<String>().replace('T', " ")).filter(|d| !d.is_empty());
        c.sub.push([Some(name), date].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "));
        if let Some(d) = description {
            c.sub.push(d);
        }
        // What this run is.
        let counts = crate::sidebar::count_text(&fit.section_counts());
        let tolerance = self.tolerance_of(&report, run);
        let within = |metric: ToleranceMetric| match metric {
            ToleranceMetric::MaxDeviation => "keep every point within",
            ToleranceMetric::RmsDeviation => "keep the RMS deviation within",
        };
        let search = run.and_then(|r| r.search).and_then(|s| self.projects.search(s));
        c.what = match (search, run) {
            (Some(search), Some(run)) => {
                let t = short(search.tolerance());
                let ended_on = self.projects.search_result(search).is_some_and(|r| r.number == run.number);
                Some(match (ended_on, search.outcome.met) {
                    (true, true) => format!(
                        "Tolerance search {} ended on this fit: the fewest control points that {} {t}.",
                        search.number,
                        within(search.optimization_config.tolerance_metric)
                    ),
                    (true, _) if fit.cancelled => format!("Tolerance search {} was cancelled on this fit.", search.number),
                    (true, false) => format!("Tolerance search {} ended on this fit without reaching {t}.", search.number),
                    (false, _) => format!("One of the fits of tolerance search {}: {counts} control points.", search.number),
                })
            }
            _ => match tolerance {
                Some((t, metric)) => Some(format!("A tolerance fit of {counts} control points that {} {}.", within(metric), short(t))),
                None => Some(format!("A fixed-count fit of {counts} control points.")),
            },
        };
        c.verdict = self.verdict();
        c.transformed = self.projects.shown().is_some_and(|r| r.transform.is_some());
        c.notices = self.notices();
        // A search's own facts, as the explorer's info box gave them.
        if search_row.is_some() && !info.pairs.is_empty() {
            let facts = info.pairs.iter().map(|(l, v)| fact(l.clone(), v.clone())).collect();
            c.groups.push(Group { name: "Search", summary: String::new(), facts, chart: Chart::None, lead: None, caution: None });
        }
        // Deviation.
        let mut deviation = vec![Fact {
            note: self.worst_place(&report),
            tip: "The largest orthogonal distance of a point to the curve",
            ..fact("Max deviation", format_error(report.max_deviation))
        }];
        deviation.push(Fact {
            tip: "The root mean square of the orthogonal distances of the points to the curve",
            ..fact("RMS deviation", format_error(report.rms_deviation))
        });
        if report.section_max_deviation.len() > 1 {
            deviation.push(fact(
                "Max per section",
                report.section_max_deviation.iter().map(|d| number(*d, ".2e")).collect::<Vec<_>>().join(", "),
            ));
        }
        if let Some((t, metric)) = tolerance {
            // Of the deviation itself: a cancelled fit's last step may meet it.
            let met = tolerance_met(&report, t, metric);
            let label = if metric == ToleranceMetric::RmsDeviation { "RMS tolerance" } else { "Tolerance" };
            deviation.push(Fact { alert: !met, ..fact(label, format!("{}, {}", short(t), if met { "met" } else { "not met" })) });
        }
        if let Some(floor) = report.precision_floor.filter(|f| *f > 0.0) {
            let decimals = self.airfoil.as_ref().map(|a| format!(", {} decimals", a.precision)).unwrap_or_default();
            // A tolerance below it asks the curve to follow the rounding.
            let below = tolerance.map(|(t, _)| t).filter(|t| *t < floor);
            deviation.push(Fact {
                tip: "The largest error the rounding of the points alone causes",
                note: below.map(|t| format!("the tolerance {} is below it", short(t))),
                alert: below.is_some(),
                ..fact("Rounding of the data", format!("{}{decimals}", format_error(floor)))
            });
        }
        c.groups.push(Group {
            name: "Deviation",
            summary: format!("max {}", number(report.max_deviation, ".2e")),
            facts: deviation,
            chart: Chart::None,
            lead: None,
            caution: None,
        });
        // Fairness and the junctions.
        if let Some(f) = &report.fairness {
            let inflections = f.inflections.map_or("not counted".to_string(), |i| i.to_string());
            let summary = format!("{} extrema, {} inflections", f.curvature_extrema, inflections);
            let facts = vec![
                fact("Curvature extrema", f.curvature_extrema.to_string()),
                fact("Inflections", inflections),
                fact("Max curvature", number(f.max_curvature, ".4g")),
                fact("Roughness ∫(dκ/ds)² ds", number(f.roughness, ".4g")),
            ];
            c.groups.push(Group { name: "Fairness", summary, facts, chart: Chart::None, lead: None, caution: None });
            let junctions: Vec<JunctionFact> = self.junction_facts(&fit, run).into_iter().filter(|j| j.measured.is_some()).collect();
            if !junctions.is_empty() {
                let fitted = run.and_then(|r| r.curve_continuity()).unwrap_or_default();
                let mut facts = Vec::new();
                for j in &junctions {
                    // A block a junction: "Junction at the nose, fitted G3",
                    // with the lamp where a jump contradicts it.
                    let as_fitted = j.fitted.as_ref().map(|f| format!(", fitted {f}")).unwrap_or_default();
                    facts.push(Fact { head: true, caution: j.caution.clone(), ..fact(format!("Junction {}{as_fitted}", j.at), "") });
                    for (label, value) in ["Gap", "Tangent angle", "Δκ", "Δ dκ/ds"].iter().zip(&j.measured.as_ref().unwrap()[1..]) {
                        facts.push(fact(*label, value.clone()));
                    }
                }
                let n = junctions.len();
                // Closed, its head keeps a caution in view: the lamp, how
                // many jump, and on hover what was found where.
                let cautioned: Vec<&JunctionFact> = junctions.iter().filter(|j| j.caution.is_some()).collect();
                let jumps = match (n, cautioned.len()) {
                    (_, 0) => String::new(),
                    // Short, to stay whole in the head: the tooltip says
                    // what jumps, by how much.
                    (1, _) => ", jumps".into(),
                    (_, m) => format!("; {m} jump{}", if m == 1 { "s" } else { "" }),
                };
                let summary = format!(
                    "{n} junction{}{}{jumps}",
                    if n == 1 { "" } else { "s" },
                    if fitted.is_empty() { String::new() } else { format!(", fitted {}", fitted.join(", ")) }
                );
                let caution = match cautioned.as_slice() {
                    [] => None,
                    [one] => one.caution.clone(),
                    several => Some(several.iter().map(|j| format!("Junction {}: {}", j.at, j.caution.as_deref().unwrap_or(""))).collect::<Vec<_>>().join("\n")),
                };
                c.groups.push(Group { name: "Junctions", summary, facts, chart: Chart::None, lead: None, caution });
            }
        }
        // The curve as fitted.
        let optimizer = run.map(|r| r.optimization_config.optimizer.display_name()).unwrap_or("");
        let mut curve = Vec::new();
        if !optimizer.is_empty() {
            curve.push(fact("Optimizer", optimizer));
        }
        curve.push(fact("Degree", fit.degree.to_string()));
        let chain = (fit.section_counts().len() > 1).then(|| format!("{} in the chain", report.control_points));
        curve.push(Fact { note: chain, ..fact("Control points", counts.clone()) });
        if !report.section_interior_knots.is_empty() {
            let knots = report.section_interior_knots.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
            curve.push(fact("Interior knots", knots));
        }
        if let Some(r) = run {
            if let Some(junctions) = r.curve_continuity().filter(|j| !j.is_empty()) {
                curve.push(fact("Continuity", junctions.join(", ")));
            }
            curve.push(fact("G0 at corners", yes_no(r.spline_config.split_at_corners)));
            curve.push(fact("Smoothing", number(r.optimization_config.smoothing_weight, ".3g")));
        }
        let summary = [optimizer.to_string(), format!("degree {}", fit.degree), counts.clone()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        c.groups.push(Group { name: "Curve", summary, facts: curve, chart: Chart::None, lead: None, caution: None });
        // The shape.
        if let Some(s) = &report.shape {
            let at_chord = |v: f64, x: f64| format!("{}% at {}% chord", number(100.0 * v, ".1f"), number(100.0 * x, ".1f"));
            let mut facts = vec![
                fact("Max thickness", at_chord(s.max_thickness, s.max_thickness_x)),
                fact("Max camber", at_chord(s.max_camber, s.max_camber_x)),
            ];
            if let Some(r) = report.fairness.as_ref().and_then(|f| f.leading_edge_radius).filter(|r| *r != 0.0) {
                facts.push(fact("Leading-edge radius", number(r, ".6g")));
            }
            let summary = format!(
                "{}% thick at {}%, {}% camber",
                number(100.0 * s.max_thickness, ".1f"),
                number(100.0 * s.max_thickness_x, ".1f"),
                number(100.0 * s.max_camber, ".1f")
            );
            c.groups.push(Group { name: "Shape", summary, facts, chart: if shape_drawn { Chart::Shape } else { Chart::None }, lead: None, caution: None });
        }
        // The solver: the convergence chart first.
        let (fits, label) = match (search_row, &search) {
            (Some(_), Some(s)) => (Some(s.outcome.fits), "Fits"),
            _ => (None, "Iterations"),
        };
        let evaluations = match (search_row, &search) {
            (Some(_), Some(s)) => s.outcome.evaluations,
            _ => fit.num_evaluations,
        };
        let seconds = match (search_row, &search) {
            (Some(_), Some(s)) => s.outcome.seconds,
            _ => fit.elapsed_seconds,
        };
        let converged = if fit.converged { "converged" } else { "not converged" };
        let lead = [optimizer.to_string(), format!("{evaluations} evaluations"), converged.to_string()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        let facts = vec![
            fact(label, fits.unwrap_or(fit.num_iterations).to_string()),
            fact("Evaluations", evaluations.to_string()),
            fact("Time", format_duration(seconds)),
            fact("Converged", yes_no(fit.converged)),
        ];
        c.groups.push(Group { name: "Solver", summary: lead.clone(), facts, chart: Chart::Convergence, lead: Some(lead), caution: None });
        c
    }

    /// The Report tab's groups, under its header.
    fn report_groups(&mut self, ui: &mut Ui, c: &Content) {
        let p = self.palette.clone();
        let width = ui.available_width().max(0.0);
        // The charts sit in a page that scrolls: the wheel scrolls the
        // page, Ctrl+wheel zooms a chart.
        self.loss.view.in_page = true;
        for group in &c.groups {
            ui.add_space(size::INSET);
            let mut open = if self.fitting() { true } else { self.group_open(group.name) };
            if group_head(ui, &p, group, &mut open, width) {
                self.set_group_open(group.name, open);
            }
            if !open {
                continue;
            }
            ui.add_space(size::CONTROL_GAP);
            if group.chart == Chart::Convergence {
                self.convergence_chart(ui, width);
            }
            if let Some(lead) = &group.lead {
                ui.add_space(size::CONTROL_GAP);
                ui.add(egui::Label::new(RichText::new(lead).color(p.ink)).wrap());
                ui.add_space(size::CONTROL_GAP);
            }
            for f in &group.facts {
                fact_row(ui, &p, f, width);
            }
            if group.chart == Chart::Shape {
                ui.add_space(size::CONTROL_GAP);
                // As tall as its y title, three major ticks and its key need.
                let height = self.report_panel.as_ref().map_or(0.0, |panel| crate::plots::shape_height(ui, &p, &panel.view, width));
                let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
                // Measured the first time it is drawn.
                if self.report_panel.as_ref().is_some_and(|panel| panel.shape.is_none()) {
                    let shape = self.fit.as_ref().and_then(|f| spline_airfoil_designer::bspline_varpro::airfoil::thickness_and_camber(&f.curves()).ok());
                    if let Some(panel) = self.report_panel.as_mut() {
                        panel.shape = Some(shape);
                    }
                }
                if let Some(panel) = self.report_panel.as_mut() {
                    panel.view.in_page = true;
                    if let Some(shape) = panel.shape.as_ref().and_then(Option::as_ref) {
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                        shape_plot(&mut child, &p, shape, &mut panel.view);
                    }
                }
            }
        }
    }

    /// The convergence chart of the shown run (live while fitting), and
    /// under it its two choices.
    fn convergence_chart(&mut self, ui: &mut Ui, width: f32) {
        let p = self.palette.clone();
        let width = width.max(0.0);
        // As tall as its y title and three major ticks need.
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, self.loss.height(ui, width)), Sense::hover());
        // What of it is in view (the tests read it).
        let seen = rect.intersect(ui.clip_rect());
        self.convergence_seen = (seen.is_positive()).then_some(seen);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        self.loss.show(&mut child, &p, self.zoom_ms);
        ui.add_space(size::CONTROL_GAP);
        let control = (width - LABEL_WIDTH).max(0.0);
        let row = |ui: &mut Ui, label: &str, add: &mut dyn FnMut(&mut Ui)| {
            ui.horizontal(|ui| {
                ui.set_min_height(size::CONTROL_HEIGHT);
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(LABEL_WIDTH - ui.spacing().item_spacing.x, size::CONTROL_HEIGHT), Sense::hover());
                ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(typeface::BASE), p.pencil);
                add(ui);
            });
        };
        let mut x = self.loss.x_axis;
        let mut changed = false;
        row(ui, "X axis", &mut |ui| {
            let items = [(0, LOSS_X[0], "The solver's iterations along x"), (1, LOSS_X[1], "The time since the fit began along x")];
            changed |= widgets::segmented(ui, &p, &mut x, &items, control);
        });
        if changed {
            self.loss.x_axis = x;
            self.loss.view.follow = true;
        }
        ui.add_space(size::CONTROL_GAP);
        let mut log = self.loss.log_mode;
        let mut changed = false;
        row(ui, "Log scale", &mut |ui| {
            let items = [
                (0, LOSS_LOG[0], "Both axes linear"),
                (1, LOSS_LOG[1], "The x axis logarithmic, y linear"),
                (2, LOSS_LOG[2], "The y axis logarithmic, x linear"),
                (3, LOSS_LOG[3], "Both axes logarithmic"),
            ];
            changed |= widgets::segmented(ui, &p, &mut log, &items, control);
        });
        if changed {
            self.loss.log_mode = log;
            self.loss.view.follow = true;
        }
    }
}

/// The Report tab's header: the run's title and sub-lines, what it is, and
/// its verdict.
fn report_header(ui: &mut Ui, p: &Palette, c: &Content) -> Option<NoticeAction> {
    ui.spacing_mut().item_spacing.y = 0.0;
    // Over the run, what is selected and compared with it: wrapped, as it
    // names every run drawn.
    if let Some(line) = &c.selection {
        ui.add(egui::Label::new(RichText::new(line).color(p.pencil)).wrap());
        if !c.title.is_empty() {
            ui.add_space(size::LABEL_GAP);
        }
    }
    if !c.title.is_empty() {
        ui.add(egui::Label::new(RichText::new(&c.title).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink)).truncate());
    }
    for line in &c.sub {
        ui.add(egui::Label::new(RichText::new(line).color(p.pencil)).truncate());
    }
    let reading = |text: &str, color| RichText::new(text).size(typeface::READING).color(color);
    if let Some(what) = &c.what {
        if !c.title.is_empty() || c.selection.is_some() {
            ui.add_space(size::LABEL_GAP);
        }
        ui.add(egui::Label::new(reading(what, p.ink)).wrap());
    }
    if let Some(v) = &c.verdict {
        ui.add_space(size::LABEL_GAP);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = size::CELL_PADDING;
            if let Some(lamp) = v.lamp {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, typeface::READING_LINE), Sense::hover());
                let color = if lamp == Glyph::LampCancelled { p.pencil } else { p.alert };
                lamp.paint(ui.painter(), egui::pos2(rect.center().x, rect.top() + typeface::READING_LINE / 2.0), 10.0, color);
            }
            ui.add(egui::Label::new(reading(&v.full, p.ink)).wrap());
        });
    }
    let mut chosen = None;
    if c.transformed {
        ui.add_space(size::LABEL_GAP);
        ui.add(egui::Label::new(reading(SHOWN_TRANSFORMED, p.ink)).wrap());
        ui.add_space(size::CONTROL_GAP);
        if widgets::push_button(ui, p, true, REVERT).on_hover_text(REVERT_TIP).clicked() {
            chosen = Some(NoticeAction::RevertTransform);
        }
    }
    for notice in &c.notices {
        ui.add_space(size::LABEL_GAP);
        chosen = chosen.or(notice_block(ui, p, notice, None));
    }
    chosen
}

/// A notice: a 3-point alert bar at its left, its text in Reading ink
/// (at most `rows` lines, whole on hover), then its actions as secondary
/// buttons; the action chosen.
/// How tall [`notice_block`] draws `notice` at most `width` wide (its
/// text cut at `rows` lines), measured as it lays it out: what a floating
/// notice needs to stand whole inside the profile.
pub fn notice_height(ui: &Ui, notice: &Notice, width: f32, rows: Option<usize>) -> f32 {
    let width = width - size::NOTICE_BAR - size::LABEL_GAP;
    let mut job = egui::text::LayoutJob::single_section(notice.text.clone(), egui::TextFormat::simple(egui::FontId::proportional(typeface::READING), egui::Color32::PLACEHOLDER));
    job.wrap = egui::text::TextWrapping { max_width: width, max_rows: rows.unwrap_or(usize::MAX), ..Default::default() };
    let text = ui.painter().layout_job(job).size().y;
    let mut button_rows = 0;
    let mut used = f32::INFINITY;
    for (label, _) in &notice.actions {
        let w = widgets::push_button_width(ui, label);
        if used + size::CONTROL_GAP + w > width {
            button_rows += 1;
            used = w;
        } else {
            used += size::CONTROL_GAP + w;
        }
    }
    text + button_rows as f32 * (size::CONTROL_GAP + size::CONTROL_HEIGHT)
}

pub fn notice_block(ui: &mut Ui, p: &Palette, notice: &Notice, rows: Option<usize>) -> Option<NoticeAction> {
    let mut chosen = None;
    let bar = size::NOTICE_BAR;
    let inner = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(bar + size::LABEL_GAP);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = ui.available_width();
            let mut job = egui::text::LayoutJob::single_section(
                notice.text.clone(),
                egui::TextFormat::simple(egui::FontId::proportional(typeface::READING), p.ink),
            );
            job.wrap = egui::text::TextWrapping { max_width: width, max_rows: rows.unwrap_or(usize::MAX), ..Default::default() };
            let galley = ui.painter().layout_job(job);
            let cut = galley.elided;
            let response = ui.add(egui::Label::new(galley).selectable(rows.is_none()));
            if cut {
                response.on_hover_text(&notice.text);
            }
            if !notice.actions.is_empty() {
                // Rows of whole buttons, as many to a row as fit: laid out
                // here, so a measuring pass gets the same rows.
                let mut rows: Vec<Vec<&(String, NoticeAction)>> = Vec::new();
                let mut used = f32::INFINITY;
                for item in &notice.actions {
                    let w = widgets::push_button_width(ui, &item.0);
                    if used + size::CONTROL_GAP + w > width {
                        rows.push(Vec::new());
                        used = w;
                    } else {
                        used += size::CONTROL_GAP + w;
                    }
                    rows.last_mut().unwrap().push(item);
                }
                for row in rows {
                    ui.add_space(size::CONTROL_GAP);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        for (label, action) in row {
                            let mut button = widgets::push_button(ui, p, true, label);
                            if let Some(tip) = action.tooltip() {
                                button = button.on_hover_text(tip);
                            }
                            if button.clicked() {
                                chosen = Some(*action);
                            }
                        }
                    });
                }
            }
        });
    });
    let r = inner.response.rect;
    ui.painter().rect_filled(Rect::from_min_size(r.min, egui::vec2(bar, r.height())), 0.0, p.alert);
    chosen
}

/// A group's head: a disclosure chevron and its name in Base Bold; closed,
/// its values follow in pencil, after the hollow-triangle lamp in alert
/// where a fact inside needs caution (what it is on hover). True when it
/// was opened or closed.
fn group_head(ui: &mut Ui, p: &Palette, group: &Group, open: &mut bool, width: f32) -> bool {
    let (name, summary) = (group.name, group.summary.as_str());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width.max(0.0), size::CONTROL_HEIGHT), Sense::click());
    let mut response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    // With the keys, a border in the edge grey, as a field's.
    if response.has_focus() {
        ui.painter().add(crate::widgets::focus_border(p, rect, egui::CornerRadius::ZERO));
    }
    let glyph = if *open { Glyph::ChevronDown } else { Glyph::ChevronRight };
    glyph.paint(ui.painter(), egui::pos2(rect.left() + size::GLYPH / 2.0, rect.center().y), size::GLYPH, p.ink);
    let name_at = egui::pos2(rect.left() + size::GLYPH + size::CONTROL_GAP, rect.center().y);
    let galley = ui.painter().layout_no_wrap(name.to_string(), crate::fonts::bold_id(typeface::BASE), p.ink);
    let name_width = galley.size().x;
    ui.painter().galley(name_at - egui::vec2(0.0, galley.size().y / 2.0), galley, p.ink);
    if !*open && !summary.is_empty() {
        let mut left = name_at.x + name_width + size::LABEL_GAP;
        if let Some(caution) = &group.caution {
            Glyph::LampNotConverged.paint(ui.painter(), egui::pos2(left + size::LAMP / 2.0, rect.center().y), size::LAMP, p.alert);
            left += size::LAMP + size::CONTROL_GAP;
            response = response.on_hover_text(caution.as_str());
        }
        let room = (rect.right() - left).max(0.0);
        let mut job = egui::text::LayoutJob::simple_singleline(summary.to_string(), egui::FontId::proportional(typeface::BASE), p.pencil);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(egui::pos2(left, rect.center().y - galley.size().y / 2.0), galley, p.pencil);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, *open, name));
    if response.clicked() {
        *open = !*open;
        return true;
    }
    false
}

/// A fact: its label in pencil in the label column, its value in ink
/// (selectable), and a note under the value. A label longer than its
/// column wraps there (never into the value, never cut short), clear of
/// the alert bar.
fn fact_row(ui: &mut Ui, p: &Palette, f: &Fact, width: f32) {
    let line = typeface::BASE_LINE + 7.0;
    if f.head {
        ui.add_space(size::CONTROL_GAP);
        ui.scope(|ui| {
            ui.set_max_width(width.max(0.0));
            let Some(caution) = &f.caution else {
                ui.add(egui::Label::new(RichText::new(&f.label).color(p.ink)).wrap());
                return;
            };
            // Cautioned: the hollow-triangle lamp in alert before it, the
            // sentence of what was found on hover.
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                let (r, lamp) = ui.allocate_exact_size(egui::vec2(size::LAMP, typeface::BASE_LINE), Sense::hover());
                Glyph::LampNotConverged.paint(ui.painter(), r.center(), size::LAMP, p.alert);
                lamp.on_hover_text(caution);
                ui.add(egui::Label::new(RichText::new(&f.label).color(p.ink)).wrap()).on_hover_text(caution);
            });
        });
        return;
    }
    let pad = (line - typeface::BASE_LINE) / 2.0;
    let label = ui.painter().layout(
        f.label.clone(),
        egui::FontId::proportional(typeface::BASE),
        p.pencil,
        LABEL_WIDTH - size::LABEL_GAP - size::CONTROL_GAP,
    );
    let top = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (r, response) = ui.allocate_exact_size(egui::vec2(LABEL_WIDTH, line.max(label.size().y + 2.0 * pad)), Sense::hover());
        // Its first line level with the value's.
        ui.painter().galley(r.min + egui::vec2(0.0, pad), label, p.pencil);
        if !f.tip.is_empty() {
            response.on_hover_text(f.tip);
        }
        ui.vertical(|ui| {
            ui.set_width((width - LABEL_WIDTH).max(0.0));
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space((line - typeface::BASE_LINE) / 2.0);
            let color = if f.alert { p.alert } else { p.ink };
            ui.add(egui::Label::new(RichText::new(&f.value).color(color)).selectable(true).wrap());
            if let Some(note) = &f.note {
                ui.add(egui::Label::new(RichText::new(note).size(typeface::MICRO).color(p.pencil)).wrap());
            }
        });
    });
    // A value that needs attention is marked at its left, a 3-point bar.
    if f.alert {
        let r = top.response.rect;
        let bar = Rect::from_min_size(egui::pos2(r.left() + LABEL_WIDTH - 8.0, r.top() + 4.0), egui::vec2(3.0, r.height() - 8.0));
        ui.painter().rect_filled(bar, 0.0, p.alert);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spline_airfoil_designer::geometry::{cut_into_sections_by, Cut, Split, Ties};

    /// A continuity label links the order of its digit: C2 and C3, which
    /// hold for a regular curve all that G2 and G3 do (equal derivatives
    /// give equal κ and dκ/ds), are cautioned as G2 and G3 are; what
    /// cannot be read links nothing.
    #[test]
    fn a_continuity_links_the_order_of_its_digit() {
        assert_eq!([order_of("G0"), order_of("G1"), order_of("G2"), order_of("G3")], [0, 1, 2, 3]);
        assert_eq!([order_of("C2"), order_of("C3")], [2, 3]);
        assert_eq!([order_of(""), order_of("G"), order_of("corner")], [0, 0, 0]);
    }

    /// A place is described beside the nose of the cut its run was fitted
    /// on: a run imported from formats 1 and 2 on an outline whose nose
    /// points tie has its junction at the first listed of them, which is
    /// at the nose, as it was described before; the outline cut now has
    /// its nose between them, and the same point is on the upper side.
    #[test]
    fn a_place_is_beside_the_nose_of_its_cut() {
        let mut points = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(81);
        points.remove(80);
        let today = AirfoilData::new(points.clone(), 2, "", "", 6).unwrap();
        let (_, junctions, seams) = cut_into_sections_by(&points, Split::from(2), Ties::First, None).unwrap();
        let imported = today.outline().with_cut(&Cut { junctions, seams }, Split::from(2)).unwrap();
        assert_eq!(place_of(&imported, &Place::Point(79)), "at the nose");
        assert_eq!(place_of(&imported, &Place::Point(80)), "at x 0.000, lower side");
        assert_eq!(place_of(&today, &Place::Point(79)), "at x 0.000, upper side");
        assert_eq!(place_of(&today, &today.junctions[0]), "at the nose");
    }

    /// The Normalize and align notice says what of the fitted curve's
    /// chord is off (0, 0) to (1, 0) by more than the data's rounding, in
    /// the words given it (the clauses joined with commas and a final
    /// "and"), and nothing within it: the data cannot tell. The message log
    /// says all three values before.
    #[test]
    fn a_chord_is_off_only_above_the_rounding() {
        use spline_airfoil_designer::Vec2;
        let chord = |le: (f64, f64), te: (f64, f64)| Chord { leading: Vec2::new(le.0, le.1), trailing: Vec2::new(te.0, te.1) };
        let rounding = 5e-7;
        assert_eq!(chord_off(&chord((0.0, 0.0), (1.0, 0.0)), rounding), None);
        assert_eq!(chord_off(&chord((4e-7, -2e-7), (1.0 + 3e-7, 2e-7)), rounding), None);
        // Each part within the rounding, the trailing edge's two together
        // too: nothing the data can tell.
        assert_eq!(chord_off(&chord((0.0, 0.0), (1.0 + 4e-7, 4e-7)), rounding), None);
        assert_eq!(
            chord_off(&chord((0.0, 6e-7), (1.0, 6e-7)), rounding).as_deref(),
            Some("On the fitted curve, the nose is 6e-07 from (0, 0). This moves this run only.")
        );
        assert_eq!(
            chord_off(&chord((-4.6e-4, 0.0043), (1.0, 0.0)), rounding).as_deref(),
            Some("On the fitted curve, the nose is 0.00432 from (0, 0), the chord is 0.246 degrees off level and 1.00047 long. This moves this run only.")
        );
        assert_eq!(
            chord_off(&chord((0.0, 0.001), (1.5, 0.001)), rounding).as_deref(),
            Some("On the fitted curve, the nose is 0.001 from (0, 0) and the chord is 1.5 long. This moves this run only.")
        );
        assert_eq!(chord_off(&chord((0.0, 0.0), (250.0, 0.0)), 5e-4).as_deref(), Some("On the fitted curve, the chord is 250 long. This moves this run only."));
        let (sin, cos) = 2f64.to_radians().sin_cos();
        assert_eq!(
            chord_off(&chord((0.0, 0.0), (cos, sin)), rounding).as_deref(),
            Some("On the fitted curve, the chord is 2 degrees off level. This moves this run only.")
        );
        assert_eq!(
            chord_off(&chord((0.0, 0.0), (2.0 * cos, 2.0 * sin)), rounding).as_deref(),
            Some("On the fitted curve, the chord is 2 degrees off level and 2 long. This moves this run only.")
        );
        assert_eq!(
            transformed_words(7, &chord((-4.6e-4, 0.0043), (1.0, 0.0))),
            "Run 7 normalized and aligned to its fitted curve (nose 0.00432 from (0, 0), chord 0.246 degrees off level and 1.00047 long before)."
        );
    }

    /// The notice is for data at unit chord, within 5e-3 of (0, 0) to
    /// (1, 0) by their farthest point: not for points in their own units.
    #[test]
    fn only_data_at_unit_chord_are_offered_the_curves_chord() {
        use spline_airfoil_designer::Vec2;
        let unit = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("4415", true).unwrap().points(41);
        let chord = Chord::of(&unit).unwrap();
        let placed: Vec<Vec2> = unit.iter().map(|&p| chord.place(p)).collect();
        assert!(data_at_unit_chord(&placed));
        assert!(data_at_unit_chord(&placed.iter().map(|&p| p + Vec2::new(0.004, 0.0)).collect::<Vec<_>>()));
        assert!(!data_at_unit_chord(&placed.iter().map(|&p| p + Vec2::new(0.006, 0.0)).collect::<Vec<_>>()));
        assert!(!data_at_unit_chord(&placed.iter().map(|&p| p * 250.0).collect::<Vec<_>>()), "millimetres");
        assert!(!data_at_unit_chord(&placed.iter().map(|&p| p * 100.0).collect::<Vec<_>>()), "percent");
        let (sin, cos) = 3f64.to_radians().sin_cos();
        assert!(!data_at_unit_chord(&placed.iter().map(|&p| Vec2::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y)).collect::<Vec<_>>()), "tilted");
    }
}
