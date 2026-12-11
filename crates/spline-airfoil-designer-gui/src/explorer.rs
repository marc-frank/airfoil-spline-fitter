//! The project explorer: the runs of the project in a filterable table,
//! their details, and the comparison plot of the shown runs.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, Key, RichText, Sense, Ui};
use spline_airfoil_designer::formatting::{format_duration, number};
use spline_airfoil_designer::geometry::{AirfoilData, Cut};
use spline_airfoil_designer::models::{FitResult, IterationRecord, OptimizationConfig, SplineConfig, ToleranceMetric};
use spline_airfoil_designer::project::{AirfoilKey, ProjectAirfoil, ProjectFile, Run, Search};

use crate::app::App;
use crate::runs::{compare, row, Cell, Filters, XAxis, COLUMNS, CONTROL_POINTS_COLUMN, RMS_DEVIATION_COLUMN};
use crate::theme::{size, Palette};
use crate::widgets::{self};

/// The project of the window.
#[derive(Default)]
pub struct Projects {
    pub file: Option<ProjectFile>,
    pub path: Option<PathBuf>,
    pub modified: bool,
    /// What each deletion took away, latest last.
    pub deleted: Vec<Deleted>,
    /// The selected rows of the run table.
    pub selected: BTreeSet<Row>,
    /// The run whose fit is shown (its number).
    pub shown_run: Option<u32>,
    /// The airfoil on screen.
    pub current: Option<AirfoilKey>,
    /// The file each airfoil was read from in this session.
    pub sources: BTreeMap<AirfoilKey, String>,
    /// Set anew ([`Self::touch`]) with every change to the airfoils, runs
    /// and searches: what was made from them is out of date when it differs.
    pub stamp: u64,
}

/// A number no earlier call returned.
fn next_stamp() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// What one deletion took away, to restore: each item goes back to its
/// place by its number (an airfoil by its key), which no other takes.
#[derive(Default)]
pub struct Deleted {
    airfoils: Vec<Arc<ProjectAirfoil>>,
    runs: Vec<Arc<Run>>,
    searches: Vec<Arc<Search>>,
    /// The searches that stayed while the fit they ended on went, with that
    /// fit: (search, fit).
    ended_on: Vec<(u32, u32)>,
}

impl Deleted {
    /// What restoring it brings back, as Edit > Restore names it: "3
    /// deleted runs", or "deleted naca4415" for an airfoil without runs.
    pub(crate) fn restored_words(&self) -> String {
        match (self.runs.len(), self.airfoils.first()) {
            (0, Some(a)) => format!("deleted {}", a.outline.display_name()),
            (k, _) => format!("{k} deleted run{}", if k == 1 { "" } else { "s" }),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.airfoils.is_empty() && self.runs.is_empty() && self.searches.is_empty()
    }

    /// The runs it took away, to give them what was measured of them
    /// meanwhile ([`crate::measuring`]): restored, they have it.
    pub(crate) fn runs_mut(&mut self) -> impl Iterator<Item = &mut Arc<Run>> {
        self.runs.iter_mut()
    }

    /// Forgets the deleted fits of a search that is run again: they are of
    /// the search it replaces, as the fits that were not deleted are.
    pub(crate) fn forget_fits_of(&mut self, search: u32) {
        self.runs.retain(|r| r.search != Some(search));
        self.ended_on.retain(|&(s, _)| s != search);
    }
}

/// A row of the run table: a run (a run of its own or a fit of a search),
/// or a tolerance search, by its number; or an airfoil, by its key, the
/// folder of its runs and searches in the Rows and the Columns views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Row {
    Run(u32),
    Search(u32),
    Airfoil(AirfoilKey),
}

impl Row {
    /// The search of a search's row.
    pub fn search(self) -> Option<u32> {
        match self {
            Row::Search(number) => Some(number),
            Row::Run(_) | Row::Airfoil(_) => None,
        }
    }

    /// The airfoil of an airfoil's row.
    pub fn airfoil(self) -> Option<AirfoilKey> {
        match self {
            Row::Airfoil(key) => Some(key),
            Row::Run(_) | Row::Search(_) => None,
        }
    }
}

impl Projects {
    /// Says that the airfoils, runs or searches changed.
    pub fn touch(&mut self) {
        self.stamp = next_stamp();
    }

    pub fn airfoils(&self) -> &[Arc<ProjectAirfoil>] {
        self.file.as_ref().map_or(&[], |f| &f.airfoils)
    }

    /// The name of an airfoil of the project, as the window shows it.
    pub fn airfoil_name(&self, key: AirfoilKey) -> &str {
        self.file.as_ref().and_then(|f| f.airfoil(key)).map_or("", |a| a.outline.display_name())
    }

    /// What a run's cells take of its airfoil `key`.
    pub fn of_row(&self, key: AirfoilKey) -> crate::runs::Of<'_> {
        crate::runs::Of::airfoil(self.file.as_ref().and_then(|f| f.airfoil(key)))
    }

    /// An airfoil of the project, as the project holds it.
    pub fn airfoil_arc(&self, key: AirfoilKey) -> Option<&Arc<ProjectAirfoil>> {
        let airfoils = self.airfoils();
        airfoils.binary_search_by_key(&key, |a| a.key).ok().map(|i| &airfoils[i])
    }

    /// A run of the project, as the project holds it.
    pub fn run_arc(&self, number: u32) -> Option<&Arc<Run>> {
        let runs = self.runs();
        runs.binary_search_by_key(&number, |r| r.number).ok().map(|i| &runs[i])
    }

    /// The latest run of an airfoil.
    pub fn last_run_of(&self, airfoil: AirfoilKey) -> Option<&Run> {
        self.runs().iter().rev().map(|r| &**r).find(|r| r.airfoil == airfoil)
    }

    /// Whether a run or search fitted the airfoil on screen.
    pub fn of_current(&self, airfoil: AirfoilKey) -> bool {
        self.current == Some(airfoil)
    }

    /// The runs and fits, by number.
    pub fn runs(&self) -> &[Arc<Run>] {
        self.file.as_ref().map_or(&[], |f| &f.runs)
    }

    /// The searches, by number.
    pub fn searches(&self) -> &[Arc<Search>] {
        self.file.as_ref().map_or(&[], |f| &f.searches)
    }

    pub fn run(&self, number: u32) -> Option<&Run> {
        self.file.as_ref()?.run(number)
    }

    pub fn search(&self, number: u32) -> Option<&Search> {
        self.file.as_ref()?.search(number)
    }

    /// The run of a row: a search's, the fit it ended on; an airfoil's, its
    /// best run ([`Self::best_run_of`]).
    pub fn run_of_row(&self, row: Row) -> Option<&Run> {
        match row {
            Row::Run(number) => self.run(number),
            Row::Search(number) => self.search_result(self.search(number)?),
            Row::Airfoil(key) => self.best_run_of(key),
        }
    }

    /// The best run of an airfoil ([`best_run`]): the one that keeps
    /// closest to its points, of the smallest max deviation. The fits of
    /// its searches count, as fits of the airfoil. What its row in the log
    /// shows, and a click on that row shows.
    pub fn best_run_of(&self, airfoil: AirfoilKey) -> Option<&Run> {
        best_run(self.runs().iter().map(|r| &**r).filter(|r| r.airfoil == airfoil))
    }

    /// The fit a search ended on; where that was deleted, its last.
    pub fn search_result(&self, search: &Search) -> Option<&Run> {
        self.search_result_arc(search).map(|r| &**r)
    }

    /// The same, as the project holds it.
    pub fn search_result_arc(&self, search: &Search) -> Option<&Arc<Run>> {
        let ended_on = search.ended_on.and_then(|n| self.run_arc(n)).filter(|r| r.search == Some(search.number));
        ended_on.or_else(|| self.runs().iter().rfind(|r| r.search == Some(search.number)))
    }

    /// A search as a run: its settings, the fit it ended on, and the
    /// search's own effort and outcome. `reached`: the control points it
    /// reached (its row) rather than its start count (its settings).
    pub fn search_as_run(&self, search: &Search, reached: bool) -> Option<Run> {
        let mut run = self.search_result(search)?.clone();
        let outcome = &search.outcome;
        run.spline_config = search.spline_config.clone();
        if reached {
            run.spline_config.num_control_points = outcome.control_points;
        }
        run.optimization_config = search.optimization_config.clone();
        run.timestamp = search.timestamp.clone();
        run.number = search.number;
        run.search = None;
        run.cut = search.cut.clone();
        let r = &mut run.result;
        r.num_iterations = outcome.fits;
        r.num_evaluations = outcome.evaluations;
        r.elapsed_seconds = outcome.seconds;
        r.converged = outcome.met;
        r.cancelled = outcome.cancelled;
        Some(run)
    }

    pub fn shown(&self) -> Option<&Run> {
        self.shown_run.and_then(|number| self.run(number))
    }

    /// The file name, or `Unsaved project`.
    pub fn name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| "Unsaved project".into(), |n| n.to_string_lossy().into_owned())
    }

    /// The explorer's label.
    pub fn label(&self) -> String {
        match &self.file {
            None => "No project".into(),
            Some(f) => {
                let (a, k) = (f.airfoils.len(), f.runs.len());
                let searches = match f.searches.len() {
                    0 => String::new(),
                    1 => ", 1 tolerance search".into(),
                    n => format!(", {n} tolerance searches"),
                };
                let s = |n: usize| if n == 1 { "" } else { "s" };
                format!(
                    "{}{}\n{a} airfoil{}, {k} optimization run{}{searches}",
                    self.name(),
                    if self.modified { "*" } else { "" },
                    s(a),
                    s(k)
                )
            }
        }
    }
}

/// The max deviation a run measured, where it is a number.
fn measured_deviation(run: &Run) -> Option<f64> {
    run.result.report.as_ref().map(|r| r.max_deviation).filter(|d| d.is_finite())
}

