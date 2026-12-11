//! Direct LSQ: one constrained linear least-squares solve on uniform knots
//! with the data parameters taken from the point spacing.
//!
//! The chain is fitted as a whole with parametric continuity, the
//! derivatives of each section per unit of the parameter the points are
//! given (position alone at a corner of the data): the ends are fixed, the sections joined
//! and, unless the junctions are free, pinned to their split points. One
//! solve, one evaluation, no iteration.
//!
//! Direct LSQ promises the least-squares curve of its parameters, from one
//! solve that always gives a curve. Where the points leave curves open (more
//! control points than they determine, or knot spans they barely reach) it
//! takes, of the curves that fit them as well, the one that bends least: the
//! solve carries a fairing term, the chain's bending as VarPro's smoothing
//! weighs it ([`bending_weights`]), at [`FAIRING`]. A chain of degree 1 does
//! not bend: it takes the one that stretches least ([`stretching_weights`],
//! at [`STRETCHING`]), so a control point the points leave open lies on the
//! line between its neighbours. (It took the control points nearest the
//! centroid, and the curve dipped towards it between the points: 2e-2 from
//! the airfoil at 30 control points to 21 points a side, 1.5e-3 now.) Like
//! the curve, either energy does not change when the points are moved,
//! turned or listed the other way round. The solve is for the control points' offsets from the
//! data centroid, as VarPro's is. (It used a ridge `1e-10·|P|²` on the
//! control points as they lie, which pulled them towards the coordinate
//! origin: NACA 2412 moved by 1e5 gave control points 1.05e-5 apart at 25
//! control points, and with 30 control points to the 21 points of a side
//! the curve followed the shift, a shift of 1 moving it by 0.10.) Rejecting
//! such counts instead would make a method that always fits fail, on a test
//! of the points' rank that a count alone does not decide.

use bspline_varpro::basis::SparseRows;
use bspline_varpro::chain::{chain_data, chain_parameters, evaluate_chain, locate};
use bspline_varpro::{bending_weights, centripetal_parameters, stretching_weights, open_uniform_knots, BSpline, ChainConstraints, End, Junction, KktSolver};
use nalgebra::DMatrix;

use super::{Chain, Monitor, RawResult, Update, UpdateKind};
use crate::models::{OptimizationConfig, Parameterization, SplineConfig};
use crate::{Result, Vec2};

/// Weight of the chain's bending against the mean squared distance of the
/// points in the solve, in the units of VarPro's smoothing weight (default
/// 5e-12): small enough that a fit the points determine moves by less than
/// 1e-6 of its RMS (NACA 2412, 81 points a side, 25 and 60 control points:
/// 4e-10 and 1.1e-6), large enough to be solved well above rounding where
/// they do not: a fit the points leave open is the same for the points
/// moved by 1e5 or listed the other way to 4e-8 (NACA 0012 and 2412, 6 to
/// 21 points a side, degrees 3 to 5, 25 to 80 control points: 3.6e-8 at
/// worst, 7.1e-9 and 1.1e-8 for 30 control points to 21 points a side).
/// Where the points barely reach a span it decides the curve between
/// them: at 75 control points to 81 points a side the curve without it
/// strays 8.7e-3 from the airfoil between the points
/// (1.8e-5 with it), for 9e-4 of the RMS at the points.
const FAIRING: f64 = 1e-15;

/// The fairing weight of a chain of degree 1, whose bending is zero: its
/// stretching ([`stretching_weights`]), which puts control points the
/// points leave open on the line between their neighbours. The stretching
/// of an airfoil is far smaller than its bending, so [`FAIRING`] would
/// leave the open directions near rounding (21 points a side, 30 control
/// points: fits 5e-6 apart for the points moved by 1e5 or reversed); at
/// 1e-11 they are 4.6e-10 apart (NACA 2412 and 0012, 6 to 21 points a side,
/// 30 to 60 control points: up to 3.3e-9), and a fit the points determine
/// (81 points a side, 25 to 75 control points) changes by less than 2e-12
/// of its RMS.
const STRETCHING: f64 = 1e-11;

