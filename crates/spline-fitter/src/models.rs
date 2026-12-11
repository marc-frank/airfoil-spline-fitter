//! Fit settings and results.

use std::fmt;

use bspline_varpro::{minimum_control_points as section_minimums, BSpline, KnotPlacement};

use crate::analysis::Report;
use crate::geometry::{Seam, Split};
use crate::{bail, Result, Vec2};

/// Continuity order linked across junctions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ContinuityMode {
    G0,
    G1,
    G2,
    G3,
}

impl ContinuityMode {
    pub const ALL: [ContinuityMode; 4] = [Self::G0, Self::G1, Self::G2, Self::G3];

    pub fn order(self) -> usize {
        self as usize
    }

    pub fn from_order(order: usize) -> Self {
        Self::ALL[order.min(3)]
    }

    /// Lowest degree that can carry this continuity.
    pub fn minimum_degree(self) -> usize {
        self.order().max(1)
    }

    /// The stored name: `G0`..`G3`.
    pub fn name(self) -> &'static str {
        ["G0", "G1", "G2", "G3"][self.order()]
    }

    /// `G0`..`G3` (case-insensitive), else `G1`.
    pub fn parse_or_default(text: &str) -> Self {
        Self::ALL.into_iter().find(|m| m.name().eq_ignore_ascii_case(text)).unwrap_or(Self::G1)
    }
}

/// Fewest control points per section for junctions of the given orders:
/// a section needs room for the conditions at both of its ends.
pub fn minimum_control_points(orders: &[usize], degree: usize) -> usize {
    section_minimums(orders, degree).into_iter().max().unwrap_or(degree + 1)
}

/// Fitting method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OptimizerType {
    /// Levenberg-Marquardt variable projection.
    VarPro,
    /// A single constrained least-squares solve.
    DirectLsq,
}

impl OptimizerType {
    pub const ALL: [OptimizerType; 2] = [Self::VarPro, Self::DirectLsq];

    /// The stored value.
    pub fn value(self) -> &'static str {
        match self {
            Self::VarPro => "gn-varpro",
            Self::DirectLsq => "direct-lsq",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::VarPro => "VarPro LM",
            Self::DirectLsq => "Direct LSQ",
        }
    }

    pub fn tooltip(self) -> &'static str {
        match self {
            Self::VarPro => {
                "Levenberg-Marquardt Variable Projection (bspline-varpro).\n\
                 Tolerance mode: fewest control points within a maximum\n\
                 orthogonal deviation, non-uniform knots.\n\
                 Geometric (G) or parametric (C) continuity per junction.\n\
                 Recommended for CAD-quality results."
            }
            Self::DirectLsq => {
                "Direct LSQ: a single solve, no iteration.\n\
                 One constrained least-squares solve on uniform knots, with the\n\
                 data parameters taken from the point spacing (Parameterization).\n\
                 Parametric continuity; junctions fixed or free (Advanced).\n\
                 Fastest, but less accurate than VarPro LM."
            }
        }
    }

    /// The type of a stored value, mapping retired optimizers to VarPro.
    /// Returns the type and whether the value was known.
    pub fn from_value(value: &str) -> (Self, bool) {
        match value.to_lowercase().as_str() {
            "gn-varpro" | "hierarchical-lsq" => (Self::VarPro, true),
            "direct-lsq" | "constrained-lsq" => (Self::DirectLsq, true),
            "orthogonal-lsq" | "param-opt" | "bfgs" | "slsqp" | "l-bfgs-b" | "cg" | "tnc" | "powell" | "nelder-mead" | "cobyla" | "de"
            | "da" | "bh" => (Self::VarPro, true),
            _ => (Self::VarPro, false),
        }
    }
}

