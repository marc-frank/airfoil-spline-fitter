//! Running a fit with the configured method.
//!
//! A fit runs in the units of the airfoil's points; what it takes and gives
//! as lengths is in chords of the outline ([`crate::geometry::ChordFrame`]):
//! the tolerance of a search, the errors of its progress, of its fits and
//! of their search, and the place a search names.

mod direct_lsq;
mod varpro;

use bspline_varpro::chain::shared_junctions;
use bspline_varpro::corners::smoothest_through;
use bspline_varpro::{minimum_control_points, Junction};

use crate::geometry::{AirfoilData, Seam};
use crate::models::{OptimizationConfig, OptimizerType, SplineConfig};
use crate::{bail, Result, Vec2};

/// What a progress update reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateKind {
    /// A residual evaluation; the error is the RMS error.
    Evaluation,
    /// A finished fit of a tolerance search; the error is the tolerance's
    /// metric of its deviations (by default the largest).
    Refit,
}

/// The state of a running fit.
#[derive(Debug, Clone, Copy)]
pub struct Update<'a> {
    pub kind: UpdateKind,
    pub control_points: &'a [Vec<Vec2>],
    pub knots: &'a [Vec<f64>],
    pub degree: usize,
    /// In chords of the airfoil.
    pub error: f64,
    /// Evaluations (residual evaluations, or linear solves) so far.
    pub evaluations: usize,
}

/// Watches a fit; returning `true` asks it to stop (Direct LSQ cannot stop).
pub trait Monitor {
    fn update(&mut self, update: &Update) -> bool;
}

/// A monitor that watches nothing.
pub struct Unmonitored;

impl Monitor for Unmonitored {
    fn update(&mut self, _: &Update) -> bool {
        false
    }
}

/// The outcome of an optimizer.
#[derive(Debug, Clone, PartialEq)]
pub struct RawResult {
    pub section_control_points: Vec<Vec<Vec2>>,
    /// The degree of its curves: the settings', or, of a fit of a Bezier
    /// tolerance search, one less than its control points.
    pub degree: usize,
    /// Knots of every section; open uniform when `None`.
    pub section_knots: Option<Vec<Vec<f64>>>,
    /// The error the run is judged by: the RMS error (Direct LSQ: of its
    /// solve), in chords of the airfoil, as is `rms_error`.
    pub error: f64,
    pub rms_error: f64,
    /// Iterations: evaluations, refits or 1 for Direct LSQ.
    pub iterations: usize,
    pub evaluations: usize,
    pub success: bool,
    pub message: String,
    /// Seconds from the start of the search to the end of this fit (fits
    /// of a tolerance search only).
    pub seconds: Option<f64>,
    /// The other fits of a tolerance search, in the order they ran. Each,
    /// like the result, is the fixed-count fit of its own count.
    pub earlier: Vec<RawResult>,
    /// For the result of a tolerance search: how the search ended.
    pub search: Option<SearchOutcome>,
}

impl RawResult {
    /// The knot vector of every section: its own, else open uniform (a
    /// section with no more control points than its degree has none).
    pub fn knots(&self) -> Result<Vec<Vec<f64>>> {
        match &self.section_knots {
            Some(knots) => Ok(knots.clone()),
            None => crate::models::open_uniform_sections(self.degree, &self.section_control_points),
        }
    }

    /// The fit it is as a run keeps it, ended after `elapsed` seconds
    /// (`cancelled`: cut short, and so not converged), without its report.
    /// A fit without knots of its own (Direct LSQ) gets the open uniform
    /// ones; a section with no more control points than its degree has
    /// none, and is no fit to keep.
    pub fn fit_result(&self, elapsed: f64, cancelled: bool) -> Result<crate::models::FitResult> {
        Ok(crate::models::FitResult {
            section_control_points: self.section_control_points.clone(),
            // Its own: a fit of a Bezier search has the degree of its count.
            degree: self.degree,
            final_error: self.error,
            num_iterations: self.iterations,
            num_evaluations: self.evaluations,
            elapsed_seconds: elapsed,
            converged: self.success && !cancelled,
            cancelled,
            section_knots: self.knots()?,
            report: None,
            rms_error: self.rms_error,
            message: self.message.clone(),
        })
    }

    /// The report of this fit and of each of its earlier fits, in that
    /// order, measured on the sections of `airfoil` it was fitted to, with
    /// the tolerance of `options` (a search's fits against the search's),
    /// as every fit is measured when it is made.
    pub fn reports(&self, options: &crate::models::OptimizationConfig, airfoil: &AirfoilData) -> Result<Vec<crate::analysis::Report>> {
        std::iter::once(self)
            .chain(&self.earlier)
            .map(|r| {
                let fit = r.fit_result(0.0, false)?;
                Ok(crate::analysis::fit_report_for(&airfoil.sections, &fit, Some(airfoil.precision), options.tolerance, options.tolerance_metric))
            })
            .collect()
    }
}

/// How a tolerance search ended.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchOutcome {
    /// Control points per section of the fit it ended on.
    pub count: usize,
    /// That fit's value of the tolerance's metric, in chords.
    pub deviation: f64,
    /// That fit's largest orthogonal deviation, in chords.
    pub max_deviation: f64,
    /// Whether that fit is within the tolerance.
    pub met: bool,
    pub message: String,
    /// Fixed-count fits it ran (the result among them).
    pub fits: usize,
    /// Evaluations of all its fits.
    pub evaluations: usize,
    pub seconds: f64,
}

/// An airfoil's sections as an optimizer fits them: the continuity of
/// every junction, the points of every section and the control points it
/// gets.
///
/// A junction at a corner of the data is G0; the others have the
/// continuity of the layout junction they are. An inserted junction's point
/// ends one section and starts the next, as a shared point does: a fit with
/// fixed junctions passes through it, and one with fitted junctions fits it
/// as it fits the airfoil's points, which holds the junction between the
/// two points it is inserted between. (Left out, a fitted junction of a
/// symmetric outline has optima either side of the axis, and the order of
/// the points picks one: NACA 0012 without its nose point, G3 with 7, 9 or
/// 10 control points 1.8e-1, 5.5e-2 and 3.2e-2 off its mirror image (with
/// the point 7.9e-12, 7.5e-6 and 7.2e-10), a Bezier curve of degree 6 to 15
/// 3.3e-3 to 1.8e-1 off (with the point 7.1e-7 at most).) It is not the
/// airfoil's: the run's error, the report and a search's deviations leave
/// it out, as they do the points added to a short section, but the fit
/// minimises it with them. A section that ends at a
/// corner is as long as the data make it, so its control points follow its
/// points: the configured count, but no more than its points determine
/// (one fewer than it has) and no fewer than its end conditions need. Where
/// even those are more than its points determine, it is fitted to its
/// points and more on the smoothest curve through them
/// ([`smoothest_through`]), so no control point is left to a penalty. The
/// other sections get the configured count, as without corners.
pub(crate) struct Chain {
    /// The points each section is fitted to.
    pub sections: Vec<Vec<Vec2>>,
    /// Continuity of every junction (as a fixed one).
    pub junctions: Vec<Junction>,
    /// Fewest control points of every section, for its end conditions.
    pub need: Vec<usize>,
    /// For a section at a corner: the most control points its points
    /// determine (at least its `need`).
    most: Vec<Option<usize>>,
    /// Which points of the chain (a junction point once) are the airfoil's.
    own: Vec<bool>,
    /// The chord of the airfoil, which lengths are given in.
    pub frame: crate::geometry::ChordFrame,
}