/// The best of `runs` (by number): of those that finished and measured a
/// max deviation the smallest, the latest of equal ones; with none such,
/// the latest run.
pub(crate) fn best_run<'a>(runs: impl Iterator<Item = &'a Run>) -> Option<&'a Run> {
    let mut best: Option<(&Run, f64)> = None;
    let mut last = None;
    for r in runs {
        last = Some(r);
        if r.result.cancelled {
            continue;
        }
        if let Some(d) = measured_deviation(r) {
            if best.is_none_or(|(_, b)| d <= b) {
                best = Some((r, d));
            }
        }
    }
    best.map(|(r, _)| r).or(last)
}

/// Whether a run goes when the `selected` rows are deleted: its own row is
/// selected, or its search's (`searches`), or its airfoil's (`airfoils`).
fn goes(r: &Run, selected: &BTreeSet<Row>, searches: &BTreeSet<u32>, airfoils: &BTreeSet<AirfoilKey>) -> bool {
    selected.contains(&Row::Run(r.number)) || r.search.is_some_and(|s| searches.contains(&s)) || airfoils.contains(&r.airfoil)
}

/// What deleting rows with airfoil rows among them removes
/// ([`App::removal`]).
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Removal {
    pub airfoils: Vec<AirfoilKey>,
    /// The runs of those airfoils.
    pub own_runs: usize,
    /// The runs of other airfoils, selected or of a search selected.
    pub other_runs: usize,
    /// The searches of other airfoils that go: selected, or left without
    /// fits.
    pub other_searches: usize,
}

impl Removal {
    /// What goes, said: "naca0012 and its 2 runs", "2 airfoils and their
    /// 9 runs", "naca0012 and its run, and 3 other runs and 1 tolerance
    /// search,", with `name` the one airfoil's.
    pub fn words(&self, name: &str) -> String {
        let a = self.airfoils.len();
        let what = if a == 1 { name.to_string() } else { format!("{a} airfoils") };
        let own = match (self.own_runs, a) {
            (0, _) => String::new(),
            (1, 1) => " and its run".into(),
            (n, 1) => format!(" and its {n} runs"),
            (1, _) => " and their run".into(),
            (n, _) => format!(" and their {n} runs"),
        };
        let mut others = Vec::new();
        if self.other_runs > 0 {
            others.push(format!("{} other run{}", self.other_runs, if self.other_runs == 1 { "" } else { "s" }));
        }
        match self.other_searches {
            0 => {}
            1 => others.push("1 tolerance search".into()),
            n => others.push(format!("{n} tolerance searches")),
        }
        let others = if others.is_empty() { String::new() } else { format!(", and {},", others.join(" and ")) };
        format!("{what}{own}{others}")
    }

    /// The runs that go either way: the airfoils' and the others.
    pub fn runs(&self) -> usize {
        self.own_runs + self.other_runs
    }

    /// The question before airfoils' rows are deleted, where runs go
    /// (`runs() > 0`), saying what each answer keeps: "Delete the 2 runs of
    /// naca0012 and keep the airfoil, or remove naca0012 from the project
    /// with its runs? 1 other run goes either way.", with `name` the one
    /// airfoil's.
    pub fn question(&self, name: &str) -> String {
        let a = self.airfoils.len();
        let (what, kept, its) = if a == 1 { (name.to_string(), "the airfoil", "its") } else { (format!("the {a} airfoils"), "the airfoils", "their") };
        let runs = |n: usize| if n == 1 { "1 run".to_string() } else { format!("{n} runs") };
        if self.own_runs == 0 {
            // Airfoils not fitted, with runs of others.
            return format!("Delete {} and keep {what}, or remove {what} from the project too?", runs(self.other_runs));
        }
        let of = if self.own_runs == 1 { "the run".to_string() } else { format!("the {} runs", self.own_runs) };
        let mut others = Vec::new();
        if self.other_runs > 0 {
            others.push(format!("{} other run{}", self.other_runs, if self.other_runs == 1 { "" } else { "s" }));
        }
        match self.other_searches {
            0 => {}
            1 => others.push("1 tolerance search".into()),
            n => others.push(format!("{n} tolerance searches")),
        }
        let either = match others.len() {
            0 => String::new(),
            1 if self.other_runs <= 1 && self.other_searches <= 1 => format!(" {} goes either way.", others[0]),
            _ => format!(" {} go either way.", others.join(" and ")),
        };
        format!("Delete {of} of {what} and keep {kept}, or remove {what} from the project with {its} runs?{either}")
    }
}

/// Inserts an item into a list ordered by `key`, at its place.
fn insert_by<T, K: Ord>(list: &mut Vec<T>, item: T, key: impl Fn(&T) -> K) {
    let at = list.partition_point(|x| key(x) < key(&item));
    list.insert(at, item);
}

/// Decimals of a control point's coordinates in its table: as many as a
/// spline file is saved with.
const CONTROL_POINT_DECIMALS: usize = 12;

/// Tables of points under the same heads: a column of texts a head, a row
/// a point. One table, or one a section of the curve, each under its title.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PointTable {
    pub heads: Vec<&'static str>,
    /// The tables: a title (none for the only one) and its rows.
    pub tables: Vec<(Option<String>, Vec<Vec<String>>)>,
    /// What the points are of, in a line above the table.
    pub about: String,
    /// What stands in the table's place while it has no rows.
    pub hint: &'static str,
    /// What its rows are called when they are counted.
    pub noun: &'static str,
}

/// The cells selected in the tables of points: the cell the selection
/// began at and the one it reaches to, each a line under the heads (a
/// title counts as one) and a column. All the cells between them, across
/// and down, are selected.
pub(crate) type PointSelection = ((usize, usize), (usize, usize));

impl PointTable {
    /// The lines under the heads, in the order drawn: a title (`None`), or
    /// a point's cells.
    fn lines(&self) -> Vec<Option<&[String]>> {
        self.tables.iter().flat_map(|(title, rows)| title.as_ref().map(|_| None).into_iter().chain(rows.iter().map(|row| Some(&row[..])))).collect()
    }

    /// The selected cells as text, and how many: a line a row, tab
    /// separated across, so they paste into a spreadsheet as cells.
    pub fn selected_text(&self, selection: PointSelection) -> (String, usize) {
        let ((a, b), (c, d)) = selection;
        let (rows, columns) = (a.min(c)..=a.max(c), b.min(d)..=b.max(d));
        let lines = self.lines();
        let picked: Vec<Vec<&str>> = rows
            .filter_map(|line| lines.get(line).copied().flatten())
            .map(|cells| columns.clone().filter_map(|k| cells.get(k).map(String::as_str)).collect())
            .collect();
        let count = picked.iter().map(Vec::len).sum();
        (picked.iter().map(|cells| cells.join("\t")).collect::<Vec<_>>().join("\n"), count)
    }

    /// Every cell.
    pub fn everything(&self) -> Option<PointSelection> {
        let lines = self.lines();
        let first = lines.iter().position(Option::is_some)?;
        Some(((first, 0), (lines.len() - 1, self.heads.len().saturating_sub(1))))
    }

    /// Points in all its tables.
    pub fn len(&self) -> usize {
        self.tables.iter().map(|(_, rows)| rows.len()).sum()
    }

    /// As text: a line a row under the heads, tab separated, so it pastes
    /// into a spreadsheet as cells; a table after the other, each under its
    /// title, an empty line between them.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for (i, (title, rows)) in self.tables.iter().enumerate() {
            if i > 0 {
                text.push('\n');
            }
            if let Some(title) = title {
                text += title;
                text.push('\n');
            }
            text += &self.heads.join("\t");
            text.push('\n');
            for row in rows {
                text += &row.join("\t");
                text.push('\n');
            }
        }
        text
    }
}

/// Where the runs plot's points are: each run's, and each search's fits'.
#[derive(Default)]
pub(crate) struct PointPlaces {
    runs: std::collections::HashMap<u32, usize>,
    searches: std::collections::HashMap<u32, Vec<usize>>,
}

