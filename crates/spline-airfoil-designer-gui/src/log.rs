//! The log (Logbook section 7.4, with the table of section 8.6): the
//! project's runs across the window under the sheet, as rows, as columns
//! or as a chart. Its top row holds the project, the filter's tokens and
//! field, the count, the view and the actions on the selected runs.
//!
//! What the rows are made from (the filter, the sort, the counts, the
//! columns' widths, the ruler's ticks) is worked out when they change, not
//! on every frame: a project has thousands of runs.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use eframe::egui::{self, Align, FontId, Key, Layout, Rect, RichText, Sense, Ui};
use spline_airfoil_designer::formatting::format_count_with;
use spline_airfoil_designer::project::{AirfoilKey, ProjectAirfoil, Run, Search};

use crate::app::App;
use crate::explorer::Row;
use crate::runs::{
    comparison_text, comparison_words, parse_filter, run_attention, search_attention, split_comparisons, term_matches, Attention, Cell, Term,
    XAxis, AIRFOIL_COLUMN, COLUMNS, CONTROL_POINTS_COLUMN, GROUPS, MAX_DEVIATION_COLUMN, RMS_DEVIATION_COLUMN, RUN_COLUMN,
};
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets::{self, RulerMark, RulerTick};

/// What the log says without a project, or without runs and an airfoil to
/// fit (Logbook section 7.4, Empty log).
pub const NO_PROJECT_HINT: &str = "Every fit is kept here as a run, to compare, reload and save as a project.";
/// What it says where the filters hide every run.
pub const NO_MATCH_HINT: &str = "No run matches these filters.";
/// The same, where the airfoils are rows (the Rows and the Columns views).
pub const NO_AIRFOIL_MATCH_HINT: &str = "No airfoil matches these filters.";
/// What the empty chart says.
pub const CHART_EMPTY_HINT: &str = "Each run is a point here. Fit the airfoil to plot the first.";
/// The chart's choices while it follows a sweep.
pub const SWEEP_CHART_TIP: &str = "The chart follows the sweep and returns to your columns when it ends";
/// The filter field's placeholder.
const FILTER_HINT: &str = "Filter runs: words, or a comparison such as >1e-5 (RMS deviation)";
/// What a cell of a setting the run did not use says on hover.
const NOT_USED_TIP: &str = "Not used by this run";
/// The en dash such a cell shows.
const NOT_USED: &str = "\u{2013}";

/// The least width the log's filter keeps: room for a comparison and a
/// word. The project name, the view's segments, then the count give way
/// to it, and filter tokens fold into one.
pub const LOG_FILTER_MIN: f32 = 240.0;

const ROW: f32 = size::ROW_HEIGHT;
const HEAD: f32 = size::HEAD_HEIGHT;
/// What a head adds to its text: the padding before it, and after it the
/// sort triangle and the funnel's box.
const HEAD_EXTRA: f32 = 2.0 * size::CELL_PADDING + size::CONTROL_GAP + size::SORT_TRIANGLE + size::FUNNEL_BOX;
const CELL_EXTRA: f32 = 2.0 * size::CELL_PADDING;
/// How far in from a column's right edge its numbers and its head end
/// (one right edge for both, Logbook section 7.4): left of the funnel's
/// box, which never covers the head.
const NUMBER_RIGHT: f32 = size::FUNNEL_BOX + size::CONTROL_GAP;

/// F8 with no row that needs attention, and with none but the current.
pub const NO_ATTENTION: &str = "No run needs attention";
pub const NO_OTHER_ATTENTION: &str = "No other runs need attention";

/// Whether the log showed its Columns view when it was last chosen:
/// "explorer/columns_view", or where that was never written,
/// "explorer/pivot", the key of the view's old name (Pivot), so a choice
/// made before the rename is kept.
pub(crate) fn kept_columns_view(store: &crate::store::Store) -> bool {
    store.bool("explorer/columns_view", store.bool("explorer/pivot", false))
}

/// The log's keyboard focus: the rows, the columns or the chart hold it,
/// and by default (Logbook section 7.4, Keys).
pub(crate) fn table_focus() -> egui::Id {
    egui::Id::unique("run_table_focus")
}

/// A column's head (in the Columns view, a row's name): one a frame, in the view shown.
pub(crate) fn head_id(column: usize) -> egui::Id {
    egui::Id::unique(("log_head", column))
}

/// Registers the log as the focus's holder for this frame (egui drops the
/// focus of a widget it does not see). `take`: a run was clicked.
fn table_focus_target(ui: &Ui, take: bool) {
    let response = ui.interact(ui.max_rect(), table_focus(), Sense::focusable_noninteractive());
    if take {
        response.request_focus();
    }
}

/// A row of the run table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowKind {
    /// A run of its own.
    Run,
    /// A tolerance search, its runs shown below it when open.
    Search { open: bool },
    /// A run of an open search.
    InSearch,
    /// An airfoil, its runs and searches shown below it (in the Columns
    /// view, after it) when open; `runs`: it has runs to open to.
    Airfoil { open: bool, runs: bool },
}

impl RowKind {
    /// Whether the row opens and closes: a chevron before its Run cell.
    fn opens(self) -> bool {
        matches!(self, RowKind::Search { .. } | RowKind::Airfoil { runs: true, .. })
    }
}

/// The rows of the log and what is worked out from them, kept until what
/// they are made from changes.
pub(crate) struct Table {
    key: TableKey,
    pub rows: Vec<(Row, Cells)>,
    /// The rows, in table order.
    pub order: Vec<Row>,
    kinds: Vec<RowKind>,
    /// How far each row stands in, in steps of `SEARCH_INDENT`: 1 for a
    /// fit of an open search or a run of an open airfoil, 2 for a fit of
    /// an open search of an open airfoil.
    depths: Vec<u8>,
    /// The rows are grouped by airfoil (the Rows and the Columns views).
    pub grouped: bool,
    /// Grouped: the airfoils shown, and those of the project.
    pub airfoils_shown: usize,
    pub airfoils_total: usize,
    /// The airfoil of each row.
    airfoils: Vec<AirfoilKey>,
    /// What each row's lamp says.
    pub(crate) lamps: Vec<Option<Attention>>,
    /// Where each row is in `order`.
    pub(crate) places: HashMap<Row, usize>,
    /// Per column: every cell that holds something holds a number.
    numeric: Vec<bool>,
    /// Per column: the rows do not all say the same.
    differs: Vec<bool>,
    /// Runs that pass the filters, runs in all, and shown rows that missed.
    pub passed: usize,
    pub total: usize,
    pub missed: usize,
    /// The column filters' tokens, by column.
    tokens: BTreeMap<usize, String>,
    /// A row opens and closes: the Run column has room for its chevron.
    has_chevrons: bool,
    /// The deepest a row stands in.
    max_depth: u8,
    /// Rows that need attention, for the ruler's ticks.
    pub(crate) attention: Vec<usize>,
    /// What F8 walks, in table order: each row with an alert lamp, and
    /// after a closed row (a search's, an airfoil's) each row with one it
    /// opens to, as (place, 0 for the row or k for the k-th inside it,
    /// row, lamp).
    pub(crate) walk: Vec<(usize, usize, Row, Attention)>,
    /// Where each row inside a closed row would stand: the closed row's
    /// place and its own place below it, from 1.
    closed_fits: HashMap<Row, (usize, usize)>,
    /// The project the rows are of (when it was made) and its largest run
    /// number: runs past it in the next table are new.
    project: Option<String>,
    max_run: u32,
    /// The ruler's ticks as drawn, for the selection, the shown row and
    /// the track's height they were worked out for.
    ruler: RefCell<Option<((BTreeSet<Row>, Option<usize>, u32), Rc<Vec<RulerMark>>)>>,
    /// The ticks of the rows that need attention, for the track's height:
    /// worked out once, as many as the library has, not again when the
    /// selection moves.
    attention_marks: RefCell<Option<(u32, Rc<Vec<RulerMark>>)>>,
    /// The width of each row's cells (the Run column's in bold), a row
    /// after the other, for a font scale: the columns' widths and the
    /// Columns view's are worked out from them.
    cell_widths: RefCell<Option<(u32, Rc<Vec<f32>>)>>,
    /// Per column: its width as rows and the lines of its head, for a
    /// font scale and whether profiles are drawn.
    widths: RefCell<Option<((u32, bool), Rc<Widths>)>>,
    /// In the Columns view: where each run's column begins and, last, where the last
    /// ends, for a font scale and the rows shown.
    lefts: RefCell<Option<((u32, Vec<usize>, bool), Rc<Vec<f32>>)>>,
}

/// The columns' widths and their heads' lines.
pub(crate) struct Widths {
    width: Vec<f32>,
    heads: Vec<Vec<String>>,
    /// A head's width on one line (a row name in the Columns view).
    names: Vec<f32>,
}

/// What the rows are made from.
#[derive(PartialEq)]
struct TableKey {
    stamp: u64,
    /// Airfoils, runs and searches (a change that was not stamped).
    counts: [usize; 3],
    filters: crate::runs::Filters,
    sort: (usize, bool),
    expanded: BTreeSet<u32>,
    /// Grouped by airfoil, and the airfoils open.
    grouped: bool,
    open_airfoils: BTreeSet<AirfoilKey>,
}

/// The width of each row's cells as drawn, by row: measured once for the
/// cells it has ([`RowCells`]), so a filter typed, a sort, a row hidden in
/// the Columns view or a run added measures no other row again. A row's
/// widths go with the cells they were measured of (held weakly: cells
/// made anew are another allocation); all go when the font scale changes.
#[derive(Default)]
pub(crate) struct CellMeasures {
    scale: Option<u32>,
    rows: HashMap<Row, (std::rc::Weak<Vec<(Cell, String)>>, Box<[f32]>)>,
}

impl CellMeasures {
    /// The widths measured of `cells`, the row's cells as they are.
    fn of(&self, row: Row, cells: &Cells) -> Option<&[f32]> {
        self.rows.get(&row).filter(|(made, _)| std::ptr::eq(made.as_ptr(), Rc::as_ptr(cells))).map(|(_, w)| &**w)
    }

    /// Forgets the rows whose cells are no more (their runs deleted, or
    /// made anew).
    fn prune(&mut self) {
        self.rows.retain(|_, (made, _)| made.strong_count() > 0);
    }
}

#[cfg(test)]
impl CellMeasures {
    /// How many rows are measured.
    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }
}

#[cfg(test)]
impl Table {
    /// The widths of the rows' cells, if measured.
    pub(crate) fn cells_measured(&self) -> Option<Rc<Vec<f32>>> {
        self.cell_widths.borrow().as_ref().map(|(_, w)| w.clone())
    }
}

/// The rows a closed row opens to, each with its lamp.
type ClosedFits = Vec<(Row, Option<Attention>)>;

/// The rows as built: [`App::build_rows`].
pub(crate) struct Built {
    pub rows: Vec<(Row, Cells)>,
    kinds: Vec<RowKind>,
    depths: Vec<u8>,
    airfoils: Vec<AirfoilKey>,
    lamps: Vec<Option<Attention>>,
    /// The rows inside closed rows that pass the filters, in the order the
    /// row lists them open: by the closed row's place, each with its lamp.
    closed: Vec<(usize, ClosedFits)>,
    passed: usize,
    total: usize,
    /// The runs of their own and searches shown that missed.
    missed: usize,
    grouped: bool,
    airfoils_total: usize,
    tokens: BTreeMap<usize, String>,
}

/// A row of the log as it is built: its row, cells, airfoil and lamp.
type Entry = (Row, Cells, AirfoilKey, Option<Attention>);

/// The Run cell of an airfoil's row: how many runs it has ("4 runs", "1
/// run"), sorted by that count, or "not fitted", as 0.
fn airfoil_run_cell(runs: usize) -> (Cell, String) {
    let text = if runs == 0 { "not fitted".to_string() } else { format_count_with(runs, "run", "runs") };
    (Cell::Keyed(runs as f64, text.clone()), text)
}

/// The cells of an airfoil's row: its run count, its
/// name, and its best run's Max deviation and Control points (`best`, that
/// run's cells); every other cell blank, as it sums its runs up.
fn airfoil_cells(runs: usize, name: &str, best: Option<&[(Cell, String)]>) -> Vec<(Cell, String)> {
    let mut cells = vec![(Cell::Blank, String::new()); COLUMNS.len()];
    cells[RUN_COLUMN] = airfoil_run_cell(runs);
    cells[AIRFOIL_COLUMN] = (Cell::Text(name.to_string()), name.to_string());
    if let Some(best) = best {
        for c in [MAX_DEVIATION_COLUMN, CONTROL_POINTS_COLUMN] {
            cells[c] = best[c].clone();
        }
    }
    cells
}

/// A row's cells with their texts, shared by the tables made of them.
pub(crate) type Cells = Rc<Vec<(Cell, String)>>;

/// Each row's cells, made once for what the row is made of: the log's
/// rows, remade when a filter is typed, a sort chosen, a search opened or
/// a run added, take them from here rather than writing every number of
/// every run again; a run added or changed makes its own row's cells
/// alone. Forgotten when the decimal point changes.
#[derive(Default)]
pub(crate) struct RowCells {
    point: Option<char>,
    rows: HashMap<Row, (Source, Option<Cells>)>,
}

/// What a row's cells are made of, held weakly: the same allocation is the
/// same content. The project changes a run, search or airfoil only through
/// `Arc::make_mut`, which (as a weak reference is held here) moves the
/// changed one to another allocation, and no other is made where a held
/// one was: cells made of one allocation are made of what it holds.
pub(crate) enum Source {
    /// A run and its airfoil.
    Run(std::sync::Weak<Run>, Option<std::sync::Weak<ProjectAirfoil>>),
    /// A search, the fit it shows and its airfoil.
    Search(std::sync::Weak<Search>, Option<std::sync::Weak<Run>>, Option<std::sync::Weak<ProjectAirfoil>>),
    /// An airfoil, how many runs it has and its best.
    Airfoil(std::sync::Weak<ProjectAirfoil>, usize, Option<std::sync::Weak<Run>>),
}

/// A weak reference to `arc`.
fn weak<T>(arc: &std::sync::Arc<T>) -> std::sync::Weak<T> {
    std::sync::Arc::downgrade(arc)
}

/// Whether `held` refers to `arc`'s allocation.
fn is_of<T>(held: &std::sync::Weak<T>, arc: &std::sync::Arc<T>) -> bool {
    std::ptr::eq(held.as_ptr(), std::sync::Arc::as_ptr(arc))
}

/// The same of what may be none (both none, too).
fn same<T>(held: &Option<std::sync::Weak<T>>, arc: Option<&std::sync::Arc<T>>) -> bool {
    match (held, arc) {
        (Some(w), Some(a)) => is_of(w, a),
        (None, None) => true,
        _ => false,
    }
}

/// What a row's cells are made of, as the project holds it now.
#[derive(Clone, Copy)]
pub(crate) enum Made<'a> {
    Run(&'a std::sync::Arc<Run>, Option<&'a std::sync::Arc<ProjectAirfoil>>),
    Search(&'a std::sync::Arc<Search>, Option<&'a std::sync::Arc<Run>>, Option<&'a std::sync::Arc<ProjectAirfoil>>),
    Airfoil(&'a std::sync::Arc<ProjectAirfoil>, usize, Option<&'a std::sync::Arc<Run>>),
}

impl Made<'_> {
    /// Whether `source` is what this is made of.
    fn is(&self, source: &Source) -> bool {
        match (self, source) {
            (Made::Run(r, a), Source::Run(sr, sa)) => is_of(sr, r) && same(sa, *a),
            (Made::Search(s, r, a), Source::Search(ss, sr, sa)) => is_of(ss, s) && same(sr, *r) && same(sa, *a),
            (Made::Airfoil(a, n, b), Source::Airfoil(sa, sn, sb)) => is_of(sa, a) && n == sn && same(sb, *b),
            _ => false,
        }
    }

    fn source(&self) -> Source {
        match *self {
            Made::Run(r, a) => Source::Run(weak(r), a.map(weak)),
            Made::Search(s, r, a) => Source::Search(weak(s), r.map(weak), a.map(weak)),
            Made::Airfoil(a, n, b) => Source::Airfoil(weak(a), n, b.map(weak)),
        }
    }
}

impl Source {
    /// Whether what it was made of is still held by the project (or a
    /// deletion that can be restored).
    fn alive(&self) -> bool {
        match self {
            Source::Run(r, _) => r.strong_count() > 0,
            Source::Search(s, _, _) => s.strong_count() > 0,
            Source::Airfoil(a, _, _) => a.strong_count() > 0,
        }
    }
}

impl RowCells {
    /// Forgets the cells written with another decimal point.
    pub(crate) fn keep_for_point(&mut self) {
        let point = spline_airfoil_designer::formatting::decimal_point();
        if self.point != Some(point) {
            self.point = Some(point);
            self.rows.clear();
        }
    }

    /// The cells of `row`, made of `made` by `make` where they were not yet.
    pub(crate) fn of(&mut self, row: Row, made: Made, make: impl FnOnce() -> Vec<(Cell, String)>) -> Cells {
        self.of_some(row, made, || Some(make())).expect("made")
    }

    /// The cells of `row` where it has some, made of `made` by `make` where
    /// they were not yet.
    fn of_some(&mut self, row: Row, made: Made, make: impl FnOnce() -> Option<Vec<(Cell, String)>>) -> Option<Cells> {
        if let Some((_, cells)) = self.rows.get(&row).filter(|(source, _)| made.is(source)) {
            return cells.clone();
        }
        let cells = make().map(Rc::new);
        self.rows.insert(row, (made.source(), cells.clone()));
        cells
    }

    /// Runs that moved to another allocation unchanged in what the log
    /// shows (`moved`: where each was, and it): the cells made of them stay.
    pub(crate) fn moved(&mut self, moved: &[(*const Run, std::sync::Arc<Run>)]) {
        if moved.is_empty() {
            return;
        }
        let to: HashMap<*const Run, &std::sync::Arc<Run>> = moved.iter().map(|(was, run)| (*was, run)).collect();
        let repoint = |held: &mut std::sync::Weak<Run>| {
            if let Some(run) = to.get(&held.as_ptr()) {
                *held = weak(run);
            }
        };
        for (source, _) in self.rows.values_mut() {
            match source {
                Source::Run(run, _) | Source::Search(_, Some(run), _) | Source::Airfoil(_, _, Some(run)) => repoint(run),
                Source::Search(_, None, _) | Source::Airfoil(_, _, None) => {}
            }
        }
    }

    /// Forgets the rows of runs, searches and airfoils that are no more,
    /// where it holds more rows than the project has (`rows`).
    fn prune(&mut self, rows: usize) {
        if self.rows.len() > rows {
            self.rows.retain(|_, (source, _)| source.alive());
        }
    }
}

/// What the row menu's item chosen does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum RowAction {
    Load,
    Compare,
    Copy,
    Delete,
}

/// What a box in the chart round no run says.
pub const NO_RUN_IN_BOX: &str = "No run is inside the box: the selection stays";

/// Rows as the statuses count them: "3 runs", "2 runs and 1 search",
/// "2 airfoils".
pub(crate) fn rows_words(rows: &BTreeSet<Row>) -> String {
    let count = |kind: fn(&Row) -> bool| rows.iter().filter(|r| kind(r)).count();
    let runs = count(|r| matches!(r, Row::Run(_)));
    let searches = count(|r| matches!(r, Row::Search(_)));
    let airfoils = count(|r| matches!(r, Row::Airfoil(_)));
    let mut parts: Vec<String> = [(airfoils, "airfoil", "airfoils"), (searches, "search", "searches")]
        .into_iter()
        .filter(|(n, _, _)| *n > 0)
        .map(|(n, one, many)| format_count_with(n, one, many))
        .collect();
    if runs > 0 || parts.is_empty() {
        parts.insert(0, format_count_with(runs, "run", "runs"));
    }
    match parts.as_slice() {
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => unreachable!(),
    }
}