impl fmt::Display for OptimizerType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Spline shape settings.
#[derive(Debug, Clone, PartialEq)]
pub struct SplineConfig {
    pub degree: usize,
    pub num_control_points: usize,
    pub num_sections: usize,
    pub continuity: ContinuityMode,
    /// Geometric (G) instead of parametric (C) continuity.
    pub geometric_continuity: bool,
    /// Per-junction continuity (`G2`, `C1`, ...), overriding the above.
    pub junction_continuity: Vec<String>,
    /// Every section is one Bezier curve: a single span, its control points
    /// one more than its degree. The two are set together, and a tolerance
    /// search raises and lowers the degree with the count, so each of its
    /// fits is Bezier too.
    pub bezier: bool,
    /// Join with G0 (C0) a junction that sits on a corner of the data,
    /// whatever continuity is set for it: for two sections, a sharp nose.
    /// The section count alone places the junctions. In a run it says the
    /// corners were looked at; the run's continuity is then the one fitted
    /// ([`Self::as_fitted`]).
    pub split_at_corners: bool,
}

impl Default for SplineConfig {
    fn default() -> Self {
        SplineConfig {
            degree: 5,
            num_control_points: 10,
            num_sections: 2,
            continuity: ContinuityMode::G3,
            geometric_continuity: true,
            junction_continuity: vec![],
            bezier: false,
            split_at_corners: true,
        }
    }
}

impl SplineConfig {
    /// Checks the settings and normalizes the per-junction entries.
    pub fn validated(mut self) -> Result<Self> {
        let s = self.num_sections;
        if s < 1 {
            bail!("num_sections must be >= 1, got {s}");
        }
        if self.bezier && self.num_control_points != self.degree + 1 {
            bail!("A Bezier curve of degree {} has {} control points, got {}", self.degree, self.degree + 1, self.num_control_points);
        }
        self.junction_continuity = self.junction_continuity.iter().map(|j| j.trim().to_uppercase()).collect();
        let minimum = self.continuity.minimum_degree();
        if s > 1 && self.junction_continuity.is_empty() && self.degree < minimum {
            bail!("{} continuity requires degree >= {minimum}, got {}", self.continuity.name(), self.degree);
        }
        if !self.junction_continuity.is_empty() {
            if self.junction_continuity.len() != s - 1 {
                bail!("{s} sections have {} junction(s), but {} continuity entries were given", s - 1, self.junction_continuity.len());
            }
            for spec in &self.junction_continuity {
                let bytes = spec.as_bytes();
                if bytes.len() != 2 || !b"CG".contains(&bytes[0]) || !b"0123".contains(&bytes[1]) {
                    bail!("Invalid junction continuity {}; use e.g. G2 or C1", bspline_varpro::numfmt::quoted(spec));
                }
                let digit = (bytes[1] - b'0') as usize;
                if digit > self.degree {
                    bail!("{spec} continuity requires degree >= {digit}");
                }
            }
        }
        Ok(self)
    }

    /// How an outline is cut into sections for these settings.
    pub fn split(&self) -> Split {
        Split { sections: self.num_sections, corners: self.split_at_corners, least: 0 }
    }

    /// The continuity set for every junction (the `num_sections - 1` the
    /// section count places): `G2`, `C1`, ... One that sits on a corner is
    /// joined with G0 whatever this says ([`Self::seam_specs`]).
    pub fn junction_specs(&self) -> Vec<String> {
        if !self.junction_continuity.is_empty() {
            return self.junction_continuity.clone();
        }
        let kind = if self.geometric_continuity { 'G' } else { 'C' };
        vec![format!("{kind}{}", self.continuity.order()); self.num_sections.saturating_sub(1)]
    }

    /// The continuity of every junction of an outline cut for these
    /// settings: `G0` at a corner of the data (`C0` with parametric
    /// continuity), else that of the layout junction it is.
    pub fn seam_specs(&self, seams: &[Seam]) -> Vec<String> {
        let layout = self.junction_specs();
        let corner = format!("{}0", if self.geometric_continuity { 'G' } else { 'C' });
        seams.iter().map(|s| s.layout.filter(|_| !s.corner).and_then(|k| layout.get(k)).cloned().unwrap_or_else(|| corner.clone())).collect()
    }