/// View state of the explorer.
pub struct ExplorerState {
    pub filters: Filters,
    /// The log shows the runs plot (its Chart view).
    pub chart: bool,
    /// The table of points last made, with what it was made of.
    point_table: Option<(u64, std::rc::Rc<PointTable>)>,
    /// The cells selected in it.
    pub(crate) point_selection: Option<PointSelection>,
    /// A line of the Points tab to scroll into view when it is next drawn
    /// (a point picked on the profile).
    pub(crate) points_scroll_to: Option<usize>,
    /// It has the keys (Ctrl+C, Ctrl+A): the last click was in it.
    pub(crate) points_have_keys: bool,
    /// The log shows its Columns view: a column per run, a row per
    /// setting (kept, "explorer/columns_view").
    pub columns_view: bool,
    /// Sort column and whether ascending.
    pub sort: (usize, bool),
    /// The comparison plot's axes (column indices).
    /// The runs plot's axes: along x a column or the runs in the order of
    /// their y values, up y any column.
    pub x_axis: XAxis,
    pub y_column: usize,
    /// The runs of the plotted points (their numbers), in plot order, with
    /// their coordinates.
    pub(crate) points: Option<Vec<(u32, [f64; 2])>>,
    /// Where each run's point is among them.
    pub(crate) point_places: PointPlaces,
    /// Where a Shift-click or Shift-arrow selects from.
    pub(crate) anchor: Option<Row>,
    /// The table's current row: the arrow keys move from it.
    pub(crate) current: Option<Row>,
    pub(crate) popup: Option<crate::log::ColumnPopup>,
    /// Where the log's table was on the last frame.
    pub table_rect: egui::Rect,
    /// Where the table of the report's Points tab was on the last frame.
    pub points_rect: egui::Rect,
    /// The Points table's line drawn with the probe's hover fill.
    pub points_probe: Option<usize>,
    /// How far the runs were scrolled on the last frame, in points: rows
    /// down, or (in the Columns view) columns sideways.
    pub scrolled: f32,
    /// The same of the settings: columns sideways, or (in the Columns view)
    /// rows down.
    pub scrolled_across: f32,
    /// What the table's box holds beside its cells: the width of the row
    /// names (in the Columns view) and the height of the header (in Rows).
    pub(crate) names: egui::Vec2,
    /// The columns in the order shown (header sections can be dragged).
    pub(crate) order: Vec<usize>,
    /// The columns hidden (a head's context menu), kept between sessions.
    pub(crate) hidden: BTreeSet<usize>,
    /// The Columns view shows only the rows that differ between the runs.
    pub(crate) only_differences: bool,
    /// The airfoils' profiles show in the log (Preferences > Runs > Profiles).
    pub(crate) profiles: bool,
    /// The profiles as drawn, by airfoil.
    pub(crate) outlines: crate::profiles::Profiles,
    /// The filter field takes the keys on its next frame (Ctrl+F, /).
    pub(crate) focus_filter: bool,
    /// The last click was outside the log: it does not take the keys back
    /// by itself.
    pub(crate) keys_elsewhere: bool,
    /// Where each header section was on the last frame, in shown order.
    pub(crate) sections: Vec<(usize, egui::Rect)>,
    /// The column whose filter glyph stands in a shaded box on this frame
    /// (under the pointer, or its drop-down open), and the box.
    pub(crate) shaded: Option<(usize, egui::Rect)>,
    /// The column whose drop-down the press of the mouse button that is
    /// still down closed: its release on that column's glyph is the end
    /// of that click, not a click that opens the drop-down again.
    pub(crate) closed_by_press: Option<usize>,
    /// Offsets a scroll bar of the table asked for: sideways, down.
    pub(crate) scroll_to: [Option<f32>; 2],
    /// Bring the current run's row into view on the next frame.
    pub(crate) reveal: bool,
    /// The log's row under the pointer on the last frame, and the row of
    /// the compared run whose line is under it on the profile.
    pub(crate) hovered_row: Option<Row>,
    pub(crate) hovered_on_plot: Option<Row>,
    /// The row a right-click opened the row menu on.
    pub(crate) menu_row: Option<Row>,
    /// The tolerance searches shown open, their runs below them.
    pub expanded: BTreeSet<u32>,
    /// The airfoils shown open, their runs and searches after them.
    pub open_airfoils: BTreeSet<AirfoilKey>,
    /// Each row's cells, made once (`log::RowCells`).
    pub(crate) row_cells: std::cell::RefCell<crate::log::RowCells>,
    /// The log's rows, as last made.
    pub(crate) table: Option<std::rc::Rc<crate::log::Table>>,
    /// New runs appended below the rows in view (in the Columns view, to
    /// the right of the columns), not seen yet, by the row that lists them
    /// (a closed row holds several): the round button at the foot counts
    /// them.
    pub(crate) unseen: std::collections::BTreeMap<Row, usize>,
    /// Following the runs a job of several fits adds (`log::Follow`).
    pub(crate) follow: crate::log::Follow,
    /// The width of each run's cells as drawn, by row, measured once
    /// (`log::CellMeasures`).
    pub(crate) measured: crate::log::CellMeasures,
}

impl Default for ExplorerState {
    fn default() -> Self {
        ExplorerState {
            filters: Filters::default(),
            chart: false,
            point_table: None,
            point_selection: None,
            points_scroll_to: None,
            points_have_keys: false,
            columns_view: false,
            sort: (0, true),
            x_axis: XAxis::Column(CONTROL_POINTS_COLUMN),
            y_column: RMS_DEVIATION_COLUMN,
            points: None,
            point_places: PointPlaces::default(),
            anchor: None,
            current: None,
            popup: None,
            table_rect: egui::Rect::NOTHING,
            points_rect: egui::Rect::NOTHING,
            points_probe: None,
            scrolled: 0.0,
            scrolled_across: 0.0,
            names: egui::Vec2::ZERO,
            order: crate::runs::default_order(),
            hidden: BTreeSet::new(),
            only_differences: false,
            profiles: true,
            outlines: Default::default(),
            focus_filter: false,
            keys_elsewhere: false,
            sections: Vec::new(),
            shaded: None,
            closed_by_press: None,
            scroll_to: [None, None],
            reveal: false,
            hovered_row: None,
            hovered_on_plot: None,
            menu_row: None,
            expanded: BTreeSet::new(),
            open_airfoils: BTreeSet::new(),
            table: None,
            row_cells: Default::default(),
            unseen: Default::default(),
            follow: Default::default(),
            measured: Default::default(),
        }
    }
}

impl ExplorerState {
    /// Whether a column's drop-down is open (Esc closes it).
    pub fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    /// Closes a column's drop-down.
    #[cfg(test)]
    pub fn close_popup(&mut self) {
        self.popup = None;
    }

    /// Scrolls the run table sideways to `offset`, as its scroll bar does.
    #[cfg(test)]
    pub fn scroll_across_to(&mut self, offset: f32) {
        self.scroll_to[0] = Some(offset);
    }

    /// Forgets the plotted points, so the next update redraws the runs.
    pub fn forget_points(&mut self) {
        self.points = None;
    }

    /// Closes every search and airfoil shown open: they are named by
    /// numbers and keys of one project, which another project gives to
    /// others.
    pub fn forget_open_rows(&mut self) {
        self.expanded.clear();
        self.open_airfoils.clear();
    }

    /// Whether the rows are grouped by airfoil, each airfoil a folder of
    /// its runs and searches: in the Rows and the Columns views (the Chart
    /// shows runs).
    pub fn grouped(&self) -> bool {
        !self.chart
    }

    /// The explorer with its columns in the order `names` (the stored
    /// [`column_names`](Self::column_names)); unknown names are skipped
    /// and a column not named follows the one it usually follows.
    pub fn with_column_names(names: &str) -> Self {
        let mut order: Vec<usize> = Vec::new();
        for name in names.split(',') {
            if let Some(c) = COLUMNS.iter().position(|col| col.name == name).filter(|c| !order.contains(c)) {
                order.push(c);
            }
        }
        // A column not named (a new one) stands after the column it follows
        // in the first order (results first).
        let first = crate::runs::default_order();
        for (k, &c) in first.iter().enumerate() {
            if !order.contains(&c) {
                let at = k.checked_sub(1).and_then(|before| order.iter().position(|&o| o == first[before])).map_or(0, |i| i + 1);
                order.insert(at, c);
            }
        }
        ExplorerState { order, ..ExplorerState::default() }
    }

    /// The columns' names in the order shown, to keep between sessions.
    pub fn column_names(&self) -> String {
        self.order.iter().map(|&c| COLUMNS[c].name).collect::<Vec<_>>().join(",")
    }

    /// Hides the columns named in `names` (the stored "explorer/hidden");
    /// the Run column always shows.
    pub fn hide_columns_named(&mut self, names: &str) {
        self.hidden = names.split(',').filter_map(crate::runs::column_named).filter(|&c| c != crate::runs::RUN_COLUMN).collect();
    }

    /// Every column of the table, hidden ones too, in the order the log
    /// shows them: Run and Airfoil, then the others in their order (what
    /// Export runs as Parquet writes).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn table_order(&self) -> Vec<usize> {
        let pinned = [crate::runs::RUN_COLUMN, crate::runs::AIRFOIL_COLUMN];
        let mut order: Vec<usize> = pinned.to_vec();
        order.extend(self.order.iter().copied().filter(|c| !pinned.contains(c)));
        order.extend(crate::runs::default_order().into_iter().filter(|c| !pinned.contains(c) && !self.order.contains(c)));
        order
    }

    /// The columns shown, in their order: the pinned ones (Run, then
    /// Airfoil unless hidden), and the others.
    pub(crate) fn shown_columns(&self) -> (Vec<usize>, Vec<usize>) {
        let pinned = [crate::runs::RUN_COLUMN, crate::runs::AIRFOIL_COLUMN];
        let shown = |c: &usize| !self.hidden.contains(c);
        let first: Vec<usize> = pinned.into_iter().filter(shown).collect();
        let rest = self.order.iter().copied().filter(|c| !pinned.contains(c)).filter(shown).collect();
        (first, rest)
    }
}

/// The Points tab's tables: a line's height, and what a cell adds to its
/// text (a gap on each side).
const CELL_EXTRA: f32 = 2.0 * size::CELL_PADDING;
const ROW_HEIGHT: f32 = 28.0;

/// What the report column's header says (the run details, once the info
/// box under the table): of an airfoil its name and what
/// its file says of it (the first line, where that is more than the name),
/// then a note or the facts of the selected run or search.
pub(crate) struct Info {
    pub airfoil: Option<(String, Option<String>)>,
    /// What to select, where nothing or several are (the tests read it).
    #[cfg_attr(not(test), allow(dead_code))]
    pub note: Option<String>,
    pub pairs: Vec<(String, String)>,
}