/// What the round button says of the new runs past the view's end (its
/// tooltip, and its name for a screen reader), of the rows that hold them
/// (a run's own, or a closed search's or airfoil's, with how many are
/// inside): "248 new runs below. Ctrl+End shows them"; "12 new runs below,
/// in 3 airfoils. ..."; "14 new runs below, 12 of them in 3 airfoils.
/// ...". In the Columns view they are "to the right".
pub(crate) fn new_runs_text(unseen: &BTreeMap<Row, usize>, columns: bool) -> String {
    let runs: usize = unseen.values().sum();
    let closed: BTreeSet<Row> = unseen.keys().copied().filter(|r| !matches!(r, Row::Run(_))).collect();
    let inside: usize = closed.iter().map(|r| unseen[r]).sum();
    let at = match inside {
        0 => String::new(),
        n if n == runs => format!(", in {}", rows_words(&closed)),
        n => format!(", {} of them in {}", grouped(n), rows_words(&closed)),
    };
    let past = if columns { "to the right" } else { "below" };
    format!("{} {past}{at}. Ctrl+End shows {}", format_count_with(runs, "new run", "new runs"), if runs == 1 { "it" } else { "them" })
}

/// The round button's tooltip, and its name for a screen reader, where no
/// new runs are past the view's end (`new_runs_text` says those).
pub const FOLLOW_TIP: &str = "Show the newest run and follow the runs as they are added";

/// Whether the log follows the runs a batch of fits adds one after another
/// (a sweep, Fit all airfoils), as a chat follows its answer while it is
/// written.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Following {
    /// No batch runs: new runs leave the view where it is.
    #[default]
    Off,
    /// Each new run's row is brought into view as it is added.
    On,
    /// The user scrolled away from the newest run: the view stays where they
    /// put it, and the round button at the foot brings it back.
    Away,
}

/// The log following a batch's runs (Logbook section 7.4, While fitting):
/// on as the batch starts; away once the user scrolls the newest run's row
/// out of view; on again when they scroll it back into view (to the end,
/// where new runs are listed last) or press the round button; off once the
/// batch has ended and its last run is in view.
#[derive(Debug, Default)]
pub(crate) struct Follow {
    pub(crate) state: Following,
    /// The run added last.
    pub(crate) newest: Option<u32>,
    /// Its row is to be brought into view the next time the runs are drawn.
    pending: bool,
    /// The batch ended: following ends once the runs have been drawn.
    ending: bool,
    /// The view the runs were drawn in last (the Columns view or not), how
    /// far along the runs it was scrolled (a change the log did not make is
    /// the user's) and how long the runs were.
    last: Option<(bool, f32, f32)>,
    /// The newest run's row was in view as last drawn.
    #[cfg(test)]
    pub(crate) newest_shown: bool,
}

impl Follow {
    /// A batch starts: its runs are followed.
    pub(crate) fn start(&mut self) {
        *self = Follow { state: Following::On, last: self.last, ..Follow::default() };
    }

    /// A batch added `run` (or put it in an earlier run's place).
    pub(crate) fn added(&mut self, run: u32) {
        if self.state != Following::Off {
            self.newest = Some(run);
            self.pending = true;
        }
    }

    /// The batch ended: a last run still to show is shown, then following
    /// ends.
    pub(crate) fn end(&mut self) {
        if self.state == Following::On && self.pending {
            self.ending = true;
        } else {
            self.state = Following::Off;
            self.pending = false;
        }
    }

    /// Whether a batch's runs are being followed (or were, until the user
    /// scrolled away).
    pub(crate) fn active(&self) -> bool {
        self.state != Following::Off
    }

    /// The round button: the newest run in view again, and followed.
    pub(crate) fn resume(&mut self) {
        if self.state != Following::Off {
            self.state = Following::On;
            self.pending = self.newest.is_some();
        }
    }

    /// Whether the newest run's row is to be brought into view now, the
    /// runs `length` long in the view `columns`: it is followed and has not
    /// been yet. Not while the runs are longer than they were drawn last:
    /// a scroll area takes an offset past the length it last had for a pull
    /// past its end, and springs back from it; the next frame brings it.
    fn take_pending(&mut self, ui: &Ui, columns: bool, length: f32) -> bool {
        if self.state != Following::On {
            self.pending = false;
        }
        if !self.pending {
            return false;
        }
        if !self.last.is_some_and(|(c, _, was)| c == columns && length <= was + 0.5) {
            ui.ctx().request_repaint();
            return false;
        }
        self.pending = false;
        true
    }

    /// Where the view drawn as `columns` was scrolled to, as last drawn.
    fn offset(&self, columns: bool) -> Option<f32> {
        self.last.filter(|(c, _, _)| *c == columns).map(|(_, at, _)| at)
    }

    /// The runs were drawn scrolled to `at`; `ours` where the log scrolled
    /// them itself. A scroll of the user's (the wheel, the scroll bar or
    /// ruler, the keys, a row revealed) follows the newest run where it
    /// leaves its row in view and stops following where it does not.
    fn drawn(&mut self, columns: bool, at: f32, length: f32, ours: bool, newest_in_view: bool) {
        let moved = !ours && self.offset(columns).is_some_and(|was| (was - at).abs() > 0.5);
        if moved && self.state != Following::Off {
            self.state = if newest_in_view { Following::On } else { Following::Away };
        }
        self.last = Some((columns, at, length));
        #[cfg(test)]
        {
            self.newest_shown = newest_in_view;
        }
    }

    /// The end of a frame of the log, its runs `listed` as rows or columns
    /// (not in the chart, which follows by its range): a batch that ended
    /// stops being followed once its last run is in view.
    pub(crate) fn frame_done(&mut self, listed: bool) {
        if !listed {
            self.pending = false;
        }
        if self.ending && !self.pending {
            self.ending = false;
            self.state = Following::Off;
            self.pending = false;
        }
    }
}

/// The offset that brings `start..start + len` into a view `view` long
/// scrolled to `at`, with `margin` beside it where there is room: as little
/// a move as does it (none where it is in view), and from an unknown place,
/// to show it last. Within `0..content - view`.
fn into_view(start: f32, len: f32, margin: f32, at: Option<f32>, view: f32, content: f32) -> f32 {
    let end = start + len + margin - view;
    let to = match at {
        Some(at) if start < at => start - margin,
        Some(at) if start + len > at + view => end,
        Some(at) => at,
        None => end,
    };
    to.clamp(0.0, (content - view).max(0.0))
}

/// Groups a count's digits: "12,407".
pub(crate) fn grouped(n: usize) -> String {
    format_count_with(n, "", "").trim_end().to_string()
}

/// What a column filter's token says: the condition that set it ("Max
/// deviation > 2e-06"), else the values it keeps or leaves out, two at
/// most ("Optimizer: VarPro LM", "Knots: not Free"), else how many it
/// keeps ("Degree: 3 of 5 values").
fn token_text(column: usize, said: Option<&String>, excluded: &BTreeSet<String>, all: &BTreeSet<String>) -> String {
    let name = COLUMNS[column].name;
    if let Some(condition) = said {
        let words: Vec<String> = parse_filter(condition).iter().map(comparison_words).collect();
        return format!("{name} {}", words.join(" "));
    }
    let shown = |v: &String| if v.is_empty() { "Not used".to_string() } else { v.clone() };
    let kept: Vec<String> = all.iter().filter(|v| !excluded.contains(*v)).map(shown).collect();
    let out: Vec<String> = excluded.iter().map(shown).collect();
    if kept.is_empty() {
        format!("{name}: none")
    } else if kept.len() <= 2 {
        format!("{name}: {}", kept.join(", "))
    } else if out.len() <= 2 {
        format!("{name}: not {}", out.join(", "))
    } else {
        format!("{name}: {} of {} values", kept.len(), all.len())
    }
}

/// A token of the top row.
#[derive(Clone)]
enum Token {
    Not,
    Column(usize, String),
    Comparison(usize, String),
}

impl Token {
    fn text(&self) -> &str {
        match self {
            Token::Not => "Not",
            Token::Column(_, t) | Token::Comparison(_, t) => t,
        }
    }
}

impl App {
    /// The rows of the log in table order, with their cells, and what the
    /// count and the tokens say. The runs of their own and the tolerance
    /// searches that pass the filters, sorted; below an open search, its
    /// runs that pass the filters, sorted the same way. A search shows when
    /// it or one of its runs passes the filters. Grouped by airfoil (the
    /// Rows and the Columns views,
    /// [`crate::explorer::ExplorerState::grouped`]), a row an airfoil,
    /// sorted by its own cells, and below an open one those rows of its
    /// airfoil; an airfoil shows when one of its rows does, or, without
    /// runs, when its name passes the filters.
    pub(crate) fn build_rows(&self) -> Built {
        let filters = &self.explorer.filters;
        let matcher = filters.matcher(None);
        let mut own: Vec<Entry> = Vec::new();
        let mut fits: BTreeMap<u32, Vec<(Entry, bool)>> = BTreeMap::new();
        let mut passed = 0;
        // Every text of each filtered column, for its token.
        let mut values: BTreeMap<usize, BTreeSet<String>> = filters.excluded.keys().map(|c| (*c, BTreeSet::new())).collect();
        let mut note = |cells: &[(Cell, String)]| {
            for (c, all) in values.iter_mut() {
                all.insert(cells[*c].1.clone());
            }
        };
        // Each row's cells are made once (`RowCells`): a filter typed, a
        // sort or a run added only matches and orders them.
        let mut made = self.explorer.row_cells.borrow_mut();
        made.keep_for_point();
        made.prune(self.projects.runs().len() + self.projects.searches().len() + self.projects.airfoils().len());
        for r in self.projects.runs() {
            let cells = self.run_row_cells(&mut made, r);
            note(&cells);
            let shows = matcher.shows(&cells);
            passed += usize::from(shows);
            let entry = (Row::Run(r.number), cells, r.airfoil, run_attention(r));
            match r.search {
                None if shows => own.push(entry),
                None => {}
                Some(s) => fits.entry(s).or_default().push((entry, shows)),
            }
        }
        for s in self.projects.searches() {
            let Some(cells) = self.search_row_cells(&mut made, s) else { continue };
            note(&cells);
            let any = fits.get(&s.number).is_some_and(|f| f.iter().any(|(_, shows)| *shows));
            if matcher.shows(&cells) || any {
                own.push((Row::Search(s.number), cells, s.airfoil, search_attention(s)));
            }
        }
        self.sort_rows_by(&mut own, |e| &e.1);
        let grouped = self.explorer.grouped();
        let mut built = Built {
            rows: Vec::new(),
            kinds: Vec::new(),
            depths: Vec::new(),
            airfoils: Vec::new(),
            lamps: Vec::new(),
            closed: Vec::new(),
            passed,
            total: self.projects.runs().len(),
            missed: own.iter().filter(|e| e.3 == Some(Attention::Missed)).count(),
            grouped,
            airfoils_total: self.projects.airfoils().len(),
            tokens: BTreeMap::new(),
        };
        // A row and, open, those inside it (closed, where they would
        // stand, for F8).
        let push = |built: &mut Built, (id, cells, airfoil, lamp): Entry, kind: RowKind, depth: u8| {
            built.kinds.push(kind);
            built.depths.push(depth);
            built.rows.push((id, cells));
            built.airfoils.push(airfoil);
            built.lamps.push(lamp);
        };
        // A run's or search's row at `depth`, its search's fits under it.
        let mut place_entry = |built: &mut Built, entry: Entry, depth: u8, closed: Option<&mut ClosedFits>| {
            let id = entry.0;
            let open = id.search().is_some_and(|s| self.explorer.expanded.contains(&s));
            let lamp = entry.3;
            let kind = if id.search().is_some() { RowKind::Search { open } } else { RowKind::Run };
            let mut inside: Vec<(Entry, bool)> = id.search().and_then(|s| fits.remove(&s)).unwrap_or_default().into_iter().filter(|(_, shows)| *shows).collect();
            self.sort_rows_by(&mut inside, |e| &e.0 .1);
            match closed {
                // Inside a closed airfoil: the row and its fits, in order.
                Some(list) => {
                    list.push((id, lamp));
                    list.extend(inside.into_iter().map(|((id, _, _, lamp), _)| (id, lamp)));
                }
                None => {
                    push(built, entry, kind, depth);
                    if open {
                        for (fit, _) in inside {
                            push(built, fit, RowKind::InSearch, depth + 1);
                        }
                    } else if !inside.is_empty() {
                        built.closed.push((built.rows.len() - 1, inside.into_iter().map(|((id, _, _, lamp), _)| (id, lamp)).collect()));
                    }
                }
            }
        };
        if grouped {
            let mut by_airfoil: BTreeMap<AirfoilKey, Vec<Entry>> = BTreeMap::new();
            for entry in own {
                by_airfoil.entry(entry.2).or_default().push(entry);
            }
            // Each airfoil's runs, in one pass (a library holds thousands).
            let mut runs_of: HashMap<AirfoilKey, Vec<&std::sync::Arc<Run>>> = HashMap::new();
            for r in self.projects.runs() {
                runs_of.entry(r.airfoil).or_default().push(r);
            }
            let mut airfoils: Vec<(Entry, Vec<Entry>, bool)> = Vec::new();
            for a in self.projects.airfoils() {
                let of = runs_of.remove(&a.key).unwrap_or_default();
                let runs = of.len();
                let inside = by_airfoil.remove(&a.key).unwrap_or_default();
                let facts = crate::runs::Of::airfoil(Some(a));
                let name = facts.name;
                let best = crate::explorer::best_run(of.iter().map(|r| &***r));
                let best_arc = best.and_then(|b| of.iter().copied().find(|r| std::ptr::eq(&***r, b)));
                let cells = made.of(Row::Airfoil(a.key), Made::Airfoil(a, runs, best_arc), || {
                    airfoil_cells(runs, name, best.map(|r| crate::runs::row(r, facts)).as_deref())
                });
                // With runs, it shows for its rows that show; without, for
                // its name: the words of the text and the Airfoil column's
                // filter, whose token counts its name among the values.
                let shows = if runs > 0 {
                    !inside.is_empty()
                } else {
                    if let Some(all) = values.get_mut(&AIRFOIL_COLUMN) {
                        all.insert(cells[AIRFOIL_COLUMN].1.clone());
                    }
                    matcher.shows_name(&cells, AIRFOIL_COLUMN)
                };
                if shows {
                    airfoils.push(((Row::Airfoil(a.key), cells, a.key, best.and_then(run_attention)), inside, runs > 0));
                }
            }
            self.sort_rows_by(&mut airfoils, |e| &e.0 .1);
            for (entry, inside, has_runs) in airfoils {
                let key = entry.2;
                let open = has_runs && self.explorer.open_airfoils.contains(&key);
                push(&mut built, entry, RowKind::Airfoil { open, runs: has_runs }, 0);
                let at = built.rows.len() - 1;
                let mut closed = ClosedFits::new();
                for e in inside {
                    place_entry(&mut built, e, 1, (!open).then_some(&mut closed));
                }
                if !closed.is_empty() {
                    built.closed.push((at, closed));
                }
            }
        } else {
            for entry in own {
                place_entry(&mut built, entry, 0, None);
            }
        }
        for (c, excluded) in &filters.excluded {
            built.tokens.insert(*c, token_text(*c, filters.said.get(c), excluded, &values[c]));
        }
        built
    }

    /// The cells of a run's row, from `made` where they were made of the run
    /// and its airfoil as they are.
    pub(crate) fn run_row_cells(&self, made: &mut RowCells, run: &std::sync::Arc<Run>) -> Cells {
        let airfoil = self.projects.airfoil_arc(run.airfoil);
        made.of(Row::Run(run.number), Made::Run(run, airfoil), || crate::runs::row(run, crate::runs::Of::airfoil(airfoil.map(|a| &**a))))
    }

    /// The cells of a search's row (none where it has no fit), from `made`
    /// where they were made of the search, its fit and airfoil as they are.
    pub(crate) fn search_row_cells(&self, made: &mut RowCells, search: &std::sync::Arc<Search>) -> Option<Cells> {
        let result = self.projects.search_result_arc(search);
        let airfoil = result.and_then(|r| self.projects.airfoil_arc(r.airfoil));
        made.of_some(Row::Search(search.number), Made::Search(search, result, airfoil), || self.search_cells(search))
    }

    /// Sorts entries by their cells, as the log is sorted.
    fn sort_rows_by<T>(&self, rows: &mut [T], cells: impl Fn(&T) -> &Cells) {
        let (column, ascending) = self.explorer.sort;
        rows.sort_by(|a, b| {
            let (x, y) = (&cells(a)[column], &cells(b)[column]);
            match (x.0.is_none(), y.0.is_none()) {
                (true, true) => std::cmp::Ordering::Equal,
                (true, false) => std::cmp::Ordering::Greater,
                (false, true) => std::cmp::Ordering::Less,
                _ => {
                    let o = crate::runs::compare(x, y);
                    if ascending {
                        o
                    } else {
                        o.reverse()
                    }
                }
            }
        });
    }

    /// The log's rows ([`Self::build_rows`]) and what is worked out from
    /// them, made anew only when the project, the filters, the sorting or
    /// the open searches changed.
    /// The run whose settings Enter in the log and Fit > Load settings
    /// load: the shown run's row where the log lists it (a closed search's,
    /// for its fit), else the one run selected.
    pub(crate) fn settings_row(&mut self) -> Option<Row> {
        let table = self.table();
        self.settings_row_in(|row| table.places.contains_key(&row))
    }

    /// The same, with `listed` saying which rows the log lists.
    fn settings_row_in(&self, listed: impl Fn(Row) -> bool) -> Option<Row> {
        let shown = self.projects.shown_run.and_then(|n| {
            let row = Row::Run(n);
            if listed(row) {
                return Some(row);
            }
            let search = Row::Search(self.projects.run(n)?.search?);
            listed(search).then_some(search)
        });
        let one = (self.projects.selected.len() == 1).then(|| *self.projects.selected.iter().next().unwrap());
        shown.or(one)
    }

