//! The project explorer: the runs of the project in a filterable table,
//! their details, and the comparison plot of the shown runs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use eframe::egui::{self, Align, Key, Layout, RichText, Sense, Ui};
use spline_fitter::bspline_varpro::KnotPlacement;
use spline_fitter::formatting::{format_duration, number};
use spline_fitter::models::{FitResult, IterationRecord, OptimizationConfig, SplineConfig, ToleranceMetric};
use spline_fitter::project::{number_runs, OptimizationRun, ProjectAirfoil, ProjectFile, ToleranceSearch};

use crate::app::App;
use crate::runs::{compare, parse_filter, row, term_matches, Cell, Filters, Term, XAxis, COLUMNS, CONTROL_POINTS_COLUMN, RMS_DEVIATION_COLUMN};
use crate::theme::{size, Glyph, Palette};
use crate::widgets::{self, caption, muted};

/// The project of the window.
#[derive(Default)]
pub struct Projects {
    pub file: Option<ProjectFile>,
    pub path: Option<PathBuf>,
    pub modified: bool,
    /// Deleted runs and searches with their positions, latest last.
    pub deleted: Vec<Deleted>,
    /// The highest number given to a run.
    pub last_number: usize,
    /// Selected runs by id.
    pub selected: BTreeSet<String>,
    /// The run whose fit is shown.
    pub shown_run: Option<String>,
    /// The airfoil on screen (its id in the project).
    pub current: Option<String>,
    /// The file each airfoil was read from in this session, by its id.
    pub sources: BTreeMap<String, String>,
    /// Set anew ([`Self::touch`]) with every change to the airfoils, runs
    /// and searches: what was made from them is out of date when it differs.
    pub stamp: u64,
}

/// A number no earlier call returned.
fn next_stamp() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// What one deletion took away, to restore.
#[derive(Default)]
pub struct Deleted {
    airfoils: Vec<(usize, ProjectAirfoil)>,
    runs: Vec<(usize, OptimizationRun)>,
    searches: Vec<(usize, ToleranceSearch)>,
}

/// A tolerance search's row id in the run table (a run's is its run id).
const SEARCH_ROW: &str = "search:";

pub fn search_row(search_id: &str) -> String {
    format!("{SEARCH_ROW}{search_id}")
}

/// The search of a row id, if it is a search's row.
pub fn row_search(row: &str) -> Option<&str> {
    row.strip_prefix(SEARCH_ROW)
}

impl Projects {
    /// Says that the airfoils, runs or searches changed.
    pub fn touch(&mut self) {
        self.stamp = next_stamp();
    }

    pub fn airfoils(&self) -> &[ProjectAirfoil] {
        self.file.as_ref().map_or(&[], |f| &f.airfoils)
    }

    /// The name of an airfoil of the project, as the window shows it.
    pub fn airfoil_name(&self, id: &str) -> &str {
        self.file.as_ref().and_then(|f| f.airfoil(id)).map_or("", |a| a.display_name())
    }

    /// The airfoils' names by their ids, to name the airfoil of many runs.
    pub fn airfoil_names(&self) -> BTreeMap<&str, &str> {
        self.airfoils().iter().map(|a| (a.id.as_str(), a.data.display_name())).collect()
    }

    /// The runs by their ids, to find many of them.
    pub fn runs_by_id(&self) -> std::collections::HashMap<&str, &OptimizationRun> {
        self.runs().iter().map(|r| (r.run_id.as_str(), r)).collect()
    }

    /// The latest run of an airfoil.
    pub fn last_run_of(&self, airfoil: &str) -> Option<&OptimizationRun> {
        self.runs().iter().rev().find(|r| r.airfoil == airfoil)
    }

    /// Whether a run or search fitted the airfoil on screen.
    pub fn of_current(&self, airfoil: &str) -> bool {
        self.current.as_deref() == Some(airfoil)
    }

    pub fn runs(&self) -> &[OptimizationRun] {
        self.file.as_ref().map_or(&[], |f| &f.runs)
    }

    pub fn searches(&self) -> &[ToleranceSearch] {
        self.file.as_ref().map_or(&[], |f| &f.searches)
    }

    pub fn run(&self, id: &str) -> Option<&OptimizationRun> {
        self.runs().iter().find(|r| r.run_id == id)
    }

    pub fn search(&self, id: &str) -> Option<&ToleranceSearch> {
        self.searches().iter().find(|s| s.search_id == id)
    }

    /// The run a search ended on (or, deleted, its last).
    pub fn search_result(&self, search: &ToleranceSearch) -> Option<&OptimizationRun> {
        self.run(&search.result_run)
            .filter(|r| r.search.as_deref() == Some(search.search_id.as_str()))
            .or_else(|| self.runs().iter().rev().find(|r| r.search.as_deref() == Some(search.search_id.as_str())))
    }

    /// A search as a run: its settings, the fit it ended on, and the
    /// search's own effort and outcome. `reached`: the control points it
    /// reached (its row) rather than its start count (its settings).
    pub fn search_as_run(&self, search: &ToleranceSearch, reached: bool) -> Option<OptimizationRun> {
        let mut run = self.search_result(search)?.clone();
        run.spline_config = search.spline_config.clone();
        if reached {
            run.spline_config.num_control_points = search.control_points;
        }
        run.optimization_config = search.optimization_config.clone();
        run.timestamp = search.timestamp.clone();
        run.number = search.number;
        run.search = None;
        let r = &mut run.result;
        r.num_iterations = search.fits;
        r.num_evaluations = search.evaluations;
        r.elapsed_seconds = search.elapsed_seconds;
        r.converged = search.met;
        r.cancelled = search.cancelled;
        Some(run)
    }

    pub fn shown(&self) -> Option<&OptimizationRun> {
        self.shown_run.as_deref().and_then(|id| self.run(id))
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

/// Whether a run of its own has the settings of a new fit (19.16.4), both
/// as runs save them (the continuity as fitted): with free knots also the
/// knot spacing. The fits of a tolerance search belong to it and are
/// replaced with it.
fn same_settings(run: &OptimizationRun, config: &SplineConfig, opt: &OptimizationConfig, fit: &FitResult) -> bool {
    let (c, o) = (&run.spline_config, &run.optimization_config);
    run.search.is_none()
        && c.degree == config.degree
        && c.num_control_points == config.num_control_points
        && c.num_sections == config.num_sections
        && c.continuity == config.continuity
        && c.geometric_continuity == config.geometric_continuity
        && c.junction_continuity == config.junction_continuity
        && c.split_at_corners == config.split_at_corners
        && o.tolerance == opt.tolerance
        && o.knot_placement == opt.knot_placement
        && o.parameterization == opt.parameterization
        && o.optimize_le_position == opt.optimize_le_position
        && o.optimizer == opt.optimizer
        && (opt.knot_placement != KnotPlacement::Free || o.min_knot_gap == opt.min_knot_gap)
        && o.smoothing_weight == opt.smoothing_weight
        && (opt.tolerance.is_none() || run.result.section_counts() == fit.section_counts())
}

/// The explorer's tables, chosen by the tabs under the project's line: the
/// runs, the coordinates of the airfoil on screen, and the control points
/// of the fit on screen.
pub const EXPLORER_TABS: [&str; 3] = ["Runs", "Coordinates", "Control points"];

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

/// View state of the explorer.
pub struct ExplorerState {
    pub filters: Filters,
    /// Which of `EXPLORER_TABS` shows.
    pub tab: usize,
    /// The table of points last made, with what it was made of.
    point_table: Option<(u64, std::rc::Rc<PointTable>)>,
    /// The cells selected in it.
    pub(crate) point_selection: Option<PointSelection>,
    /// It has the keys (Ctrl+C, Ctrl+A): the last click was in it.
    pub(crate) points_have_keys: bool,
    pub pivot: bool,
    /// Sort column and whether ascending.
    pub sort: (usize, bool),
    /// The comparison plot's axes (column indices).
    /// The runs plot's axes: along x a column or the runs in the order of
    /// their y values, up y any column.
    pub x_axis: XAxis,
    pub y_column: usize,
    /// Run ids of the plotted points, in plot order, with their coordinates.
    points: Option<Vec<(String, [f64; 2])>>,
    /// Where a Shift-click or Shift-arrow selects from.
    anchor: Option<String>,
    /// The table's current run: the arrow keys move from it.
    current: Option<String>,
    popup: Option<ColumnPopup>,
    /// The height the info box's content needed on the last frame (the
    /// table leaves it at least that).
    details_height: f32,
    /// Where the table's box was on the last frame.
    pub table_rect: egui::Rect,
    /// How far the runs were scrolled on the last frame, in points: rows
    /// down, or (pivoted) columns sideways.
    pub scrolled: f32,
    /// The same of the settings: columns sideways, or (pivoted) rows down.
    pub scrolled_across: f32,
    /// What the table's box holds beside its cells: the width of the row
    /// names (pivoted) and the height of the header (not pivoted).
    pub(crate) names: egui::Vec2,
    /// The columns in the order shown (header sections can be dragged).
    order: Vec<usize>,
    /// Where each header section was on the last frame, in shown order.
    pub(crate) sections: Vec<(usize, egui::Rect)>,
    /// The column whose filter glyph stands in a shaded box on this frame
    /// (under the pointer, or its drop-down open), and the box.
    pub(crate) shaded: Option<(usize, egui::Rect)>,
    /// The column whose drop-down the press of the mouse button that is
    /// still down closed: its release on that column's glyph is the end
    /// of that click, not a click that opens the drop-down again.
    closed_by_press: Option<usize>,
    /// Where the run table's own scroll bar moved its rows to.
    /// Offsets a scroll bar of the table asked for: sideways, down.
    scroll_to: [Option<f32>; 2],
    /// Bring the current run's row into view on the next frame.
    pub(crate) reveal: bool,
    /// The tolerance searches shown open, their runs below them.
    pub expanded: BTreeSet<String>,
    /// The run table's rows, as last made.
    table: Option<std::rc::Rc<Table>>,
}

/// The rows of the run table, kept until what they are made from changes
/// (a project of thousands of runs takes a while to lay out).
struct Table {
    key: TableKey,
    rows: Vec<(String, Vec<(Cell, String)>)>,
    /// The ids of the rows.
    order: Vec<String>,
    kinds: Vec<RowKind>,
    /// How far the runs of a search stand in.
    indent: f32,
    /// The column widths, for an order of the columns and a font scale.
    widths: std::cell::RefCell<Option<(Vec<usize>, u32, Vec<f32>)>>,
    /// Pivoted: where each run's column begins and, last, where the last
    /// one ends (each as wide as its widest cell), for a font scale.
    lefts: std::cell::RefCell<Option<(u32, std::rc::Rc<Vec<f32>>)>>,
}

/// What the rows are made from.
#[derive(PartialEq)]
struct TableKey {
    stamp: u64,
    /// Airfoils, runs and searches (a change that was not stamped).
    counts: [usize; 3],
    filters: Filters,
    sort: (usize, bool),
    expanded: BTreeSet<String>,
}

/// A row of the run table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowKind {
    /// A run of its own.
    Run,
    /// A tolerance search, its runs shown below it when open.
    Search { open: bool },
    /// A run of an open search.
    InSearch,
}

/// What the empty run table says.
pub const EMPTY_TABLE_HINT: &str = "Every fit is kept here as a run, to compare, reload and save as a project";

impl Default for ExplorerState {
    fn default() -> Self {
        ExplorerState {
            filters: Filters::default(),
            tab: 0,
            point_table: None,
            point_selection: None,
            points_have_keys: false,
            pivot: false,
            sort: (0, true),
            x_axis: XAxis::Column(CONTROL_POINTS_COLUMN),
            y_column: RMS_DEVIATION_COLUMN,
            points: None,
            anchor: None,
            current: None,
            popup: None,
            details_height: 15.0,
            table_rect: egui::Rect::NOTHING,
            scrolled: 0.0,
            scrolled_across: 0.0,
            names: egui::Vec2::ZERO,
            order: (0..COLUMNS.len()).collect(),
            sections: Vec::new(),
            shaded: None,
            closed_by_press: None,
            scroll_to: [None, None],
            reveal: false,
            expanded: BTreeSet::new(),
            table: None,
        }
    }
}

impl ExplorerState {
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
        // A column not named (a new one) stands after the column it usually
        // follows.
        for c in 0..COLUMNS.len() {
            if !order.contains(&c) {
                let at = c.checked_sub(1).and_then(|before| order.iter().position(|&o| o == before)).map_or(0, |i| i + 1);
                order.insert(at, c);
            }
        }
        ExplorerState { order, ..ExplorerState::default() }
    }

