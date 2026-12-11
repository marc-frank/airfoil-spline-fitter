//! The run explorer's filter syntax, sort order, lamps and chart groups.
//! The columns themselves, and the cells of a run, are the application
//! core's ([`spline_airfoil_designer::runs_table`]), which the Parquet export and the
//! Python module share.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use spline_airfoil_designer::formatting::{decimal_point, number};
use spline_airfoil_designer::models::ToleranceMetric;
use spline_airfoil_designer::project::{Run, Search};
pub use spline_airfoil_designer::runs_table::{
    column_named, default_order, row, Cell, Of, AIRFOIL_COLUMN, COLUMNS, CONTROL_POINTS_COLUMN, MAX_DEVIATION_COLUMN,
    RMS_DEVIATION_COLUMN, RUN_COLUMN,
};

use crate::theme::Glyph;

/// The groups of the runs chart's axis lists, each column in one.
pub const GROUPS: [(&str, &[&str]); 6] = [
    ("Results", &["Max deviation", "RMS deviation", "Worst point", "Converged", "Iterations", "Evaluations", "Time"]),
    ("Fairness", &["Curvature extrema", "Inflections", "Max curvature", "Roughness"]),
    ("Junctions", &["Junction gap", "Junction angle", "Junction Δκ", "Junction Δ dκ/ds", "Junction caution"]),
    ("Curve", &["Degree", "Control points", "Sections", "Continuity", "Type", "Per junction", "G0 at corners"]),
    ("Method", &["Optimizer", "Goal", "Tolerance", "Target", "Knots", "Knot spacing", "Parameterization", "Smoothing", "Optimize junctions"]),
    ("Identity", &["Run", "Airfoil", "Date"]),
];

/// The columns that say how a run was made (its airfoil and settings): runs
/// that differ only in the one plotted along x are a series, as a sweep's.
pub fn setting_columns() -> Vec<usize> {
    let group = |name: &str| GROUPS.iter().find(|(n, _)| *n == name).map_or(&[][..], |(_, columns)| columns);
    let names = group("Curve").iter().chain(group("Method")).chain(&["Airfoil"]);
    names.filter_map(|n| column_named(n)).collect()
}

/// Why a row of the log needs attention: its lamp in the gutter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attention {
    /// Its tolerance missed, or a search that did not reach it.
    Missed,
    NotConverged,
    Failed,
    Cancelled,
}

impl Attention {
    pub fn glyph(self) -> Glyph {
        match self {
            Attention::Missed => Glyph::LampMissed,
            Attention::NotConverged => Glyph::LampNotConverged,
            Attention::Failed => Glyph::Cross,
            Attention::Cancelled => Glyph::LampCancelled,
        }
    }

    /// Drawn in alert (a cancelled run is the user's own doing: pencil).
    pub fn alert(self) -> bool {
        self != Attention::Cancelled
    }
}

/// Whether a fit keeps within the tolerance `t` of what it limits.
pub fn tolerance_met(report: &spline_airfoil_designer::analysis::Report, t: f64, metric: ToleranceMetric) -> bool {
    let value = match metric {
        ToleranceMetric::MaxDeviation => report.max_deviation,
        ToleranceMetric::RmsDeviation => report.rms_deviation,
    };
    value <= t * (1.0 + 1e-9)
}

/// What a run's lamp says, as the report's verdict judges the run: failed
/// (no finite deviation), cancelled, its own tolerance missed, or not
/// converged. A fit of a search is one step of it: its search's row says
/// whether the search reached the tolerance, so the fit is not judged by it.
pub fn run_attention(run: &Run) -> Option<Attention> {
    let r = &run.result;
    let failed = match &r.report {
        Some(report) => !report.max_deviation.is_finite(),
        None => !r.final_error.is_finite(),
    };
    if failed {
        return Some(Attention::Failed);
    }
    if r.cancelled {
        return Some(Attention::Cancelled);
    }
    let o = &run.optimization_config;
    if let (None, Some(t), Some(report)) = (run.search, o.tolerance, &r.report) {
        if t > 0.0 && !tolerance_met(report, t, o.tolerance_metric) {
            return Some(Attention::Missed);
        }
    }
    (!r.converged).then_some(Attention::NotConverged)
}