    pub(crate) fn table(&mut self) -> Rc<Table> {
        let key = TableKey {
            stamp: self.projects.stamp,
            counts: [self.projects.airfoils().len(), self.projects.runs().len(), self.projects.searches().len()],
            filters: self.explorer.filters.clone(),
            sort: self.explorer.sort,
            expanded: self.explorer.expanded.clone(),
            grouped: self.explorer.grouped(),
            open_airfoils: if self.explorer.grouped() { self.explorer.open_airfoils.clone() } else { BTreeSet::new() },
        };
        if let Some(table) = self.explorer.table.as_ref().filter(|t| t.key == key) {
            return table.clone();
        }
        let _s = crate::perf::span("table.rebuild");
        let build_span = crate::perf::span("table.build_rows");
        let built = self.build_rows();
        drop(build_span);
        let derive_span = crate::perf::span("table.derive");
        let project = self.projects.file.as_ref().map(|f| f.created.clone());
        let max_run = self.projects.runs().iter().map(|r| r.number).max().unwrap_or(0);
        let order: Vec<Row> = built.rows.iter().map(|(id, _)| *id).collect();
        let places = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        // Per column, in one pass along the rows (each row's cells are
        // together): whether every cell holding something holds a number,
        // and whether the runs say different things (an airfoil's row,
        // blank but for what sums its runs up, is not compared).
        let mut numeric = vec![!built.rows.is_empty(); COLUMNS.len()];
        let mut differs = vec![false; COLUMNS.len()];
        let mut before: Option<&Cells> = None;
        for (row, cells) in &built.rows {
            let compared = !matches!(row, Row::Airfoil(_));
            for (c, (cell, text)) in cells.iter().enumerate() {
                numeric[c] &= cell.is_none() || cell.is_number();
                differs[c] |= compared && before.is_some_and(|b| b[c].1 != *text);
            }
            if compared {
                before = Some(cells);
            }
        }
        // An airfoil's row wears its best run's lamp, but F8 goes to the
        // run itself.
        let alert = |i: usize| built.lamps[i].filter(|l| l.alert() && !matches!(order[i], Row::Airfoil(_)));
        // F8's walk: the rows with an alert lamp, and below a closed row
        // (a search's, an airfoil's) those inside it with one, where
        // opening it shows them.
        let mut closed_fits = HashMap::new();
        let mut inside: HashMap<usize, Vec<(usize, Row, Attention)>> = HashMap::new();
        for (place, fits) in &built.closed {
            for (k, (row, lamp)) in fits.iter().enumerate() {
                closed_fits.insert(*row, (*place, k + 1));
                if let Some(lamp) = lamp.filter(|l| l.alert()) {
                    inside.entry(*place).or_default().push((k + 1, *row, lamp));
                }
            }
        }
        let mut walk = Vec::new();
        for i in 0..order.len() {
            if let Some(lamp) = alert(i) {
                walk.push((i, 0, order[i], lamp));
            }
            for &(k, row, lamp) in inside.get(&i).into_iter().flatten() {
                walk.push((i, k, row, lamp));
            }
        }
        // The ruler ticks every row F8 stops at or inside: a closed row
        // once for all that need attention inside it.
        let mut attention: Vec<usize> = walk.iter().map(|w| w.0).collect();
        attention.dedup();
        let table = Rc::new(Table {
            key,
            has_chevrons: built.kinds.iter().any(|k| k.opens()),
            max_depth: built.depths.iter().copied().max().unwrap_or(0),
            grouped: built.grouped,
            airfoils_shown: built.kinds.iter().filter(|k| matches!(k, RowKind::Airfoil { .. })).count(),
            airfoils_total: built.airfoils_total,
            depths: built.depths,
            rows: built.rows,
            order,
            kinds: built.kinds,
            airfoils: built.airfoils,
            lamps: built.lamps,
            places,
            numeric,
            differs,
            passed: built.passed,
            total: built.total,
            missed: built.missed,
            tokens: built.tokens,
            attention,
            walk,
            closed_fits,
            project,
            max_run,
            ruler: Default::default(),
            attention_marks: Default::default(),
            cell_widths: Default::default(),
            widths: Default::default(),
            lefts: Default::default(),
        });
        drop(derive_span);
        let _unseen = crate::perf::span("table.unseen");
        // Runs appended to the project's: the view keeps its place, and
        // those below it are counted by its round button, each at the row that
        // lists it, or else at the closed row it is inside (its search's,
        // its airfoil's). Not a batch's runs while the log follows them:
        // each is brought into view as it comes (a frame later where the
        // runs grew), so the button would flash up for a frame.
        match self.explorer.table.as_ref() {
            Some(old) if old.project == table.project && table.max_run > old.max_run && self.explorer.follow.state == Following::On => {}
            Some(old) if old.project == table.project && table.max_run > old.max_run => {
                for r in self.projects.runs().iter().filter(|r| r.number > old.max_run) {
                    let rows = [Some(Row::Run(r.number)), r.search.map(Row::Search), Some(Row::Airfoil(r.airfoil))];
                    if let Some(row) = rows.into_iter().flatten().find(|row| table.places.contains_key(row)) {
                        *self.explorer.unseen.entry(row).or_default() += 1;
                    }
                }
            }
            Some(old) if old.project == table.project => {}
            _ => self.explorer.unseen.clear(),
        }
        self.explorer.table = Some(table.clone());
        table
    }

    /// F8 and Shift+F8: the next (or previous) run with an alert lamp
    /// after the current row, wrapping, selected, shown and brought into
    /// view; a fit inside a closed search counts where it would stand, and
    /// its search opens to show it. With none, the status line says so;
    /// else it says what the run needs, with its lamp.
    pub(crate) fn next_attention(&mut self, forward: bool) {
        let table = self.table();
        if table.walk.is_empty() {
            self.set_status(NO_ATTENTION);
            return;
        }
        let at = |row: Row| table.places.get(&row).map(|&i| (i, 0)).or_else(|| table.closed_fits.get(&row).copied());
        let shown = self.projects.shown_run.map(Row::Run);
        let from = self.explorer.current.and_then(at).or_else(|| shown.and_then(at));
        let others: Vec<&(usize, usize, Row, Attention)> = table.walk.iter().filter(|w| Some((w.0, w.1)) != from).collect();
        let next = match (forward, from) {
            (true, Some(f)) => others.iter().find(|w| (w.0, w.1) > f).or(others.first()),
            (false, Some(f)) => others.iter().rev().find(|w| (w.0, w.1) < f).or(others.last()),
            (true, None) => others.first(),
            (false, None) => others.last(),
        };
        let Some(&&(place, sub, row, lamp)) = next else {
            self.set_status(NO_OTHER_ATTENTION);
            return;
        };
        // Inside a closed row: the rows it stands in open.
        if sub > 0 {
            self.open_to(row);
        }
        self.select_run(row);
        self.explorer.reveal = true;
        // What it needs, and where it stands among them.
        let what = match (row, lamp) {
            (Row::Search(s), Attention::Missed) => format!("Search {s} did not reach its tolerance"),
            (Row::Search(s), _) => format!("Search {s} needs attention"),
            (Row::Run(n), Attention::Missed) => format!("Run {n} missed its tolerance"),
            (Row::Run(n), Attention::NotConverged) => format!("Run {n} did not converge"),
            (Row::Run(n), Attention::Failed) => format!("Run {n} failed"),
            (Row::Run(n), _) => format!("Run {n} needs attention"),
            (Row::Airfoil(_), _) => "The airfoil's best run needs attention".to_string(),
        };
        let number = table.walk.iter().position(|w| (w.0, w.1) == (place, sub)).map_or(0, |k| k + 1);
        if !self.fitting() {
            let text = format!("{what}: {number} of {} that need attention", table.walk.len());
            self.say_kind(text, crate::messages::Kind::Problem(lamp.glyph()));
        }
    }

    /// Whether any run of the log has an alert lamp, a fit inside a closed
    /// search too.
    pub(crate) fn has_attention(&mut self) -> bool {
        !self.table().walk.is_empty()
    }

    /// The row of the shown run: its own, or the nearest row listed that
    /// it stands inside: the closed search it is a fit of, or its closed
    /// airfoil's. With no run shown, the shown airfoil's row.
    pub(crate) fn shown_place(&self, table: &Table) -> Option<usize> {
        let at = |row: Row| table.places.get(&row).copied();
        let Some(number) = self.projects.shown_run else {
            return self.projects.current.filter(|_| table.grouped).and_then(|k| at(Row::Airfoil(k)));
        };
        let run = self.projects.run(number);
        at(Row::Run(number))
            .or_else(|| at(Row::Search(run?.search?)))
            .or_else(|| at(Row::Airfoil(run?.airfoil)))
    }

    /// The row of the run a batch added last: its own, or the nearest row
    /// listed that holds it (its closed search's, its airfoil's).
    fn newest_place(&self, table: &Table) -> Option<usize> {
        let number = self.explorer.follow.newest.filter(|_| self.explorer.follow.active())?;
        let run = self.projects.run(number)?;
        [Some(Row::Run(number)), run.search.map(Row::Search), Some(Row::Airfoil(run.airfoil))]
            .into_iter()
            .flatten()
            .find_map(|row| table.places.get(&row).copied())
    }

    /// The round button of the runs `area` shows (Logbook section 7.4,
    /// While fitting), at the middle of its foot (in the Columns view, of
    /// its right edge): shown while new runs are past the view's end or a
    /// batch's newest run, followed, is scrolled out of view (`away`, the
    /// arrow pointing to it). Its arrow points the way to them, its tooltip
    /// says how many new runs there are (`new_runs_text`), or else
    /// `FOLLOW_TIP`. A click brings them into view: following again where
    /// the newest run is away, else to the end (`end`, as Ctrl+End); the
    /// count cleared and the keys back with the log. Where the newest run
    /// is away the other way (the sort puts it above, or left), the button
    /// is for it alone: the follow tip, and the runs below stay counted,
    /// the button showing them once the newest is in view.
    fn new_runs_button(&mut self, ui: &mut Ui, p: &Palette, id: egui::Id, area: Rect, columns: bool, away: Option<Glyph>, end: f32) {
        let ahead = if columns { Glyph::ArrowRight } else { Glyph::ArrowDown };
        let toward = away.is_none_or(|glyph| glyph == ahead);
        let unseen = toward && !self.explorer.unseen.is_empty();
        if away.is_none() && !unseen {
            return;
        }
        // In a box too short (narrow) for the inset, nearer its edge.
        let side = size::CONTROL_HEIGHT;
        if area.width() < side || area.height() < side {
            return;
        }
        let room = if columns { area.width() } else { area.height() };
        let inset = size::INSET.min((room - side) / 2.0) + side / 2.0;
        let centre = if columns { egui::pos2(area.right() - inset, area.center().y) } else { egui::pos2(area.center().x, area.bottom() - inset) };
        let tip = if unseen { new_runs_text(&self.explorer.unseen, columns) } else { FOLLOW_TIP.to_string() };
        if widgets::round_icon_button(ui, p, id, centre.round(), away.unwrap_or(ahead), &tip).clicked() {
            if away.is_some() {
                self.explorer.follow.resume();
            } else {
                self.explorer.scroll_to[if columns { 0 } else { 1 }] = Some(end);
            }
            if toward {
                self.explorer.unseen.clear();
            }
            ui.memory_mut(|m| m.request_focus(table_focus()));
            ui.ctx().request_repaint();
        }
    }

    /// The columns' widths as rows and their heads' lines: a column as
    /// wide as its head on up to two lines with room for the sort triangle
    /// and the funnel, or its widest cell (the Run column with a search's
    /// chevron and the indent of its runs, the Airfoil column with the
    /// profile). Measured when the rows change.
    fn widths(&mut self, ui: &Ui, table: &Table) -> Rc<Widths> {
        let profiles = self.explorer.profiles;
        let key = (ui.ctx().pixels_per_point().to_bits(), profiles);
        if let Some((_, w)) = table.widths.borrow().as_ref().filter(|(k, _)| *k == key) {
            return w.clone();
        }
        let _s = crate::perf::span("table.widths");
        let font = FontId::proportional(typeface::BASE);
        let measure = |s: &str| crate::fonts::layout_width(ui, s, &font);
        // Each column's widest cell, of the cells measured once a run (the
        // Run column's in bold, as the shown run's number is).
        let n = COLUMNS.len();
        let mut widest = vec![measure(NOT_USED); n];
        for row in self.cell_widths(ui, table).chunks_exact(n) {
            for (w, cell) in widest.iter_mut().zip(row) {
                *w = w.max(*cell);
            }
        }
        let mut width = Vec::with_capacity(n);
        let mut heads = Vec::with_capacity(n);
        let mut names = Vec::with_capacity(n);
        for (c, column) in COLUMNS.iter().enumerate() {
            let (lines, head) = head_lines(column.name, &measure);
            let mut cells = widest[c];
            if c == RUN_COLUMN {
                cells += run_text_inset(table);
            }
            if c == AIRFOIL_COLUMN && profiles {
                cells += size::PROFILE[0] + size::CELL_PADDING;
            }
            // Numbers end where their head does, left of the funnel's box.
            let cell_extra = if c != RUN_COLUMN && table.numeric[c] { size::CELL_PADDING + NUMBER_RIGHT } else { CELL_EXTRA };
            width.push((head + HEAD_EXTRA).max(cells + cell_extra).ceil());
            heads.push(lines);
            names.push(measure(column.name));
        }
        let w = Rc::new(Widths { width, heads, names });
        *table.widths.borrow_mut() = Some((key, w.clone()));
        w
    }

    /// The width of each of the table's rows' cells as drawn (an en dash
    /// where unused, the Run column's in bold), a row after the other: from
    /// [`CellMeasures`], measuring only the rows it lacks, and each shape
    /// of text once (its digits as 0, [`crate::fonts::digit_shape`]).
    fn cell_widths(&mut self, ui: &Ui, table: &Table) -> Rc<Vec<f32>> {
        let ppp = ui.ctx().pixels_per_point().to_bits();
        if let Some((_, w)) = table.cell_widths.borrow().as_ref().filter(|(k, _)| *k == ppp) {
            return w.clone();
        }
        let _s = crate::perf::span("table.measure_cells");
        let measured = &mut self.explorer.measured;
        if measured.scale != Some(ppp) {
            *measured = CellMeasures { scale: Some(ppp), rows: HashMap::new() };
        }
        measured.prune();
        let font = FontId::proportional(typeface::BASE);
        let bold_font = crate::fonts::bold_id(typeface::BASE);
        // By the shape of the text (its digits written as 0, as wide) and
        // its weight.
        let mut texts: HashMap<(std::borrow::Cow<str>, bool), f32> = HashMap::new();
        let mut widths = Vec::with_capacity(table.rows.len() * COLUMNS.len());
        for (id, cells) in &table.rows {
            if let Some(row) = measured.of(*id, cells) {
                widths.extend_from_slice(row);
                continue;
            }
            let row: Box<[f32]> = cells
                .iter()
                .enumerate()
                .map(|(c, cell)| {
                    let text = crate::fonts::digit_shape(if cell.0 == Cell::Empty && c != RUN_COLUMN { NOT_USED } else { cell.1.as_str() });
                    let bold = c == RUN_COLUMN;
                    *texts.entry((text, bold)).or_insert_with_key(|(text, bold)| crate::fonts::layout_width(ui, text, if *bold { &bold_font } else { &font }))
                })
                .collect();
            widths.extend_from_slice(&row);
            measured.rows.insert(*id, (Rc::downgrade(cells), row));
        }
        let widths = Rc::new(widths);
        *table.cell_widths.borrow_mut() = Some((ppp, widths.clone()));
        widths
    }

