//! Measuring a fit: orthogonal deviation, fairness, junction continuity,
//! leading-edge radius, thickness and camber.
//!
//! The fit runs in the units of the points; a report gives every length in
//! chords of the outline ([`ChordFrame`]): the deviations, the tolerance,
//! the rounding of the data, the leading-edge radius and the junction gaps
//! divided by the chord, the curvature and its jumps multiplied by it, the
//! slope of the curvature and its jumps by its square and the roughness by
//! its cube. So 1e-5 means the same on any file, and the reports of an
//! airfoil at unit chord are what they always were.

pub use bspline_varpro::airfoil::ToleranceSource;
use bspline_varpro::airfoil::{default_tolerance as library_default_tolerance, leading_edge_radius, thickness_and_camber, Shape};
use bspline_varpro::chain::{chain_data, largest_extent, shared_junctions};
use bspline_varpro::diagnostics::{curvature_inflections, fairness, junctions, project};
use bspline_varpro::{interior_knots, BSpline};

use crate::formatting::number;
use crate::geometry::ChordFrame;
use crate::models::{FitResult, ToleranceMetric};
use crate::Vec2;

/// Curvature measures of a fit of degree 2 or more.
#[derive(Debug, Clone, PartialEq)]
pub struct FairnessReport {
    pub curvature_extrema: usize,
    /// Where the signed curvature changes sign along the chain
    /// ([`curvature_inflections`]); `None` where not counted (reports of
    /// older files, until the window shows them).
    pub inflections: Option<usize>,
    pub roughness: f64,
    pub max_curvature_slope: f64,
    pub max_curvature: f64,
    pub junctions: Vec<JunctionReport>,
    /// `None` when it could not be measured; 0 for a sharp leading edge
    /// (a corner on a junction, [`leading_edge_radius`]), shown as "sharp".
    pub leading_edge_radius: Option<f64>,
}

/// Continuity measured at a junction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JunctionReport {
    pub gap: f64,
    pub tangent_angle_deg: f64,
    pub curvature_jump: f64,
    pub curvature_slope_jump: f64,
    /// How large κ and dκ/ds are there ([`junction_sizes`]): what its
    /// jumps are judged against ([`Self::contradicts`]). `None` where not
    /// measured (a report of a file written before it was), until
    /// [`Report::complete`] measures it.
    pub size: Option<JunctionSize>,
}

/// A jump measured at a junction that its fitted continuity rules out
/// ([`JunctionReport::contradicts`]), by its size as the report gives it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Jump {
    /// Of the curvature κ, at a junction fitted G2 or C2 or higher.
    Curvature(f64),
    /// Of its slope dκ/ds, at a junction fitted G3 or C3.
    CurvatureSlope(f64),
}

/// How large the curvature and its slope are at a junction, the larger of
/// the two sides' (absolute): what its jumps are measured against
/// ([`JunctionReport::contradicts`], [`junction_sizes`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct JunctionSize {
    pub curvature: f64,
    pub curvature_slope: f64,
}

/// What [`Report::adopt`] took: a curvature measure or the worst point
/// (what a log of runs shows), the shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Adopted {
    pub curvature: bool,
    pub shape: bool,
}

/// The [`JunctionSize`] at each junction of consecutive curves, where one
/// ends and the next starts, on a chord of `chord` (in the units of the
/// curves; [`ChordFrame::length`]).
pub fn junction_sizes(curves: &[BSpline], chord: f64) -> Vec<JunctionSize> {
    let (k, s) = (chord, chord * chord);
    curves
        .windows(2)
        .map(|w| {
            let (a, b) = (&w[0], &w[1]);
            let (ka, sa) = a.curvature_and_slope(a.knots[a.knots.len() - 1]);
            let (kb, sb) = b.curvature_and_slope(b.knots[0]);
            JunctionSize { curvature: ka.abs().max(kb.abs()) * k, curvature_slope: sa.abs().max(sb.abs()) * s }
        })
        .collect()
}

impl JunctionReport {
    /// The jump this junction measures that its fitted continuity of
    /// `order` (2 for G2 or C2, 3 for G3 or C3) rules out: in κ from order
    /// 2, in dκ/ds from order 3, larger than the solver settles anything
    /// to. The fit solves its junctions' conditions exactly and stops when
    /// a step would gain less than [`bspline_varpro::LM_TOLERANCE`] of its
    /// cost, which settles its values to the square root of that share of
    /// their size. So a jump is measured against the size of what jumps
    /// there (its [`Self::size`], [`junction_sizes`]; one not measured is
    /// taken as none), both on a unit chord as a report gives them, and
    /// against 1 where that is smaller: a jump past that root of it is one
    /// the fit did not mean. Fits of NACA outlines join with jumps of 1e-10
    /// and less; at a sharp nose, where κ is 1e3 and dκ/ds 3e5, rounding
    /// alone leaves jumps of 1e-3 in dκ/ds, a billionth of it.
    pub fn contradicts(&self, order: usize) -> Option<Jump> {
        let size = self.size.unwrap_or_default();
        let resolution = bspline_varpro::LM_TOLERANCE.sqrt();
        // Of its size, or 1; a size not a number is 1.
        let scale = |size: f64| if size.is_finite() { size.max(1.0) } else { 1.0 };
        // Not a number is no measure, and so no jump.
        if order >= 2 && self.curvature_jump > resolution * scale(size.curvature) {
            return Some(Jump::Curvature(self.curvature_jump));
        }
        if order >= 3 && self.curvature_slope_jump > resolution * scale(size.curvature_slope) {
            return Some(Jump::CurvatureSlope(self.curvature_slope_jump));
        }
        None
    }
}

/// Thickness and camber in fractions of the chord, measured along it
/// ([`thickness_and_camber`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeReport {
    pub max_thickness: f64,
    pub max_thickness_x: f64,
    pub max_camber: f64,
    pub max_camber_x: f64,
}

/// Quality measurements of a fit, every length in chords of its outline
/// (the module's doc).
///
/// Every measure is taken once, of the fit's curves and its outline's
/// points: when the run is fitted ([`fit_report_for`]), or, for a report
/// that lacks some (one of a file written before they were measured, or of
/// the import of formats 1 and 2, which measured some otherwise), by
/// [`Self::complete`]. A project file keeps them all, and reading it gives
/// them back as they were written: a measure it holds is never taken
/// again, one it lacks is measured. Nothing says which version measured
/// them; what is there is the measure.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub max_deviation: f64,
    /// The point of [`Self::max_deviation`], the first of equal ones: its
    /// index among the points of the outline the sections were cut from,
    /// which give its x and its side ([`crate::geometry::side_of`]).
    /// `None` where not measured ([`Self::complete`] measures it) or where
    /// no deviation is a number.
    pub worst_point: Option<usize>,
    pub rms_deviation: f64,
    pub section_max_deviation: Vec<f64>,
    pub control_points: usize,
    pub section_control_points: Vec<usize>,
    pub section_interior_knots: Vec<usize>,
    pub degree: usize,
    pub tolerance: Option<f64>,
    /// What the tolerance limits.
    pub tolerance_metric: ToleranceMetric,
    /// Largest error the rounding of the data alone causes.
    pub precision_floor: Option<f64>,
    /// The curvature measures and the junctions: `None` below degree 2,
    /// and where not measured ([`Self::lacks_curvature`]).
    pub fairness: Option<FairnessReport>,
    /// `None` for a chain that is not an airfoil, or when not measured
    /// ([`Self::shape_measured`]).
    pub shape: Option<ShapeReport>,
    /// Whether the shape was measured: a report of a file written before
    /// it was, or imported from formats 1 and 2 (which measured it from
    /// the horizontal), is not until [`Self::complete`] measures it.
    pub shape_measured: bool,
}

/// Measures a fit against the sections it was fitted to (cut from an
/// outline, whose chord its lengths are given in), with a `tolerance` in
/// chords.
pub fn fit_report(sections: &[Vec<Vec2>], fit: &FitResult, precision: Option<i32>, tolerance: Option<f64>) -> Report {
    fit_report_for(sections, fit, precision, tolerance, ToleranceMetric::MaxDeviation)
}

