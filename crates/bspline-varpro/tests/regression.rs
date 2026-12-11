//! Reference fits of the specification (section 21, item 11), and the
//! properties a fit has whatever its data: the same curve from either end
//! of the points, at every step; a mirror-image curve for a symmetric
//! outline; the same curve at any scale and point count; free knots no
//! worse than uniform ones and off the gap floor where the data have no
//! feature. The properties are fast and run with the suite.

use bspline_varpro::airfoil::{default_tolerance, Naca4};
use bspline_varpro::{fit, ChainOptions, Continuity, FitOptions, Junction, KnotPlacement, Silent, Vec2};

fn naca2412() -> Vec<Vec<Vec2>> {
    let points: Vec<Vec2> =
        Naca4::new("2412", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    vec![points[..81].to_vec(), points[80..].to_vec()]
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs()
}

#[test]
fn varpro_g3_fixed_count() {
    let sections = naca2412();
    assert_eq!(default_tolerance(&sections.concat(), Some(6)), 1e-6);
    let options = FitOptions {
        chain: ChainOptions { continuity: Continuity::All(Junction::new(3, true, true).unwrap()), ..ChainOptions::default() },
        knot_placement: KnotPlacement::Uniform,
        ..FitOptions::default()
    };
    let result = fit(&sections, &[25, 25], 5, &options, &mut Silent).unwrap();
    assert_eq!(result.num_control_points(), vec![25, 25]);
    assert!(result.success, "{}", result.message);
    assert_eq!(result.message, "`ftol` termination condition is satisfied.");
    // Python's 8.978e-7 (in 33 evaluations) was fitted with the bending
    // weighed by a property of the knots; the default smoothing of the
    // chain's bending over the points' parameter, against the mean squared
    // distance, weighs it 0.77 times as much here.
    assert!(close(result.rms_error, 8.889e-7, 1e-3), "rms {}", result.rms_error);
    assert_eq!(result.nfev, 32);
}

/// A fit does not depend on the end its points are listed from, so the
/// fit of a symmetric outline is symmetric: nothing asks for it. Here to
/// rounding (2e-14 to 9e-12), for geometric and parametric junctions of
/// every order, pinned to the nose point or fitted.
#[test]
fn a_symmetric_outline_gets_a_symmetric_curve() {
    let points: Vec<Vec2> = Naca4::new("0010", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    let sections = vec![points[..=80].to_vec(), points[80..].to_vec()];
    for (geometric, fixed) in [(true, true), (false, true), (true, false), (false, false)] {
        for order in 0..=3 {
            let chain = ChainOptions {
                continuity: Continuity::All(Junction::new(order, geometric, true).unwrap()),
                fix_junctions: fixed,
                ..ChainOptions::default()
            };
            let result = fit(&sections, &[25, 25], 5, &FitOptions { chain, ..FitOptions::default() }, &mut Silent).unwrap();
            let (upper, lower) = (&result.control_points[0], &result.control_points[1]);
            let apart = (0..25).map(|i| (Vec2::new(upper[24 - i].x, -upper[24 - i].y) - lower[i]).norm()).fold(0.0, f64::max);
            assert!(apart < 1e-10, "order {order}, geometric {geometric}, pinned {fixed}: {apart:e}");
            // The speed ratio and the third-order shift are odd in the
            // direction: zero at a symmetric junction, as far as the fit converges.
            let odd = result.theta.iter().step_by(2).fold(0.0f64, |m, t| m.max(t.abs()));
            assert!(odd < 1e-6, "order {order}: {:?}", result.theta);
        }
    }
}

/// The weights have no unit: a chain with a short section at the nose,
/// moved and scaled by 1000, is fitted to the same curve, its control
/// points moved and scaled alike. (A section of coincident points, which
/// was given an interval of 1 in the data's unit, is refused instead.)
#[test]
fn a_short_section_is_fitted_alike_at_any_scale() {
    let points: Vec<Vec2> = naca2412().concat();
    let points: Vec<Vec2> = points[..81].iter().chain(&points[82..]).copied().collect();
    let cut = |p: &[Vec2]| vec![p[..=78].to_vec(), p[78..=80].to_vec(), p[80..].to_vec()];
    let shift = Vec2::new(-300.0, 50.0);
    let moved: Vec<Vec2> = points.iter().map(|p| p * 1000.0 + shift).collect();
    for (order, geometric) in [(0, false), (2, false), (2, true)] {
        let chain = ChainOptions { continuity: Continuity::All(Junction::new(order, geometric, true).unwrap()), ..ChainOptions::default() };
        let options = FitOptions { chain, ..FitOptions::default() };
        let one = fit(&cut(&points), &[15, 6, 15], 5, &options, &mut Silent).unwrap();
        let other = fit(&cut(&moved), &[15, 6, 15], 5, &options, &mut Silent).unwrap();
        let apart = one
            .control_points
            .iter()
            .flatten()
            .zip(other.control_points.iter().flatten())
            .map(|(p, q)| (p - (q - shift) / 1000.0).norm())
            .fold(0.0, f64::max);
        assert!(apart < 1e-9, "order {order}, geometric {geometric}: {apart:e}");
    }
}

/// Control points of `other`, fitted to the points listed the other way
/// round, against those of `one`: the largest distance.
fn reversed_apart(one: &bspline_varpro::FitResult, other: &bspline_varpro::FitResult) -> f64 {
    let back: Vec<Vec2> = other.control_points.iter().rev().flat_map(|s| s.iter().rev().copied()).collect();
    one.control_points.iter().flatten().zip(&back).map(|(a, b)| (a - b).norm()).fold(0.0, f64::max)
}

/// The same curve whichever end a cambered outline is listed from, at every
/// step: the junction point is the end of one section and the start of the
/// other, so nothing at it is taken from one section. Part-way the fits
/// differ by rounding carried through the steps (the data moved by a
/// quarter, the same fit in other digits, differ as much: 4.7e-11 after
/// two evaluations at G3, 3e-10 after five; here at most 8.3e-11 and
/// 1.0e-9); converged, to rounding (1.1e-12 to 3.3e-11, where the junction
/// point taken from one section gave 5.6e-9 to 1.9e-6).
#[test]
fn the_direction_of_the_points_does_not_matter() {
    let points: Vec<Vec2> = Naca4::new("2412", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    let reversed: Vec<Vec2> = points.iter().rev().copied().collect();
    let cut = |p: &[Vec2]| vec![p[..=80].to_vec(), p[80..].to_vec()];
    for fixed in [true, false] {
        for order in 1..=3 {
            let chain = ChainOptions {
                continuity: Continuity::All(Junction::new(order, true, true).unwrap()),
                fix_junctions: fixed,
                ..ChainOptions::default()
            };
            for (max_nfev, bound) in [(Some(2), 1e-9), (Some(5), 1e-8), (None, 1e-10)] {
                let options = FitOptions { chain: chain.clone(), max_nfev, ..FitOptions::default() };
                let one = fit(&cut(&points), &[25, 25], 5, &options, &mut Silent).unwrap();
                let other = fit(&cut(&reversed), &[25, 25], 5, &options, &mut Silent).unwrap();
                let case = format!("G{order}, pinned {fixed}, max_nfev {max_nfev:?}");
                assert_eq!(one.nfev, other.nfev, "{case}");
                let apart = reversed_apart(&one, &other);
                assert!(apart < bound, "{case}: {apart:e}");
                // The speed ratio and the third-order shift change sign, the
                // second-order one stays.
                for (k, (t, r)) in one.theta.iter().zip(&other.theta).enumerate() {
                    let sign = if k == 1 { 1.0 } else { -1.0 };
                    assert!((t - sign * r).abs() < 1e3 * bound * (1.0 + t.abs()), "{case}: {:?} {:?}", one.theta, other.theta);
                }
            }
        }
    }
}

/// A symmetric wedge cut into four sections at mirrored points: the fit is
/// symmetric, the junctions off the axis included. Each of those is the
/// end of one section and the start of the next, listed one way above the
/// axis and the other way below it, so a rule that took the junction point
/// from one section made the fit lopsided (G3: control points 1.2e-2 apart
/// from their mirror images, the curve 1.2e-4; G1 1e-1). Part-way to
/// rounding at every order (1e-12 after five evaluations). Converged, G2
/// and G3 to rounding as far as the fit converges (3e-10 to 8e-9); at G1
/// the symmetric fit is unstable for this shape: rounding of about 1e-12
/// after ten evaluations grows about twofold each evaluation (7e-10 after
/// 18, 1e-8 after 22) until the solver stops, 7.7e-8 apart pinned and
/// 5.3e-7 fitted (the data moved, scaled or both, 2e-7 to 6e-7 of its
/// size). Which side it turns to is set by rounding, not by a one-sided
/// rule: a step commutes with reversing the points to about 1e-14.
#[test]
fn a_symmetric_wedge_in_four_sections_gets_a_symmetric_curve() {
    let xs: Vec<f64> = (0..=50).map(|i| 1.0 - i as f64 * 0.02).collect();
    let half = |x: f64| 0.1 * x.min(1.0 - x) + 0.02 * x;
    let points: Vec<Vec2> = xs.iter().map(|&x| Vec2::new(x, half(x))).chain(xs.iter().rev().skip(1).map(|&x| Vec2::new(x, -half(x)))).collect();
    let sections: Vec<Vec<Vec2>> = (0..4).map(|s| points[25 * s..=25 * (s + 1)].to_vec()).collect();
    for fixed in [true, false] {
        for order in 1..=3 {
            let chain = ChainOptions { continuity: Continuity::All(Junction::new(order, true, true).unwrap()), fix_junctions: fixed, ..ChainOptions::default() };
            for (max_nfev, bound) in [(Some(5), 1e-9), (None, if order == 1 { 1e-5 } else { 1e-7 })] {
                let result = fit(&sections, &[12; 4], 5, &FitOptions { chain: chain.clone(), max_nfev, ..FitOptions::default() }, &mut Silent).unwrap();
                let flat: Vec<Vec2> = result.control_points.iter().flatten().copied().collect();
                let n = flat.len();
                let apart = (0..n).map(|i| (Vec2::new(flat[n - 1 - i].x, -flat[n - 1 - i].y) - flat[i]).norm()).fold(0.0, f64::max);
                assert!(apart < bound, "G{order}, pinned {fixed}, max_nfev {max_nfev:?}: {apart:e}");
            }
        }
    }
}

/// Sections that share no point have no point to pin their junction to:
/// pinned or not, it is fitted, and neither section's end point is the
/// reference, so the fit is the same from either end.
#[test]
fn sections_that_share_no_point_are_fitted_alike_from_either_end() {
    let points: Vec<Vec2> = Naca4::new("2412", true).unwrap().points(41).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    let reversed: Vec<Vec2> = points.iter().rev().copied().collect();
    let fit_cut = |p: &[Vec2], at: usize, fixed: bool| {
        let chain = ChainOptions {
            continuity: Continuity::All(Junction::new(1, true, true).unwrap()),
            fix_junctions: fixed,
            ..ChainOptions::default()
        };
        fit(&[p[..at].to_vec(), p[at..].to_vec()], &[12, 12], 5, &FitOptions { chain, ..FitOptions::default() }, &mut Silent).unwrap()
    };
    // Points 0 to 39 and 40 to 80, the nose point (40) starting the second.
    let one = fit_cut(&points, 40, true);
    assert!(one.success, "{}", one.message);
    assert_eq!(one.control_points, fit_cut(&points, 40, false).control_points);
    let apart = reversed_apart(&one, &fit_cut(&reversed, 41, true));
    assert!(apart < 1e-9, "{apart:e}");
}

fn g2(smoothing: f64) -> ChainOptions {
    ChainOptions { continuity: Continuity::All(Junction::new(2, true, true).unwrap()), smoothing, ..ChainOptions::default() }
}

/// Fits of the outline `code`, 81 points a side, two sections of `count`
/// control points, on uniform and on free knots; the free-knot fit no worse.
fn free_knots_against_uniform(code: &str, count: usize, order: usize, geometric: bool) -> (bspline_varpro::FitResult, bspline_varpro::FitResult) {
    let points: Vec<Vec2> = Naca4::new(code, true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    let sections = vec![points[..=80].to_vec(), points[80..].to_vec()];
    let fit_with = |knot_placement| {
        let chain = ChainOptions { continuity: Continuity::All(Junction::new(order, geometric, true).unwrap()), ..ChainOptions::default() };
        fit(&sections, &[count, count], 5, &FitOptions { chain, knot_placement, ..FitOptions::default() }, &mut Silent).unwrap()
    };
    let (uniform, free) = (fit_with(KnotPlacement::Uniform), fit_with(KnotPlacement::Free));
    assert!(free.success, "{}", free.message);
    assert!(free.rms_error <= uniform.rms_error, "{code}, order {order}, geometric {geometric}: free {:e}, uniform {:e}", free.rms_error, uniform.rms_error);
    (uniform, free)
}

/// Where an outline has a feature: the points at which it turns faster
/// than on average, the angle it turns through at a point over the mean of
/// the chords beside it against its whole turning over its whole length. A
/// rule of the data alone, the same for every fit and stated before any
/// (NACA 0012: the nose, the first 9.5 % of the chord either side).
fn turns_fast(outline: &[Vec2]) -> Vec<bool> {
    let n = outline.len();
    let chord = |i: usize| (outline[i + 1] - outline[i]).norm();
    let turn = |i: usize| {
        let (a, b) = (outline[i] - outline[i - 1], outline[i + 1] - outline[i]);
        (a.x * b.y - a.y * b.x).atan2(a.dot(&b)).abs()
    };
    let average = (1..n - 1).map(turn).sum::<f64>() / (0..n - 1).map(chord).sum::<f64>();
    (0..n).map(|i| i > 0 && i + 1 < n && turn(i) / (0.5 * (chord(i - 1) + chord(i))) > average).collect()
}

/// The knot spans of `result` on the gap floor, each as five points of its
/// curve from one end to the other.
fn spans_on_the_floor(result: &bspline_varpro::FitResult) -> Vec<Vec<Vec2>> {
    let mut spans = Vec::new();
    for (knots, curve) in result.knots.iter().zip(result.curves()) {
        let inner = bspline_varpro::interior_knots(knots, 5);
        let ends: Vec<f64> = [0.0].iter().chain(inner).chain(&[1.0]).copied().collect();
        for w in ends.windows(2) {
            if w[1] - w[0] <= 1.1 * bspline_varpro::MIN_KNOT_GAP {
                spans.push((0..=4).map(|k| curve.point(w[0] + (w[1] - w[0]) * k as f64 / 4.0)).collect());
            }
        }
    }
    spans
}

/// NACA 0012 at 12 control points a side: free knots no worse than uniform
/// ones, and a knot span on the gap floor (0.05 at this count) only where
/// the outline has a feature, every point of the span nearest a point of
/// the outline that turns faster than on average (`turns_fast`). While the
/// penalty was divided by a property of the knots, every order from G1 to
/// C3 put three spans a side on the floor at the trailing edge, x 0.78 to 1.
fn free_knots_of_naca0012_leave_the_floor(order: usize, geometric: bool) {
    let outline: Vec<Vec2> = Naca4::new("0012", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    let fast = turns_fast(&outline);
    let (_, free) = free_knots_against_uniform("0012", 12, order, geometric);
    for span in spans_on_the_floor(&free) {
        for p in &span {
            let nearest = (0..outline.len()).min_by(|&i, &j| (outline[i] - p).norm().total_cmp(&(outline[j] - p).norm())).unwrap();
            assert!(fast[nearest], "order {order}, geometric {geometric}: a span on the floor from x = {} to {}, at x = {} the outline has no feature", span[0].x, span[4].x, p.x);
        }
    }
}

/// The penalty does not pack free knots. It is the curve's own bending,
/// which moving the knots does not change, so packing them gains nothing:
/// at G2 no knot span of NACA 0012 is on the floor, and the fit is better
/// than on uniform knots, RMS 2.765e-7 against 2.937e-7. (While the penalty
/// was divided by a property of the knots, both sections' first knots sat
/// on the gap floor, 0.05, 0.10, 0.15, at a worse RMS than uniform knots,
/// 5.04e-7 against 4.55e-7.)
///
/// At 25 a side (the app's default before it became 10), the free-knot fit is better for C2 and
/// G3 (RMS 2.270e-7 against 2.350e-7 on uniform knots, 2.367e-7 against
/// 2.674e-7) and for G2 without smoothing (1.744e-7 against 1.794e-7, 12
/// of 20 gaps a side on the floor of 0.025), but not for G2 at the default
/// smoothing: 2.495e-7 against 2.347e-7, 8 gaps a side on the floor from
/// x = 0.93 to 0.63, where the outline has no feature: a worse local
/// minimum. With the forward-difference knot columns all four ended worse
/// than uniform knots, after 63 to 80 evaluations: their rounding noise
/// stopped the fits (1274 to 1907 evaluations now; 5626 without
/// smoothing). Too slow for this suite.
#[test]
fn free_knots_leave_the_gap_floor() {
    free_knots_of_naca0012_leave_the_floor(2, true);
}

/// At G3 the free knots crowd at the nose, a knot span on the floor each
/// side of the junction (x below 0.004), and nowhere else; RMS 3.541e-7
/// against 1.840e-6 on uniform knots.
#[test]
fn free_g3_knots_reach_the_gap_floor_only_at_the_nose() {
    free_knots_of_naca0012_leave_the_floor(3, true);
}

/// At C2 the free knots crowd at the nose too, a knot span on the floor
/// each side from x = 0.007 to 0.020; RMS 2.576e-7 against 3.605e-7 on
/// uniform knots.
#[test]
fn free_c2_knots_reach_the_gap_floor_only_at_the_nose() {
    free_knots_of_naca0012_leave_the_floor(2, false);
}

/// At C3 three knot spans a side are on the floor, from the nose to
/// x = 0.032; RMS 3.512e-7 against 2.608e-6 on uniform knots.
#[test]
fn free_c3_knots_reach_the_gap_floor_only_at_the_nose() {
    free_knots_of_naca0012_leave_the_floor(3, false);
}

/// A free-knot fit, which starts on uniform knots, is no worse than the
/// uniform-knot fit of the same count: NACA 2412 at 10 control points a
/// side, G1, G2, G3 and C2,
/// RMS 1.97e-6, 1.96e-6, 5.95e-6 and 6.48e-6 against 8.71e-6, 8.66e-6,
/// 1.31e-5 and 8.72e-6. (Its knots crowd at the curvature jump of the mean
/// line, a feature of the data: see `varpro_g2_free_knots`.) A plain
/// property of a cambered outline, not a regression check: the penalty
/// divided by a property of the knots, with its Cholesky root and
/// forward-difference knot columns, passed it too (6.68e-6, 6.67e-6,
/// 6.70e-6 and 6.57e-6 against 2.08e-5, 2.08e-5, 2.26e-5 and 2.08e-5).
/// The NACA 0012 cases above, where that penalty made free knots worse
/// or packed them at the trailing edge, are the ones that catch it.
#[test]
fn free_knots_are_no_worse_than_uniform_knots() {
    for (order, geometric) in [(1, true), (2, true), (3, true), (2, false)] {
        free_knots_against_uniform("2412", 10, order, geometric);
    }
}

fn naca_cut(code: &str, per_side: usize) -> (Vec<Vec<Vec2>>, Vec<Vec<Vec2>>) {
    let points: Vec<Vec2> =
        Naca4::new(code, true).unwrap().points(per_side).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
    let reversed: Vec<Vec2> = points.iter().rev().copied().collect();
    let cut = |p: &[Vec2]| vec![p[..per_side].to_vec(), p[per_side - 1..].to_vec()];
    (cut(&points), cut(&reversed))
}

/// A free-knot fit of two sections, its junction pinned to the point they
/// share or fitted.
fn free_knot_fit(sections: &[Vec<Vec2>], count: usize, order: usize, geometric: bool, fixed: bool, max_nfev: Option<usize>) -> bspline_varpro::FitResult {
    let chain = ChainOptions { continuity: Continuity::All(Junction::new(order, geometric, true).unwrap()), fix_junctions: fixed, ..ChainOptions::default() };
    let options = FitOptions { chain, knot_placement: KnotPlacement::Free, max_nfev, ..FitOptions::default() };
    fit(sections, &[count, count], 5, &options, &mut Silent).unwrap()
}

/// Free knots on a symmetric outline are mirror images, and so are the
/// control points, at every step and with the junction pinned or fitted:
/// the penalty's rows are its quadrature, with no preferred end, and the
/// knot columns are exact. (With the Cholesky root of the penalty and
/// forward-difference knot columns these four fits, pinned, were 1.8e-5,
/// 3.4e-5, 3.6e-4 and 7.7e-6 off their mirror images; now 1.4e-11,
/// 5.9e-12, 5.1e-12 and 2.6e-11, fitted 2.5e-11, 3.7e-12, 3.8e-11 and
/// 2.2e-11, and after two and five evaluations within 1e-10, the knots
/// within 2.4e-10.) A fit can still stop lopsided where its valley is
/// flat: NACA 0012, 81 points a side, G3, 10 control points ends 4.6e-5
/// off on the optimizer's stopping test, above the symmetric fit, which a
/// start from its mirror-symmetrized state reaches (spec 8.11).
#[test]
fn a_symmetric_outline_gets_symmetric_free_knots() {
    let (sections, _) = naca_cut("0012", 21);
    for fixed in [true, false] {
        for (order, geometric, count) in [(1, true, 8), (2, true, 8), (2, false, 8), (3, true, 7)] {
            for max_nfev in [Some(2), Some(5), None] {
                let result = free_knot_fit(&sections, count, order, geometric, fixed, max_nfev);
                let case = format!("order {order}, geometric {geometric}, pinned {fixed}, max_nfev {max_nfev:?}");
                if max_nfev.is_none() {
                    assert!(result.success, "{case}: {}", result.message);
                }
                let (upper, lower) = (&result.control_points[0], &result.control_points[1]);
                let n = upper.len();
                let apart = (0..n).map(|i| (Vec2::new(upper[n - 1 - i].x, -upper[n - 1 - i].y) - lower[i]).norm()).fold(0.0, f64::max);
                assert!(apart < 1e-9, "{case}: {apart:e}");
                let apart = knots_apart(&result.knots[0], &result.knots[1]);
                assert!(apart < 1e-8, "{case}: knots {apart:e}");
            }
        }
    }
}

/// A cambered outline listed from the other end gets the same free-knot
/// fit, in as many evaluations, at every step, with the junction pinned or
/// fitted: its knots are the mirror images of the other's. (These fits,
/// pinned, were 1.3e-6, 1.0e-6, 4.8e-7 and 7.2e-5 apart, in different
/// numbers of evaluations; now 1.9e-11, 3.5e-11, 4.2e-11 and 2.2e-11,
/// fitted 2.3e-11, 1.1e-11 and 7.7e-11 at G1, G2 and C2, and after two
/// and five evaluations within 1e-10, the knots within 2.4e-10.)
///
/// G3 at 7 with its junction fitted ends in a flat valley, where the
/// optimizer crawls for hundreds of evaluations (RMS 4.065e-5 after 50,
/// 4.031e-5 after 100, 4.005e-5 after 400) and rounding grows about
/// 1.2-fold each evaluation: 1.6e-11 apart after 20, 9.7e-9 after 50,
/// 8.6e-6 after 100, 1.2e-5 at the end (400 and 416 evaluations). That is
/// not the direction: the same points moved by a quarter or scaled by 3
/// end 5.8e-6 and 1.4e-5 from the first fit, after 369 and 404. So that
/// case is held to the rule part-way only (pinned it ends 2.2e-11 apart
/// after 121 evaluations).
#[test]
fn the_direction_of_the_points_does_not_matter_with_free_knots() {
    let (forward, backward) = naca_cut("2412", 21);
    for fixed in [true, false] {
        for (order, geometric, count) in [(1, true, 8), (2, true, 8), (2, false, 8), (3, true, 7)] {
            let flat_valley = !fixed && order == 3;
            for max_nfev in [Some(2), Some(5), None].into_iter().filter(|m| !(flat_valley && m.is_none())) {
                let fit_of = |sections| free_knot_fit(sections, count, order, geometric, fixed, max_nfev);
                let (one, other) = (fit_of(&forward), fit_of(&backward));
                let case = format!("order {order}, geometric {geometric}, pinned {fixed}, max_nfev {max_nfev:?}");
                assert_eq!(one.nfev, other.nfev, "{case}");
                let apart = reversed_apart(&one, &other);
                assert!(apart < 1e-9, "{case}: {apart:e}");
                for (a, b) in one.knots.iter().zip(other.knots.iter().rev()) {
                    let apart = knots_apart(a, b);
                    assert!(apart < 1e-9, "{case}: knots {apart:e}");
                }
            }
        }
    }
}

fn search_to(sections: &[Vec<Vec2>], tolerance: f64, continuity: Continuity, knot_placement: KnotPlacement) -> bspline_varpro::FitResult {
    use bspline_varpro::{fit_to_tolerance, ToleranceOptions};
    let chain = ChainOptions { continuity, ..ToleranceOptions::default().chain };
    let options = ToleranceOptions { chain, knot_placement, ..ToleranceOptions::default() };
    fit_to_tolerance(sections, tolerance, 5, &options, &mut Silent).unwrap()
}

/// How far the knots `one` are from the mirror image of `other`.
fn knots_apart(one: &[f64], other: &[f64]) -> f64 {
    let (one, other) = (bspline_varpro::interior_knots(one, 5), bspline_varpro::interior_knots(other, 5));
    assert_eq!(one.len(), other.len());
    one.iter().zip(other.iter().rev()).map(|(a, b)| (a - (1.0 - b)).abs()).fold(0.0, f64::max)
}

/// The tolerance search has no section order: it lowers the counts in
/// rounds from one common fit, keeps the best step, and takes tied steps
/// together. A symmetric outline in two sections, listed either way, ends
/// with mirror-image counts and knots. (The search lowered section 0 first,
/// as far as the tolerance allowed, and section 1 got what was left: 6 and 8
/// control points on uniform knots, 6 and 7 with free knots, the knot in
/// section 1, whichever surface was listed first.) It holds as far as the
/// fits are symmetric, which the search does not make them: at 2e-6 the
/// warm-started uniform fit at 9 and 9 is lopsided (1.22e-6 and 6.79e-7, a
/// fresh one is symmetric at 2.02e-6), and the search ends at 9 and 7.
#[test]
fn a_symmetric_outline_gets_a_symmetric_tolerance_search() {
    let (forward, backward) = naca_cut("0012", 61);
    let g3 = Continuity::All(Junction::new(3, true, true).unwrap());
    for (placement, count) in [(KnotPlacement::Uniform, 8), (KnotPlacement::Free, 7)] {
        let one = search_to(&forward, 1e-5, g3.clone(), placement);
        let other = search_to(&backward, 1e-5, g3.clone(), placement);
        for result in [&one, &other] {
            assert!(result.success, "{placement:?}: {}", result.message);
            assert_eq!(result.num_control_points(), [count, count], "{placement:?}");
            let apart = knots_apart(&result.knots[0], &result.knots[1]);
            assert!(apart < 1e-9, "{placement:?}: knots {apart:e} off their mirror image");
        }
        // Listed the other way, each surface gets the same knots.
        for s in 0..2 {
            let apart = one.knots[s].iter().zip(&other.knots[s]).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            assert!(apart < 1e-9, "{placement:?}, section {s}: {apart:e}");
        }
    }
}

/// One section holding both surfaces of a symmetric outline gets
/// mirror-image free knots: where its worst points tie (the two ends, then
/// mirror-image spans) each gets a knot, and tied knots are removed
/// together. (Every interior knot landed on one surface, 0.26 to 0.41, at
/// 10 control points.) A looser tolerance ends with no more control points.
#[test]
fn one_section_holding_both_surfaces_gets_symmetric_knots() {
    let (sections, _) = naca_cut("0012", 61);
    let outline = [[&sections[0][..], &sections[1][1..]].concat()];
    let mut counts = Vec::new();
    for tolerance in [3e-5, 1e-4] {
        let result = search_to(&outline, tolerance, Continuity::Each(vec![]), KnotPlacement::Free);
        assert!(result.success, "{tolerance}: {}", result.message);
        let apart = knots_apart(&result.knots[0], &result.knots[0]);
        assert!(apart < 1e-7, "{tolerance}: knots {apart:e} off their mirror image");
        counts.push(result.num_control_points()[0]);
    }
    assert_eq!(counts, [8, 8]);
}

/// The smoothing weighs the bending against the mean squared distance of
/// the points, so the same outline with twice the points, the midpoints of
/// its parameter interleaved, gets nearly the same curve: here 4.1e-8
/// apart, with the points 3.9e-6 from it. (While it was against their sum,
/// doubling the points halved the smoothing, and the curves were 1.8e-6
/// apart.)
#[test]
fn twice_the_points_of_an_outline_give_the_same_curve() {
    let fit_with = |per_side: usize| {
        let points = Naca4::new("2412", true).unwrap().points(per_side);
        let sections = vec![points[..per_side].to_vec(), points[per_side - 1..].to_vec()];
        let chain = ChainOptions { continuity: Continuity::All(Junction::new(3, true, true).unwrap()), ..ChainOptions::default() };
        fit(&sections, &[15, 15], 5, &FitOptions { chain, ..FitOptions::default() }, &mut Silent).unwrap().curves()
    };
    let (one, other) = (fit_with(81), fit_with(161));
    let samples = |curves: &[bspline_varpro::BSpline]| -> Vec<Vec2> {
        curves.iter().flat_map(|c| (0..=1000).map(move |i| c.point(i as f64 / 1000.0))).collect()
    };
    let apart = bspline_varpro::chain::chain_deviations(&samples(&one), &other)
        .into_iter()
        .chain(bspline_varpro::chain::chain_deviations(&samples(&other), &one))
        .fold(0.0, f64::max);
    assert!(apart < 2e-7, "{apart:e}");
}

/// Free knots are unknowns of the one Levenberg-Marquardt loop. About 3
/// seconds; run with `cargo test --release -- --ignored`.
#[test]
#[ignore]
fn varpro_g2_free_knots() {
    let sections = naca2412();
    let options = FitOptions { chain: g2(5e-16), knot_placement: KnotPlacement::Free, ..FitOptions::default() };
    let result = fit(&sections, &[12, 12], 5, &options, &mut Silent).unwrap();
    assert!(result.success, "{}", result.message);
    // Python's 2.9394e-7 came with the first interior knot on the minimum
    // gap, where the penalty divided by a property of the knots put it
    // (4.47e-7 here before the penalty measured the curve). The fit ends
    // in a flat valley, where rounding moves the last digits (2.8486e-7 in
    // 679 evaluations with exact knot columns, 2.8487e-7 in 746 with
    // forward differences), well within the 1e-3 of specification 0.3.
    // The knots crowd, 0.05 apart on the gap floor, at the curvature jump
    // of the NACA 4-digit mean line at x = p (0.4): the upper section's
    // from 0.25 to 0.50, at x = 0.60 to 0.33. That is the data, at any
    // smoothing (at the default 5e-12 from 0.24 to 0.49, at x = 0.65 to
    // 0.32, 10 of 14 gaps on the floor; NACA 2312 and 2612 crowd at x =
    // 0.23 to 0.53 and 0.44 to 0.71, NACA 0012, without camber, not at all).
    assert!(close(result.rms_error, 2.8486e-7, 1e-3), "rms {}", result.rms_error);
}

struct Refits(Vec<(Vec<usize>, f64)>);

impl bspline_varpro::Observer for Refits {
    fn refit(&mut self, result: &bspline_varpro::FitResult, deviation: f64) -> bool {
        self.0.push((result.num_control_points(), deviation));
        false
    }
}

fn search(placement: KnotPlacement) -> (bspline_varpro::FitResult, Vec<(Vec<usize>, f64)>) {
    use bspline_varpro::{fit_to_tolerance, ToleranceOptions};
    let options = ToleranceOptions { chain: g2(5e-16), knot_placement: placement, ..ToleranceOptions::default() };
    let mut refits = Refits(vec![]);
    let result = fit_to_tolerance(&naca2412(), 1e-6, 5, &options, &mut refits).unwrap();
    assert!(result.success, "{}", result.message);
    (result, refits.0)
}

/// A few seconds; run with `cargo test --release -- --ignored`. With the
/// bending of the curve itself the search ends at 11 and 12 control
/// points; while the penalty was divided by a property of the knots, which
/// weighed it far more at few control points, it took 19 and 18.
#[test]
#[ignore]
fn varpro_g2_tolerance_search_uniform() {
    let (result, refits) = search(KnotPlacement::Uniform);
    let counts: Vec<Vec<usize>> = refits.iter().map(|r| r.0.clone()).collect();
    assert_eq!(counts, [[6, 6], [7, 7], [8, 8], [9, 9], [10, 10], [11, 11], [11, 12]]);
    assert_eq!(result.num_control_points(), vec![11, 12]);
    assert!(close(result.max_deviation.unwrap(), 8.3929e-7, 1e-3), "{:?}", result.max_deviation);
}

/// Specification 21, item 11: about 20 seconds on its own, up to a minute
/// beside the other two and other work on the machine; run with
/// `cargo test --release -- --ignored`. Python's search ended at 11 and 11
/// control points (7.9338e-7) after 9 refits, with the bending weighed by
/// a property of the knots; with the bending of the curve itself it ends
/// at 9 and 10 after 8. The removals go in rounds from one common fit, the
/// best first: from 10 and 11 to 10 and 10, then 9 and 10 (section 0 went
/// first, to 9 and 11).
#[test]
#[ignore]
fn varpro_g2_tolerance_search_free() {
    let (result, refits) = search(KnotPlacement::Free);
    let counts: Vec<Vec<usize>> = refits.iter().map(|r| r.0.clone()).collect();
    assert_eq!(counts, [[6, 6], [7, 7], [8, 8], [9, 9], [9, 10], [10, 11], [10, 10], [9, 10]]);
    assert_eq!(result.num_control_points(), vec![9, 10]);
    // Flat valleys of the free-knot fits amplify rounding differences of
    // the linear algebra over a few thousand evaluations, here in the sixth
    // digit (9.3179e-7 in 6182 evaluations; 9.3180e-7 with forward-difference
    // knot columns), well within the 1e-3 of specification 0.3.
    assert!(close(result.max_deviation.unwrap(), 9.3179e-7, 1e-3), "{:?}", result.max_deviation);
}