    /// The log: its top row over the rows, the columns or the chart, in
    /// `rect` across the body under the sheet.
    pub fn log_band(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        // A click in the log takes the keys from the report's Points table
        // and gives the log its keys again; a click elsewhere leaves them
        // there (a word selected in the report is what Ctrl+C copies).
        if let Some(inside) = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos().is_some_and(|q| rect.contains(q)))) {
            self.explorer.keys_elsewhere = !inside;
            if inside {
                self.explorer.points_have_keys = false;
            }
        }
        // Esc returns the keys to the log (Logbook section 7.4, Keys), from
        // a field that gives them up or a word selected in the report.
        if ui.input(|i| i.key_pressed(Key::Escape)) && self.dialog.is_none() && self.explorer.popup.is_none() {
            self.explorer.keys_elsewhere = false;
            self.explorer.points_have_keys = false;
        }
        self.log_view_keys(ui);
        let table = self.table();
        let top = Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        ui.painter().rect_filled(top, 0.0, p.frame);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(top.shrink2(egui::vec2(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(top.intersect(ui.clip_rect()));
        self.log_top_row(&mut row, &table);
        let below = Rect::from_min_max(egui::pos2(rect.left(), top.bottom()), rect.max);
        if below.height() < 1.0 {
            return;
        }
        self.explorer.table_rect = below;
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(below));
        inside.set_clip_rect(below.intersect(ui.clip_rect()));
        let empty = self.empty_log(&table);
        if self.explorer.chart {
            self.log_chart(&mut inside, below, &table, empty);
        } else if self.projects.file.is_none() {
            ui.painter().rect_filled(below, 0.0, p.sheet);
            hint(ui, below, below, NO_PROJECT_HINT, p.pencil);
            table_focus_target(&inside, false);
        } else {
            let cells = if self.explorer.columns_view { self.columns_view(&mut inside, below, &table) } else { self.rows_view(&mut inside, below, &table) };
            if let Some(text) = empty {
                self.empty_state(ui, cells, &text);
            }
        }
        self.run_keys(ui, &table);
        self.explorer.follow.frame_done(!self.explorer.chart && self.projects.file.is_some());
        // The log holds the keys by default (Logbook section 7.4, Keys).
        let free = ui.memory(|m| m.focused().is_none()) && self.dialog.is_none() && self.explorer.popup.is_none() && !self.explorer.keys_elsewhere;
        if free && !ui.input(|i| i.pointer.any_down()) {
            ui.memory_mut(|m| m.request_focus(table_focus()));
        }
    }

    /// What the log says where its rows end, if anything: no runs, with
    /// the airfoil to fit (under the airfoils' rows, not fitted); or filters
    /// that hide every run.
    fn empty_log(&self, table: &Table) -> Option<String> {
        // The airfoils not fitted are rows of their own (not in the Chart).
        let airfoil_rows = table.grouped && self.projects.airfoils().len() > 0;
        if airfoil_rows && table.rows.is_empty() {
            return Some(NO_AIRFOIL_MATCH_HINT.to_string());
        }
        if self.projects.runs().is_empty() {
            return Some(match &self.airfoil {
                Some(a) => format!("Fit {} (Ctrl+Enter) and its run appears here.", a.display_name()),
                None => NO_PROJECT_HINT.to_string(),
            });
        }
        (!airfoil_rows && table.rows.is_empty()).then(|| NO_MATCH_HINT.to_string())
    }

    /// The empty log's sentence in `rect`, and where filters hide every
    /// run, the button that clears them.
    fn empty_state(&mut self, ui: &mut Ui, rect: Rect, text: &str) {
        let p = self.palette.clone();
        if rect.height() < 1.0 || rect.width() < 1.0 {
            return;
        }
        let clear = text == NO_MATCH_HINT || text == NO_AIRFOIL_MATCH_HINT;
        let lift = if clear { (size::CONTROL_HEIGHT + size::LABEL_GAP) / 2.0 } else { 0.0 };
        hint(ui, rect.translate(egui::vec2(0.0, -lift)), rect, text, p.pencil);
        if clear {
            let width = widgets::push_button_width(ui, "Clear all filters");
            let at = Rect::from_center_size(rect.center() + egui::vec2(0.0, lift + size::LABEL_GAP), egui::vec2(width, size::CONTROL_HEIGHT));
            let mut button = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(Layout::top_down(Align::Center)));
            button.set_clip_rect(rect.intersect(ui.clip_rect()));
            if widgets::push_button(&mut button, &p, true, "Clear all filters").on_hover_text("Clear the filter's words, tokens and column filters").clicked() {
                self.clear_filters();
            }
        }
    }

    /// Clears every filter of the log, the inverting too.
    pub fn clear_filters(&mut self) {
        self.explorer.filters.clear();
        self.filters_changed();
    }

    /// The filters changed: the chart is plotted anew.
    pub(crate) fn filters_changed(&mut self) {
        self.explorer.forget_points();
        self.refresh_comparison();
    }

    /// The log's view keys and the view each chooses now: R Rows, C Chart,
    /// and P pivots the table, Rows to Columns and Columns back to Rows
    /// (from the Chart, Columns).
    fn view_keys(&self) -> [(Key, usize); 3] {
        let pivoted = if self.explorer.columns_view { 0 } else { 1 };
        [(Key::R, 0), (Key::P, pivoted), (Key::C, 2)]
    }

    /// The keys that choose the log's view and reach its filter, while no
    /// field has the keys: R and C for Rows and Chart, P to pivot between
    /// Rows and Columns; Ctrl+F or / for the filter field.
    fn log_view_keys(&mut self, ui: &Ui) {
        if self.typing(ui.ctx()) || self.dialog.is_some() || self.explorer.popup.is_some() {
            return;
        }
        for (key, view) in self.view_keys() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                self.set_log_view(view);
            }
        }
        let find = ui.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::F)));
        let slash = ui.input_mut(|i| {
            let pressed = i.consume_key(egui::Modifiers::NONE, Key::Slash);
            if pressed {
                // The key's text is not typed into the field it opens.
                i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t == "/"));
            }
            pressed
        });
        if find || slash {
            self.explorer.focus_filter = true;
        }
    }

    /// The log's top row: the project's name, the tokens and the filter
    /// with its "not" icon, the count, the view, then Load settings, Delete
    /// and Copy, and the chevron that hides the log. As it narrows, the name gives way first, then the view's
    /// segments become a dropdown, then the count shortens and goes, and
    /// the tokens fold into one, so the filter keeps `LOG_FILTER_MIN`.
    fn log_top_row(&mut self, ui: &mut Ui, table: &Table) {
        let p = self.palette.clone();
        let base = FontId::proportional(typeface::BASE);
        let measure = |ui: &Ui, s: &str, f: &FontId| crate::fonts::layout_width(ui, s, f);
        let name_font = crate::fonts::bold_id(typeface::BASE);
        let name = match &self.projects.file {
            None => "No project".to_string(),
            Some(_) => format!("{}{}", self.projects.name(), if self.projects.modified { "*" } else { "" }),
        };
        let filters = &self.explorer.filters;
        let runs = match (table.grouped, filters.is_set()) {
            // The airfoils shown, then the runs.
            (true, set) => format!(
                "{}{}, {}",
                if set { format!("{} of ", grouped(table.airfoils_shown)) } else { String::new() },
                format_count_with(table.airfoils_total, "airfoil", "airfoils"),
                format_count_with(table.total, "run", "runs")
            ),
            (false, true) => format!("{} of {}", grouped(table.passed), format_count_with(table.total, "run", "runs")),
            (false, false) => format_count_with(table.total, "run", "runs"),
        };
        let missed = (table.missed > 0).then(|| format!(", {} missed", grouped(table.missed)));
        let k = self.projects.selected.len();
        let selected = (k >= 2).then(|| format!(", {} selected", grouped(k)));
        // The count in full, as sentences.
        let mut count_tip = if filters.is_set() {
            format!("{} pass the filters, of {} in the project.", format_count_with(table.passed, "run", "runs"), grouped(table.total))
        } else {
            format!("{} in the project.", format_count_with(table.total, "run", "runs"))
        };
        if table.grouped {
            let of = if filters.is_set() { format!("{} of ", grouped(table.airfoils_shown)) } else { String::new() };
            count_tip = format!("{of}{} listed, by airfoil. {count_tip}", format_count_with(table.airfoils_total, "airfoil", "airfoils"));
        }
        if table.missed > 0 {
            count_tip += &format!(" {} missed their tolerance; F8 goes to the next.", grouped(table.missed));
        }
        if k >= 2 {
            count_tip += &format!(" {} rows are selected.", grouped(k));
        }
        // The tokens: Not first, then the column filters in the order of
        // the columns, then the bare comparisons.
        let mut tokens: Vec<Token> = Vec::new();
        if filters.invert {
            tokens.push(Token::Not);
        }
        for c in &self.explorer.order {
            if let Some(text) = table.tokens.get(c) {
                tokens.push(Token::Column(*c, text.clone()));
            }
        }
        for (i, term) in filters.comparisons.iter().enumerate() {
            tokens.push(Token::Comparison(i, format!("{} {}", COLUMNS[RMS_DEVIATION_COLUMN].name, comparison_words(term))));
        }
        // What each part takes.
        let gap = size::LABEL_GAP;
        let icons = 4.0 * size::CONTROL_HEIGHT + 2.0 * size::CONTROL_GAP + gap;
        let segments = widgets::segmented_by_labels_width(ui, &["Rows", "Columns", "Chart"]);
        let dropdown = widgets::combo_width(ui, &["Columns", "Chart", "Rows"]);
        let count_full = [Some(&runs), missed.as_ref(), selected.as_ref()].iter().flatten().map(|t| measure(ui, t, &base)).sum::<f32>();
        let count_short = measure(ui, &runs, &base);
        let name_width = measure(ui, &name, &name_font) + gap;
        let token_widths: Vec<f32> = tokens.iter().map(|t| widgets::token_width(ui, t.text(), true) + size::CONTROL_GAP).collect();
        let row = ui.available_width();
        let field_room = |name: bool, view: f32, count: f32, tokens: f32| {
            row - if name { name_width } else { 0.0 } - tokens - (size::CONTROL_HEIGHT + size::CONTROL_GAP) - gap - count - if count > 0.0 { gap } else { 0.0 } - view - gap - icons
        };
        let all_tokens: f32 = token_widths.iter().sum();
        let fits = |name, view, count| field_room(name, view, count, all_tokens) >= LOG_FILTER_MIN;
        let (show_name, view_width, count) = if fits(true, segments, count_full) {
            (true, segments, 2)
        } else if fits(false, segments, count_full) {
            (false, segments, 2)
        } else if fits(false, dropdown, count_full) {
            (false, dropdown, 2)
        } else if fits(false, dropdown, count_short) {
            (false, dropdown, 1)
        } else {
            (false, dropdown, 0)
        };
        let count_width = [0.0, count_short, count_full][count];
        // Tokens that do not fit fold, the earliest first, into one.
        let room = field_room(show_name, view_width, count_width, 0.0) - LOG_FILTER_MIN;
        let mut kept = tokens.len();
        let more_width = |n: usize| if n > 0 { widgets::token_width(ui, &format!("{n} more"), false) + size::CONTROL_GAP } else { 0.0 };
        while kept > 0 && token_widths[tokens.len() - kept..].iter().sum::<f32>() + more_width(tokens.len() - kept) > room {
            kept -= 1;
        }
        let folded = tokens.len() - kept;
        let as_dropdown = view_width == dropdown;
        ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
        if show_name {
            ui.add(egui::Label::new(RichText::new(name).font(name_font).color(p.ink)).truncate()).on_hover_text(self.projects.label());
            ui.add_space(gap - size::CONTROL_GAP);
        }
        let mut changed = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            // The log's own chevron, apart from the actions on runs.
            if widgets::flat_icon_button(ui, &p, Glyph::ChevronDown, "Hide the project explorer (Ctrl+Shift+E)").clicked() {
                self.set_explorer_visible(false);
            }
            ui.add_space(gap - size::CONTROL_GAP);
            let fitting = self.fitting();
            let k = self.projects.selected.len();
            let tip = "Copy the selected runs as tab-separated text, with the column names (Ctrl+C)";
            let copy = widgets::copy_button(ui, &p, k > 0, tip);
            if copy.clicked() && self.copy_selected_runs(ui.ctx(), table) {
                widgets::mark_copied(ui.ctx(), &copy);
            }
            let tip = "Delete the selected runs (Delete)\nEdit > Restore deleted runs brings them back.";
            if widgets::named_icon_button(ui, &p, Glyph::Delete, !fitting && k > 0, "Delete", tip).clicked() {
                self.confirm_delete_runs();
            }
            let tip = "Load the selected run's settings into the settings column (Enter)\nOr double-click the run.";
            if widgets::named_icon_button(ui, &p, Glyph::LoadSettings, !fitting && k == 1, "Load settings", tip).clicked() {
                let row = *self.projects.selected.iter().next().unwrap();
                self.load_settings(row);
            }
            ui.add_space(gap - size::CONTROL_GAP);
            let mut view = if self.explorer.chart { 2 } else if self.explorer.columns_view { 1 } else { 0 };
            let items = [
                (0, "Rows", "A row per run, a column per setting and result (R; P pivots to Columns)"),
                (1, "Columns", "A column per run and a row per setting and result (P; P again pivots back to Rows)"),
                (2, "Chart", "The runs as points: a column up y, another along x (C)"),
            ];
            let chose = if as_dropdown {
                let tip = "Rows: a row per run (R). Columns: a column per run (P pivots between the two). Chart: the runs as points (C).";
                widgets::named_combo(ui, &p, "log_view", "Log view", &mut view, &["Rows", "Columns", "Chart"], 0.0, tip)
            } else {
                widgets::segmented_by_labels(ui, &p, &mut view, &items)
            };
            if chose {
                self.set_log_view(view);
            }
            if count > 0 {
                ui.add_space(gap - size::CONTROL_GAP);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if count == 2 {
                        if let Some(text) = &selected {
                            ui.label(RichText::new(text).color(p.pencil)).on_hover_text(&count_tip);
                        }
                        // The misses: a text button that goes to the next
                        // run that needs attention, as F8 does.
                        // With the keys it shows the focus border round
                        // its words, the comma before it left out.
                        if let Some(text) = &missed {
                            let words = text.trim_start_matches(", ");
                            let font = base.clone();
                            let space = crate::fonts::layout_width(ui, ", x", &font) - crate::fonts::layout_width(ui, ",x", &font);
                            let galley = ui.painter().layout_no_wrap(words.to_string(), font, p.alert);
                            // The room after the words reaches into the gap
                            // before the view's choice (a point where the
                            // selected count follows); the space before them
                            // is the room on their left.
                            let room = if selected.is_some() { crate::theme::Line::Thin.width() } else { size::CONTROL_GAP };
                            ui.add_space(-room);
                            let (rect, clause) = ui.allocate_exact_size(egui::vec2(space + galley.size().x + room, size::CONTROL_HEIGHT), Sense::click());
                            ui.painter().galley(egui::pos2(rect.right() - room - galley.size().x, rect.center().y - galley.size().y / 2.0), galley, p.alert);
                            if clause.has_focus() {
                                ui.painter().add(widgets::focus_border(&p, rect, widgets::control_radius()));
                            }
                            clause.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
                            if clause.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&count_tip).clicked() {
                                self.next_attention(true);
                            }
                            ui.label(RichText::new(",").color(p.alert)).on_hover_text(&count_tip);
                        }
                    }
                    ui.label(RichText::new(&runs).color(p.pencil)).on_hover_text(&count_tip);
                });
            }
            ui.add_space(gap - size::CONTROL_GAP);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                changed |= self.filter_tokens(ui, &tokens, folded);
                changed |= self.filter_field(ui);
            });
        });
        if changed {
            self.filters_changed();
        }
    }

    /// The tokens before the filter field, `folded` of the first in one
    /// "3 more"; true when a filter changed.
    fn filter_tokens(&mut self, ui: &mut Ui, tokens: &[Token], folded: usize) -> bool {
        let p = self.palette.clone();
        let mut changed = false;
        if folded > 0 {
            let list: Vec<&str> = tokens[..folded].iter().map(Token::text).collect();
            widgets::token(ui, &p, &format!("{folded} more"), false, &list.join("\n"));
        }
        for token in &tokens[folded..] {
            let tip = match token {
                Token::Not => "Showing the runs the filters do not match",
                Token::Column(..) => "This column's filter: a click opens it",
                Token::Comparison(..) => "A bare comparison compares the RMS deviation: a click edits it",
            };
            let (chip, removed) = widgets::token(ui, &p, token.text(), true, tip);
            match token {
                Token::Not if removed || chip.clicked() => {
                    self.explorer.filters.invert = false;
                    changed = true;
                }
                Token::Column(c, _) if removed => {
                    self.explorer.filters.excluded.remove(c);
                    self.explorer.filters.said.remove(c);
                    changed = true;
                }
                Token::Column(c, _) if chip.clicked() => {
                    let anchor = Rect::from_min_size(chip.rect.left_bottom(), egui::Vec2::ZERO);
                    self.open_column_popup(*c, anchor);
                }
                Token::Comparison(i, _) if removed || chip.clicked() => {
                    let term = self.explorer.filters.comparisons.remove(*i);
                    if chip.clicked() {
                        // Back into the field, to be edited.
                        let text = &mut self.explorer.filters.text;
                        *text = format!("{} {text}", comparison_text(&term)).trim_end().to_string();
                        self.explorer.focus_filter = true;
                    }
                    changed = true;
                }
                _ => {}
            }
        }
        changed
    }

    /// The filter field and its "not" icon; true when the filter changed.
    /// Enter returns to the log, the field's bare comparisons becoming
    /// tokens; Esc empties the field, and from an empty field returns to
    /// the log; Backspace at its start removes the last token.
    fn filter_field(&mut self, ui: &mut Ui) -> bool {
        let p = self.palette.clone();
        let mut changed = false;
        let tip = "Show the runs that match in any column, and pass the filter of every\ncolumn (the funnel at the right of a column head).\nEvery word must match.\nText matches a part of a cell, for example varpro or tolerance.\nA number with a comparison compares the RMS deviation:\n>1e-5 or <=3e-4. =free matches a whole cell.\nEnter keeps the filter and returns to the runs (Ctrl+F or / comes back).";
        let width = (ui.available_width() - size::CONTROL_HEIGHT - size::CONTROL_GAP).max(size::FIELD_MIN_WIDTH);
        let before = self.explorer.filters.text.clone();
        let (edit, cleared) = widgets::clearable_field(ui, &p, "run_filter", &mut self.explorer.filters.text, width, FILTER_HINT);
        if std::mem::take(&mut self.explorer.focus_filter) {
            edit.request_focus();
        }
        changed |= edit.changed();
        if cleared {
            self.explorer.filters.text.clear();
            changed = true;
        }
        let (enter, escape, backspace) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape), i.key_pressed(Key::Backspace)));
        if edit.lost_focus() && enter {
            let (comparisons, rest) = split_comparisons(&self.explorer.filters.text);
            if !comparisons.is_empty() {
                self.explorer.filters.comparisons.extend(comparisons);
                self.explorer.filters.text = rest;
                changed = true;
            }
            // The Enter is the field's: the log it returns to does not take
            // it as its own (loading a run's settings).
            ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
            ui.memory_mut(|m| m.request_focus(table_focus()));
        } else if edit.lost_focus() && escape {
            if self.explorer.filters.text.is_empty() {
                ui.memory_mut(|m| m.request_focus(table_focus()));
            } else {
                self.explorer.filters.text.clear();
                changed = true;
                edit.request_focus();
            }
        } else if backspace && edit.has_focus() && self.explorer.filters.text == before {
            // (A Backspace that deleted nothing was at the start.)
            let at_start = self.explorer.filters.text.is_empty()
                || egui::TextEdit::load_state(ui.ctx(), edit.id)
                .and_then(|s| s.cursor.char_range())
                .is_none_or(|r| r.primary.index.0 == 0 && r.secondary.index.0 == 0);
            if at_start {
                changed |= self.remove_last_token();
            }
        }
        edit.on_hover_text(tip);
        let invert = self.explorer.filters.invert;
        let tip = "Invert the filter: show the runs it does not match";
        if widgets::named_icon_toggle(ui, &p, Glyph::InvertFilter, invert, "Invert", tip).clicked() {
            self.explorer.filters.invert = !invert;
            changed = true;
        }
        changed
    }

    /// Removes the last token of the top row: a comparison, else the last
    /// column filter, else Not. True when one went.
    fn remove_last_token(&mut self) -> bool {
        let filters = &mut self.explorer.filters;
        if filters.comparisons.pop().is_some() {
            return true;
        }
        let last = self.explorer.order.iter().rev().copied().find(|c| filters.excluded.contains_key(c));
        if let Some(c) = last {
            filters.excluded.remove(&c);
            filters.said.remove(&c);
            return true;
        }
        std::mem::replace(&mut filters.invert, false)
    }

    /// Chooses the log's view: rows, columns or chart; kept between
    /// sessions ([`kept_columns_view`]; the old key goes).
    pub fn set_log_view(&mut self, view: usize) {
        let was = self.explorer.grouped();
        self.explorer.columns_view = view == 1;
        self.explorer.chart = view == 2;
        let (columns_view, chart) = (self.explorer.columns_view, self.explorer.chart);
        self.store.set_many(|s| {
            s.remove("explorer/pivot");
            s.set_bool("explorer/columns_view", columns_view);
            s.set_bool("explorer/chart", chart);
        });
        self.ungroup_rows(was);
    }

    /// Rows that were grouped by airfoil and are not any more (the Chart
    /// view, which shows runs): an airfoil's row in the
    /// selection, or as the current or the anchor row, becomes the row of
    /// the run it showed, its best (its search's where the log lists the
    /// search and not the fit), or goes where the airfoil has no run. So
    /// nothing acts on a row no view lists: Delete does not remove an
    /// airfoil out of sight.
    fn ungroup_rows(&mut self, was_grouped: bool) {
        if !was_grouped || self.explorer.grouped() {
            return;
        }
        let table = self.table();
        let instead = |row: Row| -> Option<Row> {
            let Row::Airfoil(key) = row else { return Some(row) };
            let best = self.projects.best_run_of(key)?;
            let run = Row::Run(best.number);
            let search = best.search.map(Row::Search).filter(|s| !table.places.contains_key(&run) && table.places.contains_key(s));
            Some(search.unwrap_or(run))
        };
        let selected: BTreeSet<Row> = self.projects.selected.iter().filter_map(|&r| instead(r)).collect();
        let (current, anchor) = (self.explorer.current.and_then(instead), self.explorer.anchor.and_then(instead));
        let changed = selected != self.projects.selected;
        self.projects.selected = selected;
        (self.explorer.current, self.explorer.anchor) = (current, anchor);
        if changed {
            self.mark_selection();
        }
    }

    /// Shows or hides a column of the log; kept between sessions. The Run
    /// column always shows.
    pub fn set_column_hidden(&mut self, column: usize, hidden: bool) {
        if column == RUN_COLUMN {
            return;
        }
        if hidden {
            self.explorer.hidden.insert(column);
        } else {
            self.explorer.hidden.remove(&column);
        }
        let names: Vec<&str> = self.explorer.hidden.iter().map(|&c| COLUMNS[c].name).collect();
        self.store.set_string("explorer/hidden", &names.join(","));
    }

    /// The Columns view hides its rows that say the same for every run shown, or
    /// not; kept between sessions.
    pub fn set_only_differences(&mut self, on: bool) {
        self.explorer.only_differences = on;
        self.store.set_bool("explorer/only_differences", on);
    }

    /// Draws the airfoils' profiles in the log, or not; kept between
    /// sessions.
    pub fn set_log_profiles(&mut self, on: bool) {
        self.explorer.profiles = on;
        self.store.set_bool("explorer/profiles", on);
    }

    /// Puts the columns back in their first order (results first).
    pub fn reset_column_order(&mut self) {
        self.explorer.order = crate::runs::default_order();
        let names = self.explorer.column_names();
        self.store.set_string("explorer/columns", &names);
    }

    /// The Chart view: "Plot [y] against [x]" over the runs plot.
    fn log_chart(&mut self, ui: &mut Ui, rect: Rect, table: &Table, empty: Option<String>) {
        let p = self.palette.clone();
        let choices = Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        ui.painter().rect_filled(rect, 0.0, p.sheet);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(choices.shrink2(egui::vec2(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(choices.intersect(ui.clip_rect()));
        row.spacing_mut().item_spacing.x = size::CONTROL_GAP;
        self.runs_choices(&mut row);
        let plot = Rect::from_min_max(egui::pos2(rect.left() + size::CONTROL_GAP, choices.bottom()), rect.max - egui::vec2(size::CONTROL_GAP, size::CONTROL_GAP));
        if plot.height() < 1.0 {
            return;
        }
        // A sweep switched on, or its settings changed: the chart follows.
        if self.sweep_chart_key() != self.sweep_key {
            self.refresh_comparison();
        }
        let nothing = self.comparison.points.is_empty() && !self.fitting() && self.comparison.plan.is_none();
        if nothing {
            let text = match empty {
                // Nothing to fit: the sentence of the other views.
                Some(text) if text == NO_MATCH_HINT || text == NO_PROJECT_HINT => text,
                _ if !table.rows.is_empty() => "None of these runs has a value on both axes.".to_string(),
                _ => CHART_EMPTY_HINT.to_string(),
            };
            table_focus_target(ui, false);
            self.empty_state(ui, plot, &text);
            return;
        }
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(plot).layout(Layout::top_down(Align::Min)));
        inside.set_clip_rect(plot.intersect(ui.clip_rect()));
        // The ink ring is on the run shown now, however it came to be shown.
        let shown = self.projects.shown_run;
        self.comparison.shown = shown.and_then(|n| self.explorer.points.as_ref()?.iter().find(|(number, _)| *number == n).map(|(_, q)| *q));
        let chart_span = crate::perf::span("log.chart");
        let picked = self.comparison.show(&mut inside, &p, self.zoom_ms);
        drop(chart_span);
        // A run picked in the chart gives the log the keys, as one clicked
        // in the rows does (Ctrl+C copies the selected runs).
        table_focus_target(&inside, picked.is_some());
        match picked {
            Some(crate::plots::ChartPick::Clicked(i)) => self.click_plotted_run(i),
            Some(crate::plots::ChartPick::Boxed(points, add)) => self.box_select_runs(&points, add, &table),
            None => {}
        }
    }

    /// A box drawn in the chart (Shift-drag): selects the runs of its
    /// points (a closed search's fit by the search's row), adding to the
    /// selection with Ctrl.
    fn box_select_runs(&mut self, points: &[usize], add: bool, table: &Table) {
        let numbers: Vec<u32> = points.iter().filter_map(|&i| self.explorer.points.as_ref()?.get(i).map(|(n, _)| *n)).collect();
        let rows: BTreeSet<Row> = numbers
            .iter()
            .filter_map(|&n| {
                let own = Row::Run(n);
                if table.places.contains_key(&own) {
                    return Some(own);
                }
                let search = Row::Search(self.projects.run(n)?.search?);
                table.places.contains_key(&search).then_some(search)
            })
            .collect();
        // A box round no run leaves the selection as it is.
        if rows.is_empty() {
            self.set_status(NO_RUN_IN_BOX);
            return;
        }
        if !add {
            self.projects.selected.clear();
        }
        self.projects.selected.extend(rows.iter().copied());
        if let Some(first) = rows.iter().min_by_key(|r| table.places.get(r)) {
            self.explorer.anchor = Some(*first);
        }
        self.on_selection_changed();
        self.set_status(format!("Selected {}", rows_words(&rows)));
    }

    /// The chart's axes as one sentence: "Plot [RMS deviation] against
    /// [Control points]", each a searchable list grouped as Results,
    /// Curve, Method and Identity (along x also Sorted).
    pub fn runs_choices(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let columns: Vec<&str> = COLUMNS.iter().map(|c| c.name).collect();
        let along: Vec<&str> = std::iter::once(crate::runs::SORTED).chain(columns.iter().copied()).collect();
        let groups: Vec<(&str, Vec<usize>)> =
            GROUPS.iter().map(|(caption, names)| (*caption, names.iter().filter_map(|n| crate::runs::column_named(n)).collect())).collect();
        let shifted: Vec<(&str, Vec<usize>)> =
            std::iter::once(("Sorted", vec![0])).chain(groups.iter().map(|(c, m)| (*c, m.iter().map(|i| i + 1).collect()))).collect();
        let label = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).color(p.pencil));
        label(ui, "Plot");
        // While the chart follows a sweep its axes are the sweep's, and the
        // choices wait for it to end.
        let sweep = self.comparison.plan.as_ref().map(|plan| plan.x_column);
        let mut y = match sweep {
            Some(_) => crate::runs::column_named("RMS deviation").unwrap_or(self.explorer.y_column),
            None => self.explorer.y_column,
        };
        let mut x = match (sweep.and_then(crate::runs::column_named), self.explorer.x_axis) {
            (Some(c), _) => c + 1,
            (None, XAxis::Sorted) => 0,
            (None, XAxis::Column(c)) => c + 1,
        };
        let (y_tip, x_tip) = match sweep {
            Some(_) => (SWEEP_CHART_TIP, SWEEP_CHART_TIP),
            None => (
                "The column plotted up the y axis for each run",
                "The column the runs are plotted along, or Sorted: the runs one after\nthe other, in the order of their y values.\nOnly the runs that pass the log's filter are shown.",
            ),
        };
        ui.add_enabled_ui(sweep.is_none(), |ui| {
            if widgets::searchable_combo(ui, &p, "cmp_y", "Y axis", &mut y, &columns, &groups, y_tip) {
                self.explorer.y_column = y;
                self.filters_changed();
            }
        });
        label(ui, "against");
        ui.add_enabled_ui(sweep.is_none(), |ui| {
            if widgets::searchable_combo(ui, &p, "cmp_x", "X axis", &mut x, &along, &shifted, x_tip) {
                self.explorer.x_axis = x.checked_sub(1).map_or(XAxis::Sorted, XAxis::Column);
                self.filters_changed();
            }
        });
        if sweep.is_some() {
            // The colon against the dropdown, as in the sentence written.
            ui.add_space(-ui.spacing().item_spacing.x);
            label(ui, ": the sweep");
        }
    }

    /// Copies the selected rows as text: the heads of the columns shown, in
    /// their order, then a line a run, tab separated, so they paste into a
    /// spreadsheet as cells. True when something was copied.
    pub(crate) fn copy_selected_runs(&mut self, ctx: &egui::Context, table: &Table) -> bool {
        let rows = self.projects.selected.clone();
        self.copy_rows(ctx, table, &rows)
    }

    /// Copies `rows` as [`Self::copy_selected_runs`] copies the selected.
    fn copy_rows(&mut self, ctx: &egui::Context, table: &Table, rows: &BTreeSet<Row>) -> bool {
        let (pinned, rest) = self.explorer.shown_columns();
        let columns: Vec<usize> = pinned.into_iter().chain(rest).collect();
        let picked: Vec<(Row, String)> = table
            .rows
            .iter()
            .filter(|(id, _)| rows.contains(id))
            .map(|(id, cells)| (*id, columns.iter().map(|&c| cells[c].1.as_str()).collect::<Vec<_>>().join("\t")))
            .collect();
        if picked.is_empty() {
            return false;
        }
        let heads = columns.iter().map(|&c| COLUMNS[c].name).collect::<Vec<_>>().join("\t");
        let lines: Vec<&str> = picked.iter().map(|(_, line)| line.as_str()).collect();
        ctx.copy_text(format!("{heads}\n{}\n", lines.join("\n")));
        // Said as the rows copied are: "Copied 3 airfoils".
        let copied: BTreeSet<Row> = picked.iter().map(|(id, _)| *id).collect();
        self.set_status(format!("Copied {}", rows_words(&copied)));
        true
    }

    /// The row menu, opened by a right-click on a row (`at` finds the row
    /// under a point). On a selected row it acts on the selection; on
    /// another it acts on that row and leaves the selection as it is, so
    /// that "Compare with run 9412" (a run of the shown run's airfoil that
    /// is not shown) can add it: "Load settings  Enter", "Compare with run
    /// 9412", "Copy  Ctrl+C", then "Delete...  Delete".
    fn row_context_menu(&mut self, response: &egui::Response, at: &dyn Fn(egui::Pos2) -> Option<Row>, table: &Table) {
        if response.secondary_clicked() {
            self.explorer.menu_row = response.interact_pointer_pos().and_then(at);
        }
        let menu_row = self.explorer.menu_row;
        let p = self.palette.clone();
        let mut chosen = None;
        egui::Popup::context_menu(response).style(crate::app::menu_items_style(&p)).show(|ui| match menu_row {
            Some(row) => chosen = self.row_menu(ui, &p, row),
            // Off the rows: no menu.
            None => ui.close(),
        });
        let Some(row) = menu_row else { return };
        match chosen {
            Some(RowAction::Load) => self.load_settings(row),
            Some(RowAction::Compare) => self.click_run(row, &table.order, egui::Modifiers::COMMAND),
            Some(RowAction::Copy) => {
                let rows = if self.projects.selected.contains(&row) { self.projects.selected.clone() } else { BTreeSet::from([row]) };
                self.copy_rows(&response.ctx, table, &rows);
            }
            Some(RowAction::Delete) => {
                if !self.projects.selected.contains(&row) {
                    self.select_run(row);
                }
                self.confirm_delete_runs();
            }
            None => {}
        }
    }

    /// The row menu's items for `row`; the one chosen.
    fn row_menu(&mut self, ui: &mut Ui, p: &crate::theme::Palette, row: Row) -> Option<RowAction> {
        let busy = self.fitting().then_some("Cancel the fit first (Esc)");
        let in_selection = self.projects.selected.contains(&row);
        // Compared: a run (or a search, through its fit) of the shown run's
        // airfoil, not shown and not yet selected.
        let shown = self.projects.shown_run.and_then(|n| self.projects.run(n)).map(|r| (r.number, r.airfoil));
        let compare = match (row, shown, self.projects.run_of_row(row)) {
            (_, _, _) if in_selection => None,
            (Row::Run(n) | Row::Search(n), Some((number, airfoil)), Some(run)) if run.airfoil == airfoil && run.number != number => {
                Some(if matches!(row, Row::Search(_)) { format!("Compare with search {n}") } else { format!("Compare with run {n}") })
            }
            _ => None,
        };
        let mut entries = vec![("Load settings", "Enter")];
        if let Some(text) = &compare {
            entries.push((text.as_str(), ""));
        }
        entries.extend([("Copy", "Ctrl+C"), ("Delete...", "Delete")]);
        let m = crate::app::MenuLayout::of(ui, &entries);
        let mut chosen = None;
        // An airfoil not fitted has no run to load the settings of.
        let unfitted = self.projects.run_of_row(row).is_none().then_some("The airfoil has no run to load settings from");
        if m.item_why(ui, p, entries[0], busy.or(unfitted)) {
            chosen = Some(RowAction::Load);
        }
        let mut k = 1;
        if compare.is_some() {
            if m.item_why(ui, p, entries[1], None) {
                chosen = Some(RowAction::Compare);
            }
            k += 1;
        }
        if m.item_why(ui, p, entries[k], None) {
            chosen = Some(RowAction::Copy);
        }
        crate::app::menu_separator(ui);
        if m.item_why(ui, p, entries[k + 1], busy) {
            chosen = Some(RowAction::Delete);
        }
        chosen
    }

    /// The keys on the selected runs, in every view of the log: Delete asks
    /// to delete them; while the log has the keys, Ctrl+C copies them and
    /// Ctrl+A selects every row the filters leave.
    fn run_keys(&mut self, ui: &Ui, table: &Table) {
        // Delete is the log's while no field has the keys (a field would
        // take it to delete a character); the profile's keys leave it.
        let delete = ui.input(|i| i.key_pressed(Key::Delete));
        if delete && !self.typing(ui.ctx()) && !self.projects.selected.is_empty() && self.dialog.is_none() {
            self.confirm_delete_runs();
        }
        let has_keys = ui.memory(|m| m.has_focus(table_focus())) && !self.explorer.points_have_keys;
        if !has_keys {
            return;
        }
        if ui.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::A))) && !table.order.is_empty() {
            self.projects.selected = table.order.iter().copied().collect();
            self.explorer.anchor = table.order.first().copied();
            self.on_selection_changed();
        }
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.copy_selected_runs(ui.ctx(), table);
        }
    }

    /// The log's keys while the log is hidden (Ctrl+Shift+E), as the menu
    /// items that name them do: R, P and C, Ctrl+F and / show the log and
    /// act there; Delete and Ctrl+C act on the selected runs. Ctrl+A,
    /// which selects what the log lists, waits for the log to be shown.
    pub(crate) fn hidden_log_keys(&mut self, ctx: &egui::Context) {
        if self.typing(ctx) || self.dialog.is_some() || self.explorer.popup.is_some() || self.popover_open(ctx) {
            return;
        }
        for (key, view) in self.view_keys() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                self.set_explorer_visible(true);
                self.set_log_view(view);
            }
        }
        let find = ctx.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::F)));
        let slash = ctx.input_mut(|i| {
            let pressed = i.consume_key(egui::Modifiers::NONE, Key::Slash);
            if pressed {
                i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t == "/"));
            }
            pressed
        });
        if find || slash {
            self.set_explorer_visible(true);
            self.explorer.focus_filter = true;
        }
        if self.projects.selected.is_empty() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Delete)) {
            self.confirm_delete_runs();
        }
        // Ctrl+C is the selected runs' unless the report's Points table or
        // a word selected there has the keys.
        let elsewhere = self.explorer.points_have_keys || self.explorer.keys_elsewhere;
        if !elsewhere && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            let table = self.table();
            self.copy_selected_runs(ctx, &table);
        }
    }

    /// The current row's place in `order` when it is to be brought into view.
    fn take_reveal(&mut self, order: &[Row]) -> Option<usize> {
        let current = self.explorer.current;
        std::mem::take(&mut self.explorer.reveal).then(|| order.iter().position(|row| Some(*row) == current)).flatten()
    }

    /// The table's keys while the log has the focus. The runs are rows
    /// (in the Columns view: columns): Up and Down (there Left and Right) move to
    /// the next run and select it, Page Up and Page Down a page of rows,
    /// Ctrl+Home and Ctrl+End (there Home and End) to the first and
    /// last. Shift selects from the anchor to there; Ctrl moves without
    /// selecting, and Ctrl+Space then selects or deselects the run. Enter
    /// loads the shown run's settings. The run moved to, to scroll into
    /// view.
    fn table_keys(&mut self, ui: &Ui, order: &[Row], columns_view: bool, page: usize) -> Option<usize> {
        if !ui.memory(|m| m.has_focus(table_focus())) || order.is_empty() {
            return None;
        }
        // The arrows stay with the table instead of moving the focus.
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(table_focus(), filter));
        if ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none()) {
            // With neither a shown run nor one selected, the status says why.
            match self.settings_row_in(|row| order.contains(&row)) {
                Some(row) => self.load_settings(row),
                None => self.set_status("Select a run to load its settings"),
            }
            return None;
        }
        let (back, forward) = if columns_view { (Key::ArrowLeft, Key::ArrowRight) } else { (Key::ArrowUp, Key::ArrowDown) };
        let last = order.len() - 1;
        let current = self.explorer.current.and_then(|c| order.iter().position(|x| *x == c));
        // Right opens the current search or airfoil, Left closes it (or,
        // on a row inside one, goes up to it); in the Columns view, whose
        // runs go across, Down and Up.
        let (opens, closes) = if columns_view { (Key::ArrowDown, Key::ArrowUp) } else { (Key::ArrowRight, Key::ArrowLeft) };
        let (right, left) = ui.input(|i| (i.key_pressed(opens), i.key_pressed(closes)));
        if let (Some(c), true) = (current, right || left) {
            let open = match order[c] {
                Row::Search(search) => Some(self.explorer.expanded.contains(&search)),
                Row::Airfoil(key) if self.projects.runs().iter().any(|r| r.airfoil == key) => Some(self.explorer.open_airfoils.contains(&key)),
                _ => None,
            };
            if let Some(open) = open.filter(|open| (right && !open) || (left && *open)) {
                match order[c] {
                    Row::Search(search) => self.toggle_search(search, !open),
                    Row::Airfoil(key) => self.toggle_airfoil(key, !open),
                    Row::Run(_) => {}
                }
                ui.ctx().request_repaint();
                return None;
            }
            if left {
                // Up: a fit to its search, a run or search of its own to
                // its airfoil.
                let up = match order[c] {
                    Row::Run(number) => self.projects.run(number).map(|r| r.search.map_or(Row::Airfoil(r.airfoil), Row::Search)),
                    Row::Search(s) => self.projects.search(s).map(|s| Row::Airfoil(s.airfoil)),
                    Row::Airfoil(_) => None,
                };
                if let Some(at) = up.and_then(|row| order.iter().position(|x| *x == row)) {
                    self.click_run(order[at], order, egui::Modifiers::NONE);
                    return Some(at);
                }
            }
        }
        let (target, modifiers) = ui.input(|i| {
            let m = i.modifiers;
            let jump = |key| i.key_pressed(key) && (columns_view || m.command);
            // Without a current run, a move goes to the first.
            let at = |step: isize| current.map_or(0, |c| (c as isize + step).clamp(0, last as isize) as usize);
            let target = if i.key_pressed(back) {
                Some(at(-1))
            } else if i.key_pressed(forward) {
                Some(at(1))
            } else if !columns_view && i.key_pressed(Key::PageUp) {
                Some(at(-(page as isize)))
            } else if !columns_view && i.key_pressed(Key::PageDown) {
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
                self.click_run(order[c], order, egui::Modifiers::COMMAND);
            }
            return None;
        }
        let target = target?;
        if modifiers.command && !modifiers.shift {
            self.explorer.current = Some(order[target]);
        } else {
            let modifiers = egui::Modifiers { shift: modifiers.shift, ..Default::default() };
            self.click_run(order[target], order, modifiers);
        }
        ui.ctx().request_repaint();
        Some(target)
    }
}