/// What a search's lamp says: cancelled, or the tolerance not reached.
pub fn search_attention(search: &Search) -> Option<Attention> {
    let outcome = &search.outcome;
    if outcome.cancelled {
        Some(Attention::Cancelled)
    } else if !outcome.met {
        Some(Attention::Missed)
    } else {
        None
    }
}

/// What the runs plot has along its x axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XAxis {
    /// The runs one after the other, in the order of their y values.
    Sorted,
    /// A column of the table.
    Column(usize),
}

/// The name of [`XAxis::Sorted`], in the plot's list and the settings file.
pub const SORTED: &str = "Sorted";

impl XAxis {
    pub fn name(self) -> &'static str {
        match self {
            XAxis::Sorted => SORTED,
            XAxis::Column(c) => COLUMNS[c].name,
        }
    }

    pub fn named(name: &str) -> Option<XAxis> {
        if name == SORTED {
            return Some(XAxis::Sorted);
        }
        COLUMNS.iter().position(|c| c.name == name).map(XAxis::Column)
    }
}


/// Sort order of cells: empty cells last (in both directions, so the caller
/// sorts empty cells apart), numbers by value, keyed texts by their key
/// (one without, last), control points by their total over the sections
/// (then by the most of any), others by case-folded text.
pub fn compare(a: &(Cell, String), b: &(Cell, String)) -> Ordering {
    // As the case-folded texts compare; texts of ASCII alone (most) are
    // not written anew for it.
    let text = || {
        if a.1.is_ascii() && b.1.is_ascii() {
            a.1.bytes().map(|c| c.to_ascii_lowercase()).cmp(b.1.bytes().map(|c| c.to_ascii_lowercase()))
        } else {
            a.1.to_lowercase().cmp(&b.1.to_lowercase())
        }
    };
    match (&a.0, &b.0) {
        (Cell::Keyed(x, _), Cell::Keyed(y, _)) => x.total_cmp(y).then_with(text),
        (Cell::Counts(x), Cell::Counts(y)) => {
            let total = |c: &[usize]| c.iter().sum::<usize>();
            total(x).cmp(&total(y)).then_with(|| a.0.number().unwrap_or(0.0).total_cmp(&b.0.number().unwrap_or(0.0))).then_with(text)
        }
        _ => match (a.0.number(), b.0.number()) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            _ => text(),
        },
    }
}

/// A comparison operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Le,
    Ge,
    Ne,
    Lt,
    Gt,
    Eq,
}

/// One word of a filter.
#[derive(Debug, Clone, PartialEq)]
pub enum Term {
    /// A part of a cell text (case-folded).
    Substring(String),
    /// A whole cell text, equal (`=`) or not (`!=`).
    Whole { equal: bool, text: String },
    /// A comparison with a number.
    Numeric { op: Op, value: f64 },
}

const OPERATORS: [(&str, Op); 6] = [("<=", Op::Le), (">=", Op::Ge), ("!=", Op::Ne), ("<", Op::Lt), (">", Op::Gt), ("=", Op::Eq)];