    /// The settings as a run that fitted an outline cut for them saves
    /// them: with the continuity the curve has. A junction on a corner is
    /// joined with G0 whatever the settings say, and the run says so:
    /// - junctions that all have one continuity: that is its `continuity`,
    ///   and it has no list (two sections at a sharp nose: `G0`);
    /// - else every junction has in `junction_continuity` what the curve
    ///   has there (`G3, G0, G3` for four sections at a sharp nose).
    ///
    /// Without a corner they are the settings as they are. Fitting the same
    /// outline with the result gives the same curve, and the result of the
    /// result is the same. (A corner beside the layout's junctions, of an
    /// airfoil of a project written while corners cut the outline
    /// themselves, has no place in the list: the settings then stay.)
    pub fn as_fitted(&self, seams: &[Seam]) -> SplineConfig {
        if !seams.iter().any(|s| s.corner) {
            return self.clone();
        }
        let specs = self.seam_specs(seams);
        let mode = |spec: &str| ContinuityMode::from_order(spec[1..].parse().unwrap_or(0));
        if let Some(one) = specs.first().filter(|first| specs.iter().all(|s| s == *first)) {
            return SplineConfig { continuity: mode(one), geometric_continuity: one.starts_with('G'), junction_continuity: vec![], ..self.clone() };
        }
        // Per junction of the layout: what the seam that stands for it has.
        let mut layout = self.junction_specs();
        for (seam, spec) in seams.iter().zip(&specs) {
            if let Some(slot) = seam.layout.and_then(|k| layout.get_mut(k)) {
                *slot = spec.clone();
            }
        }
        if layout == self.junction_specs() {
            return self.clone();
        }
        SplineConfig { junction_continuity: layout, ..self.clone() }
    }

    /// Orders of the junctions.
    pub fn junction_orders(&self) -> Vec<usize> {
        self.junction_specs().iter().map(|s| s[1..].parse().unwrap_or(0)).collect()
    }

    pub fn minimum_control_points(&self) -> usize {
        minimum_control_points(&self.junction_orders(), self.degree)
    }

    /// The continuity label of the configuration: the per-junction specs
    /// joined by `, `, else the mode name.
    pub fn continuity_label(&self) -> String {
        let specs = self.junction_specs();
        if specs.is_empty() {
            self.continuity.name().to_string()
        } else {
            specs.join(", ")
        }
    }
}

/// Start parameters of Direct LSQ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Parameterization {
    #[default]
    Centripetal,
    ArcLength,
}

impl Parameterization {
    pub fn value(self) -> &'static str {
        match self {
            Self::Centripetal => "centripetal",
            Self::ArcLength => "arc_length",
        }
    }

    pub fn from_value(value: &str) -> Result<Self> {
        match value {
            "centripetal" => Ok(Self::Centripetal),
            "arc_length" => Ok(Self::ArcLength),
            _ => bail!("parameterization must be 'centripetal' or 'arc_length', got {}", bspline_varpro::numfmt::quoted(value)),
        }
    }
}

pub fn placement_value(p: KnotPlacement) -> &'static str {
    match p {
        KnotPlacement::Uniform => "uniform",
        KnotPlacement::Free => "free",
    }
}

pub fn placement_from_value(value: &str) -> Result<KnotPlacement> {
    match value {
        "uniform" => Ok(KnotPlacement::Uniform),
        "free" => Ok(KnotPlacement::Free),
        _ => bail!("knot_placement must be 'uniform' or 'free', got {}", bspline_varpro::numfmt::quoted(value)),
    }
}

/// What a tolerance limits: the largest orthogonal deviation of a data
/// point from the curve, or their root mean square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToleranceMetric {
    #[default]
    MaxDeviation,
    RmsDeviation,
}

