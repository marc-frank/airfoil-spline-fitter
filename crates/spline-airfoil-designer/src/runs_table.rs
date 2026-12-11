//! The table of runs: the run explorer's columns (one a setting or a
//! measure of a run), the cell of each run in each, and the text the log
//! writes it with. The window's log (`spline-airfoil-designer-gui`), the Parquet
//! export ([`crate::runs_parquet`]) and the Python module all take their
//! columns from here.

use crate::analysis::{largest, FairnessReport, JunctionReport, Report};
use crate::bspline_varpro::KnotPlacement;
use crate::formatting::{format_duration, number};
use crate::geometry::Side;
use crate::models::OptimizerType;
use crate::project::Run;
use crate::Vec2;

/// A cell value.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// A setting the run did not use: an en dash, "Not used".
    Empty,
    /// Nothing to say: an airfoil's row (the log's folder) sums its runs
    /// up in a few columns and leaves the others blank, and a run's measure
    /// not measured yet (an older project's, while it is measured,
    /// crate::measuring) is blank.
    Blank,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    /// Text that sorts by a number of its own, which its text does not
    /// order: a date by its instant, a search by its number. Text all the
    /// same to filters and plots.
    Keyed(f64, String),
    /// Control points per section: written as the count where every
    /// section has it ("25"), else each section's ("13, 12"); sorted by
    /// their total; as a number (a condition, the runs plot) the most of
    /// any section, the count they were set to.
    Counts(Vec<usize>),
}

impl Cell {
    /// The value as a number (bools are not numbers).
    pub fn number(&self) -> Option<f64> {
        match self {
            Cell::Int(i) => Some(*i as f64),
            Cell::Float(f) => Some(*f),
            Cell::Counts(c) => c.iter().max().map(|&most| most as f64),
            _ => None,
        }
    }

    pub fn is_number(&self) -> bool {
        self.number().is_some()
    }

    /// Whether it holds nothing: not used, or blank. Such cells sort last.
    pub fn is_none(&self) -> bool {
        matches!(self, Cell::Empty | Cell::Blank)
    }
}

/// How a column formats its numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Plain,
    Spec(&'static str),
    Duration,
}

/// What a run's cells take of its airfoil.
#[derive(Debug, Clone, Copy, Default)]
pub struct Of<'a> {
    /// Its name as the window shows it.
    pub name: &'a str,
    /// Its points (none where the project does not hold it).
    pub points: &'a [Vec2],
}

impl<'a> Of<'a> {
    /// What a run's cells take of `airfoil` (nothing where there is none).
    pub fn airfoil(airfoil: Option<&'a crate::project::ProjectAirfoil>) -> Self {
        airfoil.map_or_else(Default::default, |a| Of { name: a.outline.display_name(), points: &a.outline.coordinates })
    }
}

/// What a column's cells hold, as a typed table stores them
/// ([`crate::runs_parquet`]): the log writes them all as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The run's number ([`Cell::Int`]), an unsigned 32-bit integer.
    Number,
    /// A count ([`Cell::Int`]).
    Integer,
    /// A setting or a measure ([`Cell::Float`]), as the run keeps it.
    Real,
    Text,
    /// [`Cell::Bool`].
    YesNo,
    /// The control points of each section ([`Cell::Counts`]).
    Counts,
    /// The run's date ([`Cell::Keyed`] by its instant): the instant.
    Instant,
    /// The worst point ([`Cell::Keyed`] by its x/c): its x/c along the
    /// chord and its side ([`worst_point`]).
    Place,
}

/// A column of the run table.
pub struct Column {
    pub name: &'static str,
    pub tooltip: &'static str,
    /// Plotted on a log axis.
    pub log: bool,
    format: Format,
    /// What its cells hold, as a typed table (Parquet) stores them.
    pub kind: Kind,
    /// Of a run and its airfoil.
    value: fn(&Run, Of) -> Cell,
    /// The value only applies when this holds.
    applies: fn(&Run) -> bool,
}

fn varpro(r: &Run) -> bool {
    r.optimization_config.optimizer == OptimizerType::VarPro
}

fn always(_: &Run) -> bool {
    true
}

fn junctions(r: &Run) -> bool {
    r.spline_config.num_sections > 1
}

fn opt_float(v: Option<f64>) -> Cell {
    v.map_or(Cell::Empty, Cell::Float)
}

/// A measure of the report, blank where the run has none measured yet.
fn measured<T>(r: &Run, of: impl Fn(&Report) -> Option<T>, cell: impl Fn(T) -> Cell) -> Cell {
    r.result.report.as_ref().and_then(of).map_or(Cell::Blank, cell)
}