/// Tables of points in their box: a band of column heads that stays in
/// view, and under it a row a point, its numbers in tabular digits and
/// right-aligned in columns as wide as their widest text; where there are
/// several tables, each under its title, a caption. Only the rows in view
/// are laid out. The row under the pointer is in the hover grey, as in the
/// run table. A click selects a cell and a Shift-click all the cells from
/// the selection's first to that one (in the selection grey); a click
/// beside the columns takes the whole row. True when it was clicked.
/// The Points table's grid: a cell or row clicked selects; `probe` is
/// the line the probe stands at (the hover fill). Whether it was clicked,
/// and the line under the pointer.
fn point_grid(ui: &mut Ui, p: &Palette, table: &PointTable, selection: &mut Option<PointSelection>, scroll_to: Option<usize>, probe: Option<usize>) -> (bool, Option<usize>) {
    let mut clicked = false;
    let mut hovered = None;
    // The lines under the heads: a title, or a point.
    enum Line<'a> {
        Title(&'a str),
        Point(&'a [String]),
    }
    let lines: Vec<Line> = table
        .tables
        .iter()
        .flat_map(|(title, rows)| title.as_deref().map(Line::Title).into_iter().chain(rows.iter().map(|row| Line::Point(row))))
        .collect();
    let text = egui::FontId::proportional(crate::theme::typeface::BASE);
    let mono = egui::FontId::proportional(crate::theme::typeface::BASE);
    // A column: its head, or its longest cell (digits are all as wide).
    let digit = crate::fonts::layout_width(ui, "0", &mono);
    let widths: Vec<f32> = table
        .heads
        .iter()
        .enumerate()
        .map(|(c, head)| {
            let longest = table.tables.iter().flat_map(|(_, rows)| rows).map(|row| row[c].chars().count()).max().unwrap_or(0);
            (crate::fonts::layout_width(ui, head, &text).max(longest as f32 * digit) + CELL_EXTRA).ceil()
        })
        .collect();
    let rights: Vec<f32> = widths.iter().scan(0.0, |at, w| {
        *at += w;
        Some(*at - size::CELL_PADDING)
    }).collect();
    let full = ui.available_rect_before_wrap();
    ui.spacing_mut().item_spacing.y = 0.0;
    let (band, _) = ui.allocate_exact_size(egui::vec2(full.width(), ROW_HEIGHT), Sense::hover());
    for (head, right) in table.heads.iter().zip(&rights) {
        ui.painter().text(egui::pos2(band.left() + right, band.center().y), egui::Align2::RIGHT_CENTER, *head, text.clone(), p.pencil);
    }
    ui.painter().hline(band.x_range(), band.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
    let caption_font = crate::fonts::bold_id(crate::theme::typeface::BASE);
    let mut area = egui::ScrollArea::vertical().id_salt(("points", table.noun)).auto_shrink([false, false]);
    if let Some(line) = scroll_to {
        // The line in the middle of the view.
        area = area.vertical_scroll_offset((line as f32 * ROW_HEIGHT - (ui.available_height() - ROW_HEIGHT) / 2.0).max(0.0));
    }
    area.show_rows(ui, ROW_HEIGHT, lines.len(), |ui, range| {
        for (index, line) in lines[range.clone()].iter().enumerate().map(|(k, line)| (range.start + k, line)) {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
            let row = match line {
                Line::Point(row) => row,
                Line::Title(title) => {
                    // A caption in sentence case, at the foot of its line:
                    // it belongs to the rows under it.
                    let at = egui::pos2(rect.left() + size::CELL_PADDING, rect.bottom() - size::CONTROL_GAP);
                    let galley = ui.painter().layout_no_wrap(title.to_string(), caption_font.clone(), p.ink);
                    ui.painter().galley(at - egui::vec2(0.0, galley.size().y), galley, p.ink);
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, *title));
                    continue;
                }
            };
            if response.hovered() {
                hovered = Some(index);
            }
            if response.hovered() || probe == Some(index) {
                ui.painter().rect_filled(rect, 0.0, p.hover);
            }
            // With the keys, the row's outline in the edge grey, as a field's.
            if response.has_focus() {
                ui.painter().add(crate::widgets::focus_border(p, rect, egui::CornerRadius::ZERO));
            }
            // The column under the pointer; beside them all, the whole row.
            let cell_at = |x: f32| rights.iter().position(|right| x <= rect.left() + right + size::CELL_PADDING);
            if response.clicked() {
                clicked = true;
                let at = response.interact_pointer_pos().and_then(|q| cell_at(q.x));
                let (from, to) = at.map_or((0, row.len() - 1), |k| (k, k));
                let extend = ui.input(|i| i.modifiers.shift);
                *selection = match (*selection, extend) {
                    (Some((began, _)), true) => Some((began, (index, to))),
                    _ => Some(((index, from), (index, to))),
                };
            }
            if let Some(((a, b), (c, d))) = *selection {
                if (a.min(c)..=a.max(c)).contains(&index) {
                    for k in b.min(d)..=b.max(d).min(row.len() - 1) {
                        let left = if k == 0 { 0.0 } else { rights[k - 1] + size::CELL_PADDING };
                        let cell = egui::Rect::from_min_max(egui::pos2(rect.left() + left, rect.top()), egui::pos2(rect.left() + rights[k] + size::CELL_PADDING, rect.bottom()));
                        ui.painter().rect_filled(cell, 0.0, p.selected);
                    }
                }
            }
            for (cell, right) in row.iter().zip(&rights) {
                ui.painter().text(egui::pos2(rect.left() + right, rect.center().y), egui::Align2::RIGHT_CENTER, cell, mono.clone(), p.ink);
            }
            // Painted: the row's text for a screen reader.
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, row.join(" ")));
        }
    });
    (clicked, hovered)
}

impl App {
    /// The cells of a tolerance search's row: its settings, the fit it
    /// ended on, its effort; the Run column names it.
    pub(crate) fn search_cells(&self, search: &Search) -> Option<Vec<(Cell, String)>> {
        let run = self.projects.search_as_run(search, true)?;
        let mut cells = row(&run, self.projects.of_row(run.airfoil));
        // Sorted by its number: Search 2 before Search 10.
        let name = format!("Search {}", search.number);
        cells[0] = (Cell::Keyed(search.number.into(), name.clone()), name);
        Some(cells)
    }

    /// The visible rows in table order, with their cells: the runs of their
    /// own and the tolerance searches, sorted; below an open search, its
    /// runs that pass the filters, sorted the same way. A search shows when
    /// it or one of its runs passes the filters.
    #[cfg(test)]
    pub(crate) fn visible_rows(&self) -> Vec<(Row, Vec<(Cell, String)>)> {
        self.build_rows().rows.into_iter().map(|(row, cells)| (row, cells.to_vec())).collect()
    }

    /// The same, the rows of runs and searches alone: the airfoils' rows,
    /// the folders they stand in, left out.
    #[cfg(test)]
    pub(crate) fn run_rows(&self) -> Vec<(Row, Vec<(Cell, String)>)> {
        self.visible_rows().into_iter().filter(|(row, _)| !matches!(row, Row::Airfoil(_))).collect()
    }

    /// Every run that passes the filters, the runs of searches open or not
    /// (what the runs plot shows), by number.
    fn filtered_runs(&self) -> Vec<(u32, crate::log::Cells)> {
        let filters = self.explorer.filters.matcher(None);
        let mut made = self.explorer.row_cells.borrow_mut();
        made.keep_for_point();
        let mut rows: Vec<_> = self.projects.runs().iter().map(|r| (r.number, self.run_row_cells(&mut made, r))).filter(|(_, c)| filters.shows(c)).collect();
        drop(made);
        self.sort_rows(&mut rows);
        rows
    }

    /// Opens or closes a search's row.
    pub fn toggle_search(&mut self, search: u32, open: bool) {
        if open {
            self.explorer.expanded.insert(search);
        } else {
            self.explorer.expanded.remove(&search);
        }
    }

    /// Opens or closes an airfoil's row.
    pub fn toggle_airfoil(&mut self, airfoil: AirfoilKey, open: bool) {
        if open {
            self.explorer.open_airfoils.insert(airfoil);
        } else {
            self.explorer.open_airfoils.remove(&airfoil);
        }
    }

    /// Opens the rows `row` stands inside, so the log lists it: a fit's
    /// search, and the airfoil of a run or search.
    pub fn open_to(&mut self, row: Row) {
        let (search, airfoil) = match row {
            Row::Run(n) => self.projects.run(n).map_or((None, None), |r| (r.search, Some(r.airfoil))),
            Row::Search(s) => (None, self.projects.search(s).map(|s| s.airfoil)),
            Row::Airfoil(_) => (None, None),
        };
        if let Some(search) = search {
            self.toggle_search(search, true);
        }
        if let Some(airfoil) = airfoil {
            self.toggle_airfoil(airfoil, true);
        }
    }

    fn sort_rows<K>(&self, rows: &mut [(K, crate::log::Cells)]) {
        let (column, ascending) = self.explorer.sort;
        rows.sort_by(|a, b| {
            let (x, y) = (&a.1[column], &b.1[column]);
            match (x.0 == Cell::Empty, y.0 == Cell::Empty) {
                (true, true) => std::cmp::Ordering::Equal,
                (true, false) => std::cmp::Ordering::Greater,
                (false, true) => std::cmp::Ordering::Less,
                _ => {
                    let o = compare(x, y);
                    if ascending {
                        o
                    } else {
                        o.reverse()
                    }
                }
            }
        });
    }