    /// The columns' names in the order shown, to keep between sessions.
    pub fn column_names(&self) -> String {
        self.order.iter().map(|&c| COLUMNS[c].name).collect::<Vec<_>>().join(",")
    }
}

/// Run table: header and row heights, and what a header and a cell add to
/// their text. Every column is as narrow as its header and cells allow:
/// a cell keeps a gap on each side; a header its text's gap, then room for
/// the sort arrow and the filter chevron (kept on every column, so sorting
/// does not change the widths).
const HEADER_HEIGHT: f32 = 28.0;
const ROW_HEIGHT: f32 = 28.0;

/// What the info box under the table says: of an airfoil its name and what
/// its file says of it (the first line, where that is more than the name),
/// then a note or the facts of the selected run or search.
pub(crate) struct Info {
    pub airfoil: Option<(String, Option<String>)>,
    pub note: Option<String>,
    pub pairs: Vec<(String, String)>,
}

/// Tables of points in their box: a band of column heads that stays in
/// view, and under it a row a point, its numbers monospaced and
/// right-aligned in columns as wide as their widest text; where there are
/// several tables, each under its title, a caption. Only the rows in view
/// are laid out. The row under the pointer is in the hover grey, as in the
/// run table. A click selects a cell and a Shift-click all the cells from
/// the selection's first to that one (in the selection grey); a click
/// beside the columns takes the whole row. True when it was clicked.
fn point_grid(ui: &mut Ui, p: &Palette, table: &PointTable, selection: &mut Option<PointSelection>) -> bool {
    let mut clicked = false;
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
    let mono = egui::FontId::monospace(crate::theme::typeface::BASE);
    // A column: its head, or its longest cell (digits are all as wide).
    let digit = crate::fonts::layout_width(ui, "0", &mono, false);
    let widths: Vec<f32> = table
        .heads
        .iter()
        .enumerate()
        .map(|(c, head)| {
            let longest = table.tables.iter().flat_map(|(_, rows)| rows).map(|row| row[c].chars().count()).max().unwrap_or(0);
            (crate::fonts::layout_width(ui, head, &text, false).max(longest as f32 * digit) + CELL_EXTRA).ceil()
        })
        .collect();
    let rights: Vec<f32> = widths.iter().scan(0.0, |at, w| {
        *at += w;
        Some(*at - size::GAP)
    }).collect();
    let full = ui.available_rect_before_wrap();
    ui.spacing_mut().item_spacing.y = 0.0;
    let (band, _) = ui.allocate_exact_size(egui::vec2(full.width(), ROW_HEIGHT), Sense::hover());
    for (head, right) in table.heads.iter().zip(&rights) {
        ui.painter().text(egui::pos2(band.left() + right, band.center().y), egui::Align2::RIGHT_CENTER, *head, text.clone(), p.text_3);
    }
    ui.painter().hline(band.x_range(), band.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
    let caption_font = crate::fonts::semibold_id(crate::theme::typeface::CAPTION);
    egui::ScrollArea::vertical().id_salt(("points", table.noun)).auto_shrink([false, false]).show_rows(ui, ROW_HEIGHT, lines.len(), |ui, range| {
        for (index, line) in lines[range.clone()].iter().enumerate().map(|(k, line)| (range.start + k, line)) {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
            let row = match line {
                Line::Point(row) => row,
                Line::Title(title) => {
                    // A caption, at the foot of its line: it belongs to the
                    // rows under it.
                    let at = egui::pos2(rect.left() + size::GAP, rect.bottom() - size::TIGHT);
                    let galley = ui.painter().layout_no_wrap(title.to_uppercase(), caption_font.clone(), p.text_3);
                    ui.painter().galley(at - egui::vec2(0.0, galley.size().y), galley, p.text_3);
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, *title));
                    continue;
                }
            };
            if response.hovered() {
                ui.painter().rect_filled(rect, 0.0, p.field_hover);
            }
            // The column under the pointer; beside them all, the whole row.
            let cell_at = |x: f32| rights.iter().position(|right| x <= rect.left() + right + size::GAP);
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
                        let left = if k == 0 { 0.0 } else { rights[k - 1] + size::GAP };
                        let cell = egui::Rect::from_min_max(egui::pos2(rect.left() + left, rect.top()), egui::pos2(rect.left() + rights[k] + size::GAP, rect.bottom()));
                        ui.painter().rect_filled(cell, 0.0, p.select);
                    }
                }
            }
            for (cell, right) in row.iter().zip(&rights) {
                ui.painter().text(egui::pos2(rect.left() + right, rect.center().y), egui::Align2::RIGHT_CENTER, cell, mono.clone(), p.text);
            }
            // Painted: the row's text for a screen reader.
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, row.join(" ")));
        }
    });
    clicked
}

/// The height of the run table's box: what the pivoted table needs, a row
/// per column, the strip of its scroll bar and the box's border. The table
/// of runs has the same, so the box stays as it is when Pivot is switched.
pub(crate) fn table_box_height() -> f32 {
    COLUMNS.len() as f32 * ROW_HEIGHT + size::SCROLL_TRACK + 2.0
}
const CELL_EXTRA: f32 = 2.0 * size::GAP;
/// Centers of the filter chevron and the sort arrow, from the right edge.
const CHEVRON_INSET: f32 = 9.0;
const ARROW_INSET: f32 = 21.0;
const HEADER_EXTRA: f32 = size::GAP + size::TIGHT + ARROW_INSET + size::GLYPH / 2.0;

/// Where the items along one axis of the run table begin: rows of one
/// height, or columns of their own widths.
enum Stops {
    Even { size: f32, count: usize },
    /// Where each begins and, last, where the last one ends.
    At(std::rc::Rc<Vec<f32>>),
}

impl Stops {
    fn count(&self) -> usize {
        match self {
            Stops::Even { count, .. } => *count,
            Stops::At(at) => at.len().saturating_sub(1),
        }
    }

    fn start(&self, i: usize) -> f32 {
        match self {
            Stops::Even { size, .. } => i as f32 * size,
            Stops::At(at) => at.get(i).or(at.last()).copied().unwrap_or(0.0),
        }
    }

    fn size(&self, i: usize) -> f32 {
        self.start(i + 1) - self.start(i)
    }

    fn end(&self) -> f32 {
        self.start(self.count())
    }

    /// The items that show between `from` and `to`: from the last that
    /// begins at or before `from` to the last that begins before `to`.
    fn span(&self, from: f32, to: f32) -> std::ops::Range<usize> {
        let count = self.count();
        let (first, end) = match self {
            Stops::Even { size, .. } => ((from / size).floor().max(0.0) as usize, (to / size).ceil().max(0.0) as usize),
            Stops::At(at) => (at.partition_point(|&x| x <= from).saturating_sub(1), at.partition_point(|&x| x < to)),
        };
        first.min(count)..end.min(count)
    }
}

/// The run table's keyboard focus (a click on a run gives it).
fn table_focus() -> egui::Id {
    egui::Id::unique("run_table_focus")
}

/// Registers the table as the focus's holder for this frame (egui drops
/// the focus of a widget it does not see).
/// `take`: a run was clicked, which gives the table the focus.
fn table_focus_target(ui: &Ui, take: bool) {
    let response = ui.interact(ui.max_rect(), table_focus(), Sense::focusable_noninteractive());
    if take {
        response.request_focus();
    }
}

/// The open column filter drop-down.
struct ColumnPopup {
    column: usize,
    excluded: BTreeSet<String>,
    condition: String,
    /// The header section it drops down from (a point: right of a row name).
    anchor: egui::Rect,
    /// The condition field has had the focus it gets on opening.
    focused: bool,
}

/// The column drop-down's content width: as wide as a Qt list box wants
/// (the drop-down at least `POPUP_MIN_WIDTH`).
const POPUP_CONTENT_WIDTH: f32 = 258.0;
/// A value row of its list: a line of text and 2 px above and below, and
/// the 1 px between rows.
const POPUP_ROW: f32 = 21.0;

impl App {
    /// The cells of a tolerance search's row: its settings, the fit it
    /// ended on, its effort; the Run column names it.
    fn search_cells(&self, search: &ToleranceSearch) -> Option<Vec<(Cell, String)>> {
        let run = self.projects.search_as_run(search, true)?;
        let mut cells = row(&run, self.projects.airfoil_name(&run.airfoil));
        let name = format!("Search {}", search.number);
        cells[0] = (Cell::Text(name.clone()), name);
        Some(cells)
    }