/// The curvature measures, blank where not measured yet.
fn fairness<T>(r: &Run, of: impl Fn(&FairnessReport) -> Option<T>, cell: impl Fn(T) -> Cell) -> Cell {
    measured(r, |report| report.fairness.as_ref().and_then(&of), cell)
}

/// The largest measure of a run's junctions (any that is a number).
fn largest_at_junctions(r: &Run, of: fn(&JunctionReport) -> f64) -> Cell {
    fairness(r, |f| Some(largest(f.junctions.iter().map(of))), |v| v.map_or(Cell::Empty, Cell::Float))
}

/// Of a fit of degree 2 or more: it has curvature measures.
fn curved(r: &Run) -> bool {
    r.result.degree >= 2
}

/// Of a curve of more than one section: it has junctions.
fn joined(r: &Run) -> bool {
    curved(r) && r.result.section_control_points.len() > 1
}

/// Where a run's worst point is: its x/c along the chord of `of`'s
/// points, and its side as the report says it: beside the nose of the
/// run's own cut, by the outline's orientation
/// ([`crate::geometry::side_on_cut`]). None where the run has no worst
/// point measured, or `of` lacks it.
pub fn worst_point(r: &Run, of: Of) -> Option<(f64, Side)> {
    let i = r.result.report.as_ref()?.worst_point.filter(|&i| i < of.points.len())?;
    let x = crate::geometry::ChordFrame::of(of.points).along(of.points[i]);
    let place = crate::geometry::Place::Point(i);
    Some((x, crate::geometry::side_on_cut(of.points, r.cut.as_ref(), r.spline_config.num_sections, &place)))
}

/// The worst point's place as the log writes it ("0.570, lower"), "nose"
/// at the leading edge; sorted by x/c ([`worst_point`]).
fn worst_place(r: &Run, of: Of) -> Cell {
    let Some(report) = r.result.report.as_ref() else { return Cell::Empty };
    if let Some((x, side)) = worst_point(r, of) {
        let text = match side {
            Side::Upper => format!("{}, upper", number(x, ".3f")),
            Side::Lower => format!("{}, lower", number(x, ".3f")),
            Side::Nose => "nose".to_string(),
        };
        return Cell::Keyed(x, text);
    }
    // No deviation is a number: no point is worst.
    if report.worst_point.is_none() && !report.max_deviation.is_finite() {
        Cell::Empty
    } else {
        Cell::Blank
    }
}

/// Whether a junction of the run jumps against the continuity it was
/// fitted with, as the report's junction caution judges it
/// ([`JunctionReport::contradicts`]), from the measures stored (in chords
/// of the airfoil), against each junction's size. Blank where a measure is
/// not there yet; not used where the run's fitted continuity is not known.
fn junction_caution(r: &Run, _of: Of) -> Cell {
    let Some(fitted) = r.curve_continuity() else { return Cell::Empty };
    let jumps = |f: &FairnessReport| {
        let sized = f.junctions.iter().all(|j| j.size.is_some());
        sized.then(|| f.junctions.iter().zip(&fitted).any(|(j, label)| j.contradicts(crate::analysis::order_of(label)).is_some()))
    };
    fairness(r, jumps, Cell::Bool)
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars.flat_map(|c| c.to_lowercase())).collect()).unwrap_or_default()
}