    /// Adds a fit of an airfoil of the project as a run, fitted on `cut`,
    /// with the settings as they were set. A fit of that airfoil, cut and
    /// settings again takes the earlier run's place and number
    /// ([`Run::same_fit`]); Ok(false) when a cancelled fit would replace a
    /// finished run. An error, the project unchanged, when the project has
    /// no number left to give.
    #[allow(clippy::too_many_arguments)]
    pub fn add_run(
        &mut self,
        airfoil: AirfoilKey,
        config: &SplineConfig,
        opt: &OptimizationConfig,
        cut: Option<Cut>,
        fit: FitResult,
        history: Vec<IterationRecord>,
        replot: bool,
    ) -> spline_airfoil_designer::Result<bool> {
        let _s = crate::perf::span("add_run");
        let Some(file) = self.projects.file.as_mut() else { return Ok(false) };
        let mut run = Run {
            number: 0,
            airfoil,
            search: None,
            timestamp: spline_airfoil_designer::project::now_iso(),
            spline_config: config.clone(),
            optimization_config: opt.clone(),
            cut,
            result: fit,
            loss_history: history,
            transform: None,
        };
        let existing = file.runs.iter().position(|r| r.same_fit(&run));
        if run.result.cancelled && existing.is_some_and(|i| !file.runs[i].result.cancelled) {
            return Ok(false);
        }
        match existing {
            Some(i) => {
                run.number = file.runs[i].number;
                file.runs[i] = Arc::new(run);
            }
            None => {
                // The largest number yet: the runs stay in their order.
                run.number = file.take_run_number()?;
                file.runs.push(Arc::new(run));
            }
        }
        let number = existing.map_or_else(|| file.runs.last().map_or(0, |r| r.number), |i| file.runs[i].number);
        // The log, following a job of several fits, follows it.
        self.explorer.follow.added(number);
        // The fit of the airfoil on screen is the one shown, and its
        // airfoil's folder opens to list it.
        if self.projects.of_current(airfoil) {
            self.projects.shown_run = Some(number);
            self.toggle_airfoil(airfoil, true);
        }
        self.projects.modified = true;
        self.projects.touch();
        self.retain_selection();
        if replot {
            self.explorer.forget_points();
            self.refresh_comparison();
        }
        Ok(true)
    }

    /// Keeps the selection to the runs and searches the project has.
    pub(crate) fn retain_selection(&mut self) {
        if self.projects.selected.is_empty() {
            return;
        }
        let file = &self.projects.file;
        let holds = |row: &Row| {
            file.as_ref().is_some_and(|f| match *row {
                Row::Run(n) => f.run(n).is_some(),
                Row::Search(n) => f.search(n).is_some(),
                Row::Airfoil(key) => f.airfoil(key).is_some(),
            })
        };
        self.projects.selected.retain(holds);
    }

    /// Sets the sidebar to a run's settings, as they were set (one undo
    /// step).
    pub fn apply_run_settings(&mut self, run: &Run) {
        self.as_one_step(|app| app.settings.apply_run(run));
    }

    /// Shows a run's fit and history, on the airfoil it fitted, cut into
    /// the run's own sections ([`ProjectFile::sections_of`]): the report of
    /// the fit measures it against them. A transformed run's curve and
    /// sections are shown through its transform ([`Run::shown_result`]),
    /// so everything drawn, measured, exported or copied of it is.
    pub fn show_run(&mut self, run: &Run) {
        if !self.projects.of_current(run.airfoil) && !self.show_airfoil(run.airfoil) {
            return;
        }
        let sections = self.projects.file.as_ref().and_then(|f| f.sections_of(run).ok());
        // An airfoil the run's settings cannot cut stays as it is on screen.
        if let Some(sections) = sections {
            // The points as this run shows them: another run of the
            // airfoil may show them through another transform, or none.
            if self.main_plot.data() != sections.coordinates.as_slice() {
                self.main_plot.set_data(&sections.coordinates);
            }
            self.airfoil = Some(sections);
        }
        // Its curve in its own frame: mapped by its transform, as its
        // sections are.
        self.fit = Some(run.shown_result().into_owned());
        self.projects.shown_run = Some(run.number);
        self.loss.set_data(run.loss_history.iter().map(|r| (r.iteration, r.elapsed_seconds, r.error)).collect());
        self.show_current_fit();
    }

    pub(crate) fn load_settings(&mut self, row: Row) {
        if self.fitting() {
            return self.set_status("Cancel the fit (Esc) to load a run's settings");
        }
        // A search's row: the tolerance settings it ran with.
        if let Some(search) = row.search().and_then(|s| self.projects.search(s)).cloned() {
            let Some(settings) = self.projects.search_as_run(&search, false) else { return };
            let result = self.projects.search_result(&search).cloned();
            self.apply_run_settings(&settings);
            if let Some(run) = result {
                self.show_run(&run);
            }
            let c = &search.spline_config;
            return self.set_status(format!(
                "Applied the settings of search {} (tolerance {}, from {} control points, degree {}, {} sections)",
                search.number,
                number(search.tolerance(), ".2e"),
                c.num_control_points,
                c.degree,
                c.num_sections
            ));
        }
        let Some(run) = self.projects.run_of_row(row).cloned() else { return };
        self.apply_run_settings(&run);
        self.show_run(&run);
        self.set_status(format!(
            "Applied the settings of run {} ({}, degree {}, {} control points, {} sections)",
            run.number,
            run.optimization_config.optimizer.display_name(),
            run.spline_config.degree,
            run.spline_config.num_control_points,
            run.spline_config.num_sections
        ));
    }

    /// What deleting the selected rows removes ([`Self::delete_rows`]),
    /// counted before it does: the runs of the airfoils of airfoil rows,
    /// and the other runs and searches that go.
    pub(crate) fn removal(&self) -> Removal {
        self.removal_of(&self.projects.selected)
    }

    /// What deleting `rows` removes: every run of an airfoil's row, the
    /// other runs and searches that go; the airfoils themselves only when
    /// asked to remove them ([`Self::delete_rows`]).
    pub(crate) fn removal_of(&self, rows: &BTreeSet<Row>) -> Removal {
        let searches: BTreeSet<u32> = rows.iter().filter_map(|row| row.search()).collect();
        let airfoils: BTreeSet<AirfoilKey> = rows.iter().filter_map(|row| row.airfoil()).collect();
        let mut removal = Removal { airfoils: airfoils.iter().copied().collect(), ..Removal::default() };
        let mut kept_fits = HashSet::new();
        for r in self.projects.runs() {
            if airfoils.contains(&r.airfoil) {
                removal.own_runs += 1;
            } else if goes(r, rows, &searches, &airfoils) {
                removal.other_runs += 1;
            } else if let Some(s) = r.search {
                kept_fits.insert(s);
            }
        }
        removal.other_searches = self.projects.searches().iter().filter(|s| !airfoils.contains(&s.airfoil) && !kept_fits.contains(&s.number)).count();
        removal
    }

    /// Deletes the selected runs, and the selected searches with their
    /// runs, and every run and search of a selected airfoil, which stays:
    /// runs never take their airfoil along. Edit > Restore deleted runs
    /// gives them back.
    pub fn delete_selected_runs(&mut self) {
        let rows = self.projects.selected.clone();
        self.delete_rows(&rows, false);
    }

    /// Removes the selected airfoils from the project with their runs and
    /// searches, and the other runs and searches selected.
    pub fn remove_selected_airfoils(&mut self) {
        let rows = self.projects.selected.clone();
        self.delete_rows(&rows, true);
    }

    /// Removes the airfoil on screen from the project, with its runs and
    /// searches; Edit > Restore deleted runs brings them back.
    pub fn remove_current_airfoil(&mut self) {
        if let Some(key) = self.projects.current {
            self.delete_rows(&BTreeSet::from([Row::Airfoil(key)]), true);
        }
    }

    /// Deletes every run and search of the airfoil on screen, which stays.
    pub fn delete_runs_of_current_airfoil(&mut self) {
        if let Some(key) = self.projects.current {
            self.delete_rows(&BTreeSet::from([Row::Airfoil(key)]), false);
        }
    }

    /// Deletes the runs of `rows`, and their searches with their runs; an
    /// airfoil's row, every run and search of the airfoil. The airfoils go
    /// too only with `remove_airfoils`: an airfoil goes only where the
    /// user asked to remove it, and stays, with its points, when its last
    /// run goes. A search left without runs goes too; one that stays
    /// without the fit it ended on shows its last. One deletion, which
    /// Edit > Restore deleted runs gives back; the selection keeps what
    /// stays.
    pub(crate) fn delete_rows(&mut self, rows: &BTreeSet<Row>, remove_airfoils: bool) {
        let Some(file) = self.projects.file.as_mut() else { return };
        let searches: BTreeSet<u32> = rows.iter().filter_map(|row| row.search()).collect();
        let airfoils: BTreeSet<AirfoilKey> = rows.iter().filter_map(|row| row.airfoil()).collect();
        let mut removed = Deleted::default();
        if remove_airfoils {
            (removed.airfoils, file.airfoils) = std::mem::take(&mut file.airfoils).into_iter().partition(|a| airfoils.contains(&a.key));
        }
        (removed.runs, file.runs) = std::mem::take(&mut file.runs).into_iter().partition(|r| goes(r, rows, &searches, &airfoils));
        let with_fits: HashSet<u32> = file.runs.iter().filter_map(|r| r.search).collect();
        (removed.searches, file.searches) = std::mem::take(&mut file.searches)
            .into_iter()
            .partition(|s| !with_fits.contains(&s.number) || airfoils.contains(&s.airfoil));
        let gone: HashSet<u32> = removed.runs.iter().map(|r| r.number).collect();
        for search in &mut file.searches {
            if let Some(fit) = search.ended_on.filter(|f| gone.contains(f)) {
                Arc::make_mut(search).ended_on = None;
                removed.ended_on.push((search.number, fit));
            }
        }
        if removed.is_empty() {
            return;
        }
        let (k, n, a) = (removed.runs.len(), removed.searches.len(), removed.airfoils.len());
        let first_name = removed.airfoils.first().map(|a| a.outline.display_name().to_string());
        // The airfoil that took the place of a removed one on screen, else
        // the one before it, comes on screen.
        let next = self.projects.current.filter(|c| remove_airfoils && airfoils.contains(c)).map(|c| {
            let at = file.airfoils.partition_point(|x| x.key < c);
            file.airfoils.get(at).or(file.airfoils.last()).map(|x| x.key)
        });
        if self.projects.shown_run.is_some_and(|r| gone.contains(&r)) {
            self.fit = None;
            self.projects.shown_run = None;
            self.main_plot.clear_items();
            self.loss.reset();
        }
        self.projects.deleted.push(removed);
        self.projects.modified = true;
        self.projects.touch();
        self.retain_selection();
        match next {
            Some(Some(key)) => self.switch_airfoil(key),
            Some(None) => self.clear_airfoil(),
            None => {}
        }
        self.explorer.forget_points();
        self.refresh_comparison();
        if a > 0 {
            let batch = self.projects.deleted.last().expect("pushed above");
            let own = batch.runs.iter().filter(|r| airfoils.contains(&r.airfoil)).count();
            let other_searches = batch.searches.iter().filter(|s| !airfoils.contains(&s.airfoil)).count();
            let removal = Removal { airfoils: airfoils.into_iter().collect(), own_runs: own, other_runs: k - own, other_searches };
            let words = removal.words(&first_name.unwrap_or_default());
            return self.set_status(format!("Removed {words} from the project. Edit > Restore deleted runs brings them back."));
        }
        let searches = match n {
            0 => String::new(),
            1 => " and 1 tolerance search".into(),
            n => format!(" and {n} tolerance searches"),
        };
        self.set_status(format!("Deleted {k} run{}{searches}. Edit > Restore deleted runs brings them back.", if k == 1 { "" } else { "s" }));
    }