    /// The visible rows in table order, with their cells: the runs of their
    /// own and the tolerance searches, sorted; below an open search, its
    /// runs that pass the filters, sorted the same way. A search shows when
    /// it or one of its runs passes the filters.
    pub(crate) fn visible_rows(&self) -> Vec<(String, Vec<(Cell, String)>)> {
        let shows = |cells: &Vec<(Cell, String)>| self.explorer.filters.shows(cells);
        let names = self.projects.airfoil_names();
        let row = |r: &OptimizationRun| row(r, names.get(r.airfoil.as_str()).copied().unwrap_or(""));
        let runs_of = |id: &str| -> Vec<(String, Vec<(Cell, String)>)> {
            self.projects.runs().iter().filter(|r| r.search.as_deref() == Some(id)).map(|r| (r.run_id.clone(), row(r))).collect()
        };
        let mut rows: Vec<(String, Vec<(Cell, String)>)> = self
            .projects
            .runs()
            .iter()
            .filter(|r| r.search.is_none())
            .map(|r| (r.run_id.clone(), row(r)))
            .filter(|(_, cells)| shows(cells))
            .collect();
        for s in self.projects.searches() {
            let Some(cells) = self.search_cells(s) else { continue };
            if shows(&cells) || runs_of(&s.search_id).iter().any(|(_, c)| shows(c)) {
                rows.push((search_row(&s.search_id), cells));
            }
        }
        self.sort_rows(&mut rows);
        let mut all = Vec::with_capacity(rows.len());
        for (id, cells) in rows {
            let open = row_search(&id).filter(|s| self.explorer.expanded.contains(*s)).map(str::to_string);
            all.push((id, cells));
            if let Some(search) = open {
                let mut inside: Vec<_> = runs_of(&search).into_iter().filter(|(_, c)| shows(c)).collect();
                self.sort_rows(&mut inside);
                all.extend(inside);
            }
        }
        all
    }

    /// The run table's rows ([`Self::visible_rows`]), made anew only when
    /// the project, the filters, the sorting or the open searches changed.
    fn table(&mut self) -> std::rc::Rc<Table> {
        let key = TableKey {
            stamp: self.projects.stamp,
            counts: [self.projects.airfoils().len(), self.projects.runs().len(), self.projects.searches().len()],
            filters: self.explorer.filters.clone(),
            sort: self.explorer.sort,
            expanded: self.explorer.expanded.clone(),
        };
        if let Some(table) = self.explorer.table.as_ref().filter(|t| t.key == key) {
            return table.clone();
        }
        let rows = self.visible_rows();
        let order: Vec<String> = rows.iter().map(|(id, _)| id.clone()).collect();
        // The row of a search opens and closes at its chevron; its runs
        // below it are indented as far.
        let in_search: std::collections::HashSet<&str> =
            self.projects.runs().iter().filter(|r| r.search.is_some()).map(|r| r.run_id.as_str()).collect();
        let kinds: Vec<RowKind> = order
            .iter()
            .map(|id| match row_search(id) {
                Some(s) => RowKind::Search { open: self.explorer.expanded.contains(s) },
                None if in_search.contains(id.as_str()) => RowKind::InSearch,
                None => RowKind::Run,
            })
            .collect();
        let indent = if kinds.iter().any(|k| *k != RowKind::Run) { size::GLYPH + size::TIGHT } else { 0.0 };
        let table = std::rc::Rc::new(Table { key, rows, order, kinds, indent, widths: Default::default(), lefts: Default::default() });
        self.explorer.table = Some(table.clone());
        table
    }

    /// Every run that passes the filters, the runs of searches open or not
    /// (what the runs plot shows).
    fn filtered_runs(&self) -> Vec<(String, Vec<(Cell, String)>)> {
        let names = self.projects.airfoil_names();
        let row = |r: &OptimizationRun| row(r, names.get(r.airfoil.as_str()).copied().unwrap_or(""));
        let mut rows: Vec<_> =
            self.projects.runs().iter().map(|r| (r.run_id.clone(), row(r))).filter(|(_, c)| self.explorer.filters.shows(c)).collect();
        self.sort_rows(&mut rows);
        rows
    }

    /// Opens or closes a search's row.
    pub fn toggle_search(&mut self, search: &str, open: bool) {
        if open {
            self.explorer.expanded.insert(search.to_string());
        } else {
            self.explorer.expanded.remove(search);
        }
    }