impl ToleranceMetric {
    pub const ALL: [ToleranceMetric; 2] = [Self::MaxDeviation, Self::RmsDeviation];

    /// The stored value.
    pub fn value(self) -> &'static str {
        match self {
            Self::MaxDeviation => "max_deviation",
            Self::RmsDeviation => "rms_deviation",
        }
    }

    pub fn from_value(value: &str) -> Result<Self> {
        match value {
            "max_deviation" => Ok(Self::MaxDeviation),
            "rms_deviation" => Ok(Self::RmsDeviation),
            _ => bail!("tolerance_metric must be 'max_deviation' or 'rms_deviation', got {}", bspline_varpro::numfmt::quoted(value)),
        }
    }

    /// The name as the window shows it.
    pub fn name(self) -> &'static str {
        match self {
            Self::MaxDeviation => "Max deviation",
            Self::RmsDeviation => "RMS deviation",
        }
    }

    /// The metric of orthogonal deviations.
    pub fn of(self, deviations: &[f64]) -> f64 {
        match self {
            Self::MaxDeviation => deviations.iter().copied().fold(0.0, f64::max),
            Self::RmsDeviation if deviations.is_empty() => 0.0,
            Self::RmsDeviation => (deviations.iter().map(|d| d * d).sum::<f64>() / deviations.len() as f64).sqrt(),
        }
    }
}

/// Fitting method settings.
#[derive(Debug, Clone, PartialEq)]
pub struct OptimizationConfig {
    pub optimizer: OptimizerType,
    /// Fit the junction positions (else they stay at the section split points).
    pub optimize_le_position: bool,
    /// Weight of the curve's parametric bending against the mean squared
    /// distance of the points in VarPro fits (`ChainOptions::smoothing`):
    /// without unit, the same at any scale, knots, count and number of
    /// points.
    pub smoothing_weight: f64,
    /// Direct LSQ start parameters.
    pub parameterization: Parameterization,
    /// The tolerance of the metric `tolerance_metric`; `None` fits a fixed
    /// count.
    pub tolerance: Option<f64>,
    /// What the tolerance limits.
    pub tolerance_metric: ToleranceMetric,
    /// Uniform knots, or free knots whose positions are unknowns of the fit.
    pub knot_placement: KnotPlacement,
    /// Smallest spacing of free knots, as a fraction of a section (0 to 0.5).
    pub min_knot_gap: f64,
}

impl Default for OptimizationConfig {
    fn default() -> Self {
        OptimizationConfig {
            optimizer: OptimizerType::VarPro,
            optimize_le_position: false,
            smoothing_weight: 5e-12,
            parameterization: Parameterization::Centripetal,
            tolerance: None,
            tolerance_metric: ToleranceMetric::MaxDeviation,
            knot_placement: KnotPlacement::Uniform,
            min_knot_gap: bspline_varpro::MIN_KNOT_GAP,
        }
    }
}

impl OptimizationConfig {
    pub fn validated(self) -> Result<Self> {
        if let Some(t) = self.tolerance.filter(|t| t.is_nan() || *t <= 0.0) {
            bail!("tolerance must be positive, got {}", bspline_varpro::numfmt::shortest(t));
        }
        if !(0.0..=0.5).contains(&self.min_knot_gap) {
            bail!("min_knot_gap must be between 0 and 0.5, got {}", bspline_varpro::numfmt::shortest(self.min_knot_gap));
        }
        Ok(self)
    }
}

/// A fitted spline chain as the application keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct FitResult {
    pub section_control_points: Vec<Vec<Vec2>>,
    pub degree: usize,
    pub final_error: f64,
    pub num_iterations: usize,
    pub num_evaluations: usize,
    pub elapsed_seconds: f64,
    pub converged: bool,
    pub cancelled: bool,
    /// The knot vector of every section, always given: a fit without knots
    /// of its own (Direct LSQ) has them open uniform
    /// ([`open_uniform_sections`]).
    pub section_knots: Vec<Vec<f64>>,
    pub report: Option<Report>,
    /// The RMS distance of the data to the curve. Of most fits the final
    /// error; runs of the Python application measured it apart.
    pub rms_error: f64,
    /// What the fitting library said as it ended ("" when nothing).
    pub message: String,
}