/// The continuity a fit with these settings gives each junction of an
/// outline cut at `seams`: `G2`, `C0`, ... It is what the curve has, so the
/// labels a run shows are those it was fitted with, and [`Chain`] joins its
/// sections by it.
///
/// VarPro joins each junction as set for the layout junction it is, and a
/// corner with G0 (C0 with parametric continuity)
/// ([`SplineConfig::seam_specs`]). Direct LSQ joins every junction alike,
/// parametrically, with the order of the continuity set: C0 on a corner,
/// else `C{order}`.
pub fn fitted_junctions(config: &SplineConfig, options: &OptimizationConfig, seams: &[Seam]) -> Vec<String> {
    match options.optimizer {
        OptimizerType::VarPro => config.seam_specs(seams),
        OptimizerType::DirectLsq => seams.iter().map(|seam| format!("C{}", if seam.corner { 0 } else { config.continuity.order() })).collect(),
    }
}

impl Chain {
    pub fn new(config: &SplineConfig, options: &OptimizationConfig, airfoil: &AirfoilData) -> Result<Self> {
        if options.optimizer == OptimizerType::VarPro {
            // The settings name the junctions of a layout: the airfoil's.
            let layout = config.junction_specs().len();
            if layout + 1 != airfoil.split.sections {
                bail!("Expected {} continuity entries, got {layout}.", airfoil.split.sections.saturating_sub(1));
            }
        }
        // Joined as the labels say, read from the same text, so that a
        // run's labels and its fit cannot disagree.
        let junctions: Vec<Junction> = fitted_junctions(config, options, &airfoil.seams).iter().map(|s| s.parse::<Junction>()).collect::<Result<_>>()?;
        let need = minimum_control_points(&junctions.iter().map(|j| j.order).collect::<Vec<_>>(), config.degree);
        let at_corner = airfoil.at_corner();
        // Joined at an inserted junction's point as at a shared one.
        let joined = airfoil.joined_sections();
        let most: Vec<Option<usize>> = (0..need.len()).map(|i| at_corner[i].then(|| need[i].max(joined[i].len().saturating_sub(1)))).collect();
        let sections: Vec<Vec<Vec2>> =
            joined.iter().enumerate().map(|(i, points)| if at_corner[i] { smoothest_through(points, need[i] + 1) } else { points.clone() }).collect();
        // The airfoil's points among them, in the chain's order.
        let shared = shared_junctions(&sections);
        let mut own = Vec::new();
        for (i, (fitted, points)) in sections.iter().zip(&airfoil.sections).enumerate() {
            let mut given = points.iter().peekable();
            let flags: Vec<bool> = fitted.iter().map(|p| given.next_if(|q| *q == p).is_some()).collect();
            own.extend_from_slice(if i > 0 && shared[i - 1] { &flags[1..] } else { &flags });
        }
        Ok(Chain { sections, junctions, need, most, own, frame: airfoil.chord_frame() })
    }

    /// Control points of every section for a configured count.
    pub fn counts(&self, count: usize) -> Vec<usize> {
        self.need.iter().zip(&self.most).map(|(&need, most)| most.map_or(count, |most| count.clamp(need, most))).collect()
    }

    /// The fewest control points a count can be: what the end conditions of
    /// every section allow.
    pub fn fewest(&self) -> usize {
        self.need.iter().copied().max().unwrap_or(2)
    }

    /// The largest count worth fitting: one fewer than the points of the
    /// smallest section that takes the count as it is; of sections at
    /// corners alone, the most any of them takes.
    pub fn most(&self) -> usize {
        let plain = self.sections.iter().zip(&self.most).filter(|(_, most)| most.is_none()).map(|(s, _)| s.len() - 1).min();
        plain.or_else(|| self.most.iter().flatten().copied().max()).unwrap_or(0).max(self.fewest())
    }

    /// The first section that takes the count as it is and has too few
    /// points for its end conditions: its index, points and need.
    pub fn too_short(&self) -> Option<(usize, usize, usize)> {
        (0..self.need.len()).find(|&i| self.most[i].is_none() && self.need[i] > self.sections[i].len() - 1).map(|i| (i, self.sections[i].len(), self.need[i]))
    }

    /// The airfoil's own points of the chain, in order.
    pub fn own<T: Copy>(&self, chain: &[T]) -> Vec<T> {
        chain.iter().zip(&self.own).filter(|(_, own)| **own).map(|(v, _)| *v).collect()
    }

    /// The RMS distance of the airfoil's own points to their curve points:
    /// `fitted` (the fit's own figure, exactly) when no points were added,
    /// else from the squared distance of every point of the chain.
    pub fn rms(&self, fitted: f64, squared: impl FnOnce() -> Vec<f64>) -> f64 {
        if self.own.iter().all(|own| *own) {
            return fitted;
        }
        let mine = self.own(&squared());
        (mine.iter().sum::<f64>() / mine.len() as f64).sqrt()
    }

    /// Where the chain has points that are not the airfoil's (added to a
    /// short section, or an inserted junction's): its data, a junction
    /// point once, and which of them are the airfoil's.
    pub fn added(&self) -> Option<(Vec<Vec2>, Vec<bool>)> {
        (!self.own.iter().all(|own| *own)).then(|| (bspline_varpro::chain::chain_data(&self.sections), self.own.clone()))
    }
}

/// Fits the airfoil's sections with the configured method.
pub fn run_optimization(
    config: &SplineConfig,
    options: &OptimizationConfig,
    airfoil: &AirfoilData,
    monitor: &mut dyn Monitor,
) -> Result<RawResult> {
    // A tolerance search for Bezier sections has a chain for every degree.
    if config.bezier && options.optimizer == OptimizerType::VarPro && options.tolerance.is_some() {
        return varpro::bezier_search(config, options, airfoil, monitor);
    }
    let chain = Chain::new(config, options, airfoil)?;
    match options.optimizer {
        OptimizerType::VarPro => varpro::fit(config, options, &chain, monitor),
        OptimizerType::DirectLsq => direct_lsq::fit(config, options, &chain, monitor),
    }
}