pub const COLUMNS: [Column; 35] = [
    Column {
        name: "Run",
        tooltip: "Order in which the runs were done; a number stays when other runs are deleted",
        log: false,
        format: Format::Plain,
        kind: Kind::Number,
        value: |r, _| Cell::Int(r.number as i64),
        applies: always,
    },
    Column {
        name: "Airfoil",
        tooltip: "The airfoil the run fitted",
        log: false,
        format: Format::Plain,
        kind: Kind::Text,
        value: |_, of| Cell::Text(of.name.into()),
        applies: always,
    },
    Column {
        name: "Optimizer",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Text,
        value: |r, _| Cell::Text(r.optimization_config.optimizer.display_name().into()),
        applies: always,
    },
    Column {
        name: "Goal",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Text,
        value: |r, _| Cell::Text(if r.optimization_config.tolerance.is_some() { "Tolerance" } else { "Fixed count" }.into()),
        applies: varpro,
    },
    Column {
        name: "Tolerance",
        tooltip: "The tolerance the search had to meet, of its target",
        log: true,
        format: Format::Spec(".3g"),
        kind: Kind::Real,
        value: |r, _| opt_float(r.optimization_config.tolerance),
        applies: |r| varpro(r) && r.optimization_config.tolerance.is_some(),
    },
    Column {
        name: "Target",
        tooltip: "What the tolerance limits: the largest distance of a point to the curve, or their RMS",
        log: false,
        format: Format::Plain,
        kind: Kind::Text,
        value: |r, _| Cell::Text(r.optimization_config.tolerance_metric.name().into()),
        applies: |r| varpro(r) && r.optimization_config.tolerance.is_some(),
    },
    Column {
        name: "Knots",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Text,
        value: |r, _| {
            Cell::Text(
                match r.optimization_config.knot_placement {
                    KnotPlacement::Uniform => "Uniform",
                    KnotPlacement::Free => "Free",
                }
                .into(),
            )
        },
        applies: varpro,
    },
    Column {
        name: "Knot spacing",
        tooltip: "Smallest spacing of the free knots, as a fraction of a section",
        log: false,
        format: Format::Spec(".3g"),
        kind: Kind::Real,
        value: |r, _| Cell::Float(r.optimization_config.min_knot_gap),
        applies: |r| varpro(r) && r.optimization_config.knot_placement == KnotPlacement::Free,
    },
    Column {
        name: "Parameterization",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Text,
        value: |r, _| Cell::Text(capitalized(&r.optimization_config.parameterization.value().replace('_', " "))),
        applies: |r| r.optimization_config.optimizer == OptimizerType::DirectLsq,
    },
    Column {
        name: "Degree",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Integer,
        value: |r, _| Cell::Int(r.spline_config.degree as i64),
        applies: always,
    },
    Column {
        name: "Control points",
        tooltip: "Control points per section of the fit (a tolerance search: of the fit it ended on).\nWhere the sections differ, each section's from the start of the outline on, as 13, 12:\na section at a corner of the data takes of the count what its points determine.\nSorted by the total of all sections; a condition and the runs plot take the most of any section.",
        log: false,
        format: Format::Plain,
        kind: Kind::Counts,
        value: |r, _| Cell::Counts(r.result.section_counts()),
        applies: always,
    },
    Column {
        name: "Sections",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Integer,
        value: |r, _| Cell::Int(r.spline_config.num_sections as i64),
        applies: always,
    },
    Column {
        name: "Continuity",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Text,
        value: |r, _| Cell::Text(r.spline_config.continuity.name().into()),
        applies: junctions,
    },
    Column {
        name: "Type",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Text,
        value: |r, _| Cell::Text(if r.spline_config.geometric_continuity { "Geometric" } else { "Parametric" }.into()),
        applies: |r| varpro(r) && junctions(r),
    },
    Column {
        name: "Per junction",
        tooltip: "The continuity the curve has at each junction, from the start of the outline on:\nG0 (C0) where a junction sits on a corner of the data; Direct LSQ joins with C continuity",
        log: false,
        format: Format::Plain,
        kind: Kind::Text,
        value: |r, _| r.curve_continuity().filter(|labels| !labels.is_empty()).map_or(Cell::Empty, |labels| Cell::Text(labels.join(", "))),
        applies: always,
    },
    Column {
        name: "G0 at corners",
        tooltip: "A junction that sits on a corner of the data is joined with G0 (C0):
Per junction of a run that had one says so",
        log: false,
        format: Format::Plain,
        kind: Kind::YesNo,
        value: |r, _| Cell::Bool(r.spline_config.split_at_corners),
        applies: always,
    },
    Column {
        name: "Smoothing",
        tooltip: "",
        log: true,
        format: Format::Spec(".3g"),
        kind: Kind::Real,
        value: |r, _| Cell::Float(r.optimization_config.smoothing_weight),
        applies: varpro,
    },
    Column {
        name: "Optimize junctions",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::YesNo,
        value: |r, _| Cell::Bool(r.optimization_config.optimize_le_position),
        applies: junctions,
    },
    Column {
        name: "Max deviation",
        tooltip: "",
        log: true,
        format: Format::Spec(".3e"),
        kind: Kind::Real,
        value: |r, _| opt_float(r.result.report.as_ref().map(|x| x.max_deviation)),
        applies: always,
    },
    Column {
        name: "RMS deviation",
        tooltip: "",
        log: true,
        format: Format::Spec(".3e"),
        kind: Kind::Real,
        value: |r, _| opt_float(r.result.report.as_ref().map(|x| x.rms_deviation)),
        applies: always,
    },
    Column {
        name: "Iterations",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Integer,
        value: |r, _| Cell::Int(r.result.num_iterations as i64),
        applies: always,
    },
    Column {
        name: "Evaluations",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Integer,
        value: |r, _| Cell::Int(r.result.num_evaluations as i64),
        applies: always,
    },
    Column {
        name: "Time",
        tooltip: "",
        log: true,
        format: Format::Duration,
        kind: Kind::Real,
        value: |r, _| Cell::Float(r.result.elapsed_seconds),
        applies: always,
    },
    Column {
        name: "Converged",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::YesNo,
        value: |r, _| Cell::Bool(r.result.converged),
        applies: always,
    },
    Column {
        name: "Date",
        tooltip: "",
        log: false,
        format: Format::Plain,
        kind: Kind::Instant,
        // The minute as the clock where it was fitted showed it, sorted by
        // the instant (a date of an older project, as local time).
        value: |r, _| {
            let instant = crate::project::date_instant(&r.timestamp).map_or(f64::NAN, |t| t as f64);
            Cell::Keyed(instant, r.timestamp.chars().take(16).collect::<String>().replace('T', " "))
        },
        applies: always,
    },
    // The measures of the report, as the run keeps them.
    Column {
        name: "Worst point",
        tooltip: "Where the max deviation is: the x/c of the point farthest from the curve, along the chord, and its side",
        log: false,
        format: Format::Plain,
        kind: Kind::Place,
        value: worst_place,
        applies: always,
    },
    Column {
        name: "Curvature extrema",
        tooltip: "The peaks and dips of the curvature along the curve (wiggles)",
        log: false,
        format: Format::Plain,
        kind: Kind::Integer,
        value: |r, _| fairness(r, |f| Some(f.curvature_extrema), |n| Cell::Int(n as i64)),
        applies: curved,
    },
    Column {
        name: "Inflections",
        tooltip: "Where the curvature changes sign along the curve",
        log: false,
        format: Format::Plain,
        kind: Kind::Integer,
        value: |r, _| fairness(r, |f| f.inflections, |n| Cell::Int(n as i64)),
        applies: curved,
    },
    Column {
        name: "Max curvature",
        tooltip: "The largest curvature of the curve, on the airfoil scaled to a unit chord",
        log: true,
        format: Format::Spec(".3e"),
        kind: Kind::Real,
        value: |r, _| fairness(r, |f| Some(f.max_curvature), Cell::Float),
        applies: curved,
    },
    Column {
        name: "Roughness",
        tooltip: "The integral of the square of the curvature's slope along the curve, ∫(dκ/ds)² ds",
        log: true,
        format: Format::Spec(".3e"),
        kind: Kind::Real,
        value: |r, _| fairness(r, |f| Some(f.roughness), Cell::Float),
        applies: curved,
    },
    Column {
        name: "Junction gap",
        tooltip: "The largest gap between the ends of two sections at a junction",
        log: true,
        format: Format::Spec(".2e"),
        kind: Kind::Real,
        value: |r, _| largest_at_junctions(r, |j| j.gap),
        applies: joined,
    },
    Column {
        name: "Junction angle",
        tooltip: "The largest angle between the tangents of two sections at a junction, in degrees",
        log: true,
        format: Format::Spec(".2e"),
        kind: Kind::Real,
        value: |r, _| largest_at_junctions(r, |j| j.tangent_angle_deg),
        applies: joined,
    },
    Column {
        name: "Junction Δκ",
        tooltip: "The largest jump of the curvature at a junction",
        log: true,
        format: Format::Spec(".2e"),
        kind: Kind::Real,
        value: |r, _| largest_at_junctions(r, |j| j.curvature_jump),
        applies: joined,
    },
    Column {
        name: "Junction Δ dκ/ds",
        tooltip: "The largest jump of the curvature's slope at a junction",
        log: true,
        format: Format::Spec(".2e"),
        kind: Kind::Real,
        value: |r, _| largest_at_junctions(r, |j| j.curvature_slope_jump),
        applies: joined,
    },
    Column {
        name: "Junction caution",
        tooltip: "Whether a junction's curvature, or its slope, jumps where the continuity it was fitted with rules that out:\nthe report's caution on that junction",
        log: false,
        format: Format::Plain,
        kind: Kind::YesNo,
        value: junction_caution,
        applies: joined,
    },
];