/// Open uniform knot vectors for sections of `degree` with these control
/// points: the knots of a fit that gave none of its own. Fails for a section
/// with no more control points than its degree.
pub fn open_uniform_sections(degree: usize, control_points: &[Vec<Vec2>]) -> Result<Vec<Vec<f64>>> {
    control_points.iter().map(|points| bspline_varpro::open_uniform_knots(degree, points.len())).collect()
}

impl FitResult {
    /// Knot vector of section `i`.
    pub fn knots(&self, i: usize) -> &[f64] {
        &self.section_knots[i]
    }

    /// Whether its control points and knots are curves of its degree. A
    /// fit's are; a project file that was damaged or edited can hold a run
    /// whose are not, and such a run cannot be drawn or measured
    /// ([`Self::knots`] and [`Self::curves`] take them as they are).
    pub fn check(&self) -> crate::Result<()> {
        let sections = self.section_control_points.len();
        if sections == 0 {
            crate::bail!("it has no control points");
        }
        if self.section_knots.len() != sections {
            crate::bail!("it has {sections} sections of control points but not as many knot vectors");
        }
        for (i, (points, knots)) in self.section_control_points.iter().zip(&self.section_knots).enumerate() {
            BSpline::new(self.degree, knots.clone(), points.clone())
                .map_err(|e| crate::Error::new(format!("section {} is no curve of degree {} ({e})", i + 1, self.degree)))?;
        }
        Ok(())
    }

    /// Its curves placed by `map`, a similarity of the plane (as
    /// [`crate::geometry::Chord::place`]): a B-spline is mapped by mapping
    /// its control points, its knots stay. Every measure it holds in chords
    /// (the errors, the report) holds still where the data go with it.
    pub fn place(&mut self, map: impl Fn(Vec2) -> Vec2) {
        for p in self.section_control_points.iter_mut().flatten() {
            *p = map(*p);
        }
    }

    pub fn all_knots(&self) -> Vec<Vec<f64>> {
        self.section_knots.clone()
    }

    /// One curve per section.
    pub fn curves(&self) -> Vec<BSpline> {
        self.section_control_points
            .iter()
            .zip(&self.section_knots)
            .map(|(p, k)| BSpline { degree: self.degree, knots: k.clone(), control_points: p.clone() })
            .collect()
    }

    /// The RMS orthogonal deviation of the report (runs without one: the
    /// RMS error), the measure runs are compared by.
    pub fn rms_deviation(&self) -> f64 {
        self.report.as_ref().map_or(self.rms_error, |r| r.rms_deviation)
    }