/// The words of a filter text: whitespace after an operator belongs to
/// its operand.
fn words(text: &str) -> Vec<String> {
    let mut joined = String::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        if let Some((token, _)) = OPERATORS.iter().find(|(t, _)| rest.starts_with(t)) {
            joined.push_str(token);
            rest = rest[token.len()..].trim_start();
        } else {
            let c = rest.chars().next().unwrap();
            joined.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    joined.split_whitespace().map(String::from).collect()
}

/// The term of one word.
fn term_of(word: &str) -> Term {
    for (token, op) in OPERATORS {
        if let Some(operand) = word.strip_prefix(token).filter(|o| !o.is_empty()) {
            let parsed = operand.replace(decimal_point(), ".").parse::<f64>();
            if let Ok(value) = parsed {
                return Term::Numeric { op, value };
            }
            if matches!(op, Op::Eq | Op::Ne) {
                return Term::Whole { equal: op == Op::Eq, text: operand.to_lowercase() };
            }
            break;
        }
    }
    Term::Substring(word.to_lowercase())
}

/// Parses a filter text into terms.
pub fn parse_filter(text: &str) -> Vec<Term> {
    words(text).iter().map(|w| term_of(w)).collect()
}

/// The comparisons of a filter text (its bare comparisons, which compare
/// the RMS deviation), and the rest of the text.
pub fn split_comparisons(text: &str) -> (Vec<Term>, String) {
    let (numeric, rest): (Vec<String>, Vec<String>) = words(text).into_iter().partition(|w| matches!(term_of(w), Term::Numeric { .. }));
    (numeric.iter().map(|w| term_of(w)).collect(), rest.join(" "))
}

/// A comparison as the filter's grammar writes it: ">1e-05". Its number
/// has as few digits as say it exactly (three at least), so the text,
/// read again, compares with the same number.
pub fn comparison_text(term: &Term) -> String {
    match term {
        Term::Numeric { op, value } => {
            let token = OPERATORS.iter().find(|(_, o)| o == op).map_or("", |(t, _)| *t);
            let exact = (3..=17).find(|digits| spline_airfoil_designer::formatting::format_spec(*value, &format!(".{digits}g")).parse::<f64>().ok() == Some(*value));
            format!("{token}{}", number(*value, &format!(".{}g", exact.unwrap_or(17))))
        }
        Term::Whole { equal, text } => format!("{}{text}", if *equal { "=" } else { "!=" }),
        Term::Substring(text) => text.clone(),
    }
}

/// A comparison as its token reads it: "> 1e-05"; a word as it is.
pub fn comparison_words(term: &Term) -> String {
    let text = comparison_text(term);
    let at = text.find(|c: char| !"<>=!".contains(c)).unwrap_or(text.len());
    if at == 0 {
        return text;
    }
    format!("{} {}", &text[..at], &text[at..])
}

/// Whether a term matches a cell.
pub fn term_matches(term: &Term, cell: &Cell, text: &str) -> bool {
    match term {
        Term::Substring(s) => folded_contains(text, s),
        Term::Whole { equal, text: t } => folded_equals(text, t) == *equal,
        Term::Numeric { op, value } => cell.number().is_some_and(|v| match op {
            Op::Le => v <= *value,
            Op::Ge => v >= *value,
            Op::Ne => v != *value,
            Op::Lt => v < *value,
            Op::Gt => v > *value,
            Op::Eq => v == *value,
        }),
    }
}

/// Whether `text` case-folded contains `folded` (folded already): a text
/// of ASCII alone (most cells) compared as it is, written anew for no
/// cell of the thousands a filter goes through.
fn folded_contains(text: &str, folded: &str) -> bool {
    if !text.is_ascii() {
        return text.to_lowercase().contains(folded);
    }
    let (text, word) = (text.as_bytes(), folded.as_bytes());
    word.is_empty() || text.windows(word.len()).any(|w| w.eq_ignore_ascii_case(word))
}

/// Whether `text` case-folded is `folded` (folded already).
fn folded_equals(text: &str, folded: &str) -> bool {
    if !text.is_ascii() {
        return text.to_lowercase() == folded;
    }
    text.eq_ignore_ascii_case(folded)
}

/// The explorer's filters: global terms and excluded cell texts per column.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filters {
    pub text: String,
    /// Bare comparisons taken out of the text into tokens of their own
    /// ("RMS deviation > 1e-05"): they compare the RMS deviation.
    pub comparisons: Vec<Term>,
    /// Per filtered column, the values it leaves out. Where a condition set
    /// the filter (`said`) they are those the condition ruled out when it
    /// was set, for the column's popup to show unchecked: the condition is
    /// the filter.
    pub excluded: BTreeMap<usize, BTreeSet<String>>,
    /// The condition that set a column's filter, while the filter is what
    /// it set: the filter is the condition, applied to every row (those
    /// added later too), and its token says it ("Max deviation > 2e-06").
    pub said: BTreeMap<usize, String>,
    pub invert: bool,
}