pub fn fit(config: &SplineConfig, options: &OptimizationConfig, chain: &Chain, monitor: &mut dyn Monitor) -> Result<RawResult> {
    let alpha = match options.parameterization {
        Parameterization::Centripetal => 0.5,
        Parameterization::ArcLength => 1.0,
    };
    solve(config, chain, monitor, alpha, alpha, options.optimize_le_position)
}

/// The fit of points parameterized with exponent `alpha`, its junctions
/// joined as one curve over the parameter of exponent `rows`: in a fit the
/// same, so that the join is the one the points imply.
fn solve(
    config: &SplineConfig,
    chain: &Chain,
    monitor: &mut dyn Monitor,
    alpha: f64,
    rows: f64,
    free_junctions: bool,
) -> Result<RawResult> {
    let p = config.degree;
    let sections = &chain.sections;
    let counts = chain.counts(config.num_control_points);
    let s = sections.len();
    let knots = counts.iter().map(|&n| open_uniform_knots(p, n)).collect::<bspline_varpro::Result<Vec<_>>>()?;
    let data = chain_data(sections);
    let local: Vec<Vec<f64>> = sections.iter().map(|sec| centripetal_parameters(sec, alpha)).collect();
    let u = chain_parameters(&local, sections);
    let fixed = !(free_junctions && s > 1);
    let junctions: Vec<Junction> = chain.junctions.iter().map(|j| Junction { geometric: false, fixed, ..*j }).collect();
    let joined = ChainConstraints::new(sections, &knots, p, junctions, End::default(), End::default(), rows)?;
    let constraints = joined.build(&[]);

    let mut offsets = vec![0];
    for n in &counts {
        offsets.push(offsets[offsets.len() - 1] + n);
    }
    let basis = SparseRows::new(&u, &knots, &offsets, p, 0, |v| locate(v, s));
    // Solved for the offsets from the centroid, so that nothing depends on
    // where the data lie: the data, the constraints' right-hand side and the
    // fairing (which a translation does not change) all see offsets.
    let center = data.iter().sum::<Vec2>() / data.len() as f64;
    let centered = DMatrix::from_fn(data.len(), 2, |i, k| data[i][k] - center[k]);
    let center_rows = DMatrix::from_fn(*offsets.last().unwrap(), 2, |_, k| center[k]);
    // The bending vanishes only on a straight section, which two of its
    // points determine, and the stretching of a degree-1 chain only on a
    // section that is one point, which any of its points determines, so
    // the system is regular at any count.
    let (fairing, weight) = if p >= 2 {
        (bending_weights(joined.measures(), &knots, p), FAIRING)
    } else {
        (stretching_weights(joined.measures(), &knots, p), STRETCHING)
    };
    let a = basis.gram() + fairing.tr_mul(&fairing) * (weight * data.len() as f64);
    let d = &constraints.d - &constraints.c * &center_rows;
    let control = KktSolver::new(&a, &constraints.c, 0.0).solve(&basis.tr_mul(&centered), Some(&d)) + center_rows;

    let section_control_points: Vec<Vec<Vec2>> =
        offsets.windows(2).map(|w| (w[0]..w[1]).map(|i| Vec2::new(control[(i, 0)], control[(i, 1)])).collect()).collect();
    let curves: Vec<BSpline> = section_control_points
        .iter()
        .zip(&knots)
        .map(|(c, k)| BSpline { degree: p, knots: k.clone(), control_points: c.clone() })
        .collect();
    // Of the airfoil's own points.
    let squared: Vec<f64> = data.iter().zip(&u).map(|(d, &v)| (evaluate_chain(&curves, v, 0) - d).norm_squared()).collect();
    // In chords.
    let error = chain.frame.per_chord(chain.rms((squared.iter().sum::<f64>() / squared.len() as f64).sqrt(), || squared.clone()));
    monitor.update(&Update {
        kind: UpdateKind::Evaluation,
        control_points: &section_control_points,
        knots: &knots,
        degree: p,
        error,
        evaluations: 1,
    });
    Ok(RawResult {
        section_control_points,
        degree: p,
        section_knots: None,
        error,
        rms_error: error,
        iterations: 1,
        evaluations: 1,
        success: true,
        message: String::new(),
        seconds: None,
        earlier: vec![],
        search: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimize::Unmonitored;
    use bspline_varpro::airfoil::Naca4;
    use bspline_varpro::minimum_control_points;

    /// The junctions of a nose cut into 15, 8 and 15 control points join
    /// the sections as one curve over the parameter the points are given:
    /// measured in the other parameterization the join fits them worse, at
    /// C1 to C3, centripetal or chord length.
    #[test]
    fn a_nose_cut_is_joined_in_the_points_own_parameter() {
        let points: Vec<Vec2> =
            Naca4::new("2412", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
        let sections = vec![points[..=70].to_vec(), points[70..=80].to_vec(), points[80..].to_vec()];
        let config = SplineConfig { num_control_points: 15, ..SplineConfig::default() };
        for order in 1..=3 {
            let junctions = vec![Junction::new(order, false, true).unwrap(); 2];
            let need = minimum_control_points(&[order, order], config.degree);
            let own = vec![true; 159];
            let chain = Chain { sections: sections.clone(), junctions, need, most: vec![None, Some(8), None], own, frame: crate::geometry::ChordFrame::UNIT };
            assert_eq!(chain.counts(15), vec![15, 8, 15]);
            for (own, other) in [(0.5, 1.0), (1.0, 0.5)] {
                let error = |rows| solve(&config, &chain, &mut Unmonitored, own, rows, false).unwrap().error;
                let (right, wrong) = (error(own), error(other));
                assert!(right < 0.85 * wrong, "C{order}, parameters {own}: {right:e} against {wrong:e}");
            }
        }
    }

    fn naca2412(per_side: usize) -> Vec<Vec2> {
        Naca4::new("2412", true).unwrap().points(per_side).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect()
    }

    /// The Direct LSQ control points of `points` moved by `shift`, moved back.
    fn fitted(points: &[Vec2], degree: usize, count: usize, order: usize, free: bool, shift: Vec2) -> Vec<Vec<Vec2>> {
        use crate::geometry::AirfoilData;
        use crate::models::{ContinuityMode, OptimizerType};
        let continuity = [ContinuityMode::G0, ContinuityMode::G1, ContinuityMode::G2, ContinuityMode::G3][order];
        let config = SplineConfig { degree, num_control_points: count, continuity, geometric_continuity: false, ..SplineConfig::default() };
        let options = OptimizationConfig { optimizer: OptimizerType::DirectLsq, optimize_le_position: free, ..OptimizationConfig::default() };
        let moved: Vec<Vec2> = points.iter().map(|p| p + shift).collect();
        let airfoil = AirfoilData::new(moved, config.split(), "", "", 6).unwrap();
        let r = crate::optimize::run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        r.section_control_points.iter().map(|s| s.iter().map(|p| p - shift).collect()).collect()
    }

    fn apart(a: &[Vec<Vec2>], b: &[Vec<Vec2>]) -> f64 {
        assert_eq!(a.iter().map(Vec::len).collect::<Vec<_>>(), b.iter().map(Vec::len).collect::<Vec<_>>());
        a.iter().flatten().zip(b.iter().flatten()).map(|(x, y)| (x - y).norm()).fold(0.0, f64::max)
    }

    /// The fit of an outline moved by 1e5 is the fit moved, to the rounding
    /// of coordinates of that size (1.3e-11 to 3.1e-11 measured; a ridge on the
    /// control points as they lay put them 1.05e-5 apart), at C2 and C3,
    /// junctions fixed or free.
    #[test]
    fn a_moved_outline_gives_the_moved_fit() {
        let points = naca2412(81);
        for order in [2, 3] {
            for free in [false, true] {
                let here = fitted(&points, 5, 25, order, free, Vec2::zeros());
                for shift in [Vec2::new(1e5, 0.0), Vec2::new(1e5, -1e5)] {
                    let there = fitted(&points, 5, 25, order, free, shift);
                    assert!(apart(&here, &there) < 1e-9, "C{order}, free {free}, {shift:?}: {:e}", apart(&here, &there));
                }
            }
        }
    }

    /// With more control points than the points determine (30 to the 21
    /// points of a side) the fit is the curve through the points that bends
    /// least: within 2e-4 of the airfoil they were taken from (7.2e-5
    /// measured; the smallest control points left it by 1.3e-3, and those
    /// nearest the coordinate origin by 2.2e-3, a shift of 1 moving them by
    /// 0.10). It does not depend on where the points lie or the direction
    /// they run, beyond the rounding of a solve the points leave
    /// ill-conditioned: to 1e-7 for the points moved by 1e5 and reversed
    /// (7.1e-9 and 1.1e-8 measured).
    #[test]
    fn counts_the_points_leave_open_take_the_fairest_curve() {
        let points = naca2412(21);
        let here = fitted(&points, 5, 30, 2, false, Vec2::zeros());
        let there = fitted(&points, 5, 30, 2, false, Vec2::new(1e5, -1e5));
        assert!(apart(&here, &there) < 1e-7, "moved: {:e}", apart(&here, &there));
        let reversed: Vec<Vec2> = points.iter().rev().copied().collect();
        let back: Vec<Vec<Vec2>> = fitted(&reversed, 5, 30, 2, false, Vec2::zeros()).iter().rev().map(|s| s.iter().rev().copied().collect()).collect();
        assert!(apart(&here, &back) < 1e-7, "reversed: {:e}", apart(&here, &back));
        let curves: Vec<BSpline> =
            here.iter().map(|c| BSpline { degree: 5, knots: open_uniform_knots(5, c.len()).unwrap(), control_points: c.clone() }).collect();
        let truth = Naca4::new("2412", true).unwrap().points(1001);
        let worst = bspline_varpro::chain::chain_deviations(&truth, &curves).into_iter().fold(0.0, f64::max);
        assert!(worst < 2e-4, "{worst:e}");
    }

    /// A chain of degree 1 with more control points than points (30 to the
    /// 21 points of a side, C0, the junction free or fixed) puts the control
    /// points the points leave open on the line between their neighbours:
    /// the curve is within 2e-3 of the airfoil (1.46e-3 measured, the
    /// distance of the straight lines between its points; the control points
    /// nearest the centroid left it by 2e-2), and it is the same for the
    /// points moved by 1e5 and listed the other way to 5e-9 (4.6e-10 and
    /// 3.5e-10 measured).
    #[test]
    fn a_degree_one_chain_left_open_takes_the_straightest_curve() {
        let points = naca2412(21);
        for free in [true, false] {
            let here = fitted(&points, 1, 30, 0, free, Vec2::zeros());
            let there = fitted(&points, 1, 30, 0, free, Vec2::new(1e5, -1e5));
            assert!(apart(&here, &there) < 5e-9, "free {free}, moved: {:e}", apart(&here, &there));
            let reversed: Vec<Vec2> = points.iter().rev().copied().collect();
            let back: Vec<Vec<Vec2>> =
                fitted(&reversed, 1, 30, 0, free, Vec2::zeros()).iter().rev().map(|s| s.iter().rev().copied().collect()).collect();
            assert!(apart(&here, &back) < 5e-9, "free {free}, reversed: {:e}", apart(&here, &back));
            let curves: Vec<BSpline> =
                here.iter().map(|c| BSpline { degree: 1, knots: open_uniform_knots(1, c.len()).unwrap(), control_points: c.clone() }).collect();
            let truth = Naca4::new("2412", true).unwrap().points(1001);
            let worst = bspline_varpro::chain::chain_deviations(&truth, &curves).into_iter().fold(0.0, f64::max);
            assert!(worst < 2e-3, "free {free}: {worst:e}");
        }
    }
}