/// [`fit_report`] for a tolerance of `metric`.
pub fn fit_report_for(
    sections: &[Vec<Vec2>],
    fit: &FitResult,
    precision: Option<i32>,
    tolerance: Option<f64>,
    tolerance_metric: ToleranceMetric,
) -> Report {
    let curves = fit.curves();
    let data = chain_data(sections);
    // The sections' points are the outline's: its first and last, and
    // every other point, once.
    let frame = ChordFrame::of(&data);
    let (distances, deviation) = deviations(&data, &curves);
    // A point no curve comes near (a diverged fit) is infinitely far, as
    // the library measures it for the tolerance search
    // ([`bspline_varpro::chain::chain_deviations`]): the fit misses every
    // tolerance. It has no worst point all the same, as no distance is a
    // number to place one at.
    let distance: Vec<f64> = deviation.iter().map(|&d| if d.is_nan() { f64::INFINITY } else { frame.per_chord(d) }).collect();
    let section_max_deviation = section_points(sections, curves.len(), &distances, &deviation)
        .iter()
        .map(|points| points.iter().map(|&i| distance[i]).fold(0.0, f64::max))
        .collect();
    let degree = fit.degree;
    let fairness = fairness_report(&curves, degree, frame.length);
    let max_deviation = distance.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut report = Report {
        max_deviation,
        worst_point: first_largest(&deviation).map(|i| outline_indices(sections)[i]),
        rms_deviation: (distance.iter().map(|d| d * d).sum::<f64>() / distance.len() as f64).sqrt(),
        section_max_deviation,
        control_points: 0,
        section_control_points: vec![],
        section_interior_knots: vec![],
        degree,
        tolerance,
        tolerance_metric,
        precision_floor: None,
        fairness,
        shape: airfoil_shape(&curves),
        shape_measured: true,
    };
    report.echo(fit, precision, frame.length, tolerance, tolerance_metric);
    report
}

/// The chain indices of the points of each of `count` curves. A fit keeps
/// every point on its section, so these are the sections' points, a point
/// the sections share (their junction) in both: neither holds it more than
/// the other. Sections that are not the curve's (a run shown on another
/// cut) leave each point to every curve nearest it, and a point no curve
/// comes near (its deviation no number) to every curve.
fn section_points(sections: &[Vec<Vec2>], count: usize, distances: &[Vec<f64>], deviation: &[f64]) -> Vec<Vec<usize>> {
    if sections.len() == count {
        let shared = shared_junctions(sections);
        let mut first = 0;
        return sections
            .iter()
            .enumerate()
            .map(|(s, points)| {
                let held = (first..first + points.len()).collect();
                first += points.len() - usize::from(s + 1 < sections.len() && shared[s]);
                held
            })
            .collect();
    }
    (0..count).map(|s| (0..deviation.len()).filter(|&i| deviation[i].is_nan() || distances[s][i] == deviation[i]).collect()).collect()
}

/// The curvature measures of a fitted chain of `degree`, `None` below
/// degree 2: with the inflections, and each junction with its size, on a
/// chord of `chord` (in the units of the curves; [`ChordFrame::length`]):
/// κ and its jumps times the chord, dκ/ds and its jumps times its square,
/// the roughness times its cube, the gaps and the leading-edge radius
/// divided by it. A chord of 1 leaves every value as measured.
pub fn fairness_report(curves: &[BSpline], degree: usize, chord: f64) -> Option<FairnessReport> {
    (degree >= 2).then(|| {
        let f = fairness(curves);
        let sizes = junction_sizes(curves, chord);
        let unit = chord != 1.0;
        let times = |v: f64, power: i32| if unit { v * chord.powi(power) } else { v };
        FairnessReport {
            curvature_extrema: f.curvature_extrema,
            inflections: Some(curvature_inflections(curves).len()),
            roughness: times(f.roughness, 3),
            max_curvature_slope: times(f.max_curvature_slope, 2),
            max_curvature: times(f.max_curvature, 1),
            junctions: junctions(curves)
                .into_iter()
                .zip(sizes)
                .map(|(j, size)| JunctionReport {
                    gap: times(j.gap, -1),
                    tangent_angle_deg: j.tangent_angle.to_degrees(),
                    curvature_jump: times(j.curvature_jump, 1),
                    curvature_slope_jump: times(j.curvature_slope_jump, 2),
                    size: Some(size),
                })
                .collect(),
            leading_edge_radius: Some(leading_edge_radius(curves)).filter(|r| !r.is_nan()).map(|r| times(r, -1)),
        }
    })
}

/// The derivative order a fitted continuity label links: 3 of "G3" or
/// "C3", 0 of what it cannot read ([`JunctionReport::contradicts`]).
pub fn order_of(label: &str) -> usize {
    label.get(1..2).and_then(|d| d.parse().ok()).unwrap_or(0)
}

/// The largest of `values` that is a number, `None` without one: the
/// largest measure of the junctions of a report, as the log gives it.
pub fn largest(values: impl Iterator<Item = f64>) -> Option<f64> {
    values.filter(|v| !v.is_nan()).fold(None, |m, v| Some(m.map_or(v, |m: f64| m.max(v))))
}

/// The distance of every point to every curve, and the point's orthogonal
/// distance to the nearest of them: a number wherever one curve's is (a
/// curve that diverged, its distances no numbers, is nearest to nothing).
fn deviations(points: &[Vec2], curves: &[BSpline]) -> (Vec<Vec<f64>>, Vec<f64>) {
    let distances: Vec<Vec<f64>> = curves.iter().map(|c| project(points, c).into_iter().map(|(_, d)| d).collect()).collect();
    let deviation = (0..points.len()).map(|i| distances.iter().map(|d| d[i]).fold(f64::NAN, f64::min)).collect();
    (distances, deviation)
}

/// The index of the largest value, the first of equal ones; `None` when no
/// value is a number.
fn first_largest(values: &[f64]) -> Option<usize> {
    let largest = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    values.iter().position(|&v| v == largest)
}

/// The index among the outline's points of every point of the chain of
/// `sections` ([`chain_data`]), for sections cut from an outline: each
/// section begins on the point the one before ends on, or, at an inserted
/// junction (the sections share no point), on the point after it. A
/// junction point the chain has twice, as it does where the point is no
/// number and so not found shared, is that one point both times. (A cut
/// never inserts a junction between two points found shared:
/// `Cut::check` refuses it.)
fn outline_indices(sections: &[Vec<Vec2>]) -> Vec<usize> {
    let shared = shared_junctions(sections);
    let mut indices = Vec::new();
    let mut start = 0;
    for (s, section) in sections.iter().enumerate() {
        let skip = s > 0 && shared[s - 1];
        indices.extend((usize::from(skip)..section.len()).map(|j| start + j));
        // The next section begins on this one's last point; at a junction
        // that is not found shared, the point is no number (one point
        // twice) or inserted (the next point).
        let apart = s + 1 < sections.len() && !shared[s] && !(sections[s + 1][0].x.is_nan() || sections[s + 1][0].y.is_nan());
        start += section.len().saturating_sub(1) + usize::from(apart);
    }
    indices
}

/// The point of `points` farthest from the curves fitted to them, the first
/// of equal ones: the worst point of a report ([`Report::worst_point`]),
/// measured on the outline itself. `None` when no distance is a number.
pub fn worst_point(points: &[Vec2], curves: &[BSpline]) -> Option<usize> {
    first_largest(&deviations(points, curves).1)
}

/// Thickness and camber of a fitted chain, or `None` if it is no airfoil.
pub fn airfoil_shape(curves: &[BSpline]) -> Option<ShapeReport> {
    thickness_and_camber(curves).ok().as_ref().map(ShapeReport::of)
}