/// The control points every section of `airfoil` gets in a fixed-count fit
/// of `config`, before it runs: the configured count, a section at a corner
/// what its points determine of it ([`Chain`]).
pub fn fitted_counts(config: &SplineConfig, options: &OptimizationConfig, airfoil: &AirfoilData) -> Result<Vec<usize>> {
    Ok(Chain::new(config, options, airfoil)?.counts(config.num_control_points))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::geometry::Place;
    use crate::models::ContinuityMode;
    use bspline_varpro::airfoil::Naca4;

    pub fn naca2412() -> AirfoilData {
        let points: Vec<Vec2> =
            Naca4::new("2412", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
        AirfoilData::new(points, 2, "naca2412", "NACA 2412", 6).unwrap()
    }

    /// The settings of the reference fits (specification 21, item 11):
    /// the defaults, at the 25 control points a section they were measured
    /// at.
    pub fn reference_config() -> SplineConfig {
        SplineConfig { num_control_points: 25, ..SplineConfig::default() }
    }

    /// Evaluations of the reference G3 fit (specification 21, item 11: 33
    /// in Python, whose junctions were written from one section's side; 31
    /// while the junction point's parameter was an unknown).
    pub const REFERENCE_EVALUATIONS: usize = 32;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-3 * b.abs()
    }

    /// How far the curve's direction turns at every junction, in degrees.
    fn tangent_breaks(sections: &[Vec<Vec2>]) -> Vec<f64> {
        sections
            .windows(2)
            .map(|w| {
                let (u, v) = (w[0][w[0].len() - 1] - w[0][w[0].len() - 2], w[1][1] - w[1][0]);
                (u.x * v.y - u.y * v.x).atan2(u.dot(&v)).abs().to_degrees()
            })
            .collect()
    }

    /// Cut at every corner of the points, as an airfoil of a project
    /// written before only the nose was cut at: the fit joins whatever
    /// corners an airfoil is cut at.
    fn cut(points: Vec<Vec2>, config: &SplineConfig) -> AirfoilData {
        if config.split_at_corners {
            crate::geometry::tests::cut_at_every_corner(points, config.split(), "", "")
        } else {
            AirfoilData::new(points, config.split(), "", "", 5).unwrap()
        }
    }

    fn counts(r: &RawResult) -> Vec<usize> {
        r.section_control_points.iter().map(Vec::len).collect()
    }

    /// A corner of the data is joined with G0 and nothing else is: the
    /// round nose of Saratov keeps the continuity of the settings, its
    /// ridge gets its corner. The sections at the ridge take the control
    /// points their points determine.
    #[test]
    fn corners_are_g0_and_nothing_else_is() {
        use crate::geometry::tests::saratov;
        let config = SplineConfig { num_control_points: 8, ..Default::default() };
        let airfoil = cut(saratov(), &config);
        assert_eq!(airfoil.section_sizes(), "[15, 9, 7]");
        let options = OptimizationConfig::default();
        let chain = Chain::new(&config, &options, &airfoil).unwrap();
        assert_eq!(chain.junctions.iter().map(|j| j.label()).collect::<Vec<_>>(), ["G3", "G0"]);
        let r = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        assert!(r.success, "{}", r.message);
        assert_eq!(counts(&r), [8, 8, 6]);
        let breaks = tangent_breaks(&r.section_control_points);
        // The data turn 23 degrees at the ridge.
        assert!(breaks[0] < 1e-6 && (18.0..28.0).contains(&breaks[1]), "{breaks:?}");
        // Without the corner the ridge is rounded: no break anywhere, and
        // the points farther from the curve.
        let plain = SplineConfig { split_at_corners: false, ..config.clone() };
        let rounded = run_optimization(&plain, &options, &cut(saratov(), &plain), &mut Unmonitored).unwrap();
        assert_eq!(counts(&rounded), [8, 8]);
        assert!(tangent_breaks(&rounded.section_control_points)[0] < 1e-6 && rounded.rms_error > 1.25 * r.rms_error, "{} {}", rounded.rms_error, r.rms_error);
        // Direct LSQ: the same junctions, parametric. Its curve is free to
        // break at the ridge (how far, its fixed parameters leave open on
        // so few points) and is nearer the points for it.
        let lsq = OptimizationConfig { optimizer: OptimizerType::DirectLsq, ..options.clone() };
        let chain = Chain::new(&config, &lsq, &airfoil).unwrap();
        assert_eq!(chain.junctions.iter().map(|j| j.label()).collect::<Vec<_>>(), ["C3", "C0"]);
        let d = run_optimization(&config, &lsq, &airfoil, &mut Unmonitored).unwrap();
        let breaks = tangent_breaks(&d.section_control_points);
        assert_eq!(counts(&d), [8, 8, 6]);
        assert!(breaks[0] < 1e-6 && breaks[1] > 10.0, "{breaks:?}");
        let rounded = run_optimization(&plain, &lsq, &cut(saratov(), &plain), &mut Unmonitored).unwrap();
        assert!(tangent_breaks(&rounded.section_control_points)[0] < 1e-6 && rounded.rms_error > 1.5 * d.rms_error, "{} {}", rounded.rms_error, d.rms_error);
        // The continuity of each junction of the layout stays its own: with
        // four sections the third junction is the ridge.
        let four = SplineConfig { num_sections: 4, junction_continuity: vec!["G2".into(), "G3".into(), "G1".into()], ..config.clone() };
        let chain = Chain::new(&four, &options, &cut(saratov(), &four)).unwrap();
        assert_eq!(chain.junctions.iter().map(|j| j.label()).collect::<Vec<_>>(), ["G2", "G3", "G0"]);
        // An airfoil cut for other settings is not fitted as if it were.
        let three = SplineConfig { num_sections: 3, ..config.clone() };
        assert_eq!(run_optimization(&three, &options, &airfoil, &mut Unmonitored).unwrap_err().0, "Expected 1 continuity entries, got 2.");
    }

    /// The continuity a run is labelled with is the one its chain joins its
    /// sections with, by either method, with corners and without: VarPro
    /// as set, G0 on a corner; Direct LSQ parametric, C0 on a corner. The
    /// junctions are those the chain had before it read the labels, so
    /// fits are what they were.
    #[test]
    fn fitted_junctions_match_the_chain() {
        use crate::geometry::tests::{diamond, saratov, wedge};
        use crate::geometry::Split;
        let labels = |chain: &Chain| chain.junctions.iter().map(|j| j.label()).collect::<Vec<_>>();
        let list = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let g3 = SplineConfig::default();
        let c2 = SplineConfig { continuity: ContinuityMode::G2, geometric_continuity: false, ..g3.clone() };
        let four = SplineConfig { num_sections: 4, junction_continuity: list(&["G2", "C3", "G1"]), ..g3.clone() };
        let plain = |c: &SplineConfig| SplineConfig { split_at_corners: false, ..c.clone() };
        let lsq = OptimizationConfig { optimizer: OptimizerType::DirectLsq, ..Default::default() };
        let varpro = OptimizationConfig::default();
        // (settings, outline, the junctions fitted by VarPro, by Direct LSQ)
        let cases: Vec<(SplineConfig, AirfoilData, Vec<String>, Vec<String>)> = vec![
            // A round nose: no corner.
            (g3.clone(), naca2412(), list(&["G3"]), list(&["C3"])),
            (c2.clone(), naca2412(), list(&["C2"]), list(&["C2"])),
            // A sharp nose under two sections: a corner, unless corners are
            // left alone.
            (g3.clone(), AirfoilData::new(wedge(0.005, None), g3.split(), "", "", 5).unwrap(), list(&["G0"]), list(&["C0"])),
            (c2.clone(), AirfoilData::new(wedge(0.005, None), c2.split(), "", "", 5).unwrap(), list(&["C0"]), list(&["C0"])),
            (plain(&g3), AirfoilData::new(wedge(0.005, None), plain(&g3).split(), "", "", 5).unwrap(), list(&["G3"]), list(&["C3"])),
            // Four sections of a diamond, a corner at every junction; and
            // of a sharp nose, the nose alone.
            (four.clone(), AirfoilData::new(diamond(), four.split(), "", "", 5).unwrap(), list(&["G0", "G0", "G0"]), list(&["C0", "C0", "C0"])),
            (four.clone(), AirfoilData::new(wedge(0.005, None), four.split(), "", "", 5).unwrap(), list(&["G2", "G0", "G1"]), list(&["C3", "C0", "C3"])),
            // Cut at every corner, as projects written before: the ridge
            // beside the layout's junction.
            (g3.clone(), crate::geometry::tests::cut_at_every_corner(saratov(), Split::at_corners(2, 0), "", ""), list(&["G3", "G0"]), list(&["C3", "C0"])),
        ];
        for (config, airfoil, by_varpro, by_lsq) in cases {
            for (options, expected) in [(&varpro, by_varpro), (&lsq, by_lsq)] {
                let fitted = fitted_junctions(&config, options, &airfoil.seams);
                let chain = Chain::new(&config, options, &airfoil).unwrap();
                assert_eq!((&fitted, &labels(&chain)), (&expected, &expected), "{} {config:?}", options.optimizer);
                // As the chain joined them before it read them from the labels.
                let before: Vec<Junction> = match options.optimizer {
                    OptimizerType::VarPro => config.seam_specs(&airfoil.seams).iter().map(|s| s.parse().unwrap()).collect(),
                    OptimizerType::DirectLsq => {
                        airfoil.seams.iter().map(|s| Junction::new(if s.corner { 0 } else { config.continuity.order() }, false, true).unwrap()).collect()
                    }
                };
                assert_eq!(chain.junctions, before, "{} {config:?}", options.optimizer);
            }
        }
    }

    /// A section of very few points between two corners is fitted to its
    /// own points, by either method, and meets its neighbours at a corner.
    /// Its bending is weighed like that of any other part of the curve: the
    /// default smoothing flattens the face's bulge of 2e-4 (a curvature of
    /// about 25, over 0.008) by 5.2e-5 at its middle point, where no
    /// smoothing passes that point within 2e-6. (While the weight was scaled
    /// per section by a property of its knots, so short a section was all
    /// but exempt: 1.1e-6.) With smoothing (or with the parameters fixed,
    /// as Direct LSQ has them) its control points stay on the face they
    /// describe. Without smoothing, VarPro's seven points do not decide the
    /// six control points: with their parameters free they tell the curve
    /// ten numbers, against eight free coordinates and five parameters, and
    /// the fit leaves the face to meet the added points closer (RMS 2.8e-10
    /// in 46 evaluations). Its curve then runs 5.1e-4 past each corner (to
    /// |y| = 4.5e-3, 13 % of the face's half-height beyond it), turns back,
    /// and reaches 3.5e-5 into the airfoil; the tangent breaks at the
    /// corners are 99.3 degrees, not 80.5. Nothing asks a fit without
    /// smoothing to keep to a face its points do not determine. It kept to
    /// the face while every section's parameters shared one normalization
    /// with the 250 points beside it, which held the face's parameters near
    /// their start for 2678 evaluations.
    #[test]
    fn a_few_points_between_corners_decide_their_section() {
        use crate::geometry::tests::cut_nose;
        let config = SplineConfig { num_control_points: 10, ..Default::default() };
        let airfoil = cut(cut_nose(), &config);
        assert_eq!(airfoil.section_sizes(), "[126, 3, 126]");
        let face = &airfoil.sections[1];
        let default = OptimizationConfig::default().smoothing_weight;
        for (optimizer, smoothing_weight) in [(OptimizerType::VarPro, default), (OptimizerType::VarPro, 0.0), (OptimizerType::DirectLsq, 0.0)] {
            let options = OptimizationConfig { optimizer, smoothing_weight, ..Default::default() };
            let chain = Chain::new(&config, &options, &airfoil).unwrap();
            // Six control points need seven points: four more than the face has.
            assert_eq!((chain.sections[1].len(), chain.own.iter().filter(|own| !**own).count()), (7, 4));
            assert_eq!(chain.own(&bspline_varpro::chain::chain_data(&chain.sections)), airfoil.coordinates);
            let r = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
            assert_eq!(counts(&r), [10, 6, 10], "{optimizer} {smoothing_weight}");
            let control = &r.section_control_points[1];
            assert!((control[0] - face[0]).norm() < 1e-12 && (control[5] - face[2]).norm() < 1e-12, "{control:?}");
            let curve = crate::BSpline { degree: 5, knots: bspline_varpro::open_uniform_knots(5, 6).unwrap(), control_points: control.clone() };
            let middle = bspline_varpro::chain::chain_deviations(&face[1..2], std::slice::from_ref(&curve))[0];
            let bound = if optimizer == OptimizerType::VarPro && smoothing_weight > 0.0 { 1e-4 } else { 2e-6 };
            assert!(middle < bound, "{optimizer} {smoothing_weight}: {middle}");
            assert!(r.rms_error.is_finite() && r.rms_error < 1e-4, "{optimizer} {smoothing_weight}: {}", r.rms_error);
            // The sections meet at a corner, never folded back onto each other.
            let breaks = tangent_breaks(&r.section_control_points);
            assert!(breaks.iter().all(|b| (60.0..100.0).contains(b)), "{optimizer} {smoothing_weight}: {breaks:?}");
            if optimizer == OptimizerType::VarPro && smoothing_weight == 0.0 {
                continue;
            }
            // The face runs from corner to corner through its middle
            // point, never leaving the strip its three points span.
            let on_face: Vec<Vec2> = (0..=40).map(|i| curve.derivative(i as f64 / 40.0, 0)).collect();
            let within = |p: &Vec2| (-0.000201..=1e-9).contains(&p.x) && p.y.abs() <= 0.004 + 1e-9;
            assert!(on_face.iter().all(within), "{optimizer} {smoothing_weight}: {control:?}");
            assert!(on_face.windows(2).all(|w| w[1].y < w[0].y), "{optimizer} {smoothing_weight}: {control:?}");
        }
    }

    /// A search with corners: every fit is the single run of its count, in
    /// which a section at a corner takes what its points determine; the
    /// count goes as far as the points of the other sections allow.
    #[test]
    fn a_search_sizes_sections_at_corners_by_their_points() {
        use crate::geometry::tests::{saratov, wedge};
        let config = SplineConfig { num_control_points: 6, ..Default::default() };
        let airfoil = cut(saratov(), &config);
        let tolerance = OptimizationConfig { tolerance: Some(1e-9), ..Default::default() };
        let chain = Chain::new(&config, &tolerance, &airfoil).unwrap();
        assert_eq!((chain.fewest(), chain.most(), chain.too_short()), (6, 14, None));
        assert_eq!((chain.counts(6), chain.counts(9), chain.counts(14)), (vec![6, 6, 6], vec![9, 8, 6], vec![14, 8, 6]));
        // The tolerance is out of reach: the search fits every count.
        let r = run_optimization(&config, &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let search = r.search.clone().unwrap();
        assert!(!search.met && search.fits == 9, "{} fits: {}", search.fits, search.message);
        assert!(search.message.starts_with("Tolerance not reached: 14 control points are as many as the points of a section allow"), "{}", search.message);
        // The closest fit's control points, each section's.
        let closest = crate::formatting::section_counts(&counts(&r));
        assert!(closest.contains(", ") && search.message.contains(&format!("; the closest fit, {closest} control points, is farthest near x ")), "{}", search.message);
        for fit in r.earlier.iter().chain([&r]) {
            let n = counts(fit).into_iter().max().unwrap();
            assert_eq!(counts(fit), chain.counts(n));
            let single = run_optimization(
                &SplineConfig { num_control_points: n, ..config.clone() },
                &OptimizationConfig { tolerance: None, ..tolerance.clone() },
                &airfoil,
                &mut Unmonitored,
            )
            .unwrap();
            assert_eq!(single.section_control_points, fit.section_control_points, "{n} control points");
            assert_eq!((single.error, single.evaluations), (fit.error, fit.evaluations));
        }
        // Both sections of a sharp nose end at its corner: each takes the
        // count up to its own points, the longer one further.
        let mut sharp = wedge(0.05, None);
        sharp.truncate(sharp.len() - 4);
        let airfoil = cut(sharp, &config);
        assert_eq!(airfoil.section_sizes(), "[21, 17]");
        let chain = Chain::new(&config, &tolerance, &airfoil).unwrap();
        assert_eq!((chain.fewest(), chain.most(), chain.counts(18)), (6, 20, vec![18, 16]));
        // What a fixed-count fit of a count gives each section, before it runs.
        let fixed = OptimizationConfig::default();
        assert_eq!(fitted_counts(&SplineConfig { num_control_points: 25, ..config.clone() }, &fixed, &airfoil).unwrap(), [20, 16]);
        assert_eq!(fitted_counts(&SplineConfig { num_control_points: 12, ..config.clone() }, &fixed, &airfoil).unwrap(), [12, 12]);
    }

    /// A tolerance search for Bezier sections raises and lowers the degree
    /// with the count: every fit has one control point more than its degree
    /// and no knot inside, and is the single Bezier fit of its degree. It
    /// ends on the lowest degree within the tolerance.
    #[test]
    fn a_bezier_search_takes_the_degree_with_the_count() {
        let airfoil = naca2412();
        let bezier = |degree: usize| SplineConfig { degree, num_control_points: degree + 1, bezier: true, ..Default::default() };
        let fixed = OptimizationConfig::default();
        let tolerance = OptimizationConfig { tolerance: Some(1e-4), ..fixed.clone() };
        // Up from a low degree, and down from a high one: the same end.
        let up = run_optimization(&bezier(5), &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let down = run_optimization(&bezier(14), &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let found = up.search.clone().unwrap();
        assert!(found.met && down.search.as_ref().unwrap().met, "{}", found.message);
        assert_eq!((found.count, up.degree), (down.search.as_ref().unwrap().count, down.degree));
        assert!(up.degree > 5 && up.degree < 14, "{}", up.degree);
        for search in [&up, &down] {
            let fits: Vec<&RawResult> = search.earlier.iter().chain([search]).collect();
            assert_eq!(fits.len(), search.search.as_ref().unwrap().fits);
            for fit in &fits {
                let n = fit.degree + 1;
                assert_eq!(counts(fit), [n, n], "degree {}", fit.degree);
                // Bezier: the knots of an open curve without a span between.
                let knots = fit.section_knots.as_ref().unwrap();
                assert!(knots.iter().all(|k| k.len() == 2 * n && k[..n].iter().all(|v| *v == 0.0) && k[n..].iter().all(|v| *v == 1.0)), "{knots:?}");
                let single = run_optimization(&bezier(fit.degree), &fixed, &airfoil, &mut Unmonitored).unwrap();
                assert_eq!((single.degree, &single.section_control_points), (fit.degree, &fit.section_control_points));
            }
            // A degree after the other (the result stands last, whenever it ran).
            let mut degrees: Vec<usize> = fits.iter().map(|f| f.degree).collect();
            degrees.sort();
            assert!(degrees.windows(2).all(|w| w[1] == w[0] + 1), "{degrees:?}");
        }
        // The lowest: one degree less is not within the tolerance.
        let below = up.earlier.iter().chain(&down.earlier).find(|f| f.degree + 1 == up.degree).expect("the degree below was tried");
        let deviation = |r: &RawResult| {
            let curves: Vec<crate::BSpline> = r
                .section_control_points
                .iter()
                .zip(r.section_knots.as_ref().unwrap())
                .map(|(c, k)| crate::BSpline { degree: r.degree, knots: k.clone(), control_points: c.clone() })
                .collect();
            bspline_varpro::chain::chain_deviations(&airfoil.coordinates, &curves).into_iter().fold(0.0, f64::max)
        };
        assert!(deviation(below) > 1e-4 && deviation(&up) <= 1e-4, "{} {}", deviation(below), deviation(&up));
        // Without a tolerance it is the fit its degree and count name.
        let plain = SplineConfig { bezier: false, ..bezier(8) };
        let (a, b) = (run_optimization(&bezier(8), &fixed, &airfoil, &mut Unmonitored).unwrap(), run_optimization(&plain, &fixed, &airfoil, &mut Unmonitored).unwrap());
        assert_eq!(a, b);
        // Bezier settings have the count of their degree.
        let wrong = SplineConfig { num_control_points: 12, ..bezier(8) };
        assert_eq!(wrong.validated().unwrap_err().0, "A Bezier curve of degree 8 has 9 control points, got 12");
        // A degree too low for the junction is not tried: G3 needs room.
        assert!(up.earlier.iter().chain([&up]).all(|f| f.degree >= 3));
    }

    /// Without corners in the data the setting changes nothing.
    #[test]
    fn airfoils_without_corners_are_fitted_as_before() {
        let with = SplineConfig::default();
        let without = SplineConfig { split_at_corners: false, ..with.clone() };
        assert!(with.split_at_corners);
        let (a, b) = (naca2412().resplit(with.split()).unwrap(), naca2412().resplit(without.split()).unwrap());
        assert_eq!((&a.sections, &a.junctions, &a.seams), (&b.sections, &b.junctions, &b.seams));
        for options in [OptimizationConfig::default(), OptimizationConfig { tolerance: Some(2e-5), ..Default::default() }] {
            let (x, y) = (run_optimization(&with, &options, &a, &mut Unmonitored).unwrap(), run_optimization(&without, &options, &b, &mut Unmonitored).unwrap());
            assert_eq!((&x.section_control_points, x.error, x.evaluations), (&y.section_control_points, y.error, y.evaluations));
        }
    }

    /// Every fit of a tolerance search is the fixed-count run of its count,
    /// so double-clicking it reproduces it; the search ends on the fewest
    /// that meet the tolerance, going up from below and down from above.
    #[test]
    fn a_search_is_a_series_of_single_runs() {
        let airfoil = naca2412();
        let config = SplineConfig { num_control_points: 8, num_sections: 2, ..Default::default() };
        let tolerance = OptimizationConfig { tolerance: Some(2e-5), ..Default::default() };
        let up = run_optimization(&config, &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let search = up.search.clone().unwrap();
        assert!(search.met, "{}", search.message);
        let mut fits: Vec<&RawResult> = up.earlier.iter().chain([&up]).collect();
        fits.sort_by_key(|f| f.section_control_points[0].len());
        let counts: Vec<usize> = fits.iter().map(|f| f.section_control_points[0].len()).collect();
        assert_eq!(counts, (8..=search.count).collect::<Vec<_>>());
        assert_eq!(search.fits, counts.len());
        for fit in &fits {
            let n = fit.section_control_points[0].len();
            assert!(fit.section_control_points.iter().all(|s| s.len() == n));
            let single = run_optimization(
                &SplineConfig { num_control_points: n, ..config.clone() },
                &OptimizationConfig { tolerance: None, ..tolerance.clone() },
                &airfoil,
                &mut Unmonitored,
            )
            .unwrap();
            assert_eq!(single.section_control_points, fit.section_control_points, "{n} control points");
            assert_eq!((single.error, single.evaluations), (fit.error, fit.evaluations));
        }
        // From above, one fewer while the tolerance holds: the same end.
        let above = SplineConfig { num_control_points: search.count + 3, ..config.clone() };
        let down = run_optimization(&above, &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let from_above = down.search.unwrap();
        assert!(from_above.met && from_above.count <= search.count, "{} > {}", from_above.count, search.count);
        assert_eq!(down.section_control_points[0].len(), from_above.count);
    }

    /// With the RMS deviation as the target the search ends on the fewest
    /// whose RMS meets the tolerance: never more than for the largest
    /// deviation, which is at least the RMS.
    #[test]
    fn the_target_can_be_the_rms_deviation() {
        use crate::models::ToleranceMetric;
        let airfoil = naca2412();
        let config = SplineConfig { num_control_points: 8, num_sections: 2, ..Default::default() };
        let max = OptimizationConfig { tolerance: Some(2e-5), ..Default::default() };
        let rms = OptimizationConfig { tolerance_metric: ToleranceMetric::RmsDeviation, ..max.clone() };
        let by_max = run_optimization(&config, &max, &airfoil, &mut Unmonitored).unwrap().search.unwrap();
        let r = run_optimization(&config, &rms, &airfoil, &mut Unmonitored).unwrap();
        let by_rms = r.search.clone().unwrap();
        assert!(by_rms.met && by_rms.deviation <= 2e-5 && by_rms.deviation <= by_rms.max_deviation);
        assert!(by_rms.count < by_max.count, "{} >= {}", by_rms.count, by_max.count);
        // The search's value is the report's RMS deviation.
        let fit = crate::models::FitResult {
            section_control_points: r.section_control_points.clone(),
            degree: config.degree,
            final_error: r.error,
            num_iterations: 1,
            num_evaluations: 1,
            elapsed_seconds: 0.0,
            converged: true,
            cancelled: false,
            section_knots: r.knots().unwrap(),
            report: None,
            rms_error: r.rms_error,
            message: r.message.clone(),
        };
        let report = crate::analysis::fit_report_for(&airfoil.sections, &fit, Some(6), Some(2e-5), ToleranceMetric::RmsDeviation);
        assert!((report.rms_deviation - by_rms.deviation).abs() <= 1e-3 * by_rms.deviation, "{} {}", report.rms_deviation, by_rms.deviation);
        assert_eq!((report.target(), report.within_tolerance()), (report.rms_deviation, Some(true)));
        assert!(report.rows().iter().any(|row| row.label == "RMS tolerance"));
        assert!(report.summary_line().ends_with("(RMS tolerance 2.00e-05)"), "{}", report.summary_line());
    }

    /// How far a fit of two sections of a symmetric outline is from its own
    /// mirror image: the largest distance of a control point of the upper
    /// section from the mirrored lower one's, and of the curve from the
    /// mirrored curve, sampled at 401 parameters of each section.
    fn off_mirror(r: &RawResult, degree: usize) -> (f64, f64) {
        let (upper, lower) = (&r.section_control_points[0], &r.section_control_points[1]);
        let mirror = |p: &Vec2| Vec2::new(p.x, -p.y);
        let points = upper.iter().zip(lower.iter().rev()).map(|(a, b)| (a - mirror(b)).norm()).fold(0.0, f64::max);
        let knots = r.knots().unwrap();
        let curve = |s: usize| crate::BSpline { degree, knots: knots[s].clone(), control_points: r.section_control_points[s].clone() };
        let (a, b) = (curve(0), curve(1));
        let samples = 400;
        let off = (0..=samples)
            .map(|i| {
                let u = i as f64 / samples as f64;
                (a.point(u) - mirror(&b.point(1.0 - u))).norm()
            })
            .fold(0.0, f64::max);
        (points, off)
    }

    /// The largest distance between the control points of a fit and those
    /// of the fit of the points listed the other way round, read back.
    fn off_reversed(r: &RawResult, back: &RawResult) -> f64 {
        let n = r.section_control_points.len();
        (0..n)
            .map(|s| {
                let (a, b) = (&r.section_control_points[s], &back.section_control_points[n - 1 - s]);
                a.iter().zip(b.iter().rev()).map(|(p, q)| (p - q).norm()).fold(0.0, f64::max)
            })
            .fold(0.0, f64::max)
    }

    /// A symmetric outline without a nose point has two nose points exactly
    /// as far from its trailing edge. The cut is at a point inserted between
    /// them on the axis, which both sections end at and the fit passes
    /// through (a fixed junction) or is drawn to (a fitted one); it is not
    /// the airfoil's, so the error leaves it out. The fit is then its own
    /// mirror image to rounding, and the fit of the points listed the other
    /// way round is the same fit: NACA 0012 of 80 points a side, default
    /// settings at 25 control points a section, 2.3e-13 off in the control
    /// points with the junction fixed and 9.0e-13 with it fitted (with its
    /// nose point, 6.1e-14 and 6.3e-14). Cut at the first-listed nose point, the fit was 2.3e-2 off
    /// its mirror image, on one side one way round and on the other the
    /// other way.
    ///
    /// The inserted point is where the smoothest curve through the points
    /// puts the nose: x 8.5e-6 here, where the outline's is 0. A fit through
    /// it is that much less close to the points beside it: RMS 6.05e-7 and
    /// largest deviation 4.9e-6 with the junction fixed (fitted: 3.8e-7 and
    /// 3.0e-6), where the lopsided cut at a nose point had 6.9e-8 and
    /// 4.6e-7.
    #[test]
    fn a_symmetric_outline_without_a_nose_point_is_fitted_symmetrically() {
        let with_nose = Naca4::new("0012", true).unwrap().points(81);
        let mut without = with_nose.clone();
        without.remove(80);
        let back: Vec<Vec2> = without.iter().rev().copied().collect();
        let config = reference_config();
        let options = OptimizationConfig::default();
        let fit = |airfoil: &AirfoilData, options: &OptimizationConfig| run_optimization(&config, options, airfoil, &mut Unmonitored).unwrap();
        let cut = |points: &[Vec2]| AirfoilData::new(points.to_vec(), config.split(), "", "", 6).unwrap();
        let airfoil = cut(&without);
        let Place::Inserted { after: 79, point } = airfoil.junctions[0] else { panic!("{:?}", airfoil.junctions) };
        assert_eq!((point.y, airfoil.section_sizes()), (0.0, "[80, 80]".to_string()));
        assert!(point.x > 0.0 && point.x < 1e-5, "{point:?}");
        let chain = Chain::new(&config, &options, &airfoil).unwrap();
        assert_eq!((chain.sections[0].last(), chain.sections[1].first()), (Some(&point), Some(&point)));
        assert_eq!((chain.own.len(), chain.own.iter().filter(|own| !**own).count()), (161, 1));
        let largest = |r: &RawResult| {
            let knots = r.knots().unwrap();
            let curves: Vec<crate::BSpline> =
                (0..2).map(|s| crate::BSpline { degree: config.degree, knots: knots[s].clone(), control_points: r.section_control_points[s].clone() }).collect();
            bspline_varpro::chain::chain_deviations(&without, &curves)
        };
        for (fitted, rms, max) in [(false, 6.0539e-7, 4.861e-6), (true, 3.7775e-7, 3.020e-6)] {
            let options = OptimizationConfig { optimize_le_position: fitted, ..options.clone() };
            let (forward, reversed, nose) = (fit(&airfoil, &options), fit(&cut(&back), &options), fit(&cut(&with_nose), &options));
            assert!(forward.success, "{}", forward.message);
            let (points, curve) = off_mirror(&forward, config.degree);
            assert!(points <= 2e-12 && curve <= 2e-12 && off_mirror(&nose, config.degree).0 <= 2e-13, "{fitted}: {points:e} {curve:e}");
            assert!(off_reversed(&forward, &reversed) <= 2e-12, "{fitted}");
            // A fixed junction is on the inserted point.
            if !fitted {
                let ends = [forward.section_control_points[0].last().unwrap(), forward.section_control_points[1].first().unwrap()];
                assert!(ends.iter().all(|e| (*e - point).norm() < 1e-15), "{ends:?} {point:?}");
            }
            // The error is of the airfoil's points alone: about the curve's
            // RMS distance from them.
            let deviations = largest(&forward);
            let distance = (deviations.iter().map(|d| d * d).sum::<f64>() / deviations.len() as f64).sqrt();
            assert!(forward.rms_error >= distance && forward.rms_error < 1.5 * distance, "{} {distance}", forward.rms_error);
            assert!(close(forward.rms_error, rms) && close(deviations.iter().copied().fold(0.0, f64::max), max), "{fitted}: {} {deviations:?}", forward.rms_error);
        }
        // The inserted point holds a fitted junction on the axis where,
        // without a point there, the order of the points would pick an
        // optimum on one side of it (G3 with 7 control points 1.8e-1 off
        // its mirror image, a Bezier curve of degree 8 8.9e-2).
        let fitted = OptimizationConfig { optimize_le_position: true, ..options.clone() };
        let g3 = SplineConfig { num_control_points: 7, ..config.clone() };
        let bezier = SplineConfig { degree: 8, num_control_points: 9, bezier: true, ..config.clone() };
        for (config, bound) in [(g3, 1e-10), (bezier, 1e-8)] {
            let r = run_optimization(&config, &fitted, &airfoil, &mut Unmonitored).unwrap();
            let (points, _) = off_mirror(&r, r.degree);
            assert!(points <= bound, "{} control points: {points:e}", config.num_control_points);
            let plain = Chain { sections: airfoil.sections.clone(), ..Chain::new(&config, &fitted, &airfoil).unwrap() };
            let plain = Chain { own: vec![true; 160], ..plain };
            let without = varpro::fit(&config, &fitted, &plain, &mut Unmonitored).unwrap();
            assert!(off_mirror(&without, without.degree).0 > 1e-2, "{} control points", config.num_control_points);
        }
        // Cut at the first-listed of the two, as formats 1 and 2 cut: one
        // side has the nose point.
        let (sections, junctions, seams) = crate::geometry::cut_into_sections_by(&without, config.split(), crate::geometry::Ties::First, None).unwrap();
        assert_eq!(junctions, [Place::Point(79)]);
        let lopsided = fit(&AirfoilData { sections, junctions, seams, ..airfoil.clone() }, &options);
        assert!(off_mirror(&lopsided, config.degree).0 > 1e-2);
    }

    /// The live updates of a fit report its error as the run does, of the
    /// airfoil's own points, so the convergence chart ends on the run's
    /// RMS: with a fitted junction inserted between two points (whose
    /// point the fit is drawn to but does not reach) and with a short
    /// section's added points, in a fit and in a search. They reported the
    /// library's RMS over all the points of the chain.
    #[test]
    fn live_updates_report_the_runs_error() {
        struct Errors(Vec<f64>);
        impl Monitor for Errors {
            fn update(&mut self, u: &Update) -> bool {
                if u.kind == UpdateKind::Evaluation {
                    self.0.push(u.error);
                }
                false
            }
        }
        let tied = AirfoilData::new(crate::geometry::tests::naca0012_without_nose(), 2, "", "", 6).unwrap();
        let fitted = OptimizationConfig { optimize_le_position: true, ..Default::default() };
        let config = SplineConfig { num_control_points: 10, ..Default::default() };
        let short = cut(crate::geometry::tests::cut_nose(), &config);
        let search = OptimizationConfig { tolerance: Some(1e-5), ..Default::default() };
        for (airfoil, options) in [(&tied, &fitted), (&short, &OptimizationConfig::default()), (&short, &search)] {
            let mut errors = Errors(vec![]);
            let r = run_optimization(&config, options, airfoil, &mut errors).unwrap();
            assert!(errors.0.contains(&r.rms_error), "{} not among {:?}", r.rms_error, &errors.0[errors.0.len().saturating_sub(5)..]);
        }
    }

    #[test]
    fn reference_fits() {
        let airfoil = naca2412();
        let config = reference_config();
        let options = OptimizationConfig::default();
        let r = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        assert!(close(r.error, 8.889e-7), "{}", r.error);
        assert_eq!((r.iterations, r.evaluations), (REFERENCE_EVALUATIONS, REFERENCE_EVALUATIONS));
        assert_eq!(r.message, "`ftol` termination condition is satisfied.");

        let config = SplineConfig { continuity: ContinuityMode::G2, geometric_continuity: false, ..reference_config() };
        let options = OptimizationConfig { optimizer: OptimizerType::DirectLsq, ..options };
        let r = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        assert!(close(r.error, 1.893e-5), "{}", r.error);
        assert_eq!((r.iterations, r.evaluations), (1, 1));
        assert_eq!(r.section_control_points.iter().map(Vec::len).collect::<Vec<_>>(), vec![25, 25]);
    }

    /// A millimetre airfoil (the unit-chord file scaled by 250 and moved,
    /// and by 1000, moved and turned) is fitted in millimetres and measured
    /// in chords: a tolerance in chords means the same, and its search, its
    /// errors, its report and the place of its worst point are the unit
    /// file's, to within rounding. The automatic tolerance and the rounding
    /// of the data follow the file's decimals: the same where the scale is
    /// a power of ten, which leaves the digits as they were.
    #[test]
    fn a_millimetre_airfoil_measures_as_its_unit_chord_file() {
        use crate::analysis::{default_tolerance, Report};
        let unit = naca2412();
        assert_eq!(unit.chord_frame().length, 1.0, "a unit chord measures as it is");
        let turn = |p: Vec2, angle: f64| Vec2::new(p.x * angle.cos() - p.y * angle.sin(), p.x * angle.sin() + p.y * angle.cos());
        let config = SplineConfig::default();
        let search = OptimizationConfig { tolerance: Some(2e-6), ..Default::default() };
        let fitted = |airfoil: &AirfoilData, options: &OptimizationConfig| {
            let raw = run_optimization(&config, options, airfoil, &mut Unmonitored).unwrap();
            let reports = raw.reports(options, airfoil).unwrap();
            (raw, reports)
        };
        let near = |a: f64, b: f64, what: &str| assert!((a - b).abs() <= 1e-6 * a.abs().max(b.abs()), "{what}: {a} {b}");
        let same = |a: &Report, b: &Report| {
            near(a.max_deviation, b.max_deviation, "max deviation");
            near(a.rms_deviation, b.rms_deviation, "RMS deviation");
            for (x, y) in a.section_max_deviation.iter().zip(&b.section_max_deviation) {
                near(*x, *y, "section deviation");
            }
            assert_eq!((a.tolerance, a.worst_point, a.control_points), (b.tolerance, b.worst_point, b.control_points));
            let (f, g) = (a.fairness.as_ref().unwrap(), b.fairness.as_ref().unwrap());
            near(f.max_curvature, g.max_curvature, "max curvature");
            near(f.max_curvature_slope, g.max_curvature_slope, "max curvature slope");
            near(f.roughness, g.roughness, "roughness");
            near(f.leading_edge_radius.unwrap(), g.leading_edge_radius.unwrap(), "leading-edge radius");
            assert_eq!((f.curvature_extrema, f.inflections), (g.curvature_extrema, g.inflections));
            for (j, k) in f.junctions.iter().zip(&g.junctions) {
                // Jumps of rounding at a G3 junction: alike in size only.
                let tiny = |x: f64, y: f64, size: f64| (x - y).abs() <= 1e-6 * size;
                assert!(tiny(j.gap, k.gap, 1.0) && tiny(j.curvature_jump, k.curvature_jump, f.max_curvature), "{j:?} {k:?}");
                assert!(tiny(j.curvature_slope_jump, k.curvature_slope_jump, f.max_curvature_slope), "{j:?} {k:?}");
                let (s, t) = (j.size.unwrap(), k.size.unwrap());
                near(s.curvature, t.curvature, "junction curvature");
                near(s.curvature_slope, t.curvature_slope, "junction curvature slope");
            }
            let (s, t) = (a.shape.unwrap(), b.shape.unwrap());
            near(s.max_thickness, t.max_thickness, "thickness");
            near(s.max_camber, t.max_camber, "camber");
        };
        let (plain, plain_reports) = fitted(&unit, &OptimizationConfig::default());
        let (found, found_reports) = fitted(&unit, &search);
        for (scale, shift, angle, decimals) in [(250.0, Vec2::new(30.0, -12.5), 0.0, 3), (1000.0, Vec2::new(-400.0, 75.0), 0.3, 3)] {
            let points: Vec<Vec2> = unit.coordinates.iter().map(|&p| turn(p * scale, angle) + shift).collect();
            let mm = AirfoilData::new(points, 2, "naca2412_mm", "NACA 2412", decimals).unwrap();
            let frame = mm.chord_frame();
            near(frame.length, scale, "chord");
            assert_eq!(mm.section_sizes(), unit.section_sizes());
            // A fixed count, and a search for a tolerance in chords.
            let (raw, reports) = fitted(&mm, &OptimizationConfig::default());
            near(raw.error, plain.error, "RMS error");
            same(&reports[0], &plain_reports[0]);
            let (raw, reports) = fitted(&mm, &search);
            let (s, t) = (raw.search.as_ref().unwrap(), found.search.as_ref().unwrap());
            assert_eq!((s.count, s.met, s.fits, &s.message), (t.count, t.met, t.fits, &t.message));
            near(s.max_deviation, t.max_deviation, "search's deviation");
            assert_eq!(reports.len(), found_reports.len());
            for (a, b) in reports.iter().zip(&found_reports) {
                same(a, b);
            }
            // The worst point at the same place along the chord.
            let worst = reports[0].worst_point.unwrap();
            assert!((frame.along(mm.coordinates[worst]) - unit.coordinates[worst].x).abs() < 1e-12);
            // The rounding of the data and the automatic tolerance are of
            // the file's decimals: 3 in millimetres are 6 at a unit chord
            // of 1000.
            let floor = reports[0].precision_floor.unwrap();
            if scale == 1000.0 {
                near(floor, found_reports[0].precision_floor.unwrap(), "rounding");
                near(default_tolerance(&mm.coordinates, mm.precision), default_tolerance(&unit.coordinates, unit.precision), "automatic tolerance");
            } else {
                near(floor, crate::analysis::rounding_of_decimals(3) / scale, "rounding");
            }
        }
    }
}