/// The sentence of an empty log, in the middle of `rect`, cut at `clip`;
/// named for a screen reader (and the tests).
fn hint(ui: &Ui, rect: Rect, clip: Rect, text: &str, color: egui::Color32) {
    crate::plots::centred_hint(&ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())), rect, text, color, size::INSET);
    let at = Rect::from_center_size(rect.center(), egui::vec2(rect.width().min(clip.width()), typeface::BASE_LINE)).intersect(clip);
    if at.width() > 0.0 && at.height() > 0.0 {
        let response = ui.interact(at, ui.scope_id().with(("log_hint", text)), Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    }
}

/// A head's text on up to two lines, broken where it is narrowest, and
/// its width: so a long head ("Optimize junctions") never sets the width
/// of a column of "yes".
fn head_lines(name: &str, measure: &impl Fn(&str) -> f32) -> (Vec<String>, f32) {
    let words: Vec<&str> = name.split(' ').collect();
    let mut best = (vec![name.to_string()], measure(name));
    for k in 1..words.len() {
        let (a, b) = (words[..k].join(" "), words[k..].join(" "));
        let width = measure(&a).max(measure(&b));
        if width < best.1 {
            best = (vec![a, b], width);
        }
    }
    best
}

/// How far the Run column's text stands in at most: room for a chevron
/// where a row opens, and the indent of the deepest row.
fn run_text_inset(table: &Table) -> f32 {
    let chevron = if table.has_chevrons { size::ROW_CHEVRON } else { 0.0 };
    chevron + table.max_depth as f32 * size::SEARCH_INDENT
}

/// The fill of a row (or a run's column in the Columns view): selected wins over hover,
/// which wins over the band of its three (Logbook section 7.4, Rows).
fn row_fill(p: &Palette, index: usize, selected: bool, hovered: bool) -> Option<egui::Color32> {
    if selected {
        Some(p.selected)
    } else if hovered {
        Some(p.hover)
    } else if (index / 3) % 2 == 1 {
        Some(p.band)
    } else {
        None
    }
}

/// Where a run's cell draws, and how.
struct CellLook<'a> {
    p: &'a Palette,
    /// Its text right-aligned (a column of numbers).
    numeric: bool,
    /// How far its text stands in from the padding.
    inset: f32,
    bold: bool,
    /// The colour of its text (pencil for a row of the Columns view that agrees).
    color: egui::Color32,
    /// The airfoil's profile before its name, and its colour.
    profile: Option<(&'a [egui::Pos2], egui::Color32)>,
}

/// Paints a cell of the rows: an en dash in pencil where the run did not
/// use the setting, a number at the right (where its head ends), text at
/// the left after the profile where there is one.
fn paint_cell(painter: &egui::Painter, rect: Rect, cell: &(Cell, String), look: &CellLook) {
    let font = if look.bold { crate::fonts::bold_id(typeface::BASE) } else { FontId::proportional(typeface::BASE) };
    let pad = size::CELL_PADDING;
    let (text, color) = if cell.0 == Cell::Empty { (NOT_USED, look.p.pencil) } else { (cell.1.as_str(), look.color) };
    if look.numeric {
        painter.text(egui::pos2(rect.right() - NUMBER_RIGHT, rect.center().y), egui::Align2::RIGHT_CENTER, text, font, color);
        return;
    }
    let mut x = rect.left() + pad + look.inset;
    if let Some((outline, color)) = look.profile {
        let [w, h] = size::PROFILE;
        crate::profiles::paint(painter, Rect::from_min_size(egui::pos2(x, rect.center().y - h / 2.0), egui::vec2(w, h)), outline, color);
        x += w + pad;
    }
    painter.text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, text, font, color);
}

/// Names a painted cell for a screen reader (and the tests), and gives a
/// cell of a setting the run did not use its tooltip.
fn name_cell(ui: &Ui, id: egui::Id, rect: Rect, clip: Rect, cell: &(Cell, String)) {
    let rect = rect.intersect(clip);
    if rect.width() <= 0.0 || rect.height() <= 0.0 || cell.0 == Cell::Blank {
        return;
    }
    let response = ui.interact(rect, id, Sense::hover());
    if cell.0 == Cell::Empty {
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "Not used"));
        response.on_hover_text(NOT_USED_TIP);
    } else {
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &cell.1));
    }
}

/// Headers and pinned names sit outside the cells' ScrollArea. Forward
/// both axes there, leaving input over the cells to the ScrollArea itself.
fn scroll_pinned(ui: &mut Ui, area: Rect, viewport: Rect) {
    let over = |r| ui.ctx().rect_contains_pointer(ui.layer_id(), r);
    if over(Rect::from_min_max(area.min, viewport.max)) && !over(viewport) {
        let delta = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta));
        if delta != egui::Vec2::ZERO {
            ui.scroll_with_delta_animation(delta, egui::style::ScrollAnimation::none());
        }
    }
}