impl ShapeReport {
    /// The maxima of a measured shape.
    pub fn of(shape: &Shape) -> Self {
        ShapeReport {
            max_thickness: shape.max_thickness,
            max_thickness_x: shape.max_thickness_x,
            max_camber: shape.max_camber,
            max_camber_x: shape.max_camber_x,
        }
    }
}

impl Report {
    /// Fills what the report tells of the fit and its settings rather than
    /// measures: the control points and distinct interior knots of `fit`
    /// per section, its degree, the tolerance (in chords) with what it
    /// limits, and the precision floor of data of `precision` decimals, in
    /// chords of `chord` (the outline's, in the units of its points;
    /// [`ChordFrame::length`]). A project file keeps only the measurements,
    /// so reading one fills these again exactly as fitting did.
    pub fn echo(&mut self, fit: &FitResult, precision: Option<i32>, chord: f64, tolerance: Option<f64>, tolerance_metric: ToleranceMetric) {
        let sections = fit.section_control_points.len().min(fit.section_knots.len());
        self.control_points = fit.num_control_points();
        self.section_control_points = fit.section_counts();
        self.section_interior_knots =
            (0..sections).map(|i| bspline_varpro::basis::distinct(interior_knots(fit.knots(i), fit.degree)).len()).collect();
        self.degree = fit.degree;
        self.tolerance = tolerance;
        self.tolerance_metric = tolerance_metric;
        self.precision_floor = precision.map(|p| precision_floor_in_chords(p, chord));
    }

    /// Whether a curvature measure is missing: the curvature measures of a
    /// curve of degree 2 or more, the inflections, or a junction's size.
    /// Also whether the worst point is, where the deviation is finite (a
    /// fit whose points are not all near it has no worst point to find).
    /// What [`Self::complete`] measures without its shape, quickly (a few
    /// milliseconds a run).
    pub fn lacks_curvature(&self) -> bool {
        let worst = self.worst_point.is_none() && self.max_deviation.is_finite();
        let fairness = match &self.fairness {
            None => self.degree >= 2,
            Some(f) => f.inflections.is_none() || f.junctions.iter().any(|j| j.size.is_none()),
        };
        worst || fairness
    }

    /// Whether the shape is missing: the slow part of [`Self::complete`]
    /// (some 15 milliseconds a run).
    pub fn lacks_shape(&self) -> bool {
        !self.shape_measured
    }

    /// Measures what the report lacks, of `curves` of `degree`, the fit's,
    /// and `outline`, the points of the airfoil the run's sections cut, and
    /// nothing it holds: the worst point where it is not known (a fit with
    /// no deviation that is a number has none, and so is measured each
    /// time it is asked, which for one run is quick), the curvature
    /// measures where the report has none, else only the inflections and
    /// the junctions' sizes it lacks (in chords of the outline); with
    /// `shape`, the shape where it was not measured. The shape it measured,
    /// of which the report keeps the maxima, for a chart of it.
    pub fn complete(&mut self, outline: &[Vec2], curves: &[BSpline], degree: usize, shape: bool) -> Option<Shape> {
        if self.worst_point.is_none() {
            self.worst_point = worst_point(outline, curves);
        }
        let chord = || ChordFrame::of(outline).length;
        match &mut self.fairness {
            None => self.fairness = fairness_report(curves, degree, chord()),
            Some(f) => {
                if f.inflections.is_none() {
                    f.inflections = Some(curvature_inflections(curves).len());
                }
                if f.junctions.iter().any(|j| j.size.is_none()) {
                    for (j, size) in f.junctions.iter_mut().zip(junction_sizes(curves, chord())) {
                        j.size.get_or_insert(size);
                    }
                }
            }
        }
        (shape && self.lacks_shape()).then(|| self.measure_shape(curves)).flatten()
    }

    /// Measures the shape of `curves`, the fit's, whether or not the
    /// report has it ([`Self::complete`] measures it where it lacks it):
    /// the shape, for a chart of it.
    pub fn measure_shape(&mut self, curves: &[BSpline]) -> Option<Shape> {
        let measured = thickness_and_camber(curves).ok();
        self.shape = measured.as_ref().map(ShapeReport::of);
        self.shape_measured = true;
        measured
    }

    /// Takes over the measures `measured` (this report completed
    /// elsewhere, [`Self::complete`]) holds and this one lacks: the worst
    /// point, the curvature measures, the inflections, the junctions'
    /// sizes and the shape, each where this report has none. Says what it
    /// took.
    pub fn adopt(&mut self, measured: &Report) -> Adopted {
        let mut took = Adopted::default();
        if self.worst_point.is_none() && measured.worst_point.is_some() {
            self.worst_point = measured.worst_point;
            took.curvature = true;
        }
        match (&mut self.fairness, &measured.fairness) {
            (None, Some(f)) => {
                self.fairness = Some(f.clone());
                took.curvature = true;
            }
            (Some(mine), Some(f)) => {
                if mine.inflections.is_none() && f.inflections.is_some() {
                    mine.inflections = f.inflections;
                    took.curvature = true;
                }
                for (j, theirs) in mine.junctions.iter_mut().zip(&f.junctions) {
                    if j.size.is_none() && theirs.size.is_some() {
                        j.size = theirs.size;
                        took.curvature = true;
                    }
                }
            }
            _ => {}
        }
        if !self.shape_measured && measured.shape_measured {
            self.shape = measured.shape;
            self.shape_measured = true;
            took.shape = true;
        }
        took
    }

    /// Whether the two hold the same measures, a measure that is no number
    /// the same as another that is none: a diverged fit's report, its
    /// curvature measures no numbers, is the same as itself, where `==`
    /// says it is not.
    pub fn same(&self, other: &Report) -> bool {
        // Debug prints every float so that it reads back exactly, and every
        // NaN alike; it is taken only where `==` fails.
        self == other || format!("{self:?}") == format!("{other:?}")
    }

    /// The value its tolerance limits.
    pub fn target(&self) -> f64 {
        match self.tolerance_metric {
            ToleranceMetric::MaxDeviation => self.max_deviation,
            ToleranceMetric::RmsDeviation => self.rms_deviation,
        }
    }

    /// Whether the fit is within its tolerance (`None` without one).
    pub fn within_tolerance(&self) -> Option<bool> {
        self.tolerance.filter(|t| *t != 0.0).map(|t| self.target() <= t * (1.0 + 1e-9))
    }

    /// One line for the status bar.
    pub fn summary_line(&self) -> String {
        let mut text = format!(
            "max deviation {}, RMS {}, {} control points",
            number(self.max_deviation, ".2e"),
            number(self.rms_deviation, ".2e"),
            self.control_points
        );
        if let Some(t) = self.tolerance.filter(|t| *t != 0.0) {
            let rms = if self.tolerance_metric == ToleranceMetric::RmsDeviation { "RMS " } else { "" };
            text += &format!(" ({rms}tolerance {})", number(t, ".2e"));
        }
        text
    }