pub const RUN_COLUMN: usize = 0;
pub const AIRFOIL_COLUMN: usize = 1;
const _: () = assert!(matches!(COLUMNS[RUN_COLUMN].name.as_bytes(), b"Run"));
const _: () = assert!(matches!(COLUMNS[AIRFOIL_COLUMN].name.as_bytes(), b"Airfoil"));
pub const MAX_DEVIATION_COLUMN: usize = 18;
const _: () = assert!(matches!(COLUMNS[MAX_DEVIATION_COLUMN].name.as_bytes(), b"Max deviation"));
pub const RMS_DEVIATION_COLUMN: usize = 19;
const _: () = assert!(matches!(COLUMNS[RMS_DEVIATION_COLUMN].name.as_bytes(), b"RMS deviation"));
const _: () = assert!(matches!(COLUMNS[CONTROL_POINTS_COLUMN].name.as_bytes(), b"Control points"));
pub const CONTROL_POINTS_COLUMN: usize = 10;

/// The order of the columns of a log with no order of its own saved:
/// results first (Logbook section 7.4), then how the run was made.
pub const DEFAULT_ORDER: [&str; 35] = [
    "Run",
    "Airfoil",
    "Max deviation",
    "RMS deviation",
    "Tolerance",
    "Control points",
    "Degree",
    "Sections",
    "Continuity",
    "Converged",
    "Time",
    "Worst point",
    "Curvature extrema",
    "Inflections",
    "Max curvature",
    "Roughness",
    "Junction gap",
    "Junction angle",
    "Junction Δκ",
    "Junction Δ dκ/ds",
    "Junction caution",
    "Optimizer",
    "Goal",
    "Target",
    "Knots",
    "Knot spacing",
    "Parameterization",
    "Type",
    "Per junction",
    "G0 at corners",
    "Smoothing",
    "Optimize junctions",
    "Iterations",
    "Evaluations",
    "Date",
];