/// The filters made ready to match many rows: their texts parsed once.
pub struct Matcher<'a> {
    filters: &'a Filters,
    terms: Vec<Term>,
    /// The column filters that apply: by condition, or by values left out.
    columns: Vec<(usize, Result<Vec<Term>, &'a BTreeSet<String>>)>,
    set: bool,
}

impl Matcher<'_> {
    /// Whether a row matches the global terms and every column filter that
    /// applies.
    pub fn matches(&self, cells: &[(Cell, String)]) -> bool {
        self.terms.iter().chain(&self.filters.comparisons).all(|term| global_matches(term, cells))
            && self.columns.iter().all(|(c, filter)| column_matches(*c, filter, cells))
    }

    /// Whether a row is shown: it matches, or with the filter inverted it
    /// does not.
    pub fn shows(&self, cells: &[(Cell, String)]) -> bool {
        !self.set || self.matches(cells) != self.filters.invert
    }

    /// Whether a row that has nothing but a name shows (an airfoil not
    /// fitted, a row of its own): the words of the filter text and the
    /// filter of column `name` decide, inverted as the rest; the
    /// comparisons and the other columns' filters are of values it has
    /// none of, and leave it shown.
    pub fn shows_name(&self, cells: &[(Cell, String)], name: usize) -> bool {
        let words = !self.terms.is_empty();
        let column = self.columns.iter().find(|(c, _)| *c == name);
        if !words && column.is_none() {
            return true;
        }
        let matches = self.words_match(cells) && column.is_none_or(|(c, filter)| column_matches(*c, filter, cells));
        matches != self.filters.invert
    }

    /// Whether a row passes the words of the filter text alone.
    pub fn words_match(&self, cells: &[(Cell, String)]) -> bool {
        self.terms.iter().all(|term| global_matches(term, cells))
    }
}

/// Whether a term of the filter text holds for a row: a comparison of its
/// RMS deviation, a word in any cell, `!=text` in none.
fn global_matches(term: &Term, cells: &[(Cell, String)]) -> bool {
    match term {
        Term::Numeric { .. } => term_matches(term, &cells[RMS_DEVIATION_COLUMN].0, &cells[RMS_DEVIATION_COLUMN].1),
        // `!=text`: no cell equals the text, the exact opposite of `=text`.
        Term::Whole { equal: false, .. } => cells.iter().all(|(c, t)| term_matches(term, c, t)),
        _ => cells.iter().any(|(c, t)| term_matches(term, c, t)),
    }
}

/// Whether column `c`'s filter (a condition, or the values it leaves out)
/// passes a row.
fn column_matches(c: usize, filter: &Result<Vec<Term>, &BTreeSet<String>>, cells: &[(Cell, String)]) -> bool {
    match filter {
        Ok(terms) => terms.iter().all(|t| term_matches(t, &cells[c].0, &cells[c].1)),
        Err(excluded) => !excluded.contains(&cells[c].1),
    }
}

impl Filters {
    pub fn is_set(&self) -> bool {
        !parse_filter(&self.text).is_empty() || !self.excluded.is_empty() || !self.comparisons.is_empty()
    }

    /// Clears every filter, the inverting too.
    pub fn clear(&mut self) {
        *self = Filters::default();
    }