    /// The rows of the report window.
    pub fn rows(&self) -> Vec<ReportRow> {
        let join = |values: &[usize]| values.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
        let mut rows = vec![
            ReportRow::new("Max orthogonal deviation", number(self.max_deviation, ".3e")),
            ReportRow::new("RMS orthogonal deviation", number(self.rms_deviation, ".3e")),
            ReportRow::new(
                "Max deviation per section",
                self.section_max_deviation.iter().map(|d| number(*d, ".2e")).collect::<Vec<_>>().join(", "),
            ),
        ];
        let tolerance = self.tolerance.filter(|t| *t != 0.0);
        if let Some(t) = tolerance {
            let met = self.within_tolerance() == Some(true);
            rows.push(ReportRow {
                label: match self.tolerance_metric {
                    ToleranceMetric::MaxDeviation => "Tolerance",
                    ToleranceMetric::RmsDeviation => "RMS tolerance",
                },
                value: number(t, ".3e"),
                note: Some(if met { Note::Ok("met") } else { Note::Warn("not met") }),
            });
        }
        if let Some(floor) = self.precision_floor.filter(|f| *f != 0.0) {
            let below = tolerance.is_some_and(|t| t < floor);
            rows.push(ReportRow {
                label: "Rounding error of the data",
                value: number(floor, ".2e"),
                note: below.then_some(Note::Warn("tolerance is below the data rounding")),
            });
        }
        rows.extend([
            ReportRow::new("Degree", self.degree.to_string()),
            ReportRow::new("Control points (chain)", self.control_points.to_string()),
            ReportRow::new("Control points per section", join(&self.section_control_points)),
            ReportRow::new("Interior knots per section", join(&self.section_interior_knots)),
        ]);
        if let Some(f) = &self.fairness {
            rows.extend([
                ReportRow::new("Max curvature", number(f.max_curvature, ".4g")),
                ReportRow::new("Curvature extrema (wiggles)", f.curvature_extrema.to_string()),
                ReportRow::new("Roughness ∫(dκ/ds)² ds", number(f.roughness, ".4g")),
            ]);
            // A radius of 0 is a sharp leading edge. Reports saved before,
            // by this app or by Python, never hold 0: they took the
            // radius of one side, 1/κ.
            match f.leading_edge_radius {
                Some(0.0) => rows.push(ReportRow::new("Leading-edge radius", "sharp".to_string())),
                Some(r) => rows.push(ReportRow::new("Leading-edge radius", number(r, ".6g"))),
                None => {}
            }
        }
        if let Some(s) = &self.shape {
            let at_chord = |v: f64, x: f64| format!("{}% at {}% chord", number(100.0 * v, ".3f"), number(100.0 * x, ".1f"));
            rows.push(ReportRow::new("Max thickness", at_chord(s.max_thickness, s.max_thickness_x)));
            rows.push(ReportRow::new("Max camber", at_chord(s.max_camber, s.max_camber_x)));
        }
        rows
    }

    /// The report as text: `title`, then a line per row (label, tab,
    /// value and its note in parentheses), then the junction table with tab
    /// separated columns; it pastes into a spreadsheet as cells.
    pub fn text(&self, title: &str) -> String {
        let mut lines = vec![title.to_string()];
        for row in self.rows() {
            let note = match row.note {
                Some(Note::Ok(t) | Note::Warn(t)) => format!(" ({t})"),
                None => String::new(),
            };
            lines.push(format!("{}\t{}{note}", row.label, row.value));
        }
        let junctions = self.junction_rows();
        if !junctions.is_empty() {
            lines.push(String::new());
            lines.push(JUNCTION_COLUMNS.join("\t"));
            lines.extend(junctions.iter().map(|r| r.join("\t")));
        }
        lines.join("\n") + "\n"
    }

    /// The junction table: index, gap, tangent angle, Δκ, Δ dκ/ds.
    pub fn junction_rows(&self) -> Vec<[String; 5]> {
        let Some(f) = &self.fairness else { return vec![] };
        f.junctions
            .iter()
            .enumerate()
            .map(|(i, j)| {
                [
                    (i + 1).to_string(),
                    number(j.gap, ".1e"),
                    number(j.tangent_angle_deg, ".2e") + "°",
                    number(j.curvature_jump, ".2e"),
                    number(j.curvature_slope_jump, ".2e"),
                ]
            })
            .collect()
    }
}

/// Header of [`Report::junction_rows`].
pub const JUNCTION_COLUMNS: [&str; 5] = ["Junction", "Gap", "Tangent angle", "Δκ", "Δ dκ/ds"];

/// A remark after a report value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    Ok(&'static str),
    Warn(&'static str),
}

/// A labelled value of the report window.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportRow {
    pub label: &'static str,
    pub value: String,
    pub note: Option<Note>,
}

impl ReportRow {
    fn new(label: &'static str, value: String) -> Self {
        ReportRow { label, value, note: None }
    }
}

/// The precision floor of data of `precision` decimals, in chords of
/// `chord` (the outline's, in the units of its points): what
/// [`Report::echo`] gives a report.
pub fn precision_floor_in_chords(precision: i32, chord: f64) -> f64 {
    if chord == 1.0 {
        rounding_of_decimals(precision)
    } else {
        rounding_of_decimals(precision) / chord
    }
}

/// The largest error the rounding of points to `precision` decimals alone
/// causes (a report's precision floor, "Rounding of the data"): half the
/// last decimal in x and in y. A project file may give any decimals; of
/// the least, the floor is as infinite as 10 to the power of its negation,
/// which overflows.
pub fn rounding_of_decimals(precision: i32) -> f64 {
    0.5 * 2f64.sqrt() * precision.checked_neg().map_or(f64::INFINITY, |e| 10f64.powi(e))
}

/// Signed distances of points to the nearest section of a fit.
#[derive(Debug, Clone, PartialEq)]
pub struct FootPoints {
    /// Positive to the right of the direction of travel (outside for
    /// Selig-ordered data): `foot + distance * normal` is the point.
    pub distance: Vec<f64>,
    pub foot: Vec<Vec2>,
    /// The unit direction from the foot to the point, turned to the right
    /// of the direction of travel: the curve's normal where the foot is
    /// inside a curve.
    pub normal: Vec<Vec2>,
    /// The nearest section of every point (nondecreasing along the chain).
    pub section: Vec<usize>,
    /// The curve each foot lies on and its parameter there.
    pub curve: Vec<usize>,
    pub parameter: Vec<f64>,
}

/// Foot points of `points` on the curves, each searched on the whole of
/// every curve. Not refined from a previous fit: the solver's steps can move
/// a point's parameter anywhere on the curve, so a search started from the
/// previous step's parameters lands on the wrong part of it.
///
/// A foot on a junction is on both curves that meet there, so neither
/// curve's normal is the point's: the point's direction is the line from the
/// foot to the point, and its side is that of the sum of both curves'
/// normals (at a corner the point is on the same side of both). The same
/// line serves at an open end of the chain, where the point lies beyond
/// the curve rather than across it.
pub fn foot_points(points: &[Vec2], curves: &[BSpline]) -> FootPoints {
    let n = points.len();
    let per_curve: Vec<Vec<(f64, f64)>> = curves.iter().map(|c| project(points, c)).collect();
    let parameters: Vec<Vec<f64>> = (0..n).map(|i| per_curve.iter().map(|feet| feet[i].0).collect()).collect();
    let tie = 1e-9 * largest_extent(points).max(1e-300);
    let mut result = FootPoints { distance: vec![], foot: vec![], normal: vec![], section: vec![], curve: vec![], parameter: vec![] };
    let mut running = 0;
    for (i, point) in points.iter().enumerate() {
        let candidates: Vec<(Vec2, f64)> = curves
            .iter()
            .zip(&parameters[i])
            .map(|(c, &u)| {
                let at = c.point(u);
                (at, (point - at).norm())
            })
            .collect();
        let best = (0..curves.len()).fold(0, |b, s| if candidates[s].1 < candidates[b].1 { s } else { b });
        let near = |s: usize| candidates[s].1 <= candidates[best].1 + tie;
        let section = (0..curves.len()).find(|&s| near(s)).unwrap_or(best);
        running = running.max(section);
        // Of the curves as near as the nearest (a closed trailing edge lies
        // on the first and the last alike), the one the chain has reached:
        // the first point is on the first curve, the last on the last.
        let on = (running..curves.len()).find(|&s| near(s)).unwrap_or(best);
        let (foot, distance) = candidates[on];
        // The right-hand normals of every curve whose foot is this one.
        let right = |s: usize| {
            let tangent = curves[s].derivative(parameters[i][s], 1);
            Vec2::new(tangent.y, -tangent.x) / tangent.norm().max(1e-300)
        };
        let side: Vec2 = (0..curves.len())
            .filter(|&s| near(s) && (candidates[s].0 - foot).norm() <= tie)
            .map(right)
            .sum();
        // Normals opposite each other (a cusp) say no side: the foot's curve's.
        let side = if side.norm() > 1e-9 { side } else { right(on) };
        let away = point - foot;
        let signed = distance.copysign(away.dot(&side));
        let normal = if distance > 0.0 { away / signed } else { side / side.norm() };
        result.distance.push(signed);
        result.foot.push(foot);
        result.normal.push(normal);
        result.section.push(running);
        result.curve.push(on);
        result.parameter.push(parameters[i][on]);
    }
    result
}