    /// Brings back what the latest deletion took away, each item to its
    /// place by its number, and selects it.
    pub fn restore_deleted_runs(&mut self) {
        let (Some(batch), Some(file)) = (self.projects.deleted.pop(), self.projects.file.as_mut()) else { return };
        let k = batch.runs.len();
        self.projects.selected.clear();
        let airfoil = batch.airfoils.first().map(|a| (a.key, a.outline.display_name().to_string()));
        for airfoil in batch.airfoils {
            insert_by(&mut file.airfoils, airfoil, |a| a.key);
        }
        let restored: BTreeSet<u32> = batch.searches.iter().map(|s| s.number).collect();
        for search in batch.searches {
            self.projects.selected.insert(Row::Search(search.number));
            insert_by(&mut file.searches, search, |s| s.number);
        }
        for run in batch.runs {
            if !run.search.is_some_and(|s| restored.contains(&s)) {
                self.projects.selected.insert(Row::Run(run.number));
            }
            insert_by(&mut file.runs, run, |r| r.number);
        }
        // A search ends on its fit again.
        for (search, fit) in batch.ended_on {
            if let Ok(i) = file.searches.binary_search_by_key(&search, |s| s.number) {
                Arc::make_mut(&mut file.searches[i]).ended_on = Some(fit);
            }
        }
        self.projects.modified = true;
        self.projects.touch();
        self.explorer.forget_points();
        self.refresh_comparison();
        let runs = format!("{k} run{}", if k == 1 { "" } else { "s" });
        match airfoil {
            // A removed airfoil is back on screen.
            Some((key, name)) => {
                self.switch_airfoil(key);
                self.set_status(format!("Restored {name} and its {runs}"));
            }
            None => self.set_status(format!("Restored {runs}")),
        }
    }

    /// Redraws the comparison plot from the visible runs.
    pub fn refresh_comparison(&mut self) {
        let _s = crate::perf::span("refresh_comparison");
        // While a sweep is on, or runs, the chart follows it.
        self.sweep_key = self.sweep_chart_key();
        if let Some(chart) = self.sweep_chart() {
            return self.draw_sweep_chart(chart);
        }
        let (x_axis, yc) = (self.explorer.x_axis, self.explorer.y_column);
        // Every run, also those of searches not open in the table.
        let rows_span = crate::perf::span("refresh.rows");
        let rows = self.filtered_runs();
        drop(rows_span);
        let points_span = crate::perf::span("refresh.points");
        // A run with nothing in a column plotted is left out: the rows
        // plotted, their cells shared with the log's.
        let x_column = match x_axis {
            XAxis::Column(c) => Some(c),
            XAxis::Sorted => None,
        };
        let rows: Vec<(u32, crate::log::Cells)> = rows
            .into_iter()
            .filter(|(_, cells)| x_column.is_none_or(|c| cells[c].0 != Cell::Empty) && cells[yc].0 != Cell::Empty)
            .collect();
        // A column's values along an axis: its numbers, or, where it holds
        // text (yes and no too), the place of each text in their list sorted
        // as the table sorts them (dates by their instant), with the texts
        // as the axis' labels.
        let along = |column: usize| -> (Vec<f64>, Option<Vec<(f64, String)>>) {
            let values = || rows.iter().map(|(_, cells)| &cells[column]);
            if values().all(|v| v.0.is_number()) {
                return (values().map(|v| v.0.number().unwrap()).collect(), None);
            }
            let mut texts: Vec<&(Cell, String)> = values().map(|v| (v.1.as_str(), v)).collect::<BTreeMap<_, _>>().into_values().collect();
            texts.sort_by(|a, b| compare(a, b));
            let labels: Vec<&str> = texts.iter().map(|v| v.1.as_str()).collect();
            let place: std::collections::HashMap<&str, usize> = labels.iter().enumerate().map(|(i, l)| (*l, i)).collect();
            let ticks = labels.iter().enumerate().map(|(i, l)| (i as f64, l.to_string())).collect();
            (values().map(|v| place[v.1.as_str()] as f64).collect(), Some(ticks))
        };
        let (ys, y_ticks) = along(yc);
        let (xs, ticks) = match x_column {
            Some(xc) => along(xc),
            // Sorted: each run's place among the y values, from 1; runs of
            // one value in the table's order.
            None => {
                let mut order: Vec<usize> = (0..ys.len()).collect();
                order.sort_by(|&a, &b| ys[a].total_cmp(&ys[b]));
                let mut place = vec![0.0; ys.len()];
                for (rank, &i) in order.iter().enumerate() {
                    place[i] = (rank + 1) as f64;
                }
                (place, None)
            }
        };
        // The rows in the order of their points, along x and then up.
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by(|&a, &b| xs[a].total_cmp(&xs[b]).then(ys[a].total_cmp(&ys[b])));
        let xy: Vec<(u32, [f64; 2])> = order.iter().map(|&i| (rows[i].0, [xs[i], ys[i]])).collect();
        drop(points_span);
        let labels_span = crate::perf::span("refresh.labels");
        // "max deviation", but "RMS deviation".
        let lower = |name: &str| if name.starts_with("RMS") { name.to_string() } else { name.to_lowercase() };
        let y_name = COLUMNS[yc].name;
        let c = &mut self.comparison;
        c.x_label = match x_axis {
            XAxis::Column(xc) => COLUMNS[xc].name.into(),
            XAxis::Sorted => format!("Runs sorted by {}", lower(y_name)),
        };
        c.y_label = y_name.into();
        let x_log = matches!(x_axis, XAxis::Column(xc) if COLUMNS[xc].log);
        c.log_x = x_log && ticks.is_none() && xy.iter().all(|p| p.1[0] > 0.0);
        c.log_y = COLUMNS[yc].log && y_ticks.is_none() && xy.iter().all(|p| p.1[1] > 0.0);
        // The runs' shared tolerance (of their search), where the y axis is
        // the metric it limits.
        let y = y_name;
        let projects = &self.projects;
        let tolerance_of = |number: u32| {
            let run = projects.run(number)?;
            match run.search.and_then(|s| projects.search(s)) {
                Some(search) => {
                    let o = &search.optimization_config;
                    o.tolerance.filter(|_| y == o.tolerance_metric.name())
                }
                None => run.optimization_config.tolerance.filter(|_| y == "Max deviation"),
            }
        };
        let tolerances: BTreeSet<u64> = xy.iter().map(|(number, _)| tolerance_of(*number).map_or(u64::MAX, f64::to_bits)).collect();
        c.tolerance = match tolerances.into_iter().collect::<Vec<_>>()[..] {
            [bits] if bits != u64::MAX => Some(f64::from_bits(bits)),
            _ => None,
        };
        // Each point's tooltip, said when it is hovered: "Run 12: 2 × 30
        // control points, max deviation 8.71e-06", the control points as the
        // readout writes them ("13, 12" where the sections differ), the y
        // value as the cell's text for text, a number as a readout shows it.
        let texts = y_ticks.is_some();
        let named = lower(y_name);
        let said: Vec<(u32, crate::log::Cells, f64)> = order.iter().map(|&i| (rows[i].0, rows[i].1.clone(), ys[i])).collect();
        c.labels = crate::plots::Labels::new(said.len(), move |i| {
            let (number, cells, y) = &said[i];
            let value = match (texts, y.fract() == 0.0) {
                (true, _) => cells[yc].1.clone(),
                (false, true) => format!("{y}"),
                (false, false) => spline_airfoil_designer::formatting::format_error(*y),
            };
            let counts = match &cells[crate::runs::CONTROL_POINTS_COLUMN].0 {
                Cell::Counts(counts) => crate::sidebar::count_text(counts),
                _ => String::new(),
            };
            format!("Run {number}: {counts} control points, {named} {value}")
        });
        c.ticks = ticks;
        c.y_ticks = y_ticks;
        drop(labels_span);
        let set_span = crate::perf::span("refresh.set");
        c.hold_moved = self.explorer.follow.active();
        c.set(xy.iter().map(|p| p.1).collect(), x_axis == XAxis::Sorted);
        // Runs that differ only in the setting along x are a series (a
        // sweep's), and the fits of a search are one: each is joined by a
        // line. Along a result, or sorted, nothing is.
        let settings = crate::runs::setting_columns();
        let along_setting = x_column.filter(|c| settings.contains(c));
        // Each point's run as the project holds it.
        let runs: Vec<Option<&Run>> = xy.iter().map(|(number, _)| projects.run(*number)).collect();
        if let Some(xc) = along_setting {
            let _series = crate::perf::span("refresh.series");
            // A search's fits by its number; the other runs by their
            // settings' texts, first by one of them (the airfoil's name,
            // unless along x), so that only runs alike in it are compared
            // in all.
            let first = if xc != crate::runs::AIRFOIL_COLUMN && settings.contains(&crate::runs::AIRFOIL_COLUMN) {
                crate::runs::AIRFOIL_COLUMN
            } else {
                settings.iter().copied().find(|&c| c != xc).unwrap_or(xc)
            };
            let mut searches: std::collections::HashMap<u32, Vec<usize>> = std::collections::HashMap::new();
            let mut alike: std::collections::HashMap<&str, Vec<usize>> = std::collections::HashMap::new();
            for (i, &k) in order.iter().enumerate() {
                match runs[i].map(|r| r.search) {
                    Some(Some(search)) => searches.entry(search).or_default().push(i),
                    Some(None) => alike.entry(rows[k].1[first].1.as_str()).or_default().push(i),
                    None => {}
                }
            }
            let mut series: Vec<Vec<usize>> = searches.into_values().filter(|g| g.len() >= 2).collect();
            for points in alike.into_values().filter(|g| g.len() >= 2) {
                let mut groups: std::collections::HashMap<Vec<&str>, Vec<usize>> = std::collections::HashMap::new();
                for i in points {
                    let key = settings.iter().filter(|&&c| c != xc).map(|&c| rows[order[i]].1[c].1.as_str()).collect();
                    groups.entry(key).or_default().push(i);
                }
                series.extend(groups.into_values().filter(|g| g.len() >= 2));
            }
            series.sort_unstable_by_key(|g| g[0]);
            c.series = series;
        }
        c.exceptions = runs.iter().enumerate().filter(|(_, r)| r.and_then(crate::runs::run_attention).is_some_and(|a| a.alert())).map(|(i, _)| i).collect();
        drop(set_span);
        let outlines_span = crate::perf::span("refresh.outlines");
        let profiles = self.explorer.profiles;
        c.airfoils = runs.iter().map(|r| r.and_then(|r| projects.airfoil_arc(r.airfoil)).filter(|_| profiles).cloned()).collect();
        drop(outlines_span);
        let _places = crate::perf::span("refresh.places");
        // Where each run's point is, and each search's fits': a change of
        // the selection or the shown run marks them without going through
        // every run.
        let mut places = PointPlaces::default();
        for (i, (number, _)) in xy.iter().enumerate() {
            places.runs.insert(*number, i);
            if let Some(search) = runs[i].and_then(|r| r.search) {
                places.searches.entry(search).or_default().push(i);
            }
        }
        self.explorer.points = Some(xy);
        self.explorer.point_places = places;
        self.mark_selection();
    }