impl App {
    /// The overview ruler's ticks for the rows, the selection, the shown
    /// row and a track `height` tall: worked out when one of them changes
    /// (kept on the table), not on every frame.
    fn ruler_marks(&self, table: &Table, shown: Option<usize>, height: f32) -> Rc<Vec<RulerMark>> {
        let selected = &self.projects.selected;
        if let Some((_, marks)) = table.ruler.borrow().as_ref().filter(|((s, w, h), _)| s == selected && *w == shown && *h == height.to_bits()) {
            return marks.clone();
        }
        let attention = table.attention_marks.borrow().as_ref().filter(|(h, _)| *h == height.to_bits()).map(|(_, m)| m.clone());
        let attention = attention.unwrap_or_else(|| {
            let ticks = table.attention.iter().map(|&i| (i, RulerTick::Attention));
            let marks = Rc::new(widgets::ruler_marks(table.rows.len(), height, ticks));
            *table.attention_marks.borrow_mut() = Some((height.to_bits(), marks.clone()));
            marks
        });
        // Each kind's ticks are merged on their own: the selection's and
        // the shown run's follow the attention's.
        let ticks = selected
            .iter()
            .filter_map(|id| table.places.get(id))
            .map(|&i| (i, RulerTick::Selected))
            .chain(shown.map(|i| (i, RulerTick::Shown)));
        let mut marks = attention.as_ref().clone();
        marks.extend(widgets::ruler_marks(table.rows.len(), height, ticks));
        let marks = Rc::new(marks);
        *table.ruler.borrow_mut() = Some(((selected.clone(), shown, height.to_bits()), marks.clone()));
        marks
    }