/// The columns, by index, in [`DEFAULT_ORDER`].
pub fn default_order() -> Vec<usize> {
    DEFAULT_ORDER.iter().map(|name| column_named(name).expect("a column of DEFAULT_ORDER")).collect()
}

/// The index of the column called `name`.
pub fn column_named(name: &str) -> Option<usize> {
    COLUMNS.iter().position(|c| c.name == name)
}

impl Column {
    pub fn cell(&self, run: &Run, of: Of) -> Cell {
        if (self.applies)(run) {
            (self.value)(run, of)
        } else {
            Cell::Empty
        }
    }

    pub fn text(&self, cell: &Cell) -> String {
        match (cell, self.format) {
            (Cell::Empty | Cell::Blank, _) => String::new(),
            (Cell::Bool(b), _) => if *b { "yes" } else { "no" }.into(),
            (Cell::Float(v), Format::Duration) => format_duration(*v),
            (Cell::Float(v), Format::Spec(spec)) => number(*v, spec),
            (Cell::Int(i), _) => i.to_string(),
            (Cell::Float(v), Format::Plain) => crate::bspline_varpro::numfmt::shortest(*v),
            (Cell::Text(t), _) | (Cell::Keyed(_, t), _) => t.clone(),
            (Cell::Counts(c), _) => crate::formatting::section_counts(c),
        }
    }
}

/// Every cell of a run with its text; `of` is its airfoil.
pub fn row(run: &Run, of: Of) -> Vec<(Cell, String)> {
    COLUMNS
        .iter()
        .map(|c| {
            let cell = c.cell(run, of);
            let text = c.text(&cell);
            (cell, text)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitalizes_like_python() {
        assert_eq!(capitalized("arc length"), "Arc length");
        assert_eq!(capitalized("centripetal"), "Centripetal");
    }

    /// Every column's cells are of its kind: the Parquet export writes a
    /// column of one type.
    #[test]
    fn cells_are_of_their_columns_kind() {
        for bytes in [&include_bytes!("../tests/fixtures/format3.asfproj")[..], &include_bytes!("../tests/fixtures/python.asfproj")[..]] {
            let project = crate::project::v3::open(bytes.to_vec()).unwrap().finish().unwrap().project;
            for run in &project.runs {
                let of = Of::airfoil(project.airfoil(run.airfoil));
                for column in &COLUMNS {
                    let cell = column.cell(run, of);
                    let fits = match (column.kind, &cell) {
                        (_, Cell::Empty | Cell::Blank) => column.kind != Kind::Number,
                        (Kind::Number | Kind::Integer, Cell::Int(_)) | (Kind::Real, Cell::Float(_)) | (Kind::Text, Cell::Text(_)) => true,
                        (Kind::YesNo, Cell::Bool(_)) | (Kind::Counts, Cell::Counts(_)) => true,
                        (Kind::Instant | Kind::Place, Cell::Keyed(..)) => true,
                        _ => false,
                    };
                    assert!(fits, "{} of run {}: {cell:?}", column.name, run.number);
                }
            }
        }
    }
}