    /// Control points per section as one number, as the sidebar sets them:
    /// where the sections differ, the most of any (a section at a corner
    /// takes of the count what its points determine; a tolerance run of an
    /// older project grew each section apart). [`Self::section_counts`]
    /// says each section's.
    pub fn control_points_per_section(&self) -> usize {
        self.section_control_points.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// Control points of the chain, each junction point once.
    pub fn num_control_points(&self) -> usize {
        let sections = self.section_control_points.len();
        self.section_control_points.iter().map(Vec::len).sum::<usize>() + 1 - sections.max(1)
    }

    pub fn section_counts(&self) -> Vec<usize> {
        self.section_control_points.iter().map(Vec::len).collect()
    }
}

/// One record of a fit's error history.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IterationRecord {
    pub iteration: usize,
    pub error: f64,
    pub elapsed_seconds: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings a run saves have the continuity of its curve: G0 at
    /// a junction on a corner.
    #[test]
    fn settings_as_fitted() {
        let (corner, layout) = (|k| Seam { corner: true, layout: k }, |k| Seam { corner: false, layout: Some(k) });
        let list = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let set = SplineConfig::default();
        assert_eq!((set.continuity, set.geometric_continuity, set.split_at_corners), (ContinuityMode::G3, true, true));
        // No corner: the settings.
        assert_eq!(set.as_fitted(&[layout(0)]), set);
        assert_eq!(set.as_fitted(&[]), set);
        // Two sections at a sharp nose: G0. (One section cut there, of a
        // project written while corners cut the outline themselves, too.)
        let g0 = SplineConfig { continuity: ContinuityMode::G0, ..set.clone() };
        assert_eq!(set.as_fitted(&[corner(Some(0))]), g0);
        let one = SplineConfig { num_sections: 1, ..set.clone() };
        assert_eq!(one.as_fitted(&[corner(None)]), SplineConfig { continuity: ContinuityMode::G0, ..one.clone() });
        // Parametric: C0.
        let c3 = SplineConfig { geometric_continuity: false, ..set.clone() };
        let c0 = c3.as_fitted(&[corner(Some(0))]);
        assert_eq!((c0.continuity, c0.geometric_continuity, c0.junction_specs()), (ContinuityMode::G0, false, list(&["C0"])));
        // Four sections: the list of the layout's junctions, the nose G0.
        let four = SplineConfig { num_sections: 4, ..set.clone() };
        let seams = [layout(0), corner(Some(1)), layout(2)];
        let fitted = four.as_fitted(&seams);
        assert_eq!(fitted, SplineConfig { junction_continuity: list(&["G3", "G0", "G3"]), ..four.clone() });
        let listed = SplineConfig { junction_continuity: list(&["G2", "C3", "G1"]), ..four.clone() };
        assert_eq!(listed.as_fitted(&seams).junction_continuity, list(&["G2", "G0", "G1"]));
        // A corner that stands for two junctions of the layout: both.
        assert_eq!(four.as_fitted(&[layout(0), corner(Some(1))]).junction_continuity, list(&["G3", "G0", "G3"]));
        // Of a project written while corners cut the outline themselves: a
        // corner beside the layout's junctions, which the settings cannot
        // name.
        let three = SplineConfig { num_sections: 3, ..set.clone() };
        assert_eq!(three.as_fitted(&[layout(0), corner(None), layout(1)]), three);
        // Fitted again with what was saved: the same junctions, and saved
        // the same.
        for (config, seams) in [(&set, &[corner(Some(0))][..]), (&one, &[corner(None)]), (&c3, &[corner(Some(0))]), (&four, &seams), (&listed, &seams), (&three, &[layout(0), corner(None), layout(1)])] {
            let saved = config.as_fitted(seams);
            assert_eq!(saved.seam_specs(seams), config.seam_specs(seams), "{config:?}");
            assert_eq!(saved.as_fitted(seams), saved, "{config:?}");
            assert!(saved.clone().validated().is_ok(), "{saved:?}");
        }
    }

    #[test]
    fn spline_config_rules() {
        let c = SplineConfig { continuity: ContinuityMode::G2, geometric_continuity: false, degree: 1, ..Default::default() };
        assert_eq!(c.validated().unwrap_err().0, "G2 continuity requires degree >= 2, got 1");
        let c = SplineConfig { num_sections: 3, junction_continuity: vec![" g2".into(), "c1".into()], ..Default::default() };
        let c = c.validated().unwrap();
        assert_eq!(c.junction_specs(), vec!["G2", "C1"]);
        assert_eq!(c.minimum_control_points(), 6);
        let bad = SplineConfig { num_sections: 3, junction_continuity: vec!["G2".into()], ..Default::default() };
        assert_eq!(bad.validated().unwrap_err().0, "3 sections have 2 junction(s), but 1 continuity entries were given");
        assert_eq!(minimum_control_points(&[], 1), 2);
        assert_eq!(minimum_control_points(&[3, 3], 1), 8);
    }
}