    /// The rows view: the gutter, the pinned Run and Airfoil columns and
    /// the other columns, under their heads, the overview ruler at the
    /// right. Only the rows in view are drawn. Where the rows leave room
    /// below them (all of it without rows), for the empty log's sentence.
    fn rows_view(&mut self, ui: &mut Ui, area: Rect, table: &Rc<Table>) -> Rect {
        let p = self.palette.clone();
        let (pinned, rest) = self.explorer.shown_columns();
        self.explorer.sections.clear();
        self.explorer.shaded = None;
        if !ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            self.explorer.closed_by_press = None;
        }
        let widths = self.widths(ui, table);
        let w = |c: usize| widths.width[c];
        let pinned_width = size::GUTTER + pinned.iter().map(|&c| w(c)).sum::<f32>();
        let mut lefts = vec![0.0];
        for &c in &rest {
            lefts.push(lefts.last().unwrap() + w(c));
        }
        let rows = table.rows.len();
        let content = egui::vec2(*lefts.last().unwrap(), rows as f32 * ROW);
        ui.painter().rect_filled(area, 0.0, p.sheet);
        let head = Rect::from_min_size(area.min, egui::vec2(area.width(), HEAD.min(area.height())));
        ui.painter().rect_filled(head, 0.0, p.frame);
        let body = Rect::from_min_max(egui::pos2(area.left(), head.bottom()), area.max.max(head.left_bottom()));
        self.explorer.names = egui::vec2(0.0, HEAD);
        let mut bars = [false; 2];
        for _ in 0..2 {
            bars[0] = content.x > body.width() - pinned_width - if bars[1] { size::RULER } else { 0.0 };
            bars[1] = content.y > body.height() - if bars[0] { size::SCROLL_BAR } else { 0.0 };
        }
        let right = (body.right() - if bars[1] { size::RULER } else { 0.0 }).max(body.left());
        let bottom = (body.bottom() - if bars[0] { size::SCROLL_BAR } else { 0.0 }).max(body.top());
        let pinned_rect = Rect::from_min_max(body.min, egui::pos2((body.left() + pinned_width).min(right), bottom));
        let viewport = Rect::from_min_max(egui::pos2(pinned_rect.right(), body.top()), egui::pos2(right, bottom));
        let rows_rect = Rect::from_min_max(body.min, viewport.max);
        let page = (viewport.height() / ROW).floor().max(1.0) as usize;
        let order = &table.order;
        let reveal = self.table_keys(ui, order, false, page).or_else(|| self.take_reveal(order));
        let grid = ui.scope_id().with("run_rows");
        let mut area_ = egui::ScrollArea::both()
            .id_salt("run_rows")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if let Some(x) = self.explorer.scroll_to[0].take() {
            area_ = area_.horizontal_scroll_offset(x);
        }
        let bottom_offset = (rows as f32 * ROW - viewport.height()).max(0.0);
        // A batch's newest run: its row brought into view as it comes, while
        // the log follows the batch (a scroll bar dragged on this frame
        // first).
        let newest = self.newest_place(table);
        let mut followed = false;
        if let Some(y) = self.explorer.scroll_to[1].take() {
            area_ = area_.vertical_scroll_offset(y);
        } else if self.explorer.follow.take_pending(ui, false, content.y) {
            if let Some(i) = newest {
                let at = self.explorer.follow.offset(false);
                area_ = area_.vertical_scroll_offset(into_view(i as f32 * ROW, ROW, ROW, at, viewport.height(), content.y));
                followed = true;
            }
        }
        let focused = ui.memory(|m| m.has_focus(table_focus()));
        let shown = self.shown_place(table);
        let current = self.explorer.current.and_then(|c| table.places.get(&c).copied()).or(shown);
        let mut clicked: Option<(usize, egui::Modifiers)> = None;
        let mut double: Option<usize> = None;
        let mut hovered: Option<usize> = None;
        // A compared run's line under the pointer on the profile: its row
        // has the hover fill, as if the pointer were on it.
        let linked = self.explorer.hovered_on_plot.and_then(|r| table.places.get(&r).copied());
        let mut drawn = egui::Vec2::ZERO;
        let numeric = |c: usize| c != RUN_COLUMN && table.numeric[c];
        let row_of = |y: f32, offset: f32| -> Option<usize> {
            let i = ((y - body.top() + offset) / ROW).floor();
            (i >= 0.0 && (i as usize) < rows).then_some(i as usize)
        };
        let mut cells_ui = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
        cells_ui.set_clip_rect(viewport.intersect(ui.clip_rect()));
        let selected = &self.projects.selected;
        let mut cells_response = None;
        let scrolled = area_.show_viewport(&mut cells_ui, |ui, visible| {
            scroll_pinned(ui, area, viewport);
            drawn = visible.min.to_vec2();
            let (all, _) = ui.allocate_exact_size(content, Sense::hover());
            let response = ui.interact(viewport, grid.with("cells"), Sense::CLICK);
            cells_response = Some(response.clone());
            let over = |r: Rect| ui.ctx().rect_contains_pointer(ui.layer_id(), r);
            hovered = ui.ctx().pointer_hover_pos().filter(|_| over(rows_rect)).and_then(|q| row_of(q.y, drawn.y));
            let first = (visible.top() / ROW).floor().max(0.0) as usize;
            let end = ((visible.bottom() / ROW).ceil().max(0.0) as usize).min(rows);
            let columns = (lefts.partition_point(|&x| x <= visible.left()).saturating_sub(1))..lefts.partition_point(|&x| x < visible.right()).min(rest.len());
            for i in first..end {
                let (id, cells) = &table.rows[i];
                let y = all.top() + i as f32 * ROW;
                let line = Rect::from_min_max(egui::pos2(viewport.left(), y), egui::pos2(viewport.right(), y + ROW));
                if let Some(fill) = row_fill(&p, i, selected.contains(id) && linked != Some(i), hovered == Some(i) || linked == Some(i)) {
                    ui.painter().rect_filled(line, 0.0, fill);
                }
                for k in columns.clone() {
                    let c = rest[k];
                    let rect = Rect::from_min_size(egui::pos2(all.left() + lefts[k], y), egui::vec2(w(c), ROW));
                    let look = CellLook { p: &p, numeric: numeric(c), inset: 0.0, bold: false, color: p.ink, profile: None };
                    paint_cell(ui.painter(), rect, &cells[c], &look);
                    name_cell(ui, grid.with((id, c)), rect, viewport, &cells[c]);
                }
            }
            // The run to bring into view, along the runs only: within a
            // page of the view just into it with a row's margin; farther a
            // third of the way down the rows.
            if let Some(i) = reveal.filter(|&i| i < rows) {
                let top = i as f32 * ROW;
                let page = visible.height();
                let near = top + ROW >= visible.top() - page && top <= visible.bottom() + page;
                let x = all.left() + visible.center().x;
                let line = if near {
                    Rect::from_min_size(egui::pos2(x, all.top() + top - ROW), egui::vec2(0.0, 3.0 * ROW))
                } else {
                    Rect::from_min_size(egui::pos2(x, all.top() + top - (page / 3.0).floor()), egui::vec2(0.0, 0.0))
                };
                ui.scroll_to_rect(line, if near { None } else { Some(Align::Min) });
            }
            if response.clicked() {
                clicked = response.interact_pointer_pos().and_then(|q| row_of(q.y, drawn.y)).map(|i| (i, ui.input(|i| i.modifiers)));
            }
            if response.double_clicked() {
                double = response.interact_pointer_pos().and_then(|q| row_of(q.y, drawn.y));
            }
        });
        let offset = scrolled.state.clamped_offset();
        (self.explorer.scrolled, self.explorer.scrolled_across) = (offset.y, offset.x);
        let in_view = |i: usize| i as f32 * ROW >= offset.y - 0.5 && (i + 1) as f32 * ROW <= offset.y + viewport.height() + 0.5;
        let newest_in_view = newest.map_or(offset.y >= bottom_offset - 0.5, in_view);
        self.explorer.follow.drawn(false, offset.y, content.y, followed && reveal.is_none(), newest_in_view);
        // New runs seen (in view or above it) leave the round button's count.
        let seen = ((offset.y + viewport.height()) / ROW + 0.01).floor().max(0.0) as usize;
        self.explorer.unseen.retain(|row, _| table.places.get(row).is_some_and(|&i| i >= seen));
        // The row under the pointer, for the compared runs' lines.
        self.explorer.hovered_row = hovered.and_then(|i| table.order.get(i).copied());
        // The pinned part: the gutter, Run and Airfoil, scrolled down only.
        let pin = ui.interact(pinned_rect, grid.with("pinned"), Sense::CLICK);
        if pin.clicked() {
            clicked = pin.interact_pointer_pos().and_then(|q| row_of(q.y, drawn.y)).map(|i| (i, ui.input(|i| i.modifiers)));
        }
        if pin.double_clicked() {
            double = pin.interact_pointer_pos().and_then(|q| row_of(q.y, drawn.y));
        }
        let painter = ui.painter().with_clip_rect(pinned_rect.intersect(ui.clip_rect()));
        let first = (drawn.y / ROW).floor().max(0.0) as usize;
        let end = (((drawn.y + viewport.height()) / ROW).ceil().max(0.0) as usize).min(rows);
        let mut toggle: Option<(Row, bool)> = None;
        let chevron_room = if table.has_chevrons { size::ROW_CHEVRON } else { 0.0 };
        for i in first..end {
            let (id, cells) = &table.rows[i];
            let y = body.top() + i as f32 * ROW - drawn.y;
            let line = Rect::from_min_max(egui::pos2(pinned_rect.left(), y), egui::pos2(pinned_rect.right(), y + ROW));
            if let Some(fill) = row_fill(&p, i, self.projects.selected.contains(id) && linked != Some(i), hovered == Some(i) || linked == Some(i)) {
                painter.rect_filled(line, 0.0, fill);
            }
            // The gutter: the shown run's bar at its left edge, the lamp.
            if shown == Some(i) {
                painter.rect_filled(Rect::from_min_size(line.min, egui::vec2(size::SHOWN_BAR, ROW)), 0.0, p.ink);
            }
            if let Some(lamp) = table.lamps[i] {
                let color = if lamp.alert() { p.alert } else { p.pencil };
                lamp.glyph().paint(&painter, egui::pos2(line.left() + size::GUTTER / 2.0 + 0.5, line.center().y), size::LAMP, color);
            }
            let mut x = pinned_rect.left() + size::GUTTER;
            for &c in &pinned {
                let rect = Rect::from_min_size(egui::pos2(x, y), egui::vec2(w(c), ROW));
                x += w(c);
                let mut look = CellLook { p: &p, numeric: false, inset: 0.0, bold: false, color: p.ink, profile: None };
                let outline;
                if c == RUN_COLUMN {
                    // The shown run's own row in bold; a row it stands
                    // inside wears the bar only (an airfoil's run count is
                    // in pencil).
                    let airfoil_row = matches!(id, Row::Airfoil(_));
                    look.bold = shown == Some(i) && !airfoil_row;
                    if airfoil_row {
                        look.color = p.pencil;
                    }
                    let depth = table.depths[i] as f32 * size::SEARCH_INDENT;
                    look.inset = depth + chevron_room;
                    let opens = match table.kinds[i] {
                        RowKind::Search { open } => Some((open, "search")),
                        RowKind::Airfoil { open, runs: true } => Some((open, "airfoil")),
                        _ => None,
                    };
                    if let Some((open, what)) = opens {
                        let centre = egui::pos2(rect.left() + depth + size::CELL_PADDING + size::ROW_CHEVRON / 2.0 - 2.0, rect.center().y);
                        let hit = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON + size::CONTROL_GAP, ROW)).intersect(pinned_rect);
                        let chevron = ui.interact(hit, grid.with(("open_row", id)), Sense::click());
                        let glyph = if open { Glyph::ChevronDown } else { Glyph::ChevronRight };
                        glyph.paint(&painter, centre, size::ROW_CHEVRON, if chevron.hovered() { p.ink } else { p.pencil });
                        // With the keys, the focus border round the chevron,
                        // as wide as the glyph, so it stays clear of the
                        // row's name after it.
                        if chevron.has_focus() {
                            let around = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON, ROW - size::CONTROL_GAP)).intersect(hit);
                            painter.add(widgets::focus_border(&p, around, widgets::control_radius()));
                        }
                        let tip = if open { format!("Hide the runs of this {what} (Left)") } else { format!("Show the runs of this {what} (Right)") };
                        if chevron.on_hover_text(tip).clicked() {
                            toggle = Some((*id, !open));
                        }
                    }
                } else if c == AIRFOIL_COLUMN && self.explorer.profiles {
                    outline = self.projects.file.as_ref().and_then(|f| crate::profiles::airfoil_of(f, table.airfoils[i])).map(|a| self.explorer.outlines.of(a));
                    let color = if shown == Some(i) && !matches!(id, Row::Airfoil(_)) { p.ink } else { p.pencil };
                    look.profile = outline.as_deref().map(|o| (o, color));
                    let [pw, ph] = size::PROFILE;
                    let box_ = Rect::from_min_size(egui::pos2(rect.left() + size::CELL_PADDING, rect.center().y - ph / 2.0), egui::vec2(pw, ph)).intersect(pinned_rect);
                    if box_.width() > 0.0 && box_.height() > 0.0 {
                        ui.interact(box_, grid.with(("profile", id)), Sense::hover()).on_hover_text(crate::profiles::TOOLTIP);
                    }
                }
                paint_cell(&painter, rect, &cells[c], &look);
                name_cell(ui, grid.with((id, c)), rect, pinned_rect, &cells[c]);
            }
        }
        // The focus row: a 1-point outline inside it in the edge grey, as a
        // field's border with the keys, while the log has the keys.
        if let Some(i) = current.filter(|_| focused) {
            let y = body.top() + i as f32 * ROW - drawn.y;
            let line = Rect::from_min_max(egui::pos2(rows_rect.left(), y), egui::pos2(rows_rect.right(), y + ROW));
            ui.painter().with_clip_rect(rows_rect.intersect(ui.clip_rect())).add(widgets::focus_border(&p, line, egui::CornerRadius::ZERO));
        }
        // The heads: the gutter's and the pinned ones, then the others as
        // far as they are scrolled sideways.
        let mut x = area.left() + size::GUTTER;
        for &c in &pinned {
            let rect = Rect::from_min_size(egui::pos2(x, head.top()), egui::vec2(w(c), HEAD));
            x += w(c);
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            cell.set_clip_rect(rect.intersect(Rect::from_min_max(head.min, egui::pos2(pinned_rect.right(), head.bottom()))).intersect(ui.clip_rect()));
            self.head_cell(&mut cell, &p, c, false, numeric(c), &widths.heads[c]);
        }
        let scrolled_heads = Rect::from_min_max(egui::pos2(viewport.left(), head.top()), egui::pos2(viewport.right(), head.bottom()));
        for (k, &c) in rest.iter().enumerate() {
            let rect = Rect::from_min_size(egui::pos2(viewport.left() + lefts[k] - drawn.x, head.top()), egui::vec2(w(c), HEAD));
            if !rect.intersects(scrolled_heads) {
                continue;
            }
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            cell.set_clip_rect(scrolled_heads.intersect(ui.clip_rect()));
            self.head_cell(&mut cell, &p, c, false, numeric(c), &widths.heads[c]);
        }
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        // The scroll bars: the ruler down the right, a bar along the bottom.
        if bars[1] {
            let track = Rect::from_min_max(egui::pos2(right, body.top()), egui::pos2(body.right(), bottom));
            let marks = self.ruler_marks(table, shown, widgets::ruler_inner(track).height());
            if let Some(to) = widgets::overview_ruler(ui, &p, grid.with("ruler"), track, offset.y, viewport.height(), rows, ROW, &marks) {
                self.explorer.scroll_to[1] = Some(to);
                ui.ctx().request_repaint();
            }
        }
        if bars[0] {
            // Along the whole box, under the pinned columns too, so that
            // scrolled to the start its thumb starts at the box's edge.
            let track = Rect::from_min_max(egui::pos2(body.left(), bottom), egui::pos2(viewport.right(), body.bottom()));
            if let Some(to) = widgets::scroll_bar(ui, &p, grid.with("across"), track, offset.x, content.x, viewport.width(), true) {
                self.explorer.scroll_to[0] = Some(to);
                ui.ctx().request_repaint();
            }
        }
        // New runs below the view, or a batch's newest run scrolled away
        // from: the round button at the middle of the foot, its arrow
        // pointing to them, shows them (and follows again).
        let away = newest.filter(|&i| self.explorer.follow.state == Following::Away && !in_view(i));
        let glyph = away.map(|i| if (i as f32) * ROW < offset.y { Glyph::ArrowUp } else { Glyph::ArrowDown });
        self.new_runs_button(ui, &p, grid.with("follow"), rows_rect, false, glyph, bottom_offset);
        // A right-click on a row: the row menu.
        let at_row = |q: egui::Pos2| row_of(q.y, drawn.y).map(|i| order[i]);
        for response in cells_response.iter().chain([&pin]) {
            self.row_context_menu(response, &at_row, table);
        }
        table_focus_target(ui, clicked.is_some() || toggle.is_some());
        if let Some((row, open)) = toggle {
            match row {
                Row::Search(search) => self.toggle_search(search, open),
                Row::Airfoil(key) => self.toggle_airfoil(key, open),
                Row::Run(_) => {}
            }
            self.explorer.current = Some(row);
        } else {
            if let Some((i, modifiers)) = clicked {
                self.click_run(order[i], order, modifiers);
            }
            if let Some(i) = double {
                self.load_settings(order[i]);
            }
        }
        let below = (body.top() + rows as f32 * ROW - drawn.y).clamp(body.top(), area.bottom());
        Rect::from_min_max(egui::pos2(area.left(), below), area.max)
    }

    /// The Columns view: a column per run and a row per column of the log, the
    /// runs' numbers in a head row and the rows' names at the left, both
    /// in view while the rest scrolls. Rows that agree in every run shown
    /// are in pencil, rows that differ in ink; "Only differences" hides
    /// the first. Where the columns leave room right of them (all of the
    /// cells' box without columns), for the empty log's sentence.
    fn columns_view(&mut self, ui: &mut Ui, area: Rect, table: &Rc<Table>) -> Rect {
        let p = self.palette.clone();
        let (pinned, rest) = self.explorer.shown_columns();
        self.explorer.sections.clear();
        self.explorer.shaded = None;
        if !ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            self.explorer.closed_by_press = None;
        }
        let mut settings: Vec<usize> = pinned.into_iter().chain(rest).filter(|&c| c != RUN_COLUMN).collect();
        if self.explorer.only_differences {
            settings.retain(|&c| table.differs[c]);
        }
        let profiles = self.explorer.profiles;
        let height = |c: usize| if c == AIRFOIL_COLUMN && profiles { size::PROFILE_ROW } else { ROW };
        let mut tops = vec![0.0];
        for &c in &settings {
            tops.push(tops.last().unwrap() + height(c));
        }
        let widths = self.widths(ui, table);
        let font = FontId::proportional(typeface::BASE);
        let bold = crate::fonts::bold_id(typeface::BASE);
        let corner = widgets::checkbox_width(ui, "Only differences") + 2.0 * size::CELL_PADDING;
        let names = settings.iter().map(|&c| widths.names[c] + HEAD_EXTRA).fold(corner, f32::max).ceil();
        // A run's column: its widest cell (the profile in the Airfoil row),
        // its number in bold with its lamp (a folder's, an airfoil's or a
        // search's, with its chevron before it), and 12 between columns.
        // The cells are measured once; which rows show only picks among
        // them.
        let key = (ui.ctx().pixels_per_point().to_bits(), settings.clone(), profiles);
        let kept = table.lefts.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, l)| l.clone());
        let lefts = kept.unwrap_or_else(|| {
            let cells = self.cell_widths(ui, table);
            let n = COLUMNS.len();
            let mut lefts = Vec::with_capacity(table.rows.len() + 1);
            let mut at = 0.0;
            lefts.push(at);
            for (i, widths) in cells.chunks_exact(n).enumerate() {
                let chevron = if table.kinds[i].opens() { size::ROW_CHEVRON + size::CONTROL_GAP } else { 0.0 };
                let head = widths[RUN_COLUMN] + chevron + 2.0 * (size::LAMP + size::CONTROL_GAP);
                let widest = settings.iter().map(|&c| if c == AIRFOIL_COLUMN && profiles { widths[c].max(size::PROFILE[0]) } else { widths[c] }).fold(head, f32::max);
                at += (widest + size::RUN_COLUMN_GAP).ceil();
                lefts.push(at);
            }
            let lefts = Rc::new(lefts);
            *table.lefts.borrow_mut() = Some((key, lefts.clone()));
            lefts
        });
        let runs = table.rows.len();
        let content = egui::vec2(*lefts.last().unwrap(), *tops.last().unwrap());
        ui.painter().rect_filled(area, 0.0, p.sheet);
        let head = Rect::from_min_size(area.min, egui::vec2(area.width(), HEAD.min(area.height())));
        ui.painter().rect_filled(head, 0.0, p.frame);
        let body = Rect::from_min_max(egui::pos2(area.left(), head.bottom()), area.max.max(head.left_bottom()));
        self.explorer.names = egui::vec2(names, 0.0);
        let mut bars = [false; 2];
        for _ in 0..2 {
            bars[0] = content.x > body.width() - names - if bars[1] { size::SCROLL_BAR } else { 0.0 };
            bars[1] = content.y > body.height() - if bars[0] { size::SCROLL_BAR } else { 0.0 };
        }
        let right = (body.right() - if bars[1] { size::SCROLL_BAR } else { 0.0 }).max(body.left());
        let bottom = (body.bottom() - if bars[0] { size::SCROLL_BAR } else { 0.0 }).max(body.top());
        let viewport = Rect::from_min_max(egui::pos2((body.left() + names).min(right), body.top()), egui::pos2(right, bottom));
        let heads = Rect::from_min_max(egui::pos2(viewport.left(), head.top()), egui::pos2(viewport.right(), head.bottom()));
        let order = &table.order;
        let reveal = self.table_keys(ui, order, true, 1).or_else(|| self.take_reveal(order));
        // The wheel scrolls through the runs: sideways, where the rows all
        // show and there is nothing to scroll down to.
        if !bars[1] && ui.rect_contains_pointer(area) {
            ui.input_mut(|i| {
                if i.smooth_scroll_delta.x == 0.0 {
                    i.smooth_scroll_delta = egui::vec2(i.smooth_scroll_delta.y, 0.0);
                }
            });
        }
        let grid = ui.scope_id().with("run_columns_view");
        let mut area_ = egui::ScrollArea::both()
            .id_salt("run_columns_view")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        // A batch's newest run: its column brought into view as it comes.
        let newest = self.newest_place(table);
        let mut followed = false;
        if let Some(x) = self.explorer.scroll_to[0].take() {
            area_ = area_.horizontal_scroll_offset(x);
        } else if self.explorer.follow.take_pending(ui, true, content.x) {
            if let Some(i) = newest {
                let at = self.explorer.follow.offset(true);
                area_ = area_.horizontal_scroll_offset(into_view(lefts[i], lefts[i + 1] - lefts[i], 0.0, at, viewport.width(), content.x));
                followed = true;
            }
        }
        if let Some(y) = self.explorer.scroll_to[1].take() {
            area_ = area_.vertical_scroll_offset(y);
        }
        let focused = ui.memory(|m| m.has_focus(table_focus()));
        let shown = self.shown_place(table);
        let current = self.explorer.current.and_then(|c| table.places.get(&c).copied()).or(shown);
        let run_at = |x: f32, offset: f32| -> Option<usize> {
            let x = x - viewport.left() + offset;
            let i = lefts.partition_point(|&l| l <= x);
            (i >= 1 && i <= runs).then(|| i - 1)
        };
        let columns_area = Rect::from_min_max(heads.min, viewport.max);
        let mut drawn = egui::Vec2::ZERO;
        let mut hovered = None;
        let mut clicked: Option<(usize, egui::Modifiers)> = None;
        let mut double = None;
        let mut cells_ui = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
        cells_ui.set_clip_rect(viewport.intersect(ui.clip_rect()));
        let selected = &self.projects.selected;
        let file = self.projects.file.as_ref();
        let outlines = &mut self.explorer.outlines;
        let scrolled = area_.show_viewport(&mut cells_ui, |ui, visible| {
            scroll_pinned(ui, area, viewport);
            drawn = visible.min.to_vec2();
            let (all, _) = ui.allocate_exact_size(content, Sense::hover());
            let over = |r: Rect| ui.ctx().rect_contains_pointer(ui.layer_id(), r);
            hovered = ui.ctx().pointer_hover_pos().filter(|_| over(columns_area)).and_then(|q| run_at(q.x, drawn.x));
            let first = lefts.partition_point(|&x| x <= visible.left()).saturating_sub(1).min(runs);
            let end = lefts.partition_point(|&x| x < visible.right()).min(runs);
            let rows = tops.partition_point(|&y| y <= visible.top()).saturating_sub(1).min(settings.len())..tops.partition_point(|&y| y < visible.bottom()).min(settings.len());
            // The bands of the rows, then the runs' fills over them.
            for k in rows.clone() {
                if (k / 3) % 2 == 1 {
                    let band = Rect::from_min_max(egui::pos2(viewport.left(), all.top() + tops[k]), egui::pos2(viewport.right(), all.top() + tops[k + 1]));
                    ui.painter().rect_filled(band, 0.0, p.band);
                }
            }
            for i in first..end {
                let (id, cells) = &table.rows[i];
                let column = Rect::from_min_max(egui::pos2(all.left() + lefts[i], viewport.top()), egui::pos2(all.left() + lefts[i + 1], viewport.bottom()));
                if let Some(fill) = row_fill(&p, 0, selected.contains(id), hovered == Some(i)) {
                    ui.painter().rect_filled(column, 0.0, fill);
                }
                for k in rows.clone() {
                    let c = settings[k];
                    let rect = Rect::from_min_max(egui::pos2(column.left(), all.top() + tops[k]), egui::pos2(column.right(), all.top() + tops[k + 1]));
                    let color = if table.differs[c] { p.ink } else { p.pencil };
                    let cell = &cells[c];
                    let (text, color) = if cell.0 == Cell::Empty { (NOT_USED, p.pencil) } else { (cell.1.as_str(), color) };
                    if c == AIRFOIL_COLUMN && profiles {
                        // The profile centred over the name: the outline,
                        // not its box, which a thick one does not fill.
                        if let Some(airfoil) = file.and_then(|f| crate::profiles::airfoil_of(f, table.airfoils[i])) {
                            let outline = outlines.of(airfoil);
                            let [pw, ph] = size::PROFILE;
                            let left = rect.center().x - crate::profiles::width(&outline) / 2.0;
                            let profile = Rect::from_min_size(egui::pos2(left, rect.top() + size::CONTROL_GAP), egui::vec2(pw, ph));
                            let own = shown == Some(i) && !matches!(id, Row::Airfoil(_));
                            crate::profiles::paint(ui.painter(), profile, &outline, if own { p.ink } else { p.pencil });
                        }
                        ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - ROW / 2.0), egui::Align2::CENTER_CENTER, text, font.clone(), color);
                    } else {
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, font.clone(), color);
                    }
                    name_cell(ui, grid.with((id, c)), rect, viewport, cell);
                }
            }
            if let Some(i) = reveal.filter(|&i| i < runs) {
                let line = Rect::from_min_size(egui::pos2(all.left() + lefts[i], all.top() + visible.center().y), egui::vec2(lefts[i + 1] - lefts[i], 0.0));
                ui.scroll_to_rect(line, None);
            }
        });
        let offset = scrolled.state.clamped_offset();
        (self.explorer.scrolled, self.explorer.scrolled_across) = (offset.x, offset.y);
        let in_view = |i: usize| lefts[i] >= offset.x - 0.5 && lefts[i + 1] <= offset.x + viewport.width() + 0.5;
        let newest_in_view = newest.map_or(offset.x >= content.x - viewport.width() - 0.5, in_view);
        self.explorer.follow.drawn(true, offset.x, content.x, followed && reveal.is_none(), newest_in_view);
        // New runs seen (in view or left of it) leave the round button's
        // count.
        let seen = lefts[1..].partition_point(|&x| x <= offset.x + viewport.width() + 0.5);
        self.explorer.unseen.retain(|row, _| table.places.get(row).is_some_and(|&i| i >= seen));
        // A click anywhere in a run's column, its head too, picks it.
        let response = ui.interact(columns_area, grid.with("columns"), Sense::CLICK);
        if response.clicked() {
            clicked = response.interact_pointer_pos().and_then(|q| run_at(q.x, drawn.x)).map(|i| (i, ui.input(|i| i.modifiers)));
        }
        if response.double_clicked() {
            double = response.interact_pointer_pos().and_then(|q| run_at(q.x, drawn.x));
        }
        // A right-click on a run's column: the row menu.
        self.row_context_menu(&response, &|q: egui::Pos2| run_at(q.x, drawn.x).map(|i| table.order[i]), table);
        // The head row: the runs' numbers, the shown run's in bold under an
        // ink bar, each with its lamp; a folder (an airfoil, its run count
        // in pencil, or a search) with its chevron before its name, which
        // opens it to its runs, as columns after it.
        let painter = ui.painter().with_clip_rect(heads.intersect(ui.clip_rect()));
        let first = lefts.partition_point(|&x| x <= drawn.x).saturating_sub(1).min(runs);
        let end = lefts.partition_point(|&x| x < drawn.x + viewport.width()).min(runs);
        let mut toggle: Option<(Row, bool)> = None;
        for i in first..end {
            let (id, cells) = &table.rows[i];
            let rect = Rect::from_min_max(egui::pos2(viewport.left() + lefts[i] - drawn.x, head.top()), egui::pos2(viewport.left() + lefts[i + 1] - drawn.x, head.bottom()));
            if self.projects.selected.contains(id) {
                painter.rect_filled(rect, 0.0, p.selected);
            } else if hovered == Some(i) {
                painter.rect_filled(rect, 0.0, p.raised);
            }
            if shown == Some(i) {
                painter.rect_filled(Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::SHOWN_BAR)), 0.0, p.ink);
            }
            // The shown run's own column in bold; a folder it stands inside
            // wears the bar only.
            let airfoil_row = matches!(id, Row::Airfoil(_));
            let f = if shown == Some(i) && !airfoil_row { bold.clone() } else { font.clone() };
            let color = if airfoil_row { p.pencil } else { p.ink };
            let opens = match table.kinds[i] {
                RowKind::Search { open } => Some((open, "search")),
                RowKind::Airfoil { open, runs: true } => Some((open, "airfoil")),
                _ => None,
            };
            match opens {
                Some((open, what)) => {
                    let galley = painter.layout_no_wrap(cells[RUN_COLUMN].1.clone(), f, color);
                    let group = size::ROW_CHEVRON + size::CONTROL_GAP + galley.size().x;
                    let left = (rect.center().x - group / 2.0).round();
                    let centre = egui::pos2(left + size::ROW_CHEVRON / 2.0, rect.center().y);
                    let hit = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON + size::CONTROL_GAP, HEAD)).intersect(heads);
                    let chevron = ui.interact(hit, grid.with(("open_column", id)), Sense::click());
                    let glyph = if open { Glyph::ChevronDown } else { Glyph::ChevronRight };
                    glyph.paint(&painter, centre, size::ROW_CHEVRON, if chevron.hovered() { p.ink } else { p.pencil });
                    if chevron.has_focus() {
                        let around = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON, HEAD - 2.0 * size::CONTROL_GAP)).intersect(hit);
                        painter.add(widgets::focus_border(&p, around, widgets::control_radius()));
                    }
                    let x = left + size::ROW_CHEVRON + size::CONTROL_GAP;
                    painter.galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);
                    let tip = if open { format!("Hide the runs of this {what} (Up)") } else { format!("Show the runs of this {what} (Down)") };
                    if chevron.on_hover_text(tip).clicked() {
                        toggle = Some((*id, !open));
                    }
                }
                None => {
                    painter.text(rect.center(), egui::Align2::CENTER_CENTER, &cells[RUN_COLUMN].1, f, color);
                }
            }
            if let Some(lamp) = table.lamps[i] {
                let color = if lamp.alert() { p.alert } else { p.pencil };
                lamp.glyph().paint(&painter, egui::pos2(rect.left() + size::RUN_COLUMN_GAP / 2.0 + size::LAMP / 2.0, rect.center().y), size::LAMP, color);
            }
            name_cell(ui, grid.with((id, RUN_COLUMN)), rect, heads, &cells[RUN_COLUMN]);
        }
        // The focus column: the same outline inside it.
        if let Some(i) = current.filter(|_| focused && *lefts.last().unwrap() > 0.0) {
            let rect = Rect::from_min_max(egui::pos2(viewport.left() + lefts[i] - drawn.x, head.top()), egui::pos2(viewport.left() + lefts[i + 1] - drawn.x, viewport.bottom()));
            ui.painter().with_clip_rect(columns_area.intersect(ui.clip_rect())).add(widgets::focus_border(&p, rect, egui::CornerRadius::ZERO));
        }
        // The corner: Only differences.
        let corner_rect = Rect::from_min_max(head.min, egui::pos2(viewport.left(), head.bottom()));
        let mut corner_ui = ui.new_child(egui::UiBuilder::new().max_rect(corner_rect.shrink2(egui::vec2(size::CELL_PADDING, 0.0))).layout(Layout::left_to_right(Align::Center)));
        corner_ui.set_clip_rect(corner_rect.intersect(ui.clip_rect()));
        let mut only = self.explorer.only_differences;
        let tip = "Hide the rows that say the same for every run shown";
        if widgets::checkbox(&mut corner_ui, &p, &mut only, "Only differences").on_hover_text(tip).clicked() {
            self.set_only_differences(only);
        }
        // The rows' names, as heads: a click sorts, the funnel filters.
        let names_rect = Rect::from_min_max(body.min, egui::pos2(viewport.left(), bottom));
        for (k, &c) in settings.iter().enumerate() {
            let rect = Rect::from_min_size(egui::pos2(body.left(), body.top() + tops[k] - drawn.y), egui::vec2(names, height(c)));
            if !rect.intersects(names_rect) {
                continue;
            }
            // The rows' band of three reaches across their names.
            if (k / 3) % 2 == 1 {
                ui.painter().with_clip_rect(names_rect.intersect(ui.clip_rect())).rect_filled(rect, 0.0, p.band);
            }
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            cell.set_clip_rect(names_rect.intersect(ui.clip_rect()));
            self.head_cell(&mut cell, &p, c, true, false, &[COLUMNS[c].name.to_string()]);
        }
        let rule = egui::Stroke::new(1.0, p.rule);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, rule);
        ui.painter().vline(viewport.left() - 0.5, egui::Rangef::new(head.top(), bottom), rule);
        let tracks = [
            // Along the whole box, under the row names too (as in the rows).
            Rect::from_min_max(egui::pos2(body.left(), bottom), egui::pos2(viewport.right(), body.bottom())),
            Rect::from_min_max(egui::pos2(right, body.top()), egui::pos2(body.right(), bottom)),
        ];
        for (axis, sideways) in [(0, true), (1, false)] {
            if !bars[axis] {
                continue;
            }
            let (at, all, view) = if sideways { (offset.x, content.x, viewport.width()) } else { (offset.y, content.y, viewport.height()) };
            if let Some(to) = widgets::scroll_bar(ui, &p, grid.with(("bar", axis)), tracks[axis], at, all, view, sideways) {
                self.explorer.scroll_to[axis] = Some(to);
                ui.ctx().request_repaint();
            }
        }
        // New runs to the right of the view, or a batch's newest run
        // scrolled away from: the round button at the middle of the right
        // edge.
        let away = newest.filter(|&i| self.explorer.follow.state == Following::Away && !in_view(i));
        let glyph = away.map(|i| if lefts[i] < offset.x { Glyph::ArrowLeft } else { Glyph::ArrowRight });
        self.new_runs_button(ui, &p, grid.with("follow"), viewport, true, glyph, (content.x - viewport.width()).max(0.0));
        table_focus_target(ui, clicked.is_some() || toggle.is_some());
        if let Some((row, open)) = toggle {
            match row {
                Row::Search(search) => self.toggle_search(search, open),
                Row::Airfoil(key) => self.toggle_airfoil(key, open),
                Row::Run(_) => {}
            }
            self.explorer.current = Some(row);
        } else {
            if let Some((i, modifiers)) = clicked {
                self.click_run(order[i], order, modifiers);
            }
            if let Some(i) = double {
                self.load_settings(order[i]);
            }
        }
        let after = (viewport.left() + content.x - drawn.x).clamp(viewport.left(), viewport.right());
        Rect::from_min_max(egui::pos2(after, viewport.top()), viewport.max)
    }

    /// A column's head (in the Columns view, a row's name): its name on up to two
    /// lines (Base ink; over numbers at the right, where the numbers end),
    /// the sort triangle after it (over numbers, before it), a 1-point rule
    /// at its right, and the funnel in its box at its right end, under the
    /// pointer and always while the column is filtered. Hover fills it
    /// raised on the frame (a row name of the Columns view on the sheet: hover). A
    /// click, Enter or Space sorts by the column; on the funnel, or Alt+Down,
    /// opens its filter; a drag moves the column; the context menu has the
    /// rest. With the keys, a ring inside it.
    fn head_cell(&mut self, ui: &mut Ui, p: &Palette, column: usize, vertical: bool, numeric: bool, lines: &[String]) {
        let col = &COLUMNS[column];
        let filtered = self.explorer.filters.excluded.contains_key(&column);
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let response = ui.interact(rect, head_id(column), Sense::click_and_drag());
        self.explorer.sections.push((column, rect));
        let pinned = [RUN_COLUMN, AIRFOIL_COLUMN].contains(&column);
        // A head dragged onto another takes its place (Run and Airfoil stay
        // where they are pinned).
        if response.drag_stopped() && !pinned {
            if let Some(pos) = response.interact_pointer_pos() {
                let across = |r: &Rect| if vertical { r.y_range().contains(pos.y) } else { r.x_range().contains(pos.x) };
                if let Some(&(target, _)) = self.explorer.sections.iter().find(|(c, r)| *c != column && across(r)) {
                    let order = &mut self.explorer.order;
                    let to = if [RUN_COLUMN, AIRFOIL_COLUMN].contains(&target) {
                        order.iter().position(|c| ![RUN_COLUMN, AIRFOIL_COLUMN].contains(c)).unwrap_or(0)
                    } else {
                        order.iter().position(|&c| c == target).unwrap_or(0)
                    };
                    order.retain(|&c| c != column);
                    order.insert(to.min(order.len()), column);
                    let names = self.explorer.column_names();
                    self.store.set_string("explorer/columns", &names);
                }
            }
        }
        if response.dragged() && !pinned {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        let button = Rect::from_min_max(egui::pos2(rect.right() - size::FUNNEL_BOX, rect.top()), rect.right_bottom()).shrink2(egui::vec2(0.0, 2.0));
        let hovered = response.hovered() && !response.dragged();
        let over = hovered && response.hover_pos().is_some_and(|q| q.x >= button.left());
        let open = self.explorer.popup.as_ref().is_some_and(|popup| popup.column == column);
        if response.is_pointer_button_down_on() && !over {
            ui.painter().rect_filled(rect, 0.0, p.selected);
        } else if hovered {
            // Heads stand on the frame; the Columns view's row names on the sheet.
            ui.painter().rect_filled(rect, 0.0, if vertical { p.hover } else { p.raised });
        }
        if over || open {
            ui.painter().rect_filled(button, egui::CornerRadius::same(size::CONTROL_RADIUS), p.selected);
            self.explorer.shaded = Some((column, button));
        }
        let font = FontId::proportional(typeface::BASE);
        let line = typeface::BASE_LINE;
        let sorted = (self.explorer.sort.0 == column).then_some(self.explorer.sort.1);
        // Over numbers the text ends where they do.
        let text_right = rect.right() - NUMBER_RIGHT;
        // Two lines stand in the middle of the head; one stands where the
        // second would, so the heads of a row share their last line.
        let n = lines.len() as f32;
        let top = if vertical { rect.center().y - line * n / 2.0 } else { rect.center().y + line * (1.0 - n) };
        let last = top + line * (n - 0.5);
        let mut widest: f32 = 0.0;
        let mut last_left = rect.left();
        for (k, text) in lines.iter().enumerate() {
            let y = top + line * (k as f32 + 0.5);
            let galley = ui.painter().layout_no_wrap(text.clone(), font.clone(), p.ink);
            widest = widest.max(galley.size().x);
            let x = if numeric { text_right - galley.size().x } else { rect.left() + size::CELL_PADDING };
            last_left = x;
            ui.painter().galley(egui::pos2(x, y - galley.size().y / 2.0), galley, p.ink);
        }
        if let Some(ascending) = sorted {
            // On the last line: after the name, or over numbers before it.
            let x = if numeric { last_left - size::CONTROL_GAP - size::SORT_TRIANGLE } else { rect.left() + size::CELL_PADDING + widest + size::CONTROL_GAP };
            let glyph = if ascending { Glyph::SortUp } else { Glyph::SortDown };
            glyph.paint(ui.painter(), egui::pos2(x + size::SORT_TRIANGLE / 2.0, last), size::GLYPH, p.ink);
        }
        if filtered || hovered || open {
            let glyph = if filtered { Glyph::FilterFilled } else { Glyph::Filter };
            glyph.paint(ui.painter(), button.center(), size::GLYPH, p.ink);
        }
        if !vertical {
            let divider = egui::Rangef::new(rect.center().y - size::HEAD_DIVIDER / 2.0, rect.center().y + size::HEAD_DIVIDER / 2.0);
            ui.painter().vline(rect.right() - 0.5, divider, egui::Stroke::new(1.0, p.rule));
        }
        if response.has_focus() {
            ui.painter().add(widgets::focus_border(p, rect, egui::CornerRadius::ZERO));
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, Key::ArrowDown)) {
                let anchor = if vertical { Rect::from_min_size(rect.right_top(), egui::Vec2::ZERO) } else { rect };
                self.open_column_popup(column, anchor);
            }
        }
        let response = if col.tooltip.is_empty() { response } else { response.on_hover_text(col.tooltip) };
        if response.clicked() {
            let x = response.interact_pointer_pos().map_or(0.0, |q| q.x);
            if x >= button.left() {
                // A click on the funnel of the open popup closed it with its
                // press; any other opens this column's.
                if self.explorer.closed_by_press.take() != Some(column) {
                    // In the Columns view the popup opens right of the row's name.
                    let anchor = if vertical { Rect::from_min_size(rect.right_top(), egui::Vec2::ZERO) } else { rect };
                    self.open_column_popup(column, anchor);
                }
            } else {
                let (c, asc) = self.explorer.sort;
                self.explorer.sort = (column, if c == column { !asc } else { true });
                self.filters_changed();
            }
        }
        response.context_menu(|ui| {
            if ui.button("Plot as x axis").clicked() {
                self.explorer.x_axis = XAxis::Column(column);
                self.filters_changed();
            }
            if ui.button("Plot as y axis").clicked() {
                self.explorer.y_column = column;
                self.filters_changed();
            }
            ui.separator();
            if ui.button("Filter this column...").clicked() {
                self.open_column_popup(column, rect);
            }
            if ui.button("Clear all filters").clicked() {
                self.clear_filters();
            }
            ui.separator();
            let tip = if column == RUN_COLUMN { "The Run column always shows" } else { "The Shown columns menu below shows it again" };
            if ui.add_enabled(column != RUN_COLUMN, egui::Button::new("Hide this column")).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                self.set_column_hidden(column, true);
                ui.close();
            }
            ui.menu_button("Shown columns", |ui| {
                let palette = self.palette.clone();
                for c in crate::runs::default_order() {
                    let mut shows = !self.explorer.hidden.contains(&c);
                    ui.add_enabled_ui(c != RUN_COLUMN, |ui| {
                        if widgets::checkbox(ui, &palette, &mut shows, COLUMNS[c].name).clicked() {
                            self.set_column_hidden(c, !shows);
                        }
                    });
                }
            });
            if ui.button("Reset column order").on_hover_text("Results first: Run, Airfoil, Max deviation, RMS deviation, ...").clicked() {
                self.reset_column_order();
                ui.close();
            }
        });
    }
}