    /// Marks the selected runs' points (a selected search's, its fits') and
    /// the shown run's: as many lookups as runs selected.
    pub(crate) fn mark_selection(&mut self) {
        if self.explorer.points.is_none() {
            return self.refresh_comparison();
        }
        let points = self.explorer.points.as_ref().unwrap();
        let places = &self.explorer.point_places;
        let mut marked: Vec<usize> = Vec::new();
        for row in &self.projects.selected {
            match row {
                Row::Run(number) => marked.extend(places.runs.get(number)),
                Row::Search(search) => marked.extend(places.searches.get(search).into_iter().flatten()),
                // The chart shows runs: an airfoil's row is the Rows' and
                // the Columns view's only.
                Row::Airfoil(_) => {}
            }
        }
        marked.sort_unstable();
        marked.dedup();
        self.comparison.marked = marked.into_iter().map(|i| points[i].1).collect();
        self.comparison.shown = self.projects.shown_run.and_then(|number| places.runs.get(&number)).map(|&i| points[i].1);
    }

    /// A click on the `index`th point of the runs plot: selects its run as
    /// a plain click on its row does, and brings the row into view.
    pub fn click_plotted_run(&mut self, index: usize) {
        let Some(number) = self.explorer.points.as_ref().and_then(|p| p.get(index)).map(|(number, _)| *number) else { return };
        // Its search opens, to show the run.
        let row = Row::Run(number);
        self.open_to(row);
        self.click_run(row, &[row], egui::Modifiers::NONE);
        self.explorer.reveal = true;
    }

    pub(crate) fn on_selection_changed(&mut self) {
        if self.projects.selected.len() == 1 {
            let row = *self.projects.selected.iter().next().unwrap();
            // A search shows the fit it ended on. While fitting the log
            // stays usable, but the fit holds the sheet.
            let run = self.projects.run_of_row(row).cloned();
            match (run, row) {
                // An airfoil's row stands for the airfoil.
                (Some(_), Row::Airfoil(_)) if self.fitting() => self.set_status("Cancel the fit (Esc) to show another airfoil"),
                (Some(_), _) if self.fitting() => self.set_status("Cancel the fit (Esc) to show another run"),
                (Some(run), _) => self.show_run(&run),
                // An airfoil without runs: its points, not fitted yet.
                (None, Row::Airfoil(key)) if !self.projects.of_current(key) || self.projects.shown_run.is_some() => {
                    if self.fitting() {
                        self.set_status("Cancel the fit (Esc) to show another airfoil");
                    } else {
                        self.switch_airfoil(key);
                    }
                }
                (None, _) => {}
            }
        }
        self.mark_selection();
    }

    /// The table of points of tab `tab`: the coordinates of the airfoil on
    /// screen as it is loaded (with the decimals of its file), or the
    /// control points of the fit on screen, a section after the other (a
    /// junction's point ends one and begins the next). Made when its points
    /// change, not on every frame.
    pub(crate) fn point_table(&mut self, tab: usize) -> std::rc::Rc<PointTable> {
        use std::hash::{Hash, Hasher};
        let mut of = std::collections::hash_map::DefaultHasher::new();
        (tab, spline_airfoil_designer::formatting::decimal_point()).hash(&mut of);
        let bits = |points: &[spline_airfoil_designer::Vec2], of: &mut std::collections::hash_map::DefaultHasher| {
            points.len().hash(of);
            points.iter().for_each(|q| (q.x.to_bits(), q.y.to_bits()).hash(of));
        };
        let name = self.airfoil.as_ref().map(|a| a.display_name().to_string());
        name.hash(&mut of);
        match (tab, &self.airfoil, &self.fit) {
            (1, Some(a), _) => (a.precision, bits(&a.coordinates, &mut of)).hash(&mut of),
            (2, _, Some(f)) => (f.degree, f.section_control_points.iter().for_each(|s| bits(s, &mut of))).hash(&mut of),
            _ => {}
        }
        let key = of.finish();
        if let Some((_, table)) = self.explorer.point_table.as_ref().filter(|(k, _)| *k == key) {
            return table.clone();
        }
        // With as many decimals; a value that is nothing at those decimals
        // is written without the sign its rounding left it.
        let fixed = |v: f64, decimals: usize| {
            let text = number(v, &format!(".{decimals}f"));
            let nothing = text.starts_with('-') && text[1..].chars().all(|c| !c.is_ascii_digit() || c == '0');
            if nothing { text[1..].to_string() } else { text }
        };
        let named = |about: String| name.as_ref().map_or(String::new(), |n| format!("{n}: {about}"));
        let table = match tab {
            1 => {
                let decimals = self.airfoil.as_ref().map_or(0, |a| a.precision.clamp(0, 16) as usize);
                let points = self.airfoil.as_ref().map_or(&[][..], |a| &a.coordinates[..]);
                let rows: Vec<Vec<String>> =
                    points.iter().enumerate().map(|(i, q)| vec![(i + 1).to_string(), fixed(q.x, decimals), fixed(q.y, decimals)]).collect();
                PointTable {
                    heads: vec!["Point", "x", "y"],
                    tables: if rows.is_empty() { vec![] } else { vec![(None, rows)] },
                    about: if points.is_empty() { String::new() } else { named(format!("{} points", points.len())) },
                    hint: "Open or create an airfoil to see its coordinates",
                    noun: "points",
                }
            }
            _ => {
                let sections = self.fit.as_ref().map_or(&[][..], |f| &f.section_control_points[..]);
                // A table a section, so that no row has to say which it is of.
                let tables = sections
                    .iter()
                    .enumerate()
                    .map(|(s, points)| {
                        let rows = points
                            .iter()
                            .enumerate()
                            .map(|(i, q)| vec![(i + 1).to_string(), fixed(q.x, CONTROL_POINT_DECIMALS), fixed(q.y, CONTROL_POINT_DECIMALS)])
                            .collect();
                        (Some(format!("Section {}", s + 1)), rows)
                    })
                    .collect();
                let counts: Vec<usize> = sections.iter().map(Vec::len).collect();
                let about = match &self.fit {
                    Some(f) => named(format!("degree {}, {} control points", f.degree, crate::sidebar::count_text(&counts))),
                    None => String::new(),
                };
                PointTable { heads: vec!["Point", "x", "y"], tables, about, hint: "Fit the airfoil to see the control points of its curve", noun: "control points" }
            }
        };
        let table = std::rc::Rc::new(table);
        self.explorer.point_table = Some((key, table.clone()));
        // Other points: what was selected of the last ones is not of these.
        self.explorer.point_selection = None;
        table
    }

    /// Copies the table of points as text. True when it is copied.
    pub(crate) fn copy_points(&mut self, ctx: &egui::Context, table: &PointTable) -> bool {
        match crate::parent::copy_text(ctx, table.text()) {
            Ok(()) => self.set_status(format!("Copied {} {}", table.len(), table.noun)),
            Err(e) => {
                self.fail(format!("Could not copy the {}: {}", table.noun, crate::messages::lower_first(&e)));
                return false;
            }
        }
        true
    }