/// A tolerance a fit can meet, in chords of the outline ([`ChordFrame`]):
/// from the decimals of the coordinates (an outline's precision: 0 is whole
/// numbers), never read again from points that may have been turned or
/// scaled since they were rounded, and the noise of the points.
pub fn default_tolerance(coordinates: &[Vec2], precision: i32) -> f64 {
    ChordFrame::of(coordinates).per_chord(library_default_tolerance(coordinates, Some(precision)))
}

/// [`default_tolerance`] and which of its rules set it: the last decimal
/// of the file, the noise of the points or the airfoil's size (its chord).
pub fn default_tolerance_and_source(coordinates: &[Vec2], precision: i32) -> (f64, ToleranceSource) {
    let (tolerance, source) = bspline_varpro::airfoil::default_tolerance_and_source(coordinates, Some(precision));
    (ChordFrame::of(coordinates).per_chord(tolerance), source)
}

#[cfg(test)]
mod tests {
    /// A junction fitted G2 or higher whose κ (G2) or dκ/ds (G3) jumps
    /// past the solver's resolution of their size there contradicts its
    /// continuity; one fitted lower, or with jumps of a fit's size, does
    /// not.
    #[test]
    fn a_jump_contradicts_the_continuity_fitted() {
        use super::{JunctionReport, JunctionSize, Jump};
        let at = |size: JunctionSize| {
            move |dk: f64, dks: f64| JunctionReport { gap: 0.0, tangent_angle_deg: 0.0, curvature_jump: dk, curvature_slope_jump: dks, size: Some(size) }
        };
        let j = at(JunctionSize::default());
        // As fitted: G2 jumps of 1e-10 in κ, and dκ/ds free to jump.
        assert_eq!(j(1e-10, 2e3).contradicts(2), None);
        assert_eq!(j(1e-10, 3e-8).contradicts(3), None);
        assert_eq!(j(0.42, 0.0).contradicts(2), Some(Jump::Curvature(0.42)));
        assert_eq!(j(0.42, 5.0).contradicts(3), Some(Jump::Curvature(0.42)), "κ first");
        assert_eq!(j(0.0, 5.0).contradicts(3), Some(Jump::CurvatureSlope(5.0)));
        assert_eq!(j(0.42, 5.0).contradicts(1), None, "G1 lets κ jump");
        // On a chord of 1000 a jump of 1e-6 in κ is 1e-3 on a unit chord,
        // which a report gives.
        assert_eq!(j(1e-3, 0.0).contradicts(2), Some(Jump::Curvature(1e-3)));
        assert_eq!(j(1e-6, 0.0).contradicts(2), None);
        assert_eq!(j(f64::NAN, f64::NAN).contradicts(3), None);
        // A size not measured is taken as none.
        assert_eq!(JunctionReport { size: None, ..j(0.42, 0.0) }.contradicts(2), Some(Jump::Curvature(0.42)));
        // At a sharp nose, fitted G3 (E904 of the airfoil library): κ 1e3
        // and dκ/ds 3.2e5 on both sides, which rounding leaves 7.4e-4 apart,
        // a jump of 2.3e-9 of it.
        let nose = at(JunctionSize { curvature: 1.034082e3, curvature_slope: 3.222160e5 });
        assert_eq!(nose(2e-9, 7.4e-4).contradicts(3), None);
        // A jump of a thousandth of it is one.
        assert_eq!(nose(0.0, 322.0).contradicts(3), Some(Jump::CurvatureSlope(322.0)));
        assert_eq!(nose(1.03, 0.0).contradicts(3), Some(Jump::Curvature(1.03)));
        // A size not a number judges as 1.
        let none = at(JunctionSize { curvature: f64::NAN, curvature_slope: f64::INFINITY });
        assert_eq!(none(0.42, 0.0).contradicts(2), Some(Jump::Curvature(0.42)));
    }

    /// The sizes at a junction are the larger of its two sides', measured
    /// where the curves meet.
    #[test]
    fn a_junction_is_sized_by_its_larger_side() {
        use bspline_varpro::{BSpline, Vec2};
        // A bend, then a curve almost straight on from where it ends.
        let bend = BSpline::uniform(3, vec![Vec2::new(0.0, 0.0), Vec2::new(0.3, 0.2), Vec2::new(0.6, 0.1), Vec2::new(1.0, 0.0)]).unwrap();
        let flat = BSpline::uniform(3, vec![Vec2::new(1.0, 0.0), Vec2::new(1.4, -0.1), Vec2::new(1.8, -0.2), Vec2::new(2.2, -0.3)]).unwrap();
        let sizes = super::junction_sizes(&[bend.clone(), flat.clone()], 1.0);
        assert_eq!(sizes.len(), 1);
        let (ka, sa) = bend.curvature_and_slope(bend.domain().1);
        let (kb, sb) = flat.curvature_and_slope(flat.domain().0);
        assert!(ka.abs() > kb.abs() && sa.abs() > 0.0, "{ka} {kb}");
        assert_eq!(sizes[0], super::JunctionSize { curvature: ka.abs().max(kb.abs()), curvature_slope: sa.abs().max(sb.abs()) });
    }

    use super::*;
    use crate::models::{ContinuityMode, OptimizationConfig, SplineConfig};
    use crate::optimize::{run_optimization, RawResult, Unmonitored};