/// The open column popup.
pub(crate) struct ColumnPopup {
    pub column: usize,
    excluded: BTreeSet<String>,
    condition: String,
    /// The head it drops down from (a point: right of a row name in the Columns view).
    anchor: Rect,
    /// The condition field has had the focus it gets on opening.
    focused: bool,
    /// The column's values with their counts, for the filters they were
    /// counted under.
    values: Option<(u64, crate::runs::Filters, Rc<Vec<Value>>)>,
}

/// A value of a column, with how many rows hold it.
pub(crate) struct Value {
    cell: Cell,
    pub(crate) text: String,
    pub(crate) count: usize,
    airfoil: Option<AirfoilKey>,
}

impl App {
    /// The values of a column among the rows the other filters let
    /// through, plus the excluded ones, each with how many of those rows
    /// hold it; blanks last, numbers first.
    pub(crate) fn column_values(&self, column: usize) -> Vec<Value> {
        let mut seen: BTreeMap<String, Value> = BTreeMap::new();
        let filters = &self.explorer.filters;
        let others = filters.matcher(Some(column));
        let excluded = filters.excluded.get(&column);
        // The rows' cells as the log has them (`RowCells`).
        let mut made = self.explorer.row_cells.borrow_mut();
        made.keep_for_point();
        let runs: Vec<(Cells, AirfoilKey)> = self.projects.runs().iter().map(|r| (self.run_row_cells(&mut made, r), r.airfoil)).collect();
        let searches: Vec<(Cells, AirfoilKey)> =
            self.projects.searches().iter().filter_map(|s| self.search_row_cells(&mut made, s).map(|c| (c, s.airfoil))).collect();
        drop(made);
        let mut offer = |cells: &[(Cell, String)], airfoil: AirfoilKey, passes: bool| {
            let (cell, text) = &cells[column];
            if passes || excluded.is_some_and(|e| e.contains(text)) {
                let value = seen.entry(text.clone()).or_insert_with(|| Value { cell: cell.clone(), text: text.clone(), count: 0, airfoil: Some(airfoil) });
                value.count += usize::from(passes);
            }
        };
        for (cells, airfoil) in runs.into_iter().chain(searches) {
            offer(&cells, airfoil, others.matches(&cells));
        }
        // An airfoil not fitted is a row of its name (not in the Chart),
        // which the Airfoil column filters (and nothing else does).
        if column == AIRFOIL_COLUMN && self.explorer.grouped() {
            let fitted: HashSet<AirfoilKey> = self.projects.runs().iter().map(|r| r.airfoil).collect();
            for a in self.projects.airfoils().iter().filter(|a| !fitted.contains(&a.key)) {
                let cells = airfoil_cells(0, a.outline.display_name(), None);
                offer(&cells, a.key, others.words_match(&cells));
            }
        }
        let mut values: Vec<Value> = seen.into_values().collect();
        let rank = |v: &Value| if v.text.is_empty() { 2 } else if v.cell.is_number() { 0 } else { 1 };
        values.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| crate::runs::compare(&(a.cell.clone(), a.text.clone()), &(b.cell.clone(), b.text.clone()))));
        values
    }

    pub fn open_column_popup(&mut self, column: usize, anchor: Rect) {
        let excluded = self.explorer.filters.excluded.get(&column).cloned().unwrap_or_default();
        self.explorer.popup = Some(ColumnPopup { column, excluded, condition: String::new(), anchor, focused: false, values: None });
    }

    /// Applies the popup's exclusions to the column filter. A filter a
    /// condition set stays while the condition rules nothing out yet: it
    /// applies to the runs to come.
    fn apply_popup(&mut self) {
        let Some(popup) = &self.explorer.popup else { return };
        let filters = &mut self.explorer.filters;
        let wanted = (!popup.excluded.is_empty() || filters.said.contains_key(&popup.column)).then(|| popup.excluded.clone());
        if filters.excluded.get(&popup.column) == wanted.as_ref() {
            return;
        }
        match wanted {
            Some(excluded) => filters.excluded.insert(popup.column, excluded),
            None => filters.excluded.remove(&popup.column),
        };
        self.filters_changed();
    }

    /// The column popup (Logbook section 7.4): 300 wide under its head. A
    /// header with the column's name, Sort up, Sort down and Clear filter;
    /// the condition, focused, with its syntax under it; Keep matching and
    /// Add matching; "All values" with its count; the values with theirs.
    pub(crate) fn column_popup(&mut self, ctx: &egui::Context) {
        let Some(popup) = &self.explorer.popup else { return };
        let p = self.palette.clone();
        let column = popup.column;
        let width = size::COLUMN_POPUP_WIDTH;
        let inner = width - 2.0 * size::INSET;
        let screen = ctx.content_rect();
        let anchor = popup.anchor;
        let x = if anchor.left() + width > screen.right() { anchor.right().min(screen.right()) - width } else { anchor.left() };
        let position = egui::pos2(x.max(screen.left()), anchor.bottom());
        // The values, counted anew only when the project or the filters change.
        let filters = self.explorer.filters.clone();
        let stamp = self.projects.stamp;
        let kept = popup.values.as_ref().filter(|(s, f, _)| *s == stamp && *f == filters).map(|(_, _, v)| v.clone());
        let fresh = kept.is_none();
        let values = kept.unwrap_or_else(|| Rc::new(self.column_values(column)));
        let condition = self.explorer.filters.said.get(&column).map(|c| parse_filter(c));
        if let Some(popup) = self.explorer.popup.as_mut() {
            popup.values = Some((stamp, filters, values.clone()));
            // A filter a condition set shows the values it rules out now
            // unchecked, those of runs added since it was set too.
            if let Some(terms) = condition.filter(|_| fresh) {
                let out = values.iter().filter(|v| !terms.iter().all(|t| term_matches(t, &v.cell, &v.text)));
                popup.excluded.extend(out.map(|v| v.text.clone()));
            }
        }
        let profiles = self.explorer.profiles && column == AIRFOIL_COLUMN;
        let outlines: Vec<Option<crate::profiles::Outline>> = values
            .iter()
            .map(|v| {
                let airfoil = v.airfoil.filter(|_| profiles)?;
                let a = crate::profiles::airfoil_of(self.projects.file.as_ref()?, airfoil)?;
                Some(self.explorer.outlines.of(a))
            })
            .collect();
        let mut close = false;
        let mut sort = None;
        let filtered = self.explorer.filters.excluded.contains_key(&column);
        let mut said: Option<Option<String>> = None;
        let area = egui::Area::new(egui::Id::unique("column_popup")).order(egui::Order::Foreground).fixed_pos(position).show(ctx, |ui| {
            let frame = egui::Frame::new()
                .fill(p.sheet)
                .stroke(egui::Stroke::new(1.0, p.rule))
                .corner_radius(egui::CornerRadius::same(size::MENU_RADIUS))
                // The theme's level-1 elevation.
                .shadow(ctx.global_style().visuals.popup_shadow)
                .inner_margin(egui::Margin::same(size::INSET as i8));
            frame.show(ui, |ui| {
                ui.set_width(inner);
                ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
                // The header: the name, Sort up, Sort down; Clear filter at
                // the right.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let name = RichText::new(COLUMNS[column].name).font(crate::fonts::bold_id(typeface::BASE)).color(p.ink);
                    ui.add(egui::Label::new(name).truncate());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let tip = "Clear this column's filter";
                        if widgets::named_icon_button(ui, &p, Glyph::ClearFilter, filtered || !self.explorer.popup.as_ref().unwrap().excluded.is_empty(), "Clear filter", tip).clicked() {
                            let popup = self.explorer.popup.as_mut().unwrap();
                            popup.excluded.clear();
                            said = Some(None);
                            close = true;
                        }
                        ui.add_space(size::LABEL_GAP);
                        if widgets::named_icon_button(ui, &p, Glyph::SortDown, true, "Sort descending", "Sort by this column, largest first").clicked() {
                            sort = Some(false);
                        }
                        if widgets::named_icon_button(ui, &p, Glyph::SortUp, true, "Sort ascending", "Sort by this column, smallest first").clicked() {
                            sort = Some(true);
                        }
                    });
                });
                let popup = self.explorer.popup.as_mut().unwrap();
                let tip = "Unchecks the values it does not match. Enter keeps the result,\nShift+Enter checks the values it matches instead.\nEvery word must match.\nText matches a part of a cell, for example varpro or tolerance.\nA number with a comparison compares the value:\n>1e-5, <=12, =5 or !=3. =free matches the whole cell.";
                let (edit, cleared) = widgets::clearable_field(ui, &p, "popup_condition", &mut popup.condition, inner, "Condition");
                let edit = edit.on_hover_text(tip);
                // Focused on opening: asked again until it has the keys (the
                // popup's first frame only sizes it, and drops a request).
                if !popup.focused {
                    if edit.has_focus() {
                        popup.focused = true;
                    } else {
                        edit.request_focus();
                    }
                }
                ui.add_space(-size::CONTROL_GAP + 1.0);
                ui.label(RichText::new("for example >1e-5, <=12, =5 or !=3").size(typeface::MICRO).color(p.pencil));
                let terms: Vec<Term> = parse_filter(&popup.condition);
                let matches = |v: &Value| terms.iter().all(|t| term_matches(t, &v.cell, &v.text));
                let ruled_out: BTreeSet<String> =
                    if terms.is_empty() { BTreeSet::new() } else { values.iter().filter(|v| !matches(v)).map(|v| v.text.clone()).collect() };
                // Keep matching: a filter the condition alone sets is said
                // by it in its token; anything else is said by its values.
                let keep = |popup: &mut ColumnPopup, add: bool, said: &mut Option<Option<String>>| {
                    if !terms.is_empty() {
                        let alone = popup.excluded.is_empty() && !add;
                        if add {
                            for v in values.iter().filter(|v| matches(v)) {
                                popup.excluded.remove(&v.text);
                            }
                        } else {
                            popup.excluded.extend(ruled_out.iter().cloned());
                        }
                        *said = Some(alone.then(|| popup.condition.trim().to_string()));
                        popup.condition.clear();
                    }
                };
                // The clear button keeps what the condition showed, then empties it.
                if cleared {
                    keep(popup, false, &mut said);
                    popup.condition.clear();
                }
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                // Enter elsewhere in the popup closes it.
                if ui.input(|i| i.key_pressed(Key::Enter)) && !edit.has_focus() && !edit.lost_focus() {
                    close = true;
                }
                if enter {
                    let shift = ui.input(|i| i.modifiers.shift);
                    keep(popup, shift, &mut said);
                }
                let half = (inner - size::CONTROL_GAP) / 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                    ui.add_enabled_ui(!terms.is_empty(), |ui| {
                        let keep_tip = "Uncheck the values the condition does not match (Enter)";
                        if widgets::push_button_sized(ui, &p, true, "Keep matching", half).on_hover_text(keep_tip).clicked() {
                            keep(popup, false, &mut said);
                        }
                        let add_tip = "Check the values the condition matches (Shift+Enter)";
                        if widgets::push_button_sized(ui, &p, true, "Add matching", half).on_hover_text(add_tip).clicked() {
                            keep(popup, true, &mut said);
                        }
                    });
                });
                let shown_excluded: BTreeSet<String> = popup.excluded.union(&ruled_out).cloned().collect();
                let all = shown_excluded.is_empty();
                let none = values.iter().all(|v| shown_excluded.contains(&v.text));
                let total: usize = values.iter().map(|v| v.count).sum();
                let count_at = |ui: &Ui, row: Rect, n: usize| {
                    ui.painter().text(egui::pos2(row.right() - size::CELL_PADDING, row.center().y), egui::Align2::RIGHT_CENTER, grouped(n), FontId::proportional(typeface::BASE), p.pencil);
                };
                let (row, _) = ui.allocate_exact_size(egui::vec2(inner, ROW), Sense::hover());
                let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(row.shrink2(egui::vec2(size::CONTROL_GAP + 2.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
                let mut every = all;
                if widgets::tristate_checkbox(&mut cell, &p, &mut every, !all && !none, "All values").clicked() {
                    keep(popup, false, &mut said);
                    if popup.excluded.is_empty() {
                        popup.excluded = values.iter().map(|v| v.text.clone()).collect();
                    } else {
                        popup.excluded.clear();
                    }
                    said = Some(None);
                }
                count_at(ui, row, total);
                // The values in a framed list, ten rows before it scrolls.
                let rows = values.len().clamp(1, size::POPUP_VALUES) as f32;
                let (list, _) = ui.allocate_exact_size(egui::vec2(inner, rows * ROW + 4.0), Sense::hover());
                let radius = egui::CornerRadius::same(size::CONTROL_RADIUS);
                ui.painter().rect(list, radius, p.field, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
                let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink(2.0)));
                crate::theme::scroll_handles(&mut inside, &p);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(&mut inside, ROW, values.len(), |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for k in range {
                        let v = &values[k];
                        let mut checked = !shown_excluded.contains(&v.text);
                        let text = if v.text.is_empty() { "Not used" } else { v.text.as_str() };
                        let color = if ruled_out.contains(&v.text) { p.pencil } else { p.ink };
                        let (row, hover) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), Sense::hover());
                        if hover.hovered() {
                            ui.painter().rect_filled(row, 0.0, p.raised);
                        }
                        let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(row.shrink2(egui::vec2(size::CONTROL_GAP, 0.0))).layout(Layout::left_to_right(Align::Center)));
                        if widgets::checkbox(&mut cell, &p, &mut checked, RichText::new(text).color(color)).clicked() {
                            keep(popup, false, &mut said);
                            if checked {
                                popup.excluded.remove(&v.text);
                            } else {
                                popup.excluded.insert(v.text.clone());
                            }
                            said = Some(None);
                        }
                        let count = grouped(v.count);
                        count_at(ui, row, v.count);
                        if let Some(outline) = &outlines[k] {
                            let w = crate::fonts::layout_width(ui, &count, &FontId::proportional(typeface::BASE));
                            let [pw, ph] = size::PROFILE;
                            let at = Rect::from_min_size(egui::pos2(row.right() - size::CELL_PADDING - w - size::LABEL_GAP - pw, row.center().y - ph / 2.0), egui::vec2(pw, ph));
                            crate::profiles::paint(ui.painter(), at, outline, p.pencil);
                        }
                    }
                });
            });
        });
        let mut said_changed = false;
        if let Some(said) = said {
            let before = self.explorer.filters.said.get(&column).cloned();
            match said {
                Some(condition) => self.explorer.filters.said.insert(column, condition),
                None => self.explorer.filters.said.remove(&column),
            };
            said_changed = self.explorer.filters.said.get(&column) != before.as_ref();
        }
        if let Some(ascending) = sort {
            self.explorer.sort = (column, ascending);
            close = true;
        }
        self.apply_popup();
        if sort.is_some() || said_changed {
            self.filters_changed();
        }
        let rect = area.response.rect;
        let clicked_outside = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !rect.contains(q)));
        let escape = ctx.input(|i| i.key_pressed(Key::Escape));
        if close || escape || clicked_outside {
            if let Some(popup) = self.explorer.popup.as_mut() {
                popup.condition.clear();
                if clicked_outside {
                    self.explorer.closed_by_press = Some(popup.column);
                }
            }
            self.apply_popup();
            if !self.explorer.filters.excluded.contains_key(&column) {
                self.explorer.filters.said.remove(&column);
            }
            self.explorer.popup = None;
        }
    }
}