    /// The report's Points tab: the choice of the data or the control
    /// points, a line saying what they are of, and their table down to the
    /// tab's end. Its copy icon is in the tab row (crate::report).
    pub(crate) fn points_view(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        let mut kind = self.point_kind;
        let items = [(0, crate::report::POINT_KINDS[0], "The airfoil's points as read"), (1, crate::report::POINT_KINDS[1], "The control points of the shown fit")];
        if widgets::segmented(ui, &p, &mut kind, &items, ui.available_width()) {
            self.set_point_kind(kind);
        }
        let table = self.point_table(self.point_kind + 1);
        if !table.about.is_empty() {
            ui.add(egui::Label::new(RichText::new(table.about.clone()).color(p.pencil)).truncate());
        }
        let height = ui.available_height().max(80.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
        self.explorer.points_rect = rect;
        let radius = egui::CornerRadius::ZERO;
        ui.painter().rect_filled(rect, radius, p.sheet);
        if table.len() == 0 {
            crate::plots::centred_hint(ui.painter(), rect, table.hint, p.pencil, size::INSET);
        } else {
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(1.0)));
            inside.set_clip_rect(rect.shrink(1.0));
            let scroll_to = self.explorer.points_scroll_to.take();
            // The data's rows are the probe's points, a line each.
            let data = self.point_kind == 0;
            let probe = self.probe.shown().filter(|_| data);
            self.explorer.points_probe = probe;
            let (clicked, hovered) = point_grid(&mut inside, &p, &table, &mut self.explorer.point_selection, scroll_to, probe);
            if let Some(i) = hovered.filter(|_| data) {
                self.probe.hovered(i);
            }
            // The table has the keys from a click in it to a click elsewhere.
            let pressed = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
            if clicked {
                self.explorer.points_have_keys = true;
            } else if pressed.is_some_and(|at| !rect.contains(at)) {
                self.explorer.points_have_keys = false;
            }
        }
        if self.explorer.points_have_keys && !self.typing(ui.ctx()) {
            // Ctrl+A selects every cell, Ctrl+C copies the selected ones.
            if ui.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::A))) {
                self.explorer.point_selection = table.everything();
            }
            let copy = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
            if let (true, Some(selection)) = (copy, self.explorer.point_selection) {
                let (text, count) = table.selected_text(selection);
                ui.ctx().copy_text(text);
                self.set_status(format!("Copied {count} value{}", if count == 1 { "" } else { "s" }));
            }
        }
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
    }

    /// Selects one run (or a search's row), as a plain click on it does:
    /// it shows in the plots, on its airfoil, and in the info box.
    pub fn select_run(&mut self, row: Row) {
        self.click_run(row, &[row], egui::Modifiers::NONE);
    }

    /// The first row of the run table that shows a run, and that run (a
    /// search's row: the fit it ended on; an airfoil's, its best run): an
    /// airfoil not fitted is passed over. None for a table without runs.
    pub(crate) fn first_row(&mut self) -> Option<(Row, Run)> {
        let table = self.table();
        table.order.iter().find_map(|&row| Some((row, self.projects.run_of_row(row)?.clone())))
    }

    pub(crate) fn click_run(&mut self, row: Row, order: &[Row], modifiers: egui::Modifiers) {
        self.explorer.current = Some(row);
        if modifiers.shift {
            if self.explorer.anchor.is_none() {
                self.explorer.anchor = Some(row);
            }
            if let Some(anchor) = self.explorer.anchor {
                let (a, b) = (order.iter().position(|x| *x == anchor), order.iter().position(|x| *x == row));
                if let (Some(a), Some(b)) = (a, b) {
                    // A range covers what lies between its ends: an open
                    // folder lists its rows there one by one, so its own
                    // row, which stands for all of them (an airfoil's for
                    // the airfoil too), is taken only as an end. A closed
                    // folder's row holds its rows, and is taken.
                    let (from, to) = (a.min(b), a.max(b));
                    let range: Vec<Row> = (from..=to).filter(|&i| i == from || i == to || !self.opens_onto(order, i)).map(|i| order[i]).collect();
                    let selected = &mut self.projects.selected;
                    if !modifiers.command {
                        selected.clear();
                    }
                    selected.extend(range);
                }
            }
        } else if modifiers.command {
            let selected = &mut self.projects.selected;
            if !selected.remove(&row) {
                selected.insert(row);
            }
            self.explorer.anchor = Some(row);
        } else {
            let selected = &mut self.projects.selected;
            selected.clear();
            selected.insert(row);
            self.explorer.anchor = Some(row);
        }
        self.on_selection_changed();
    }

    /// Whether `order[i]` is the row of an open folder: the row after it
    /// is one of its own (a run or search of the airfoil, a fit of the
    /// search).
    fn opens_onto(&self, order: &[Row], i: usize) -> bool {
        let Some(&next) = order.get(i + 1) else { return false };
        match (order[i], next) {
            (Row::Airfoil(key), Row::Run(n)) => self.projects.run(n).is_some_and(|r| r.airfoil == key),
            (Row::Airfoil(key), Row::Search(s)) => self.projects.search(s).is_some_and(|s| s.airfoil == key),
            (Row::Search(s), Row::Run(n)) => self.projects.run(n).is_some_and(|r| r.search == Some(s)),
            _ => false,
        }
    }

    /// What the info box says.
    pub(crate) fn info(&self) -> Info {
        let named = |a: &AirfoilData| (a.display_name().to_string(), a.description().map(String::from));
        // The airfoil of the one run or search selected, else the one on screen.
        let of = |key: AirfoilKey| {
            let airfoil = self.projects.file.as_ref().and_then(|f| f.airfoil(key))?;
            Some((airfoil.outline.display_name().to_string(), airfoil.outline.description().map(String::from)))
        };
        let shown = self.airfoil.as_ref().map(named);
        let k = self.projects.selected.len();
        if k == 0 {
            return Info { airfoil: shown, note: Some("Select a run to view details".into()), pairs: vec![] };
        }
        if k > 1 {
            return Info { airfoil: shown, note: Some(self.selection_words()), pairs: vec![] };
        }
        let row = *self.projects.selected.iter().next().unwrap();
        if let Some(search) = row.search().and_then(|s| self.projects.search(s)) {
            let (c, o, outcome) = (&search.spline_config, &search.optimization_config, &search.outcome);
            let start = c.num_control_points.to_string();
            let result = if outcome.cancelled {
                "cancelled"
            } else if outcome.met {
                "within the tolerance"
            } else {
                "tolerance not reached"
            };
            // Of the fit it ended on, written as the sidebar's readout.
            let ended_on = self.projects.search_result(search).map(|r| crate::sidebar::count_text(&r.result.section_counts()));
            let mut pairs = vec![
                ("Tolerance search".to_string(), search.number.to_string()),
                ("Target".to_string(), o.tolerance_metric.name().to_string()),
                ("Tolerance".to_string(), number(search.tolerance(), ".3e")),
                ("Start count".to_string(), start),
                ("Control points".to_string(), ended_on.unwrap_or_else(|| outcome.control_points.to_string())),
                ("Max deviation".to_string(), number(outcome.max_deviation, ".3e")),
                ("Result".to_string(), result.to_string()),
                ("Fits".to_string(), outcome.fits.to_string()),
                ("Evaluations".to_string(), outcome.evaluations.to_string()),
                ("Time".to_string(), format_duration(outcome.seconds)),
            ];
            // With an RMS target, its value beside the largest deviation.
            if o.tolerance_metric == ToleranceMetric::RmsDeviation {
                let rms = self.projects.search_result(search).and_then(|r| r.result.report.as_ref()).map(|r| r.rms_deviation);
                if let Some(rms) = rms {
                    pairs.insert(5, ("RMS deviation".to_string(), number(rms, ".3e")));
                }
            }
            return Info { airfoil: of(search.airfoil), note: None, pairs };
        }
        let Some(run) = self.projects.run_of_row(row) else { return Info { airfoil: shown, note: None, pairs: vec![] } };
        // What the run did, under the names of the table's columns: the
        // sections and their control points as the sidebar's readout writes
        // them, the continuity its curve has at each junction (G0 where
        // one sat on a corner, none for one section), and whether it
        // looked for corners at all.
        let (c, o, r) = (&run.spline_config, &run.optimization_config, &run.result);
        let yes_no = |b: bool| if b { "yes" } else { "no" }.to_string();
        let mut pairs = vec![
            ("Optimizer".to_string(), o.optimizer.display_name().to_string()),
            ("Degree".to_string(), c.degree.to_string()),
            ("Control points".to_string(), crate::sidebar::count_text(&r.section_counts())),
        ];
        if let Some(junctions) = run.curve_continuity().filter(|j| !j.is_empty()) {
            pairs.push(("Continuity".into(), junctions.join(", ")));
        }
        pairs.push(("G0 at corners".into(), yes_no(c.split_at_corners)));
        if let Some(t) = o.tolerance {
            pairs.push(("Target".into(), o.tolerance_metric.name().to_string()));
            pairs.push(("Tolerance".into(), number(t, ".3e")));
        }
        // The deviations of the report; the solver's error only for a run
        // without one (as the sidebar's readout).
        match &r.report {
            Some(rep) => {
                pairs.push(("Max deviation".into(), number(rep.max_deviation, ".3e")));
                pairs.push(("RMS deviation".into(), number(rep.rms_deviation, ".3e")));
            }
            None => pairs.push(("RMS error".into(), number(r.final_error, ".3e"))),
        }
        pairs.extend([
            ("Iterations".into(), r.num_iterations.to_string()),
            ("Evaluations".into(), r.num_evaluations.to_string()),
            ("Time".into(), format_duration(r.elapsed_seconds)),
            ("Converged".into(), yes_no(r.converged)),
        ]);
        Info { airfoil: of(run.airfoil), note: None, pairs }
    }}