    fn to_fit(raw: RawResult, degree: usize) -> FitResult {
        let section_knots = raw.knots().unwrap();
        FitResult {
            section_control_points: raw.section_control_points,
            degree,
            final_error: raw.error,
            num_iterations: raw.iterations,
            num_evaluations: raw.evaluations,
            elapsed_seconds: 0.0,
            converged: raw.success,
            cancelled: false,
            section_knots,
            report: None,
            rms_error: raw.rms_error,
            message: raw.message,
        }
    }

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs()
    }

    /// Each foot point says the curve it lies on and its parameter there,
    /// and the rounding of the data is half the last decimal in x and y.
    #[test]
    fn a_foot_knows_its_curve_and_parameter() {
        let airfoil = crate::optimize::tests::naca2412();
        let fit = to_fit(run_optimization(&SplineConfig::default(), &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap(), 5);
        let curves = fit.curves();
        let feet = foot_points(&airfoil.coordinates, &curves);
        assert_eq!((feet.curve.len(), feet.parameter.len()), (airfoil.coordinates.len(), airfoil.coordinates.len()));
        for i in 0..airfoil.coordinates.len() {
            assert!((curves[feet.curve[i]].point(feet.parameter[i]) - feet.foot[i]).norm() < 1e-12, "point {i}");
        }
        // A closed trailing edge lies on the first and the last curve alike:
        // the first point goes to the first, the last to the last, and the
        // curves follow on between them.
        assert!(airfoil.coordinates[0] == airfoil.coordinates[airfoil.coordinates.len() - 1], "a closed trailing edge");
        assert!(feet.curve.windows(2).all(|w| w[0] <= w[1]), "{:?}", feet.curve);
        assert_eq!((feet.curve.first(), feet.curve.last()), (Some(&0), Some(&(curves.len() - 1))));
        assert!((rounding_of_decimals(6) - 0.5 * 2f64.sqrt() * 1e-6).abs() < 1e-20);
        assert_eq!(rounding_of_decimals(i32::MIN), f64::INFINITY);
    }

    #[test]
    fn reference_reports() {
        let airfoil = crate::optimize::tests::naca2412();
        assert_eq!(default_tolerance(&airfoil.coordinates, 6), 1e-6);
        let config = crate::optimize::tests::reference_config();
        let options = OptimizationConfig::default();
        let fit = to_fit(run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap(), 5);
        let r = fit_report(&airfoil.sections, &fit, Some(6), None);
        assert!(close(r.max_deviation, 4.509e-6, 1e-3), "{}", r.max_deviation);
        assert!(close(r.rms_deviation, 8.889e-7, 1e-3), "{}", r.rms_deviation);
        let f = r.fairness.as_ref().unwrap();
        assert_eq!(f.curvature_extrema, 5);
        // The worst point is the outline's point of the largest deviation,
        // which gives its x and side; the inflections are those the
        // profile marks.
        let worst = r.worst_point.unwrap();
        let curves = fit.curves();
        let distances = bspline_varpro::diagnostics::distance_to_curves(&airfoil.coordinates, &curves);
        assert_eq!(distances[worst].to_bits(), r.max_deviation.to_bits());
        assert!(distances[..worst].iter().all(|&d| d < r.max_deviation));
        assert_eq!((worst, crate::geometry::side_of(&airfoil.coordinates, worst)), (46, crate::geometry::Side::Upper));
        assert_eq!(f.inflections, Some(0));
        assert_eq!(bspline_varpro::diagnostics::curvature_inflections(&curves).len(), 0);
        assert!(close(f.leading_edge_radius.unwrap(), 0.015698, 1e-3));
        let s = r.shape.unwrap();
        // Along the chord from the point farthest from the trailing edge,
        // which is 0.0016 above the mean line's start on this cambered nose
        // and turns the chord by 0.09 degrees: Python measured from the
        // horizontal through the trailing edge, 2.000 % at 40.65 %.
        assert!(close(s.max_thickness, 0.120047, 1e-4) && close(s.max_thickness_x, 0.29873, 1e-3), "{s:?}");
        assert!(close(s.max_camber, 0.019069, 1e-3) && close(s.max_camber_x, 0.41672, 1e-3), "{s:?}");
        assert_eq!(r.summary_line(), "max deviation 4.51e-06, RMS 8.89e-07, 49 control points");
        // As text: the title, a tab between label and value, the junction table.
        let text = r.text("NACA 2412");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "NACA 2412");
        assert_eq!(lines[1], "Max orthogonal deviation\t4.509e-06");
        assert!(lines.contains(&"Control points (chain)\t49"), "{text}");
        assert!(lines.contains(&"Junction\tGap\tTangent angle\tΔκ\tΔ dκ/ds"), "{text}");
        assert!(text.ends_with('\n'));

        let config = SplineConfig { continuity: ContinuityMode::G2, geometric_continuity: false, ..crate::optimize::tests::reference_config() };
        let options = OptimizationConfig { optimizer: crate::models::OptimizerType::DirectLsq, ..options };
        let fit = to_fit(run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap(), 5);
        let r = fit_report(&airfoil.sections, &fit, Some(6), None);
        assert!(close(r.max_deviation, 4.313e-5, 1e-3), "{}", r.max_deviation);
        assert!(close(r.rms_deviation, 8.747e-6, 1e-3), "{}", r.rms_deviation);
        // 8 in Python, which counted each section on its own and so missed
        // the leading edge's peak (κ = 70.86) on the junction; the curve as
        // one piece has 9.
        assert_eq!(r.fairness.as_ref().unwrap().curvature_extrema, 9);

        // A cambered airfoil whose lower side turns from convex at the nose
        // to concave: one inflection, on the lower side.
        let points: Vec<Vec2> = bspline_varpro::airfoil::Naca4::new("6409", true)
            .unwrap()
            .points(81)
            .iter()
            .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
            .collect();
        let airfoil = crate::geometry::AirfoilData::new(points, 2, "naca6409", "NACA 6409", 6).unwrap();
        let reference = crate::optimize::tests::reference_config();
        let fit = to_fit(run_optimization(&reference, &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap(), 5);
        let r = fit_report(&airfoil.sections, &fit, Some(6), None);
        assert_eq!(r.fairness.unwrap().inflections, Some(1));
        assert_eq!(bspline_varpro::diagnostics::curvature_inflections(&fit.curves())[0].0, 1, "on the lower section");
    }

    /// The curvature measures do not depend on the end the points are
    /// listed from: the same curves listed the other way measure the same
    /// (their junctions in the other order), and a file listed clockwise
    /// fits to a curve that measures as the one listed counterclockwise.
    /// Every figure is a size (|κ|, |Δκ|, |Δ dκ/ds|) or a count of places.
    #[test]
    fn curvature_measures_are_the_same_either_way_round() {
        let points: Vec<Vec2> = bspline_varpro::airfoil::Naca4::new("6409", true)
            .unwrap()
            .points(41)
            .iter()
            .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
            .collect();
        let back: Vec<Vec2> = points.iter().rev().copied().collect();
        let config = SplineConfig { num_control_points: 12, ..Default::default() };
        let fitted = |points: Vec<Vec2>| {
            let airfoil = crate::geometry::AirfoilData::new(points, 2, "naca6409", "NACA 6409", 6).unwrap();
            let fit = to_fit(run_optimization(&config, &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap(), config.degree);
            (fit_report(&airfoil.sections, &fit, Some(6), None).fairness.unwrap(), fit.curves())
        };
        let ((f, curves), (b, _)) = (fitted(points), fitted(back));
        let reversed: Vec<BSpline> = curves
            .iter()
            .rev()
            .map(|c| BSpline {
                knots: c.knots.iter().rev().map(|t| 1.0 - t).collect(),
                control_points: c.control_points.iter().rev().copied().collect(),
                ..c.clone()
            })
            .collect();
        let (same, other) = (fairness_report(&curves, 5, 1.0).unwrap(), fairness_report(&reversed, 5, 1.0).unwrap());
        for (a, b, exact) in [(&same, &other, true), (&f, &b, false)] {
            // The curves listed the other way measure to within rounding;
            // a fit of the file listed the other way to within the fit.
            let rel = if exact { 1e-9 } else { 1e-3 };
            assert_eq!((a.curvature_extrema, a.inflections), (b.curvature_extrema, b.inflections));
            assert_eq!(a.inflections, Some(1), "the lower side turns concave");
            assert!(close(a.max_curvature, b.max_curvature, rel) && close(a.max_curvature_slope, b.max_curvature_slope, rel), "{a:?} {b:?}");
            assert!(close(a.roughness, b.roughness, rel) && close(a.leading_edge_radius.unwrap(), b.leading_edge_radius.unwrap(), rel), "{a:?} {b:?}");
            assert_eq!(a.junctions.len(), b.junctions.len());
            for (ja, jb) in a.junctions.iter().zip(b.junctions.iter().rev()) {
                // Jumps of rounding at a G3 junction: alike in size only.
                let near = |x: f64, y: f64, size: f64| (x - y).abs() <= rel * size.max(x.abs()).max(y.abs()) || x.max(y) < 1e-9 * size;
                assert!(near(ja.curvature_jump, jb.curvature_jump, a.max_curvature), "{ja:?} {jb:?}");
                assert!(near(ja.curvature_slope_jump, jb.curvature_slope_jump, a.max_curvature_slope), "{ja:?} {jb:?}");
                assert!(near(ja.tangent_angle_deg, jb.tangent_angle_deg, 1.0) && near(ja.gap, jb.gap, 1.0), "{ja:?} {jb:?}");
            }
        }
    }

    /// A NACA 0012 of 81 points and a fit of it.
    fn naca0012_fit() -> (crate::geometry::AirfoilData, FitResult) {
        let points: Vec<Vec2> = bspline_varpro::airfoil::Naca4::new("0012", true)
            .unwrap()
            .points(41)
            .iter()
            .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
            .collect();
        let airfoil = crate::geometry::AirfoilData::new(points, 2, "naca0012", "NACA 0012", 6).unwrap();
        let config = SplineConfig { num_control_points: 8, ..Default::default() };
        let fit = to_fit(run_optimization(&config, &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap(), config.degree);
        (airfoil, fit)
    }

    /// A report of an older file, without the shape, the worst point, the
    /// inflections and the junctions' sizes, or without its curvature
    /// measures, gets them as the fit's own report has them, measured on the
    /// outline; the shape only when asked, as it is the slow part. What a
    /// report holds is kept, whatever it is: nothing says it was measured
    /// otherwise.
    #[test]
    fn a_report_of_an_older_file_gets_what_it_lacks() {
        let (airfoil, fit) = naca0012_fit();
        let full = fit_report(&airfoil.sections, &fit, Some(6), None);
        assert!(full.worst_point.is_some() && full.fairness.as_ref().unwrap().inflections.is_some());
        assert!(full.fairness.as_ref().unwrap().junctions.iter().all(|j| j.size.is_some()));
        assert!(!full.lacks_curvature() && !full.lacks_shape());
        let mut old = full.clone();
        old.worst_point = None;
        old.fairness.as_mut().unwrap().inflections = None;
        old.fairness.as_mut().unwrap().junctions[0].size = None;
        old.shape = None;
        old.shape_measured = false;
        assert!(old.lacks_curvature() && old.lacks_shape());
        let curves = fit.curves();
        let mut quick = old.clone();
        assert!(quick.complete(&airfoil.coordinates, &curves, fit.degree, false).is_none());
        assert!(!quick.lacks_curvature() && quick.lacks_shape());
        assert_eq!(quick, Report { shape: None, shape_measured: false, ..full.clone() });
        let shape = old.complete(&airfoil.coordinates, &curves, fit.degree, true);
        assert_eq!(old, full);
        assert_eq!(shape.as_ref().map(ShapeReport::of), full.shape);
        // Without curvature measures (as the import of formats 1 and 2
        // leaves them out): all of them.
        let mut none = Report { fairness: None, ..full.clone() };
        assert!(none.lacks_curvature());
        none.complete(&airfoil.coordinates, &curves, fit.degree, true);
        assert_eq!(none, full);
        // What it holds is kept.
        let mut kept = full.clone();
        kept.worst_point = Some(3);
        let stale = kept.fairness.as_mut().unwrap();
        (stale.inflections, stale.curvature_extrema) = (Some(7), 99);
        kept.shape.as_mut().unwrap().max_camber = 0.5;
        let before = kept.clone();
        assert!(kept.complete(&airfoil.coordinates, &curves, fit.degree, true).is_none());
        assert_eq!(kept, before);
        // A report completed elsewhere gives this one what it lacks, and
        // nothing else.
        let mut adopting = Report { worst_point: None, shape: None, shape_measured: false, ..before.clone() };
        adopting.fairness.as_mut().unwrap().junctions[0].size = None;
        assert_eq!(adopting.adopt(&full), Adopted { curvature: true, shape: true });
        assert_eq!(adopting, Report { worst_point: full.worst_point, shape: full.shape, ..before.clone() });
        assert_eq!(adopting.clone().adopt(&full), Adopted::default(), "nothing left to take");
        let mut bare = Report { fairness: None, ..full.clone() };
        assert_eq!(bare.adopt(&quick), Adopted { curvature: true, shape: false });
        assert_eq!(bare, full);
        let mut shapeless = Report { shape: None, shape_measured: false, ..full.clone() };
        assert_eq!(shapeless.adopt(&full), Adopted { curvature: false, shape: true });
    }

    /// A diverged fit, its control points no numbers, has no worst point and
    /// no inflections. Its deviation is infinite, as the tolerance search
    /// measures it, so it misses every tolerance, on its own cut and on
    /// another; and its report is the same as itself, though its curvature
    /// measures are no numbers.
    #[test]
    fn a_diverged_fit_has_no_worst_point_and_no_inflections() {
        let (airfoil, mut fit) = naca0012_fit();
        for c in fit.section_control_points.iter_mut().flatten() {
            *c = Vec2::repeat(f64::NAN);
        }
        let r = fit_report(&airfoil.sections, &fit, Some(6), Some(1e-3));
        assert_eq!((r.worst_point, r.fairness.as_ref().unwrap().inflections), (None, Some(0)));
        // It lacks nothing to measure: no worst point is there to find.
        assert!(!r.lacks_curvature());
        let searched = bspline_varpro::chain::chain_deviations(&chain_data(&airfoil.sections), &fit.curves());
        assert!(searched.iter().all(|&d| d == f64::INFINITY));
        assert_eq!((r.max_deviation, r.rms_deviation), (f64::INFINITY, f64::INFINITY));
        assert_eq!(r.section_max_deviation, [f64::INFINITY; 2]);
        assert_eq!(r.within_tolerance(), Some(false));
        let rms = fit_report_for(&airfoil.sections, &fit, Some(6), Some(1e-3), ToleranceMetric::RmsDeviation);
        assert_eq!(rms.within_tolerance(), Some(false));
        let points = airfoil.coordinates.clone();
        let other_cut = vec![points[..=10].to_vec(), points[10..30].to_vec(), points[29..].to_vec()];
        let other = fit_report(&other_cut, &fit, Some(6), Some(1e-3));
        assert_eq!((other.max_deviation, other.worst_point), (f64::INFINITY, None));
        assert_eq!(other.section_max_deviation, [f64::INFINITY; 2]);
        assert!(r != r.clone() && r.same(&r.clone()), "the report holds a NaN, and is the same as itself all the same");
        assert!(!r.same(&fit_report(&airfoil.sections, &naca0012_fit().1, Some(6), Some(1e-3))));
    }

    /// The worst point is the outline's point also where a junction point is
    /// no number, which the chain then has twice: after it every index
    /// would be one too high, the last one past the outline.
    #[test]
    fn the_worst_point_is_the_outlines_point_past_a_junction_that_is_no_number() {
        let (airfoil, fit) = naca0012_fit();
        let mut points = airfoil.coordinates.clone();
        let (n, nose) = (points.len(), crate::geometry::tests::indices(&airfoil.junctions)[0]);
        points[nose] = Vec2::repeat(f64::NAN);
        points[n - 1].y -= 0.01;
        let sections = vec![points[..=nose].to_vec(), points[nose..].to_vec()];
        assert_eq!(chain_data(&sections).len(), n + 1, "the chain has the junction point twice");
        let r = fit_report(&sections, &fit, Some(6), None);
        assert_eq!(r.worst_point, Some(n - 1));
        assert_eq!(crate::geometry::side_of(&airfoil.coordinates, n - 1), crate::geometry::Side::Lower);
        assert_eq!(worst_point(&points, &fit.curves()), Some(n - 1));
    }

    /// At a junction inserted between two points the report counts the
    /// outline's points alone: the inserted point is none of them, so the
    /// RMS is over the outline's points, and the worst point (also one past
    /// the junction) is the outline's index.
    #[test]
    fn the_report_counts_the_outlines_points_past_an_inserted_junction() {
        let points = crate::geometry::tests::naca0012_without_nose();
        let n = points.len();
        let airfoil = crate::geometry::AirfoilData::new(points.clone(), 2, "", "", 6).unwrap();
        assert!(matches!(airfoil.junctions[0], crate::geometry::Place::Inserted { after: 79, .. }));
        let config = SplineConfig { num_control_points: 8, ..Default::default() };
        let fit = to_fit(run_optimization(&config, &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap(), config.degree);
        assert_eq!(chain_data(&airfoil.sections), points);
        let r = fit_report(&airfoil.sections, &fit, Some(6), None);
        let (_, deviation) = deviations(&points, &fit.curves());
        // Per chord: its leading edge is the inserted point, a little ahead
        // of x 0, so the chord is not 1.
        let frame = ChordFrame::of(&points);
        let rms = (deviation.iter().map(|&d| frame.per_chord(d) * frame.per_chord(d)).sum::<f64>() / n as f64).sqrt();
        assert_eq!((r.rms_deviation, r.worst_point), (rms, worst_point(&points, &fit.curves())));
        // Moved off, the last point is the worst, by its own index.
        let mut moved = points.clone();
        moved[n - 1].y -= 0.01;
        let sections = crate::geometry::split_at(&moved, &airfoil.junctions);
        assert_eq!(fit_report(&sections, &fit, Some(6), None).worst_point, Some(n - 1));
        let mut moved = points.clone();
        moved[80].y -= 0.01;
        let sections = crate::geometry::split_at(&moved, &airfoil.junctions);
        assert_eq!(fit_report(&sections, &fit, Some(6), None).worst_point, Some(80), "the first point past the junction");
    }

    /// A symmetric fit whose nose bulges out on both sides of its middle
    /// has two leading-edge tops at the same distance; the chord runs
    /// through their middle, so it reports no camber, whichever end the
    /// points are listed from. The first-listed top was the leading edge:
    /// -0.0258 % one way round, +0.0258 % the other.
    #[test]
    fn a_symmetric_fit_has_no_camber_either_way() {
        let points: Vec<Vec2> = bspline_varpro::airfoil::Naca4::new("0012", true)
            .unwrap()
            .points(81)
            .iter()
            .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
            .collect();
        let config = SplineConfig { continuity: ContinuityMode::G0, ..Default::default() };
        let options = OptimizationConfig { optimizer: crate::models::OptimizerType::DirectLsq, ..Default::default() };
        let reversed: Vec<Vec2> = points.iter().rev().copied().collect();
        let shapes: Vec<_> = [points, reversed]
            .into_iter()
            .map(|points| {
                let airfoil = crate::geometry::AirfoilData::new(points, 2, "naca0012", "NACA 0012", 6).unwrap();
                let fit = to_fit(run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap(), 5);
                fit_report(&airfoil.sections, &fit, Some(6), None).shape.unwrap()
            })
            .collect();
        for s in &shapes {
            // Rounding of zero is zero, at the middle of the chord.
            assert_eq!((s.max_camber, s.max_camber_x), (0.0, 0.5), "{s:?}");
            assert!((s.max_thickness - shapes[0].max_thickness).abs() < 1e-10, "{s:?}");
        }
    }

    /// A point whose nearest curve point is a junction is as near both
    /// sections there: its whisker runs on the line from the junction to
    /// the point, on the side of both sections, whichever is listed first
    /// (listed the other way round, the direction of travel and so the
    /// signs turn round). So does a point beyond an open end of the chain;
    /// inside a curve the direction is the curve's normal.
    #[test]
    fn a_foot_on_a_junction_is_on_both_sections() {
        let line = |a: Vec2, b: Vec2| BSpline { degree: 1, knots: bspline_varpro::open_uniform_knots(1, 2).unwrap(), control_points: vec![a, b] };
        let (end, corner, top) = (Vec2::new(1.0, 0.0), Vec2::zeros(), Vec2::new(0.0, 1.0));
        // Beyond the corner, beyond the chain's first point, above the first section.
        let points = [Vec2::new(-0.1, -0.1), Vec2::new(1.1, 0.05), Vec2::new(0.5, 0.2)];
        let forward = foot_points(&points, &[line(end, corner), line(corner, top)]);
        let reversed = foot_points(&points, &[line(top, corner), line(corner, end)]);
        for (i, point) in points.iter().enumerate() {
            for feet in [&forward, &reversed] {
                assert!((feet.foot[i] + feet.normal[i] * feet.distance[i] - point).norm() < 1e-15, "{i}: {feet:?}");
                assert!((feet.normal[i].norm() - 1.0).abs() < 1e-15, "{i}: {feet:?}");
            }
            assert!((forward.foot[i] - reversed.foot[i]).norm() < 1e-15, "{i}");
            assert!((forward.distance[i] + reversed.distance[i]).abs() < 1e-15, "{i}");
            assert!((forward.normal[i] + reversed.normal[i]).norm() < 1e-15, "{i}");
        }
        // Outside the turn, so left of both sections as they run.
        assert!(forward.distance[0] < 0.0 && forward.foot[0].norm() < 1e-15, "{forward:?}");
        assert!((forward.normal[0] - Vec2::new(1.0, 1.0) / 2f64.sqrt()).norm() < 1e-15, "{forward:?}");
        assert!((forward.normal[2] - Vec2::new(0.0, 1.0)).norm() < 1e-15 && (forward.distance[2] - 0.2).abs() < 1e-15, "{forward:?}");
    }

    /// The point two sections share is in both: its deviation counts in
    /// each, whichever curve is nearer it. Listed the other way round, each
    /// section's deviation is the same (to rounding of the projection).
    #[test]
    fn a_junction_point_counts_in_both_sections() {
        let a = vec![Vec2::new(1.0, 0.0), Vec2::new(0.5, 0.0), Vec2::new(0.0, 0.0)];
        let b = vec![Vec2::new(0.0, 0.0), Vec2::new(0.5, 0.0), Vec2::new(1.0, -0.02)];
        // Both curves end 0.01 above the shared point, the second nearer it
        // (where the point counted in the second section alone).
        let curves = vec![vec![Vec2::new(1.0, 0.0), Vec2::new(0.0, 0.01)], vec![Vec2::new(0.0, 0.01), Vec2::new(1.0, -0.03)]];
        let fit = |curves: Vec<Vec<Vec2>>| FitResult {
            section_knots: crate::models::open_uniform_sections(1, &curves).unwrap(),
            section_control_points: curves,
            degree: 1,
            final_error: 0.0,
            num_iterations: 0,
            num_evaluations: 0,
            elapsed_seconds: 0.0,
            converged: true,
            cancelled: false,
            report: None,
            rms_error: 0.0,
            message: String::new(),
        };
        let r = fit_report(&[a.clone(), b.clone()], &fit(curves.clone()), None, None);
        // In chords of the outline, whose trailing edge is 0.01 below its
        // nose.
        let chord = ChordFrame::of(&[a.clone(), b[1..].to_vec()].concat()).length;
        assert!((chord - 1.0001f64.sqrt()).abs() < 1e-15, "{chord}");
        let junction = (0..2).map(|s| project(&[Vec2::zeros()], &fit(curves.clone()).curves()[s])[0].1).fold(f64::INFINITY, f64::min) / chord;
        assert!(junction > 0.0099 && r.section_max_deviation.iter().all(|&d| d == junction), "{:?} {junction}", r.section_max_deviation);
        let backwards = |p: &[Vec2]| p.iter().rev().copied().collect::<Vec<_>>();
        let reversed = fit_report(&[backwards(&b), backwards(&a)], &fit(curves.iter().rev().map(|c| backwards(c)).collect()), None, None);
        for (x, y) in reversed.section_max_deviation.iter().rev().zip(&r.section_max_deviation) {
            assert!((x - y).abs() < 1e-15, "{:?} {:?}", reversed.section_max_deviation, r.section_max_deviation);
        }
    }

    /// A radius of 0 is a sharp leading edge, and the report says so; no
    /// radius, no row.
    #[test]
    fn a_sharp_leading_edge_is_reported_as_sharp() {
        let fairness = |radius: Option<f64>| FairnessReport {
            curvature_extrema: 1,
            inflections: None,
            roughness: 1.0,
            max_curvature_slope: 1.0,
            max_curvature: 1.0,
            junctions: vec![],
            leading_edge_radius: radius,
        };
        let report = |radius: Option<f64>| Report {
            max_deviation: 1e-6,
            worst_point: None,
            rms_deviation: 1e-7,
            section_max_deviation: vec![1e-6],
            control_points: 10,
            section_control_points: vec![10],
            section_interior_knots: vec![4],
            degree: 5,
            tolerance: None,
            tolerance_metric: ToleranceMetric::MaxDeviation,
            precision_floor: None,
            fairness: Some(fairness(radius)),
            shape: None,
            shape_measured: true,
        };
        let row = |radius: Option<f64>| report(radius).rows().into_iter().find(|r| r.label == "Leading-edge radius").map(|r| r.value);
        assert_eq!(row(Some(0.0)).as_deref(), Some("sharp"));
        assert_eq!(row(Some(0.0157)).as_deref(), Some("0.0157"));
        assert_eq!(row(Some(f64::INFINITY)).as_deref(), Some("inf"));
        assert_eq!(row(None), None);
    }
}