    /// The filters ready to match rows, leaving out the filter of column
    /// `skip`.
    pub fn matcher(&self, skip: Option<usize>) -> Matcher<'_> {
        let columns = self
            .excluded
            .iter()
            .filter(|(c, _)| Some(**c) != skip)
            .map(|(c, excluded)| (*c, self.said.get(c).map(|condition| parse_filter(condition)).ok_or(excluded)))
            .collect();
        Matcher { filters: self, terms: parse_filter(&self.text), columns, set: self.is_set() }
    }

    /// Whether a row matches the global terms and every column filter,
    /// leaving out the filter of column `skip`.
    #[cfg(test)]
    pub fn matches_except(&self, cells: &[(Cell, String)], skip: Option<usize>) -> bool {
        self.matcher(skip).matches(cells)
    }

    /// Whether a row is shown.
    #[cfg(test)]
    pub fn shows(&self, cells: &[(Cell, String)]) -> bool {
        self.matcher(None).shows(cells)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spline_airfoil_designer::runs_table::DEFAULT_ORDER;

    #[test]
    fn parses_filters() {
        assert_eq!(
            parse_filter(" >= 1e-5 varpro =free !=x"),
            vec![
                Term::Numeric { op: Op::Ge, value: 1e-5 },
                Term::Substring("varpro".into()),
                Term::Whole { equal: true, text: "free".into() },
                Term::Whole { equal: false, text: "x".into() },
            ]
        );
        assert_eq!(parse_filter("<inf"), vec![Term::Numeric { op: Op::Lt, value: f64::INFINITY }]);
        assert!(term_matches(&Term::Substring("pro".into()), &Cell::Empty, "VarPro LM"));
        assert!(!term_matches(&Term::Numeric { op: Op::Gt, value: 1.0 }, &Cell::Bool(true), "yes"));
    }

    /// The measures of a curve are written with a fixed number of digits,
    /// so a right-aligned column lines its digits up whatever the value:
    /// every number of one column as long as the others.
    #[test]
    fn measures_line_their_digits_up() {
        for name in ["Max deviation", "RMS deviation", "Max curvature", "Roughness", "Junction gap", "Junction Δκ"] {
            let column = COLUMNS.iter().find(|c| c.name == name).unwrap_or_else(|| panic!("{name}"));
            let lengths: Vec<usize> = [66.91, 65.1, 64.8, 263_400.0, 238_000.0, 3.93e-5, 1.0].iter().map(|v| column.text(&Cell::Float(*v)).chars().count()).collect();
            assert!(lengths.iter().all(|l| *l == lengths[0]), "{name}: {lengths:?}");
        }
    }

    /// Specification 21, item 21.
    #[test]
    fn whole_cell_terms_are_opposites() {
        let rows: Vec<Vec<(Cell, String)>> = ["Uniform", "Free", ""]
            .iter()
            .map(|k| vec![(Cell::Text(k.to_string()), k.to_string()), (Cell::Text("VarPro LM".into()), "VarPro LM".into())])
            .collect();
        let shown = |text: &str| {
            let f = Filters { text: text.into(), ..Filters::default() };
            rows.iter().map(|r| f.matches_except(r, None)).collect::<Vec<_>>()
        };
        assert_eq!(shown("=free"), vec![false, true, false]);
        assert_eq!(shown("!=free"), vec![true, false, true]);
    }

    /// Dates sort by the instant, not by the clock time they show: ten past
    /// two in winter time comes after half past two in summer time, the
    /// night the clocks go back. Searches sort by number.
    #[test]
    fn keyed_cells_sort_by_their_key() {
        let date = COLUMNS.iter().find(|c| c.name == "Date").unwrap();
        let result = spline_airfoil_designer::models::FitResult {
            section_control_points: vec![],
            degree: 3,
            final_error: 0.0,
            num_iterations: 0,
            num_evaluations: 0,
            elapsed_seconds: 0.0,
            converged: true,
            cancelled: false,
            section_knots: vec![],
            report: None,
            rms_error: 0.0,
            message: String::new(),
        };
        let mut run = spline_airfoil_designer::project::Run {
            number: 1,
            airfoil: spline_airfoil_designer::project::AirfoilKey(1),
            timestamp: String::new(),
            spline_config: Default::default(),
            optimization_config: Default::default(),
            cut: None,
            result,
            loss_history: vec![],
            search: None,
            transform: None,
        };
        let mut at = |timestamp: &str| {
            run.timestamp = timestamp.into();
            let cell = date.cell(&run, Of::default());
            let text = date.text(&cell);
            (cell, text)
        };
        let summer = at("2026-10-25T02:30:00.000000+02:00");
        let winter = at("2026-10-25T02:10:00.000000+01:00");
        assert_eq!((summer.1.as_str(), winter.1.as_str()), ("2026-10-25 02:30", "2026-10-25 02:10"));
        assert_eq!(compare(&summer, &winter), Ordering::Less);
        // A text that is no date goes after the dates.
        assert_eq!(compare(&at("unknown"), &summer), Ordering::Greater);
        let search = |n: u32| (Cell::Keyed(n.into(), format!("Search {n}")), format!("Search {n}"));
        assert_eq!(compare(&search(2), &search(10)), Ordering::Less);
        // Beside a run's number, as text: runs first.
        assert_eq!(compare(&(Cell::Int(12), "12".into()), &search(2)), Ordering::Less);
    }

    /// The default order holds every column once, results first; the
    /// chart's groups hold every column once.
    #[test]
    fn every_column_has_its_place() {
        let mut order = default_order();
        assert_eq!(&DEFAULT_ORDER[..4], ["Run", "Airfoil", "Max deviation", "RMS deviation"]);
        order.sort();
        assert_eq!(order, (0..COLUMNS.len()).collect::<Vec<_>>());
        let mut grouped: Vec<usize> = GROUPS.iter().flat_map(|(_, names)| names.iter().map(|n| column_named(n).unwrap())).collect();
        grouped.sort();
        assert_eq!(grouped, (0..COLUMNS.len()).collect::<Vec<_>>());
    }

    /// A bare comparison leaves the text for a token of its own.
    #[test]
    fn comparisons_leave_the_text() {
        let (terms, rest) = split_comparisons("varpro > 1e-5 =free <=3");
        assert_eq!(terms, vec![Term::Numeric { op: Op::Gt, value: 1e-5 }, Term::Numeric { op: Op::Le, value: 3.0 }]);
        assert_eq!(rest, "varpro =free");
        assert_eq!(comparison_words(&terms[0]), "> 1e-05");
        assert_eq!(parse_filter(&comparison_text(&terms[1])), vec![terms[1].clone()]);
        let rows = vec![(Cell::Float(2e-5), "2.000e-05".to_string()); COLUMNS.len()];
        let mut f = Filters { comparisons: vec![Term::Numeric { op: Op::Lt, value: 1e-5 }], ..Filters::default() };
        assert!(f.is_set() && !f.shows(&rows));
        f.invert = true;
        assert!(f.shows(&rows));
    }

    /// A token's comparison reads back as the number it compares with, not
    /// a rounding of it; a word reads with no space before it.
    #[test]
    fn a_comparison_reads_back_exactly() {
        for value in [1e-5, 1.2345e-5, 0.1 + 0.2, 3.0, 2.5e-12] {
            let term = Term::Numeric { op: Op::Gt, value };
            assert_eq!(parse_filter(&comparison_text(&term)), vec![term.clone()], "{value}");
        }
        assert_eq!(comparison_text(&Term::Numeric { op: Op::Gt, value: 1e-5 }), ">1e-05");
        assert_eq!(comparison_words(&Term::Numeric { op: Op::Gt, value: 1.2345e-5 }), "> 1.2345e-05");
        assert_eq!(comparison_words(&Term::Substring("varpro".into())), "varpro");
        assert_eq!(comparison_words(&Term::Whole { equal: false, text: "free".into() }), "!= free");
    }

    /// A column filter a condition set is that condition: a row it rules
    /// out stays out though its value was not among those left out when it
    /// was set (a run added later, or one another filter hid then).
    #[test]
    fn a_condition_filters_every_row() {
        let column = column_named("Max deviation").unwrap();
        let row = |deviation: f64| {
            let mut cells = vec![(Cell::Text(String::new()), String::new()); COLUMNS.len()];
            cells[column] = (Cell::Float(deviation), format!("{deviation:e}"));
            cells
        };
        let mut f = Filters::default();
        f.excluded.insert(column, [format!("{:e}", 3e-5)].into());
        f.said.insert(column, "<1e-5".into());
        assert!(f.shows(&row(4e-6)));
        assert!(!f.shows(&row(3e-5)));
        assert!(!f.shows(&row(7e-5)), "a value not left out when it was set");
        assert!(f.matches_except(&row(7e-5), Some(column)), "the column's own filter left out");
        // Values left out by hand: only those.
        f.said.clear();
        assert!(f.shows(&row(7e-5)) && !f.shows(&row(3e-5)));
    }

    /// The Control points column: sections alike read as their count,
    /// sections that differ (a section at a corner takes what its points
    /// determine) as each section's. It sorts by the total of the sections,
    /// and a condition and the runs plot take the most of any section.
    #[test]
    fn control_points_read_per_section_and_sort_by_their_total() {
        let column = &COLUMNS[CONTROL_POINTS_COLUMN];
        let cell = |counts: &[usize]| {
            let result = spline_airfoil_designer::models::FitResult {
                section_control_points: counts.iter().map(|&n| vec![spline_airfoil_designer::Vec2::zeros(); n]).collect(),
                degree: 3,
                final_error: 0.0,
                num_iterations: 0,
                num_evaluations: 0,
                elapsed_seconds: 0.0,
                converged: true,
                cancelled: false,
                section_knots: vec![],
                report: None,
                rms_error: 0.0,
                message: String::new(),
            };
            let run = spline_airfoil_designer::project::Run {
                number: 1,
                airfoil: spline_airfoil_designer::project::AirfoilKey(1),
                timestamp: String::new(),
                spline_config: Default::default(),
                optimization_config: Default::default(),
                cut: None,
                result,
                loss_history: vec![],
                search: None,
                transform: None,
            };
            let cell = column.cell(&run, Of::default());
            let text = column.text(&cell);
            (cell, text)
        };
        let [one, alike, corner, more, three] = [cell(&[30]), cell(&[12, 12]), cell(&[13, 12]), cell(&[13, 13]), cell(&[9, 8, 6])];
        let texts: Vec<&str> = [&one, &alike, &corner, &more, &three].iter().map(|c| c.1.as_str()).collect();
        assert_eq!(texts, ["30", "12", "13, 12", "13", "9, 8, 6"]);
        // By the total: 23, 24, 25, 26, 30.
        let mut sorted = [one.clone(), more.clone(), three.clone(), corner.clone(), alike.clone()];
        sorted.sort_by(compare);
        assert_eq!(sorted.iter().map(|c| c.1.as_str()).collect::<Vec<_>>(), ["9, 8, 6", "12", "13, 12", "13", "30"]);
        // As a number, the most of any section.
        assert_eq!([&alike, &corner, &three].map(|c| c.0.number()), [Some(12.0), Some(13.0), Some(9.0)]);
        let holds = |condition: &str, c: &(Cell, String)| parse_filter(condition).iter().all(|t| term_matches(t, &c.0, &c.1));
        assert!(holds("<=12", &alike) && !holds("<=12", &corner) && holds(">12", &corner) && holds("=13", &corner));
        // A word finds the text, a section's count too.
        assert!(holds("13, 12", &corner) && holds("12", &corner));
    }
}