    fn sort_rows(&self, rows: &mut [(String, Vec<(Cell, String)>)]) {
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

    /// Adds a fit of an airfoil of the project as a run (replacing that
    /// airfoil's run of the same settings); false when a cancelled fit
    /// would replace a finished run. The run saves the settings with the
    /// continuity it was fitted with: G0 at a junction on a corner.
    pub fn add_run(
        &mut self,
        airfoil: &str,
        config: &SplineConfig,
        opt: &OptimizationConfig,
        fit: FitResult,
        history: Vec<IterationRecord>,
        replot: bool,
    ) -> bool {
        let Some(file) = self.projects.file.as_mut() else { return false };
        let saved = file.config_as_fitted(airfoil, config, fit.section_control_points.len().saturating_sub(1));
        let config = &saved;
        let existing = file.runs.iter().position(|r| r.airfoil == airfoil && same_settings(r, config, opt, &fit));
        if fit.cancelled && existing.is_some_and(|i| !file.runs[i].result.cancelled) {
            return false;
        }
        let mut run = OptimizationRun::new(airfoil, config.clone(), opt.clone(), fit, history);
        let id = run.run_id.clone();
        match existing {
            Some(i) => {
                run.number = file.runs[i].number;
                file.runs[i] = run;
            }
            None => {
                file.runs.push(run);
                self.projects.last_number = number_runs(&mut file.runs, self.projects.last_number);
            }
        }
        // The fit of the airfoil on screen is the one shown.
        if self.projects.of_current(airfoil) {
            self.projects.shown_run = Some(id);
        }
        self.projects.modified = true;
        self.projects.touch();
        self.retain_selection();
        if replot {
            self.explorer.forget_points();
            self.refresh_comparison();
        }
        true
    }

    /// Keeps the selection to the runs and searches the project has.
    pub(crate) fn retain_selection(&mut self) {
        if self.projects.selected.is_empty() {
            return;
        }
        let ids: BTreeSet<String> = self.projects.runs().iter().map(|r| r.run_id.clone()).collect();
        let rows: BTreeSet<String> = self.projects.searches().iter().map(|s| search_row(&s.search_id)).collect();
        self.projects.selected.retain(|id| ids.contains(id) || rows.contains(id));
    }

    /// Sets the sidebar to a run's settings (one undo step).
    pub fn apply_run_settings(&mut self, run: &OptimizationRun) {
        self.as_one_step(|app| app.settings.apply_run(run));
    }

    /// Shows a run's fit and history, on the airfoil it fitted.
    pub fn show_run(&mut self, run: &OptimizationRun) {
        if !self.projects.of_current(&run.airfoil) && !self.show_airfoil(&run.airfoil) {
            return;
        }
        self.fit = Some(run.result.clone());
        self.projects.shown_run = Some(run.run_id.clone());
        self.loss.set_data(run.loss_history.iter().map(|r| (r.iteration, r.elapsed_seconds, r.error)).collect());
        self.show_current_fit();
    }

    pub(crate) fn load_settings(&mut self, id: &str) {
        if self.fitting() {
            return self.set_status("Cancel the running fit to load a run");
        }
        // A search's row: the tolerance settings it ran with.
        if let Some(search) = row_search(id).and_then(|s| self.projects.search(s)).cloned() {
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
        let Some(run) = self.projects.run(id).cloned() else { return };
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

    /// Deletes the selected runs, and the selected searches with their
    /// runs; a search left without runs goes too.
    pub fn delete_selected_runs(&mut self) {
        let Some(file) = self.projects.file.as_mut() else { return };
        let selected = std::mem::take(&mut self.projects.selected);
        let searches: BTreeSet<&str> = selected.iter().filter_map(|id| row_search(id)).collect();
        let mut removed = Deleted::default();
        let mut i = 0;
        while i < file.runs.len() {
            let r = &file.runs[i];
            if selected.contains(&r.run_id) || r.search.as_deref().is_some_and(|s| searches.contains(s)) {
                removed.runs.push((i + removed.runs.len(), file.runs.remove(i)));
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < file.searches.len() {
            let id = file.searches[i].search_id.as_str();
            if file.runs.iter().any(|r| r.search.as_deref() == Some(id)) {
                i += 1;
            } else {
                removed.searches.push((i + removed.searches.len(), file.searches.remove(i)));
            }
        }
        let k = removed.runs.len();
        let gone = |id: &String| !file.runs.iter().any(|r| &r.run_id == id);
        if self.projects.shown_run.as_ref().is_some_and(gone) {
            self.fit = None;
            self.projects.shown_run = None;
            self.main_plot.clear_items();
            self.loss.reset();
        }
        let n = removed.searches.len();
        self.projects.deleted.push(removed);
        self.projects.modified = true;
        self.projects.touch();
        self.explorer.forget_points();
        self.refresh_comparison();
        let searches = match n {
            0 => String::new(),
            1 => " and 1 tolerance search".into(),
            n => format!(" and {n} tolerance searches"),
        };
        self.set_status(format!("Deleted {k} run{}{searches}; Edit > Restore deleted runs brings them back", if k == 1 { "" } else { "s" }));
    }

    pub fn restore_deleted_runs(&mut self) {
        let (Some(batch), Some(file)) = (self.projects.deleted.pop(), self.projects.file.as_mut()) else { return };
        let k = batch.runs.len();
        self.projects.selected.clear();
        let airfoil = batch.airfoils.first().map(|(_, a)| (a.id.clone(), a.data.display_name().to_string()));
        for (index, airfoil) in batch.airfoils {
            let at = index.min(file.airfoils.len());
            file.airfoils.insert(at, airfoil);
        }
        let restored: BTreeSet<String> = batch.searches.iter().map(|(_, s)| s.search_id.clone()).collect();
        for (index, search) in batch.searches {
            self.projects.selected.insert(search_row(&search.search_id));
            let at = index.min(file.searches.len());
            file.searches.insert(at, search);
        }
        for (index, run) in batch.runs {
            if !run.search.as_ref().is_some_and(|s| restored.contains(s)) {
                self.projects.selected.insert(run.run_id.clone());
            }
            let at = index.min(file.runs.len());
            file.runs.insert(at, run);
        }
        self.projects.modified |= k > 0;
        self.projects.touch();
        self.explorer.forget_points();
        self.refresh_comparison();
        let runs = format!("{k} run{}", if k == 1 { "" } else { "s" });
        match airfoil {
            // A removed airfoil is back on screen.
            Some((id, name)) => {
                self.switch_airfoil(&id);
                self.set_status(format!("Restored {name} and its {runs}"));
            }
            None => self.set_status(format!("Restored {runs}")),
        }
    }

    /// Removes the airfoil on screen from the project, with its runs and
    /// searches; Edit > Restore deleted runs brings them back.
    pub fn remove_current_airfoil(&mut self) {
        let (Some(file), Some(id)) = (self.projects.file.as_mut(), self.projects.current.clone()) else { return };
        let Some(at) = file.airfoils.iter().position(|a| a.id == id) else { return };
        let mut removed = Deleted::default();
        removed.airfoils.push((at, file.airfoils.remove(at)));
        let mut i = 0;
        while i < file.runs.len() {
            if file.runs[i].airfoil == id {
                removed.runs.push((i + removed.runs.len(), file.runs.remove(i)));
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < file.searches.len() {
            if file.searches[i].airfoil == id {
                removed.searches.push((i + removed.searches.len(), file.searches.remove(i)));
            } else {
                i += 1;
            }
        }
        // The airfoil that took its place in the list, else the one before.
        let next = file.airfoils.get(at).or(file.airfoils.last()).map(|a| a.id.clone());
        let k = removed.runs.len();
        let name = removed.airfoils[0].1.data.display_name().to_string();
        self.projects.modified |= k > 0;
        self.projects.touch();
        self.projects.deleted.push(removed);
        self.retain_selection();
        match next {
            Some(next) => self.switch_airfoil(&next),
            None => self.clear_airfoil(),
        }
        self.explorer.forget_points();
        self.refresh_comparison();
        let runs = match k {
            0 => String::new(),
            1 => " and its run".into(),
            k => format!(" and its {k} runs"),
        };
        self.set_status(format!("Removed {name}{runs} from the project; Edit > Restore deleted runs brings them back"));
    }

    /// Redraws the comparison plot from the visible runs.
    pub fn refresh_comparison(&mut self) {
        let (x_axis, yc) = (self.explorer.x_axis, self.explorer.y_column);
        // Every run, also those of searches not open in the table.
        let rows = self.filtered_runs();
        // A run with nothing in a column plotted is left out.
        let plotted = |cells: &[(Cell, String)]| {
            let x = match x_axis {
                XAxis::Column(c) => Some(cells[c].clone()).filter(|x| x.0 != Cell::Empty)?,
                XAxis::Sorted => (Cell::Empty, String::new()),
            };
            let y = Some(cells[yc].clone()).filter(|y| y.0 != Cell::Empty)?;
            Some((x, y))
        };
        let points: Vec<(String, (Cell, String), (Cell, String))> =
            rows.into_iter().filter_map(|(id, cells)| plotted(&cells).map(|(x, y)| (id, x, y))).collect();
        // A column's values along an axis: its numbers, or, where it holds
        // text (yes and no too), the place of each text in their sorted
        // list, with the texts as the axis' labels.
        let along = |values: Vec<&(Cell, String)>| -> (Vec<f64>, Option<Vec<(f64, String)>>) {
            if values.iter().all(|v| v.0.is_number()) {
                return (values.iter().map(|v| v.0.number().unwrap()).collect(), None);
            }
            let mut labels: Vec<&str> = values.iter().map(|v| v.1.as_str()).collect::<BTreeSet<_>>().into_iter().collect();
            labels.sort_by_key(|l| l.to_lowercase());
            let place: std::collections::HashMap<&str, usize> = labels.iter().enumerate().map(|(i, l)| (*l, i)).collect();
            let ticks = labels.iter().enumerate().map(|(i, l)| (i as f64, l.to_string())).collect();
            (values.iter().map(|v| place[v.1.as_str()] as f64).collect(), Some(ticks))
        };
        let (ys, y_ticks) = along(points.iter().map(|p| &p.2).collect());
        let (xs, ticks) = match x_axis {
            XAxis::Column(_) => along(points.iter().map(|p| &p.1).collect()),
            // Sorted: each run's place among the y values, from 1; runs of
            // one value in the table's order.
            XAxis::Sorted => {
                let mut order: Vec<usize> = (0..ys.len()).collect();
                order.sort_by(|&a, &b| ys[a].total_cmp(&ys[b]));
                let mut place = vec![0.0; ys.len()];
                for (rank, &i) in order.iter().enumerate() {
                    place[i] = (rank + 1) as f64;
                }
                (place, None)
            }
        };
        // What each point says of its y value: the cell's text for text,
        // the number as a readout shows it.
        let said: Vec<String> = points
            .iter()
            .zip(&ys)
            .map(|(p, &y)| match (&y_ticks, y.fract() == 0.0) {
                (Some(_), _) => p.2 .1.clone(),
                (None, true) => format!("{y}"),
                (None, false) => spline_fitter::formatting::format_error(y),
            })
            .collect();
        let mut xy: Vec<(String, [f64; 2], String)> = points.into_iter().zip(xs.iter().zip(&ys)).zip(said).map(|(((id, _, _), (&x, &y)), said)| (id, [x, y], said)).collect();
        xy.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]).then(a.1[1].total_cmp(&b.1[1])));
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
        c.ticks = ticks;
        c.y_ticks = y_ticks;
        // The runs' shared tolerance (of their search), where the y axis is
        // the metric it limits.
        let y = y_name;
        let runs = self.projects.runs_by_id();
        let tolerance_of = |id: &str| {
            let run = *runs.get(id)?;
            match run.search.as_deref().and_then(|s| self.projects.search(s)) {
                Some(search) => {
                    let o = &search.optimization_config;
                    o.tolerance.filter(|_| y == o.tolerance_metric.name())
                }
                None => run.optimization_config.tolerance.filter(|_| y == "Max deviation"),
            }
        };
        let tolerances: BTreeSet<u64> = xy.iter().map(|(id, ..)| tolerance_of(id).map_or(u64::MAX, f64::to_bits)).collect();
        c.tolerance = match tolerances.into_iter().collect::<Vec<_>>()[..] {
            [bits] if bits != u64::MAX => Some(f64::from_bits(bits)),
            _ => None,
        };
        // "Run 12: 30 control points, max deviation 8.71e-06"
        let label = |id: &str, said: &str| {
            runs.get(id).map_or_else(String::new, |r| format!("Run {}: {} control points, {} {said}", r.number, r.control_points_per_section(), lower(y_name)))
        };
        c.labels = xy.iter().map(|(id, _, said)| label(id, said)).collect();
        let xy: Vec<(String, [f64; 2])> = xy.into_iter().map(|(id, q, _)| (id, q)).collect();
        let unique = xy.windows(2).all(|w| w[0].1[0] != w[1].1[0]);
        c.set(xy.iter().map(|p| p.1).collect(), unique);
        self.explorer.points = Some(xy);
        self.mark_selection();
    }

    fn mark_selection(&mut self) {
        if self.explorer.points.is_none() {
            return self.refresh_comparison();
        }
        let points = self.explorer.points.as_ref().unwrap();
        // A selected search marks its runs.
        let searches: BTreeSet<&str> = self.projects.selected.iter().filter_map(|id| row_search(id)).collect();
        let of_selected: std::collections::HashSet<&str> = self
            .projects
            .runs()
            .iter()
            .filter(|r| r.search.as_deref().is_some_and(|s| searches.contains(s)))
            .map(|r| r.run_id.as_str())
            .collect();
        let selected = |id: &String| self.projects.selected.contains(id) || of_selected.contains(id.as_str());
        self.comparison.marked = points.iter().filter(|(id, _)| selected(id)).map(|(_, p)| *p).collect();
    }

    /// A click on the `index`th point of the runs plot: selects its run as
    /// a plain click on its row does, and brings the row into view.
    pub fn click_plotted_run(&mut self, index: usize) {
        let Some(id) = self.explorer.points.as_ref().and_then(|p| p.get(index)).map(|(id, _)| id.clone()) else { return };
        // Its search opens, to show the run.
        if let Some(search) = self.projects.run(&id).and_then(|r| r.search.clone()) {
            self.toggle_search(&search, true);
        }
        self.click_run(&id, std::slice::from_ref(&id), egui::Modifiers::NONE);
        self.explorer.reveal = true;
    }

    fn on_selection_changed(&mut self) {
        self.mark_selection();
        if self.projects.selected.len() == 1 && !self.fitting() {
            let id = self.projects.selected.iter().next().unwrap().clone();
            // A search shows the fit it ended on.
            let run = match row_search(&id).and_then(|s| self.projects.search(s)) {
                Some(search) => self.projects.search_result(search).cloned(),
                None => self.projects.run(&id).cloned(),
            };
            if let Some(run) = run {
                self.show_run(&run);
            }
        }
    }

    pub fn explorer_rail(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        egui::Panel::right("explorer_rail")
            .resizable(false)
            .exact_size(size::CONTROL_HEIGHT + 8.0)
            .frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin { left: 4, right: 4, top: 10, bottom: 12 }))
            .show(ui, |ui| {
                if widgets::flat_icon_button(ui, &p, Glyph::ChevronLeft, "Show the project explorer (Ctrl+Shift+E)").clicked() {
                    self.set_explorer_visible(true);
                }
            });
    }

    pub fn explorer_panel(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let mut panel = egui::Panel::right("explorer")
            .resizable(true)
            .default_size(self.store.float("panels/explorer_width", f64::from(size::EXPLORER_WIDTH + size::SPLITTER)) as f32)
            .size_range(size::EXPLORER_MIN_WIDTH..=ui.available_width() * 0.6)
            .frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin { left: 12, right: 12, top: 10, bottom: 12 }));
        if std::mem::take(&mut self.reset_explorer) {
            panel = panel.exact_size(size::EXPLORER_WIDTH + size::SPLITTER);
        }
        let shown = panel.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = size::GROUP;
            ui.horizontal(|ui| {
                caption(ui, &p, "Project");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::flat_icon_button(ui, &p, Glyph::ChevronRight, "Hide the project explorer (Ctrl+Shift+E)").clicked() {
                        self.set_explorer_visible(false);
                    }
                });
            });
            muted(ui, &p, self.projects.label());
            let mut tab = self.explorer.tab;
            if ui.horizontal(|ui| widgets::caption_tabs(ui, &p, &mut tab, &EXPLORER_TABS)).inner {
                self.set_explorer_tab(tab);
            }
            if self.explorer.tab != 0 {
                return self.points_tab(ui);
            }
            self.filter_bar(ui);
            ui.add_space(size::GAP - size::GROUP);
            // The table is as tall as its pivoted view needs, less where the
            // info box and the buttons below it (a group's space before
            // each) leave less.
            let below = self.explorer.details_height + size::CONTROL_HEIGHT + 2.0 * size::GROUP;
            let table_height = (ui.available_height() - below).max(80.0).min(table_box_height());
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, table_height), Sense::hover());
            self.explorer.table_rect = rect;
            let radius = egui::CornerRadius::same(size::RADIUS);
            ui.painter().rect_filled(rect, radius, p.panel);
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(1.0)));
            inside.set_clip_rect(rect.shrink(1.0));
            let pivoted = self.explorer.pivot;
            self.run_grid(&mut inside, pivoted);
            // No runs yet: what will be here, where the cells will be (beside
            // the row names, below the header).
            if self.projects.runs().is_empty() {
                let cells = egui::Rect::from_min_max(rect.min + self.explorer.names, rect.max);
                crate::plots::centred_hint(ui.painter(), cells, EMPTY_TABLE_HINT, p.text_3, size::PAD);
            }
            ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
            // The buttons at the panel's end; the info box between the table
            // and them.
            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                let fitting = self.fitting();
                let k = self.projects.selected.len();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = size::GROUP;
                    if widgets::push_button(ui, &p, !fitting && k == 1, "Load settings")
                        .on_hover_text("Set the sidebar to the selected run's settings (or double-click the run)")
                        .clicked()
                    {
                        let id = self.projects.selected.iter().next().unwrap().clone();
                        self.load_settings(&id);
                    }
                    if widgets::push_button(ui, &p, !fitting && k > 0, "Delete")
                        .on_hover_text("Delete the selected runs from the project (Delete key).\nEdit > Restore deleted runs brings them back.")
                        .clicked()
                    {
                        self.confirm_delete_runs();
                    }
                });
                // The info box takes all the room between the table and
                // the buttons; the table leaves it what its content needs.
                let room = ui.available_size();
                let details = ui.allocate_ui_with_layout(room, Layout::top_down(Align::LEFT), |ui| {
                    ui.set_min_size(room);
                    self.details(ui)
                });
                if details.inner != self.explorer.details_height {
                    self.explorer.details_height = details.inner;
                    ui.ctx().request_repaint();
                }
            });
        });
        // Double-clicking the edge puts the default width back.
        let rect = shown.response.rect;
        self.remember_width(ui.ctx(), "panels/explorer_width", rect.width());
        if widgets::edge_double_clicked(ui.ctx(), rect, rect.left()) {
            self.reset_explorer = true;
            ui.ctx().request_repaint();
        }
        self.column_popup(ui.ctx());
    }

    /// Chooses the explorer's table, kept between sessions.
    pub fn set_explorer_tab(&mut self, tab: usize) {
        self.explorer.tab = tab.min(EXPLORER_TABS.len() - 1);
        self.store.set_int("explorer/tab", self.explorer.tab as i64);
    }

    /// The table of points of tab `tab`: the coordinates of the airfoil on
    /// screen as it is loaded (with the decimals of its file), or the
    /// control points of the fit on screen, a section after the other (a
    /// junction's point ends one and begins the next). Made when its points
    /// change, not on every frame.
    pub(crate) fn point_table(&mut self, tab: usize) -> std::rc::Rc<PointTable> {
        use std::hash::{Hash, Hasher};
        let mut of = std::collections::hash_map::DefaultHasher::new();
        (tab, spline_fitter::formatting::decimal_point()).hash(&mut of);
        let bits = |points: &[spline_fitter::Vec2], of: &mut std::collections::hash_map::DefaultHasher| {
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
    fn copy_points(&mut self, ctx: &egui::Context, table: &PointTable) -> bool {
        match crate::parent::copy_text(ctx, table.text()) {
            Ok(()) => self.set_status(format!("Copied {} {}", table.len(), table.noun)),
            Err(e) => {
                self.fail(format!("Copy failed: {e}"));
                return false;
            }
        }
        true
    }

    /// The Coordinates and Control points tabs: a header row saying what
    /// the points are of, with Copy at its right end, and their table down
    /// to the panel's end.
    fn points_tab(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let table = self.point_table(self.explorer.tab);
        if !table.about.is_empty() {
            // The tool of the block at the right end of its header row, as
            // the choices of a plot and the report's Copy: not under it.
            let row = egui::vec2(ui.available_width(), size::CONTROL_HEIGHT);
            let tip = "Copy the table as text: a line per point, tab separated, so it\npastes into a spreadsheet as cells";
            let copy = ui
                .allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let copy = widgets::copy_button(ui, &p, table.len() > 0, tip);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| muted(ui, &p, table.about.clone()));
                    copy
                })
                .inner;
            if copy.clicked() && self.copy_points(ui.ctx(), &table) {
                widgets::mark_copied(ui.ctx(), &copy);
            }
        }
        ui.add_space(size::GAP - size::GROUP);
        let height = ui.available_height().max(80.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
        self.explorer.table_rect = rect;
        let radius = egui::CornerRadius::same(size::RADIUS);
        ui.painter().rect_filled(rect, radius, p.panel);
        if table.len() == 0 {
            crate::plots::centred_hint(ui.painter(), rect, table.hint, p.text_3, size::PAD);
        } else {
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(1.0)));
            inside.set_clip_rect(rect.shrink(1.0));
            let clicked = point_grid(&mut inside, &p, &table, &mut self.explorer.point_selection);
            // The table has the keys from a click in it to a click elsewhere.
            let pressed = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
            if clicked {
                self.explorer.points_have_keys = true;
            } else if pressed.is_some_and(|at| !rect.contains(at)) {
                self.explorer.points_have_keys = false;
            }
        }
        if self.explorer.points_have_keys && !ui.ctx().egui_wants_keyboard_input() {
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

    fn filter_bar(&mut self, ui: &mut Ui) {
        let mut changed = false;
        let p = self.palette.clone();
        // Right to left: the toggles, then the filter in the width they leave.
        let row = egui::vec2(ui.available_width(), size::CONTROL_HEIGHT);
        ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
            let pivot = self.explorer.pivot;
            if widgets::icon_button(ui, &p, Glyph::Pivot, pivot, "Pivot: swap rows and columns, one column per run and one row per setting").clicked() {
                self.explorer.pivot = !pivot;
                // Kept between sessions, as the theme is.
                self.store.set_bool("explorer/pivot", !pivot);
            }
            let invert = self.explorer.filters.invert;
            if widgets::toggle_button(ui, &p, "Invert", invert, "Show the runs the filters do not match").clicked() {
                self.explorer.filters.invert = !invert;
                changed = true;
            }
            let tip = "Show the runs that match in any column, and pass the filter of every\ncolumn (the drop-down at the right of a column header).\nEvery word must match.\nText matches a part of a cell, for example varpro or tolerance.\nA number with a comparison compares the RMS deviation:\n>1e-5 or <=3e-4. =free matches a whole cell.";
            let width = ui.available_width();
            let (edit, cleared) = widgets::clearable_field(ui, &p, "run_filter", &mut self.explorer.filters.text, width, "Filter all columns");
            changed |= edit.on_hover_text(tip).changed();
            if cleared {
                self.explorer.filters.text.clear();
                changed = true;
            }
        });
        if changed {
            self.explorer.forget_points();
            self.refresh_comparison();
        }
    }

    /// Selects one run (or a search's row), as a plain click on it does:
    /// it shows in the plots, on its airfoil, and in the info box.
    pub fn select_run(&mut self, id: &str) {
        self.click_run(id, &[id.to_string()], egui::Modifiers::NONE);
    }

    /// The first row of the run table and the run it shows (a search's
    /// row: the fit it ended on); none for a table without rows.
    pub(crate) fn first_row(&mut self) -> Option<(String, OptimizationRun)> {
        let row = self.table().order.first()?.clone();
        let run = match row_search(&row).and_then(|s| self.projects.search(s)) {
            Some(search) => self.projects.search_result(search).cloned(),
            None => self.projects.run(&row).cloned(),
        }?;
        Some((row, run))
    }

    fn click_run(&mut self, id: &str, order: &[String], modifiers: egui::Modifiers) {
        self.explorer.current = Some(id.to_string());
        let selected = &mut self.projects.selected;
        if modifiers.shift {
            if self.explorer.anchor.is_none() {
                self.explorer.anchor = Some(id.to_string());
            }
            if let Some(anchor) = &self.explorer.anchor {
                let (a, b) = (order.iter().position(|x| x == anchor), order.iter().position(|x| x == id));
                if let (Some(a), Some(b)) = (a, b) {
                    if !modifiers.command {
                        selected.clear();
                    }
                    selected.extend(order[a.min(b)..=a.max(b)].iter().cloned());
                }
            }
        } else if modifiers.command {
            if !selected.remove(id) {
                selected.insert(id.to_string());
            }
            self.explorer.anchor = Some(id.to_string());
        } else {
            selected.clear();
            selected.insert(id.to_string());
            self.explorer.anchor = Some(id.to_string());
        }
        self.on_selection_changed();
    }

    /// A column header: name (click sorts), sort arrow and filter glyph.
    fn header_cell(&mut self, ui: &mut Ui, p: &Palette, column: usize, vertical: bool) {
        let col = &COLUMNS[column];
        let filtered = self.explorer.filters.excluded.contains_key(&column);
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.explorer.sections.push((column, rect));
        // A section dragged onto another takes its place.
        if response.drag_stopped() {
            if let Some(pos) = response.interact_pointer_pos() {
                let across = |r: &egui::Rect| if vertical { r.y_range().contains(pos.y) } else { r.x_range().contains(pos.x) };
                if let Some(&(target, _)) = self.explorer.sections.iter().find(|(c, r)| *c != column && across(r)) {
                    let order = &mut self.explorer.order;
                    let to = order.iter().position(|&c| c == target).unwrap_or(0);
                    order.retain(|&c| c != column);
                    order.insert(to.min(order.len()), column);
                    // The order is kept between sessions.
                    let names = self.explorer.column_names();
                    self.store.set_string("explorer/columns", &names);
                }
            }
        }
        if response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        let glyph_x = rect.right() - CHEVRON_INSET;
        // The glyph is a button of its own in the section: under the
        // pointer, and while its drop-down is open, it stands in a box of
        // the hover grey, as a flat icon button does.
        let button = egui::Rect::from_min_max(egui::pos2(glyph_x - CHEVRON_INSET, rect.top()), rect.right_bottom()).shrink2(egui::vec2(0.0, 2.0));
        let over = !response.dragged() && response.hover_pos().is_some_and(|q| q.x >= button.left());
        let open = self.explorer.popup.as_ref().is_some_and(|popup| popup.column == column);
        if over || open {
            ui.painter().rect_filled(button, egui::CornerRadius::same(size::RADIUS), p.field_hover);
            self.explorer.shaded = Some((column, button));
        }
        ui.painter().text(
            rect.left_center() + egui::vec2(size::GAP, 0.0),
            egui::Align2::LEFT_CENTER,
            col.name,
            egui::FontId::proportional(crate::theme::typeface::BASE),
            p.text_3,
        );
        let glyph = if filtered { Glyph::Filter } else { Glyph::ChevronDown };
        glyph.paint(ui.painter(), egui::pos2(glyph_x, rect.center().y), size::GLYPH, if filtered || over || open { p.text } else { p.text_3 });
        if self.explorer.sort.0 == column {
            let arrow = if self.explorer.sort.1 { Glyph::SortUp } else { Glyph::SortDown };
            arrow.paint(ui.painter(), egui::pos2(rect.right() - ARROW_INSET, rect.center().y), size::GLYPH, p.text_2);
        }
        let response = if col.tooltip.is_empty() { response } else { response.on_hover_text(col.tooltip) };
        if response.clicked() {
            let x = response.interact_pointer_pos().map_or(0.0, |q| q.x);
            if x >= button.left() {
                // A click on the glyph of the open drop-down closed it with
                // its press; any other opens this column's.
                if self.explorer.closed_by_press.take() != Some(column) {
                    // Pivoted, the drop-down opens right of the row name.
                    let anchor = if vertical { egui::Rect::from_min_size(rect.right_top(), egui::Vec2::ZERO) } else { rect };
                    self.open_column_popup(column, anchor);
                }
            } else {
                let (c, asc) = self.explorer.sort;
                self.explorer.sort = (column, if c == column { !asc } else { true });
                self.explorer.forget_points();
                self.refresh_comparison();
            }
        }
        response.context_menu(|ui| {
            if ui.button("Plot as x axis").clicked() {
                self.explorer.x_axis = XAxis::Column(column);
                self.explorer.forget_points();
                self.refresh_comparison();
            }
            if ui.button("Plot as y axis").clicked() {
                self.explorer.y_column = column;
                self.explorer.forget_points();
                self.refresh_comparison();
            }
            ui.separator();
            if ui.button("Filter this column...").clicked() {
                self.open_column_popup(column, rect);
            }
            if ui.button("Clear all filters").clicked() {
                self.explorer.filters = Filters { invert: self.explorer.filters.invert, ..Filters::default() };
                self.explorer.forget_points();
                self.refresh_comparison();
            }
        });
    }

    /// The run table: a grid of the runs along one axis and their settings
    /// along the other, with the settings' names in a band that stays in
    /// view. As rows, a run is a row and the band the header above them;
    /// pivoted, a run is a column and the band the row names at the left.
    /// Only the cells in view are laid out, whichever way the runs run: a
    /// project has thousands of them.
    fn run_grid(&mut self, ui: &mut Ui, pivoted: bool) {
        let p = self.palette.clone();
        let table = self.table();
        let (rows, order, kinds, indent) = (&table.rows, &table.order, &table.kinds, table.indent);
        let columns: Vec<usize> = self.explorer.order.clone();
        self.explorer.sections.clear();
        self.explorer.shaded = None;
        if !ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            self.explorer.closed_by_press = None;
        }
        let text = egui::FontId::proportional(crate::theme::typeface::BASE);
        let mono = egui::FontId::monospace(crate::theme::typeface::BASE);
        let measure = |s: &str, font: &egui::FontId| crate::fonts::layout_width(ui, s, font, false);
        let header_width = |c: usize| crate::fonts::layout_width(ui, COLUMNS[c].name, &text, false) + HEADER_EXTRA;
        let scale = ui.ctx().pixels_per_point().to_bits();
        // Along the settings and along the runs: the band's size, and where
        // each setting and each run begins. Sizes fit their contents, and
        // are measured when the runs change, not on every frame.
        let (band, settings, runs) = if pivoted {
            // Row names as wide as the widest; a run's column as wide as
            // its widest cell.
            let band = columns.iter().map(|&c| header_width(c)).fold(0.0, f32::max);
            let kept = table.lefts.borrow().as_ref().filter(|(s, _)| *s == scale).map(|(_, lefts)| lefts.clone());
            let lefts = kept.unwrap_or_else(|| {
                let mut lefts = Vec::with_capacity(rows.len() + 1);
                let mut at = 0.0;
                lefts.push(at);
                for (_, cells) in rows.iter() {
                    let widest =
                        cells.iter().map(|(cell, value)| measure(value, if cell.is_number() { &mono } else { &text })).fold(0.0, f32::max);
                    at += (widest + CELL_EXTRA).ceil();
                    lefts.push(at);
                }
                let lefts = std::rc::Rc::new(lefts);
                *table.lefts.borrow_mut() = Some((scale, lefts.clone()));
                lefts
            });
            (band, Stops::Even { size: ROW_HEIGHT, count: columns.len() }, Stops::At(lefts))
        } else {
            // A column as wide as its header with room for its glyphs, or
            // its widest cell.
            let kept = table.widths.borrow().as_ref().filter(|(c, s, _)| *c == columns && *s == scale).map(|(_, _, w)| w.clone());
            let widths: Vec<f32> = kept.unwrap_or_else(|| {
                let widths: Vec<f32> = columns
                    .iter()
                    .map(|&c| {
                        let cells = rows
                            .iter()
                            .map(|(_, cells)| measure(&cells[c].1, if cells[c].0.is_number() { &mono } else { &text }) + CELL_EXTRA)
                            .fold(0.0, f32::max);
                        let first = columns.first() == Some(&c);
                        header_width(c).max(cells + if first { indent } else { 0.0 }).ceil()
                    })
                    .collect();
                *table.widths.borrow_mut() = Some((columns.clone(), scale, widths.clone()));
                widths
            });
            let mut at = vec![0.0];
            for width in &widths {
                at.push(at.last().unwrap() + width);
            }
            (HEADER_HEIGHT, Stops::At(std::rc::Rc::new(at)), Stops::Even { size: ROW_HEIGHT, count: rows.len() })
        };
        // A place along the runs and along the settings, as a place on screen.
        let xy = |run: f32, setting: f32| if pivoted { egui::vec2(run, setting) } else { egui::vec2(setting, run) };
        let full = ui.max_rect();
        self.explorer.names = xy(band, 0.0);
        // The band at the top (pivoted: the left), the cells in the rest,
        // less a scroll bar's track where they do not all show.
        let body = egui::Rect::from_min_max(full.min + xy(band, 0.0), full.max);
        let content = xy(runs.end(), settings.end());
        let mut bars = [false; 2];
        for _ in 0..2 {
            bars[0] = content.x > body.width() - if bars[1] { size::SCROLL_TRACK } else { 0.0 };
            bars[1] = content.y > body.height() - if bars[0] { size::SCROLL_TRACK } else { 0.0 };
        }
        let tracks = egui::vec2(if bars[1] { size::SCROLL_TRACK } else { 0.0 }, if bars[0] { size::SCROLL_TRACK } else { 0.0 });
        let viewport = egui::Rect::from_min_max(body.min, (body.max - tracks).max(body.min));
        let page = (viewport.height() / ROW_HEIGHT).floor().max(1.0) as usize;
        let reveal = self.table_keys(ui, order, pivoted, if pivoted { 1 } else { page }).or_else(|| self.take_reveal(order));
        let delete = ui.input(|i| i.key_pressed(egui::Key::Delete));
        // Ctrl+C copies the selected runs while the table has the keys: the
        // heads of the columns in the order shown, then a line a run, tab
        // separated, so they paste into a spreadsheet as cells.
        let copy = ui.memory(|m| m.has_focus(table_focus())) && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
        if copy {
            let picked: Vec<String> = rows
                .iter()
                .filter(|(id, _)| self.projects.selected.contains(id))
                .map(|(_, cells)| columns.iter().map(|&c| cells[c].1.as_str()).collect::<Vec<_>>().join("\t"))
                .collect();
            if !picked.is_empty() {
                let heads = columns.iter().map(|&c| COLUMNS[c].name).collect::<Vec<_>>().join("\t");
                ui.ctx().copy_text(format!("{heads}\n{}\n", picked.join("\n")));
                self.status = format!("Copied {} run{}", picked.len(), if picked.len() == 1 { "" } else { "s" });
                self.status_failed = false;
            }
        }
        let mut clicked: Option<(String, egui::Modifiers)> = None;
        let mut double: Option<String> = None;
        let mut toggle: Option<(String, bool)> = None;
        // The wheel scrolls through the runs: pivoted that is sideways,
        // where the rows (the settings) all show and there is nothing to
        // scroll down to.
        if pivoted && !bars[1] && ui.rect_contains_pointer(full) {
            ui.input_mut(|i| {
                if i.smooth_scroll_delta.x == 0.0 {
                    i.smooth_scroll_delta = egui::vec2(i.smooth_scroll_delta.y, 0.0);
                }
            });
        }
        let grid = ui.scope_id().with(("run_grid", pivoted));
        // The table stays where it is scrolled to when its rows change
        // (sorted another way, filtered, a run added): the columns in view
        // stay in view.
        let mut area = egui::ScrollArea::both()
            .id_salt(("run_grid", pivoted))
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if let Some(x) = self.explorer.scroll_to[0].take() {
            area = area.horizontal_scroll_offset(x);
        }
        if let Some(y) = self.explorer.scroll_to[1].take() {
            area = area.vertical_scroll_offset(y);
        }
        // A selected run in the selection grey, the one under the pointer
        // in the hover grey of a field.
        let (selection, hover) = (p.select, p.field_hover);
        // How far the cells are scrolled as they are drawn.
        let mut drawn = egui::Vec2::ZERO;
        let mut cells_ui = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
        cells_ui.set_clip_rect(viewport.intersect(ui.clip_rect()));
        let scrolled = area.show_viewport(&mut cells_ui, |ui, visible| {
            drawn = visible.min.to_vec2();
            let (all, _) = ui.allocate_exact_size(content, Sense::hover());
            let (run_view, setting_view) = if pivoted { (visible.x_range(), visible.y_range()) } else { (visible.y_range(), visible.x_range()) };
            let shown = settings.span(setting_view.min, setting_view.max);
            let cell_rect = |i: usize, k: usize| egui::Rect::from_min_size(all.min + xy(runs.start(i), settings.start(k)), xy(runs.size(i), settings.size(k)));
            // A run across the settings in view.
            let run_rect = |i: usize| egui::Rect::from_min_size(all.min + xy(runs.start(i), setting_view.min), xy(runs.size(i), setting_view.span()));
            for i in runs.span(run_view.min, run_view.max) {
                let (id, cells) = &rows[i];
                // Every cell has its text for a screen reader; the run takes
                // the clicks, over all of them.
                for k in shown.clone() {
                    let value = &cells[columns[k]].1;
                    if !value.is_empty() {
                        let named = ui.interact(cell_rect(i, k), grid.with((id, columns[k])), Sense::hover());
                        named.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, value));
                    }
                }
                let rect = run_rect(i);
                let response = ui.interact(rect, grid.with(("run", id)), Sense::click());
                if self.projects.selected.contains(id) {
                    ui.painter().rect_filled(rect, 0.0, selection);
                } else if response.hovered() {
                    ui.painter().rect_filled(rect, 0.0, hover);
                }
                for k in shown.clone() {
                    let (cell, value) = &cells[columns[k]];
                    let rect = cell_rect(i, k);
                    let font = if cell.is_number() { mono.clone() } else { text.clone() };
                    // Pivoted, a cell is centred; as rows, numbers stand at
                    // the right and text at the left, the first cell's as
                    // far in as the runs of a search stand in.
                    let (at, align) = if pivoted {
                        (rect.center(), egui::Align2::CENTER_CENTER)
                    } else if cell.is_number() {
                        (rect.right_center() - egui::vec2(CELL_EXTRA / 2.0, 0.0), egui::Align2::RIGHT_CENTER)
                    } else {
                        let stand_in = if k == 0 { indent } else { 0.0 };
                        (rect.left_center() + egui::vec2(CELL_EXTRA / 2.0 + stand_in, 0.0), egui::Align2::LEFT_CENTER)
                    };
                    ui.painter().text(at, align, value, font, p.text);
                    // A search's row opens and closes at its first cell.
                    if let (false, 0, RowKind::Search { open }, Some(search)) = (pivoted, k, kinds[i], row_search(id)) {
                        let centre = egui::pos2(rect.left() + CELL_EXTRA / 2.0 + size::GLYPH / 2.0, rect.center().y);
                        let hit = egui::Rect::from_center_size(centre, egui::vec2(size::GLYPH + size::TIGHT, ROW_HEIGHT));
                        let chevron = ui.interact(hit, grid.with(("open_search", search)), Sense::click());
                        let glyph = if open { Glyph::ChevronDown } else { Glyph::ChevronRight };
                        glyph.paint(ui.painter(), centre, size::GLYPH, if chevron.hovered() { p.text } else { p.text_2 });
                        let chevron = chevron.on_hover_text(if open { "Hide the runs of this search" } else { "Show the runs of this search" });
                        if chevron.clicked() {
                            toggle = Some((search.to_string(), !open));
                        }
                    }
                }
                if response.clicked() {
                    clicked = Some((id.clone(), ui.input(|i| i.modifiers)));
                }
                if response.double_clicked() {
                    double = Some(id.clone());
                }
            }
            // The run to bring into view, in view or not: along the runs
            // only. Across the settings it is a line in the middle of what
            // shows, which is in view wherever the table is scrolled to;
            // the run across all the settings in view reached to the view's
            // very edges, and a fraction of a pixel beyond one of them moved
            // the table sideways with every step through the runs.
            if let Some(i) = reveal.filter(|&i| i < rows.len()) {
                let line = egui::Rect::from_min_size(all.min + xy(runs.start(i), setting_view.center()), xy(runs.size(i), 0.0));
                ui.scroll_to_rect(line, None);
            }
        });
        let offset = scrolled.state.clamped_offset();
        (self.explorer.scrolled, self.explorer.scrolled_across) = if pivoted { (offset.x, offset.y) } else { (offset.y, offset.x) };
        // The band: the settings in view, scrolled as the cells are drawn.
        let (along, start) = if pivoted { (viewport.y_range(), drawn.y) } else { (viewport.x_range(), drawn.x) };
        let band_view = if pivoted {
            egui::Rect::from_min_max(full.min, egui::pos2(body.left(), viewport.bottom()))
        } else {
            egui::Rect::from_min_max(full.min, egui::pos2(viewport.right(), body.top()))
        };
        for k in settings.span(start, start + along.span()) {
            let at = along.min + settings.start(k) - start;
            let rect = if pivoted {
                egui::Rect::from_min_size(egui::pos2(full.left(), at), egui::vec2(band, settings.size(k)))
            } else {
                egui::Rect::from_min_size(egui::pos2(at, full.top()), egui::vec2(settings.size(k), band))
            };
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            cell.set_clip_rect(band_view.intersect(ui.clip_rect()));
            self.header_cell(&mut cell, &p, columns[k], pivoted);
        }
        // Ruled off from the cells, as far as the settings go.
        let ruled = (along.min + settings.end() - start).min(along.max);
        let rule = egui::Stroke::new(1.0, p.rule);
        if pivoted {
            ui.painter().vline(body.left() - 0.5, egui::Rangef::new(full.top(), ruled), rule);
        } else {
            ui.painter().hline(egui::Rangef::new(full.left(), ruled), body.top() - 0.5, rule);
        }
        // The scroll bars at the box's edges, beside and below the cells.
        let bar_tracks = [
            egui::Rect::from_min_max(egui::pos2(body.left(), full.bottom() - size::SCROLL_TRACK), egui::pos2(viewport.right(), full.bottom())),
            egui::Rect::from_min_max(egui::pos2(full.right() - size::SCROLL_TRACK, body.top()), egui::pos2(full.right(), viewport.bottom())),
        ];
        for (axis, sideways) in [(0, true), (1, false)] {
            if !bars[axis] {
                continue;
            }
            let (at, all, view) = if sideways { (offset.x, content.x, viewport.width()) } else { (offset.y, content.y, viewport.height()) };
            if let Some(to) = widgets::scroll_bar(ui, &p, grid.with(("bar", axis)), bar_tracks[axis], at, all, view, sideways) {
                self.explorer.scroll_to[axis] = Some(to);
                ui.ctx().request_repaint();
            }
        }
        table_focus_target(ui, clicked.is_some() || toggle.is_some());
        if let Some((search, open)) = toggle {
            self.toggle_search(&search, open);
            self.explorer.current = Some(search_row(&search));
        } else {
            if let Some((id, modifiers)) = clicked {
                self.click_run(&id, order, modifiers);
            }
            if let Some(id) = double {
                self.load_settings(&id);
            }
        }
        if delete && !self.projects.selected.is_empty() && !ui.ctx().egui_wants_keyboard_input() {
            self.confirm_delete_runs();
        }
    }

    /// Qt's table keys while the run table has the focus. The runs are rows
    /// (pivoted: columns): Up and Down (pivoted: Left and Right) move to
    /// the next run and select it, Page Up and Page Down a page of rows,
    /// Ctrl+Home and Ctrl+End (pivoted: Home and End) to the first and
    /// last. Shift selects from the anchor to there; Ctrl moves without
    /// selecting, and Ctrl+Space then selects or deselects the run. The
    /// run moved to, to scroll into view.
    /// The current run's place in `order` when it is to be brought into view.
    fn take_reveal(&mut self, order: &[String]) -> Option<usize> {
        let current = self.explorer.current.as_ref();
        std::mem::take(&mut self.explorer.reveal).then(|| order.iter().position(|id| Some(id) == current)).flatten()
    }

    fn table_keys(&mut self, ui: &Ui, order: &[String], pivoted: bool, page: usize) -> Option<usize> {
        if !ui.memory(|m| m.has_focus(table_focus())) || order.is_empty() {
            return None;
        }
        // The arrows stay with the table instead of moving the focus.
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(table_focus(), filter));
        let (back, forward) = if pivoted { (Key::ArrowLeft, Key::ArrowRight) } else { (Key::ArrowUp, Key::ArrowDown) };
        let last = order.len() - 1;
        let current = self.explorer.current.as_ref().and_then(|c| order.iter().position(|x| x == c));
        // Right opens the current search, Left closes it (or, on one of its
        // runs, goes up to it).
        if let (false, Some(c)) = (pivoted, current) {
            let (right, left) = ui.input(|i| (i.key_pressed(Key::ArrowRight), i.key_pressed(Key::ArrowLeft)));
            let id = order[c].clone();
            if let Some(search) = row_search(&id) {
                let open = self.explorer.expanded.contains(search);
                if (right && !open) || (left && open) {
                    self.toggle_search(search, right);
                    ui.ctx().request_repaint();
                    return None;
                }
            } else if left {
                if let Some(search) = self.projects.run(&id).and_then(|r| r.search.clone()) {
                    let row = search_row(&search);
                    let at = order.iter().position(|x| *x == row);
                    self.click_run(&row, order, egui::Modifiers::NONE);
                    return at;
                }
            }
        }
        let (target, modifiers) = ui.input(|i| {
            let m = i.modifiers;
            let jump = |key| i.key_pressed(key) && (pivoted || m.command);
            // Without a current run, a move goes to the first.
            let at = |step: isize| current.map_or(0, |c| (c as isize + step).clamp(0, last as isize) as usize);
            let target = if i.key_pressed(back) {
                Some(at(-1))
            } else if i.key_pressed(forward) {
                Some(at(1))
            } else if !pivoted && i.key_pressed(Key::PageUp) {
                Some(at(-(page as isize)))
            } else if !pivoted && i.key_pressed(Key::PageDown) {
                Some(at(page as isize))
            } else if jump(Key::Home) {
                Some(0)
            } else if jump(Key::End) {
                Some(last)
            } else {
                None
            };
            (target, m)
        });
        if modifiers.command && ui.input(|i| i.key_pressed(Key::Space)) {
            if let Some(c) = current {
                self.click_run(&order[c], order, egui::Modifiers::COMMAND);
            }
            return None;
        }
        let target = target?;
        if modifiers.command && !modifiers.shift {
            self.explorer.current = Some(order[target].clone());
        } else {
            let modifiers = egui::Modifiers { shift: modifiers.shift, ..Default::default() };
            self.click_run(&order[target], order, modifiers);
        }
        ui.ctx().request_repaint();
        Some(target)
    }

    /// The info box (no border, no fill of its own: the room between the
    /// table and the buttons): the airfoil's name as its title, what the
    /// airfoil's file says of it, then the facts of the selected run or
    /// search (or what to select). The height they need.
    fn details(&mut self, ui: &mut Ui) -> f32 {
        let p = self.palette.clone();
        let Info { airfoil, note, pairs } = self.info();
        let small = |text: &str, color| RichText::new(text).size(crate::theme::typeface::MUTED).color(color);
        ui.scope(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = size::TIGHT;
            if let Some((name, description)) = &airfoil {
                ui.add(egui::Label::new(RichText::new(name).color(p.text)).truncate());
                if let Some(description) = description {
                    ui.add(egui::Label::new(small(description, p.text_3)).wrap());
                }
                ui.add_space(size::GROUP - size::TIGHT);
            }
            if let Some(note) = &note {
                ui.add(egui::Label::new(small(note, p.text_3)).wrap());
            }
            widgets::readout_list(ui, &p, &pairs);
        })
        .response
        .rect
        .height()
    }

    /// What the info box says.
    pub(crate) fn info(&self) -> Info {
        let named = |a: &spline_fitter::geometry::AirfoilData| (a.display_name().to_string(), a.description().map(String::from));
        // The airfoil of the one run or search selected, else the one on screen.
        let of = |id: &str| self.projects.file.as_ref().and_then(|f| f.airfoil(id)).map(named);
        let shown = self.airfoil.as_ref().map(named);
        let k = self.projects.selected.len();
        if k == 0 {
            return Info { airfoil: shown, note: Some("Select a run to view details".into()), pairs: vec![] };
        }
        if k > 1 {
            return Info { airfoil: shown, note: Some(format!("{k} runs selected")), pairs: vec![] };
        }
        let id = self.projects.selected.iter().next().unwrap();
        if let Some(search) = row_search(id).and_then(|s| self.projects.search(s)) {
            let (c, o) = (&search.spline_config, &search.optimization_config);
            let start = c.num_control_points.to_string();
            let result = if search.cancelled {
                "cancelled"
            } else if search.met {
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
                ("Control points".to_string(), ended_on.unwrap_or_else(|| search.control_points.to_string())),
                ("Max deviation".to_string(), number(search.max_deviation, ".3e")),
                ("Result".to_string(), result.to_string()),
                ("Fits".to_string(), search.fits.to_string()),
                ("Evaluations".to_string(), search.evaluations.to_string()),
                ("Time".to_string(), format_duration(search.elapsed_seconds)),
            ];
            // With an RMS target, its value beside the largest deviation.
            if o.tolerance_metric == ToleranceMetric::RmsDeviation {
                let rms = self.projects.search_result(search).and_then(|r| r.result.report.as_ref()).map(|r| r.rms_deviation);
                if let Some(rms) = rms {
                    pairs.insert(5, ("RMS deviation".to_string(), number(rms, ".3e")));
                }
            }
            return Info { airfoil: of(&search.airfoil), note: None, pairs };
        }
        let Some(run) = self.projects.run(id) else { return Info { airfoil: shown, note: None, pairs: vec![] } };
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
        let junctions = self.projects.file.as_ref().map(|f| f.junction_continuity(run)).unwrap_or_default();
        if !junctions.is_empty() {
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
        Info { airfoil: of(&run.airfoil), note: None, pairs }
    }

    /// The values of a column among the rows other filters let through,
    /// plus the excluded ones; blanks last, numbers first.
    fn column_values(&self, column: usize) -> Vec<(Cell, String)> {
        let mut seen: BTreeMap<String, Cell> = BTreeMap::new();
        let searches = self.projects.searches().iter().filter_map(|s| self.search_cells(s));
        let names = self.projects.airfoil_names();
        let row = |r: &OptimizationRun| row(r, names.get(r.airfoil.as_str()).copied().unwrap_or(""));
        for cells in self.projects.runs().iter().map(row).chain(searches) {
            if self.explorer.filters.matches_except(&cells, Some(column))
                || self.explorer.filters.excluded.get(&column).is_some_and(|e| e.contains(&cells[column].1))
            {
                seen.entry(cells[column].1.clone()).or_insert(cells[column].0.clone());
            }
        }
        let mut values: Vec<(Cell, String)> = seen.into_iter().map(|(t, c)| (c, t)).collect();
        values.sort_by(|a, b| {
            let rank = |v: &(Cell, String)| {
                if v.1.is_empty() {
                    2
                } else if v.0.is_number() {
                    0
                } else {
                    1
                }
            };
            rank(a).cmp(&rank(b)).then_with(|| compare(a, b))
        });
        values
    }

    pub fn open_column_popup(&mut self, column: usize, anchor: egui::Rect) {
        let excluded = self.explorer.filters.excluded.get(&column).cloned().unwrap_or_default();
        self.explorer.popup = Some(ColumnPopup { column, excluded, condition: String::new(), anchor, focused: false });
    }

    /// Applies the popup's exclusions to the column filter.
    fn apply_popup(&mut self) {
        let Some(popup) = &self.explorer.popup else { return };
        if popup.excluded.is_empty() {
            self.explorer.filters.excluded.remove(&popup.column);
        } else {
            self.explorer.filters.excluded.insert(popup.column, popup.excluded.clone());
        }
        self.explorer.forget_points();
        self.refresh_comparison();
    }

    fn column_popup(&mut self, ctx: &egui::Context) {
        let Some(popup) = &self.explorer.popup else { return };
        let p = self.palette.clone();
        let column = popup.column;
        // Under the section's left edge, or right-aligned to its right edge
        // (as far as it shows) where it would pass the window's edge.
        let width = POPUP_CONTENT_WIDTH.max(size::POPUP_MIN_WIDTH - 2.0 * size::PAD) + 2.0 * size::PAD;
        let screen = ctx.content_rect();
        let anchor = popup.anchor;
        let x = if anchor.left() + width > screen.right() { anchor.right().min(screen.right()) - width } else { anchor.left() };
        let position = egui::pos2(x.max(screen.left()), anchor.bottom());
        let values = self.column_values(column);
        let mut close = false;
        let area = egui::Area::new(egui::Id::unique("column_popup")).order(egui::Order::Foreground).fixed_pos(position).show(ctx, |ui| {
            let frame = egui::Frame::new()
                .fill(p.field)
                .stroke(egui::Stroke::new(1.0, p.rule_strong))
                .corner_radius(egui::CornerRadius::same(size::RADIUS))
                .inner_margin(egui::Margin::same(size::PAD as i8));
            frame.show(ui, |ui| {
                ui.set_width(POPUP_CONTENT_WIDTH.max(size::POPUP_MIN_WIDTH - 2.0 * size::PAD));
                ui.spacing_mut().item_spacing.y = size::GAP;
                let half = (POPUP_CONTENT_WIDTH - size::GAP) / 2.0;
                caption(ui, &p, COLUMNS[column].name);
                ui.horizontal(|ui| {
                    for (text, ascending) in [("Sort ascending", true), ("Sort descending", false)] {
                        if ui.add_sized([half, size::CONTROL_HEIGHT], egui::Button::new(text)).clicked() {
                            self.explorer.sort = (column, ascending);
                            close = true;
                        }
                    }
                });
                let popup = self.explorer.popup.as_mut().unwrap();
                let tip = "Unchecks the values it does not match. Enter keeps the result,\nShift+Enter checks the values it matches instead.\nEvery word must match.\nText matches a part of a cell, for example varpro or tolerance.\nA number with a comparison compares the value:\n>1e-5, <=12, =5 or !=3. =free matches the whole cell.";
                let (edit, cleared) = widgets::clearable_field(ui, &p, "popup_condition", &mut popup.condition, POPUP_CONTENT_WIDTH, "Condition");
                let edit = edit.on_hover_text(tip);
                if !popup.focused {
                    edit.request_focus();
                    popup.focused = true;
                }
                let terms: Vec<Term> = parse_filter(&popup.condition);
                let matches = |v: &(Cell, String)| terms.iter().all(|t| term_matches(t, &v.0, &v.1));
                let ruled_out: BTreeSet<String> = if terms.is_empty() { BTreeSet::new() } else { values.iter().filter(|v| !matches(v)).map(|v| v.1.clone()).collect() };
                let keep = |popup: &mut ColumnPopup, add: bool| {
                    if !terms.is_empty() {
                        if add {
                            for v in values.iter().filter(|v| matches(v)) {
                                popup.excluded.remove(&v.1);
                            }
                        } else {
                            popup.excluded.extend(ruled_out.iter().cloned());
                        }
                        popup.condition.clear();
                    }
                };
                // The clear button keeps what the condition showed, then empties it.
                if cleared {
                    keep(popup, false);
                    popup.condition.clear();
                }
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                // Enter elsewhere in the drop-down closes it.
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !edit.has_focus() && !edit.lost_focus() {
                    close = true;
                }
                if enter {
                    let shift = ui.input(|i| i.modifiers.shift);
                    keep(popup, shift);
                }
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!terms.is_empty(), |ui| {
                        let keep_tip = "Uncheck the values the condition does not match (Enter)";
                        if ui.add_sized([half, size::CONTROL_HEIGHT], egui::Button::new("Keep matching")).on_hover_text(keep_tip).clicked() {
                            keep(popup, false);
                        }
                        let add_tip = "Check the values the condition matches (Shift+Enter)";
                        if ui.add_sized([half, size::CONTROL_HEIGHT], egui::Button::new("Add matching")).on_hover_text(add_tip).clicked() {
                            keep(popup, true);
                        }
                    });
                });
                let shown_excluded: BTreeSet<String> = popup.excluded.union(&ruled_out).cloned().collect();
                let all = shown_excluded.is_empty();
                let none = values.iter().all(|v| shown_excluded.contains(&v.1));
                let mut select_all = all;
                let r = widgets::tristate_checkbox(ui, &p, &mut select_all, !all && !none, "Select all");
                if r.clicked() {
                    keep(popup, false);
                    if popup.excluded.is_empty() {
                        popup.excluded = values.iter().map(|v| v.1.clone()).collect();
                    } else {
                        popup.excluded.clear();
                    }
                }
                // The values in a framed list, at most ten rows tall.
                let rows = values.len().clamp(1, 10) as f32;
                let (list, _) = ui.allocate_exact_size(egui::vec2(POPUP_CONTENT_WIDTH, rows * POPUP_ROW + 4.0), egui::Sense::hover());
                let radius = egui::CornerRadius::same(size::RADIUS);
                ui.painter().rect(list, radius, p.panel, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
                let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink(2.0)));
                crate::theme::scroll_handles(&mut inside, &p);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut inside, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for v in &values {
                        let mut checked = !shown_excluded.contains(&v.1);
                        let text = if v.1.is_empty() { "Not used" } else { v.1.as_str() };
                        let color = if ruled_out.contains(&v.1) { p.text_3 } else { p.text };
                        let (row, hover) = ui.allocate_exact_size(egui::vec2(ui.available_width(), POPUP_ROW), egui::Sense::hover());
                        if hover.hovered() {
                            ui.painter().rect_filled(row, 0.0, p.field_hover);
                        }
                        let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(row.shrink2(egui::vec2(size::TIGHT, 0.0))).layout(Layout::left_to_right(Align::Center)));
                        if widgets::checkbox(&mut cell, &p, &mut checked, RichText::new(text).color(color)).clicked() {
                            keep(popup, false);
                            if checked {
                                popup.excluded.remove(&v.1);
                            } else {
                                popup.excluded.insert(v.1.clone());
                            }
                        }
                    }
                });
                if ui.add_sized([POPUP_CONTENT_WIDTH, size::CONTROL_HEIGHT], egui::Button::new("Clear filter")).clicked() {
                    popup.excluded.clear();
                    close = true;
                }
            });
        });
        self.apply_popup();
        let rect = area.response.rect;
        let clicked_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !rect.contains(q)));
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if close || escape || clicked_outside {
            if let Some(popup) = self.explorer.popup.as_mut() {
                popup.condition.clear();
                if clicked_outside {
                    self.explorer.closed_by_press = Some(popup.column);
                }
            }
            self.apply_popup();
            self.explorer.popup = None;
        }
    }
}
