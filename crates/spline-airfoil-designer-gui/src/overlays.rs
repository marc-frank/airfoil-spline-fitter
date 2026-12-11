//! Geometry of the plot overlays: curvature comb, deviation whiskers and
//! the tolerance band.

use spline_airfoil_designer::analysis::FootPoints;
use spline_airfoil_designer::geometry::ChordFrame;
use spline_airfoil_designer::bspline_varpro::basis::linspace;
use spline_airfoil_designer::{BSpline, Vec2};

/// Teeth per section of the fine grid the comb measures on, at least.
const COMB_FINE_SAMPLES: usize = 4000;
/// Share of the turning angle in the tooth spacing.
const COMB_TURNING_SHARE: f64 = 0.5;

/// Segments and polylines of one colour parity (even or odd section).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Strokes {
    /// Teeth or whiskers, base to tip.
    pub teeth: Vec<[Vec2; 2]>,
    /// Envelopes through the tips, one polyline per section or run.
    pub envelopes: Vec<Vec<Vec2>>,
}

/// Comb quantities.
pub const QUANTITIES: [&str; 4] = ["Curvature (κ)", "Gradient (dκ/ds)", "Acceleration (d²κ/ds²)", "Jerk (d³κ/ds³)"];

fn cumulative_trapezoid(values: &[f64], t: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; values.len()];
    for i in 1..values.len() {
        out[i] = out[i - 1] + 0.5 * (values[i] + values[i - 1]) * (t[i] - t[i - 1]);
    }
    out
}

fn interp(x: f64, xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len();
    if !x.is_finite() || n < 2 || x <= xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    // Within 0..n-1 also where `xs` is not ordered (not a number in it).
    let i = xs.partition_point(|&v| v <= x).saturating_sub(1).min(n - 2);
    let (x0, x1) = (xs[i], xs[i + 1]);
    if x1 == x0 {
        ys[i]
    } else {
        ys[i] + (x - x0) / (x1 - x0) * (ys[i + 1] - ys[i])
    }
}

fn fine_grid(n: usize) -> Vec<f64> {
    linspace(0.0, 1.0, COMB_FINE_SAMPLES.max(20 * n))
}

/// `κ` and `dκ/ds`, 0 where the curve does not move.
fn curvature_and_slope(curve: &BSpline, u: f64) -> (f64, f64) {
    let d = curve.derivatives(u, 3);
    let v = d[1].norm_squared();
    if v <= 0.0 {
        return (0.0, 0.0);
    }
    spline_airfoil_designer::bspline_varpro::curve::curvature_and_slope(d[1], d[2], d[3])
}

/// Parameters of `n` teeth, evenly spaced in a blend of arc length and
/// turning angle, so a leading edge that turns through most of the angle in
/// a short distance gets a matching share of the teeth.
pub fn comb_parameters(curve: &BSpline, n: usize) -> Vec<f64> {
    let t = fine_grid(n);
    let mut speed = Vec::with_capacity(t.len());
    let mut turning = Vec::with_capacity(t.len());
    for &u in &t {
        let d = curve.derivatives(u, 2);
        let v = d[1].norm();
        let cubed = v * v * v;
        let kappa = if cubed <= 1e-12 { 0.0 } else { spline_airfoil_designer::bspline_varpro::curve::cross(d[1], d[2]) / cubed };
        speed.push(v);
        turning.push(if kappa.is_nan() { 0.0 } else { kappa.abs() } * v);
    }
    let s = cumulative_trapezoid(&speed, &t);
    let turn = cumulative_trapezoid(&turning, &t);
    let (s_last, turn_last) = (s[s.len() - 1], turn[turn.len() - 1]);
    if s_last <= 0.0 {
        return linspace(0.0, 1.0, n);
    }
    let measure: Vec<f64> = s
        .iter()
        .zip(&turn)
        .map(|(a, b)| {
            let arc = a / s_last;
            if turn_last > 0.0 {
                (1.0 - COMB_TURNING_SHARE) * arc + COMB_TURNING_SHARE * b / turn_last
            } else {
                arc
            }
        })
        .collect();
    linspace(0.0, 1.0, n).into_iter().map(|v| interp(v, &measure, &t)).collect()
}

/// NumPy's `gradient(values, x, edge_order=2)`.
fn gradient(f: &[f64], x: &[f64]) -> Vec<f64> {
    let n = f.len();
    if n < 3 {
        return vec![0.0; n];
    }
    let mut g = vec![0.0; n];
    for i in 1..n - 1 {
        let (hs, hd) = (x[i] - x[i - 1], x[i + 1] - x[i]);
        g[i] = (hs * hs * f[i + 1] + (hd * hd - hs * hs) * f[i] - hd * hd * f[i - 1]) / (hs * hd * (hd + hs));
    }
    let (d1, d2) = (x[1] - x[0], x[2] - x[1]);
    g[0] = -(2.0 * d1 + d2) / (d1 * (d1 + d2)) * f[0] + (d1 + d2) / (d1 * d2) * f[1] - d1 / (d2 * (d1 + d2)) * f[2];
    let (d1, d2) = (x[n - 2] - x[n - 3], x[n - 1] - x[n - 2]);
    g[n - 1] = d2 / (d1 * (d1 + d2)) * f[n - 3] - (d2 + d1) / (d1 * d2) * f[n - 2] + (2.0 * d2 + d1) / (d2 * (d1 + d2)) * f[n - 1];
    g
}

/// The comb quantity (κ, dκ/ds, d²κ/ds² or d³κ/ds³) at `t`. Orders above
/// the first are differentiated numerically on a dense grid.
pub fn comb_values(curve: &BSpline, t: &[f64], quantity: usize) -> Vec<f64> {
    if quantity <= 1 {
        return t
            .iter()
            .map(|&u| {
                let (k, s) = curvature_and_slope(curve, u);
                if quantity == 0 {
                    k
                } else {
                    s
                }
            })
            .collect();
    }
    let fine = fine_grid(t.len());
    let speed: Vec<f64> = fine.iter().map(|&u| curve.derivative(u, 1).norm()).collect();
    let slope: Vec<f64> = fine.iter().map(|&u| curvature_and_slope(curve, u).1).collect();
    let s = cumulative_trapezoid(&speed, &fine);
    let keep: Vec<usize> = (0..fine.len()).filter(|&i| i == 0 || s[i] > s[i - 1]).collect();
    let grid: Vec<f64> = keep.iter().map(|&i| fine[i]).collect();
    let s: Vec<f64> = keep.iter().map(|&i| s[i]).collect();
    let mut values: Vec<f64> = keep.iter().map(|&i| slope[i]).collect();
    for _ in 0..quantity - 1 {
        values = gradient(&values, &s);
    }
    t.iter().map(|&u| interp(u, &grid, &values)).collect()
}

/// Points of the curves at 200 parameters each, in chain order.
fn chain_samples(curves: &[BSpline]) -> Vec<Vec2> {
    curves.iter().flat_map(|c| linspace(0.0, 1.0, 200).into_iter().map(move |u| c.point(u))).collect()
}

/// The chord of the curves, which the report's measures are in
/// ([`ChordFrame`] of their points at 200 parameters each): from the
/// leading edge, the point farthest from the trailing-edge midpoint, to
/// that midpoint, whatever their size, place or tilt; 1 for curves at unit
/// chord, and for curves without a chord.
pub fn chord_of_curves(curves: &[BSpline]) -> f64 {
    ChordFrame::of(&chain_samples(curves)).length
}

/// How the comb's teeth grow with the quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombLaw {
    /// As the trace draws it: `r asinh(v / r)` of the reference `r`, true
    /// to the quantity where it is small and growing as its logarithm where
    /// it is large, so the nose stays in view.
    Compressed,
    /// In proportion to the quantity: today's comb.
    Linear,
}

impl CombLaw {
    /// A tooth's length for `value` of a comb whose reference is
    /// `reference`, in the units of the value; it keeps the value's sign.
    pub fn length(self, value: f64, reference: f64) -> f64 {
        match self {
            CombLaw::Compressed if reference > 0.0 => reference * (value / reference).asinh(),
            _ => value,
        }
    }
}

/// One tooth of the comb: where it stands on the curve, the outline's
/// outward normal there (the curve's right normal times the chain's
/// [`orientation`]), and the quantity there on the airfoil scaled to a
/// unit chord, signed as it is shown ([`shown_sign`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tooth {
    pub base: Vec2,
    pub normal: Vec2,
    pub value: f64,
}

/// The comb of a chain of curves before it is scaled: the teeth of each
/// section, the chord, and the reference: the median size of the quantity
/// over points spread evenly along the whole outline.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CombTeeth {
    pub sections: Vec<Vec<Tooth>>,
    pub chord: f64,
    pub reference: f64,
}

/// Points along the outline the comb's reference is measured at.
const REFERENCE_SAMPLES: usize = 800;

/// The length of a curve, measured along 400 chords.
fn arc_length(curve: &BSpline) -> f64 {
    let points = curve.points(&linspace(0.0, 1.0, 400));
    points.windows(2).map(|w| (w[1] - w[0]).norm()).sum()
}

/// What a value of the comb's `quantity` on curves of chord `chord` is
/// multiplied by to be the value on the airfoil scaled to a unit chord.
pub fn unit_chord_factor(chord: f64, quantity: usize) -> f64 {
    chord.powi(quantity as i32 + 1)
}

/// The chord of a chain of curves ([`chord_of_curves`]) and the reference
/// of the comb's `quantity` along it: the median size of the quantity, on the
/// airfoil scaled to a unit chord, over points spread evenly along the
/// whole outline, so a short section counts for as little as it is long.
/// The comb's compressed law and the trace's curvature channel share it.
pub fn comb_reference(curves: &[BSpline], quantity: usize) -> (f64, f64) {
    let chord = chord_of_curves(curves);
    let unit = unit_chord_factor(chord, quantity);
    let lengths: Vec<f64> = curves.iter().map(arc_length).collect();
    let total: f64 = lengths.iter().sum();
    let mut sizes: Vec<f64> = Vec::new();
    for (curve, length) in curves.iter().zip(&lengths) {
        let n = if total > 0.0 { ((REFERENCE_SAMPLES as f64 * length / total).round() as usize).max(5) } else { 5 };
        let t = arc_parameters(curve, n);
        sizes.extend(comb_values(curve, &t, quantity).into_iter().map(|v| (v * unit).abs()).filter(|v| v.is_finite()));
    }
    sizes.sort_by(f64::total_cmp);
    (chord, sizes.get(sizes.len() / 2).copied().unwrap_or(0.0))
}

/// The orientation of a chain of curves: [`orientation`] of its points
/// at 200 parameters each, in chain order.
pub fn chain_orientation(curves: &[BSpline]) -> f64 {
    orientation(&chain_samples(curves))
}

/// The sign a value of the comb's `quantity` (κ, or its `quantity`-th
/// derivative along the arc) on an outline of `orientation` (+1
/// counterclockwise, -1 clockwise: [`orientation`], [`chain_orientation`])
/// is shown with, wherever the app shows one: the comb, the trace's
/// curvature channel and its readout, the curvature points' values and
/// the data's own curvature ([`data_curvature`]).
///
/// The one rule: κ is positive where the outline is convex (bends toward
/// its inside), and its derivatives are taken along the arc running
/// counterclockwise round it. κ as computed is positive where the curve
/// turns counterclockwise as it runs, so convex is positive for points
/// listed counterclockwise (Selig order) and negative for points listed
/// clockwise; times the orientation it is convex-positive either way. The
/// arc run counterclockwise is the arc as listed times the orientation, so
/// the `n`-th derivative takes the orientation `n` times more: the sign is
/// the orientation to the power `n + 1`, the orientation for κ and
/// d²κ/ds², +1 for dκ/ds and d³κ/ds³ (which a reversal leaves as they are:
/// κ and the direction of the arc turn round together). Every value is the
/// same at the same place of the outline whichever end its points are
/// listed from, and as before for points listed counterclockwise.
pub fn shown_sign(orientation: f64, quantity: usize) -> f64 {
    if quantity % 2 == 0 {
        orientation
    } else {
        1.0
    }
}

/// The curvature comb's teeth: per section, `density` teeth along the
/// outward normal, spaced as [`comb_parameters`] spaces them, with the
/// quantity of the airfoil scaled to a unit chord (the comb looks the same
/// at any size of the data), signed as shown ([`shown_sign`]): a convex
/// outline has its κ comb outside, whichever end its points are listed
/// from, as does every other quantity where it is positive.
///
/// A chain that encloses no area (a straight line, or an S whose two lobes
/// cancel, where dκ/ds is not 0) takes its orientation from the direction
/// it runs ([`orientation`]). The trace shows the same values.
pub fn comb_teeth(curves: &[BSpline], quantity: usize, density: usize) -> CombTeeth {
    let density = density.max(5);
    let (chord, reference) = comb_reference(curves, quantity);
    let turning = chain_orientation(curves);
    let unit = shown_sign(turning, quantity) * unit_chord_factor(chord, quantity);
    let sections = curves
        .iter()
        .map(|curve| {
            let t = comb_parameters(curve, density);
            let values = comb_values(curve, &t, quantity);
            t.iter()
                .zip(&values)
                .map(|(&u, &v)| {
                    let d = curve.derivatives(u, 1);
                    let speed = d[1].norm();
                    let normal = if speed > 1e-12 { Vec2::new(d[1].y, -d[1].x) / speed * turning } else { Vec2::zeros() };
                    Tooth { base: d[0], normal, value: if v.is_finite() { v * unit } else { 0.0 } }
                })
                .collect()
        })
        .collect();
    CombTeeth { sections, chord, reference }
}

/// Points of each section's grid of the station measure.
const STATION_SAMPLES: usize = 2000;

/// The trace's station axis along a chain of curves: the comb's own
/// blended measure, half arc length and half turning angle
/// (`COMB_TURNING_SHARE`), over the whole outline, 0 where the first
/// section starts and 1 where the last ends. The nose, which turns through
/// nearly 180° in a few per cent of the arc, gets about a third of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stations {
    /// Per section, its grid of parameters and the station at each
    /// (nondecreasing along the chain).
    pub sections: Vec<(Vec<f64>, Vec<f64>)>,
}

/// The blend of arc length and turning, each cumulative and as a share of
/// its whole.
fn blend(arc: f64, arc_total: f64, turn: f64, turn_total: f64) -> f64 {
    let arc = if arc_total > 0.0 { arc / arc_total } else { 0.0 };
    if turn_total > 0.0 {
        (1.0 - COMB_TURNING_SHARE) * arc + COMB_TURNING_SHARE * turn / turn_total
    } else {
        arc
    }
}

impl Stations {
    /// The stations of a chain of curves.
    pub fn of_curves(curves: &[BSpline]) -> Self {
        let t = linspace(0.0, 1.0, STATION_SAMPLES);
        let mut arcs = Vec::with_capacity(curves.len());
        let mut turns = Vec::with_capacity(curves.len());
        for curve in curves {
            let mut speed = Vec::with_capacity(t.len());
            let mut turning = Vec::with_capacity(t.len());
            for &u in &t {
                let d = curve.derivatives(u, 2);
                let v = d[1].norm();
                let cubed = v * v * v;
                let kappa = if cubed <= 1e-12 { 0.0 } else { spline_airfoil_designer::bspline_varpro::curve::cross(d[1], d[2]) / cubed };
                speed.push(if v.is_finite() { v } else { 0.0 });
                turning.push(if kappa.is_finite() { kappa.abs() * v } else { 0.0 });
            }
            arcs.push(cumulative_trapezoid(&speed, &t));
            turns.push(cumulative_trapezoid(&turning, &t));
        }
        let arc_total: f64 = arcs.iter().map(|a| a[a.len() - 1]).sum();
        let turn_total: f64 = turns.iter().map(|a| a[a.len() - 1]).sum();
        let (mut arc_before, mut turn_before) = (0.0, 0.0);
        let mut sections = Vec::with_capacity(curves.len());
        for (k, (arc, turn)) in arcs.iter().zip(&turns).enumerate() {
            let stations = if arc_total > 0.0 {
                arc.iter().zip(turn).map(|(a, b)| blend(arc_before + a, arc_total, turn_before + b, turn_total)).collect()
            } else {
                // A chain that does not move: its sections side by side.
                t.iter().map(|u| (k as f64 + u) / curves.len() as f64).collect()
            };
            arc_before += arc[arc.len() - 1];
            turn_before += turn[turn.len() - 1];
            sections.push((t.clone(), stations));
        }
        Stations { sections }
    }

    /// The station of parameter `u` of section `section`.
    pub fn station(&self, section: usize, u: f64) -> f64 {
        let Some((t, s)) = self.sections.get(section) else { return 0.0 };
        interp(u, t, s)
    }

    /// The section and parameter at `station`: the first section whose
    /// stretch holds it.
    pub fn parameter(&self, station: f64) -> Option<(usize, f64)> {
        let last = self.sections.len().checked_sub(1)?;
        let k = self.sections.iter().position(|(_, s)| station <= s[s.len() - 1]).unwrap_or(last);
        Some((k, self.parameter_in(k, station)))
    }

    /// The parameter of section `section` at `station` (its end's beyond
    /// its stretch).
    pub fn parameter_in(&self, section: usize, station: f64) -> f64 {
        let Some((t, s)) = self.sections.get(section) else { return 0.0 };
        interp(station, s, t)
    }

    /// Where each junction is: the station where a section ends and the
    /// next begins.
    pub fn junctions(&self) -> Vec<f64> {
        let n = self.sections.len().saturating_sub(1);
        self.sections[..n].iter().map(|(_, s)| s[s.len() - 1]).collect()
    }
}

/// The stations of the points of a polyline (the data before there is a
/// curve) by the same blend: the arc along it, and the turning at each
/// point as it is passed.
pub fn polyline_stations(points: &[Vec2]) -> Vec<f64> {
    let n = points.len();
    if n < 2 {
        return vec![0.0; n];
    }
    let mut arc = vec![0.0; n];
    let mut turn = vec![0.0; n];
    for i in 1..n {
        arc[i] = arc[i - 1] + (points[i] - points[i - 1]).norm();
        turn[i] = turn[i - 1];
        if i + 1 < n {
            let (a, b) = (points[i] - points[i - 1], points[i + 1] - points[i]);
            let angle = spline_airfoil_designer::bspline_varpro::curve::cross(a, b).atan2(a.dot(&b)).abs();
            if angle.is_finite() {
                turn[i] += angle;
            }
        }
    }
    let (arc_total, turn_total) = (arc[n - 1], turn[n - 1]);
    if arc_total <= 0.0 {
        return linspace(0.0, 1.0, n);
    }
    arc.iter().zip(&turn).map(|(a, t)| blend(*a, arc_total, *t, turn_total)).collect()
}

/// The data's own curvature: for each point with a neighbour on either
/// side, the Menger curvature of the three (the circle through them),
/// signed as the curve's κ is shown on an outline of `orientation`
/// ([`shown_sign`]: positive where it is convex). The first and last point
/// have none.
pub fn data_curvature(points: &[Vec2], orientation: f64) -> Vec<(usize, f64)> {
    let sign = shown_sign(orientation, 0);
    (1..points.len().saturating_sub(1))
        .filter_map(|i| {
            let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
            let lengths = (b - a).norm() * (c - b).norm() * (c - a).norm();
            let k = sign * 2.0 * spline_airfoil_designer::bspline_varpro::curve::cross(b - a, c - b) / lengths;
            (lengths > 0.0 && k.is_finite()).then_some((i, k))
        })
        .collect()
}

/// Parameters of `n` points evenly spaced along the arc of a curve.
fn arc_parameters(curve: &BSpline, n: usize) -> Vec<f64> {
    let t = fine_grid(n);
    let speed: Vec<f64> = t.iter().map(|&u| curve.derivative(u, 1).norm()).collect();
    let s = cumulative_trapezoid(&speed, &t);
    let last = s[s.len() - 1];
    // A curve that does not move, or one with a point that is not a
    // number (a diverged fit's): evenly in the parameter.
    if !(last.is_finite() && last > 0.0) {
        return linspace(0.0, 1.0, n);
    }
    let measure: Vec<f64> = s.iter().map(|v| v / last).collect();
    linspace(0.0, 1.0, n).into_iter().map(|v| interp(v, &measure, &t)).collect()
}

/// Index of the points inside the curve in [`Deviation`]'s strokes and dots.
pub const INSIDE: usize = 0;
/// Index of the points outside the curve.
pub const OUTSIDE: usize = 1;

/// The deviation overlay and the tolerance line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Deviation {
    /// Whiskers and envelopes of the points inside and outside the curve.
    pub strokes: [Strokes; 2],
    /// Tips of the whiskers, one dot per data point, by side.
    pub dots: [Vec<Vec2>; 2],
    /// The whiskers of the points beyond the tolerance (among the strokes
    /// too), by side: misses, drawn in alert.
    pub beyond: [Vec<[Vec2; 2]>; 2],
    /// Those of them cut at the cap: the break mark goes on them.
    pub broken: Vec<[Vec2; 2]>,
}

/// +1 when the points run counterclockwise, else -1: the rule the sides
/// are named by too ([`spline_airfoil_designer::geometry::side_of`]).
pub use spline_airfoil_designer::geometry::orientation;

/// Every data point's distance from the curve, drawn outward whatever its
/// sign: a whisker of length `scale · |distance|` along the outward normal,
/// by its side (inside or outside the curve); at scale 1 every length is
/// the real distance. With a `limit` (the tolerance, a real distance) the
/// points farther from the curve are also listed as beyond it, and their
/// whiskers longer than `cap` (drawn length) are cut there.
pub fn deviation(coords: &[Vec2], feet: &FootPoints, scale: f64, limit: Option<f64>, cap: f64) -> Option<Deviation> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    if coords.len() < 2 || !positive(scale) {
        return None;
    }
    let out_sign = orientation(coords);
    // Signed toward the outside, so the side is the sign.
    let outward: Vec<f64> = feet.distance.iter().map(|d| d * out_sign).collect();
    let side = |v: f64| if v > 0.0 { OUTSIDE } else { INSIDE };
    let normal = |i: usize| feet.normal[i] * out_sign;
    let beyond = |i: usize| limit.is_some_and(|l| outward[i].abs() > l);
    let reach = |i: usize| {
        let length = scale * outward[i].abs();
        if beyond(i) { length.min(cap) } else { length }
    };
    let tips: Vec<Vec2> = (0..coords.len()).map(|i| feet.foot[i] + normal(i) * reach(i)).collect();
    let mut out = Deviation::default();
    let mut run = vec![tips[0]];
    for i in 0..coords.len() {
        let s = side(outward[i]);
        out.strokes[s].teeth.push([feet.foot[i], tips[i]]);
        out.dots[s].push(tips[i]);
        if beyond(i) {
            out.beyond[s].push([feet.foot[i], tips[i]]);
            if scale * outward[i].abs() > cap {
                out.broken.push([feet.foot[i], tips[i]]);
            }
        }
        let next = i + 1;
        if next == coords.len() {
            out.strokes[s].envelopes.push(std::mem::take(&mut run));
        } else if side(outward[next]) != s {
            // The envelope meets the curve where the deviation changes sign.
            let t = outward[i].abs() / (outward[i].abs() + outward[next].abs()).max(1e-300);
            let zero = feet.foot[i] + (feet.foot[next] - feet.foot[i]) * t;
            run.push(zero);
            out.strokes[s].envelopes.push(std::mem::replace(&mut run, vec![zero, tips[next]]));
        } else {
            run.push(tips[next]);
        }
    }
    Some(out)
}

/// The tolerance line of the data alone (no fit needed): every data point
/// moved `reach` out along the outward normal of the data polygon there
/// (the direction from its neighbour before to the one after, turned).
pub fn tolerance_line(coords: &[Vec2], reach: f64) -> Vec<Vec2> {
    let n = coords.len();
    if n < 2 || !(reach.is_finite() && reach > 0.0) {
        return vec![];
    }
    let out_sign = orientation(coords);
    (0..n)
        .map(|i| {
            let (a, b) = (coords[i.saturating_sub(1)], coords[(i + 1).min(n - 1)]);
            // Repeated neighbours: the direction of the whole polygon.
            let t = if (b - a).norm() > 0.0 { b - a } else { coords[n - 1] - coords[0] };
            let normal = Vec2::new(t.y, -t.x) / t.norm().max(1e-300) * out_sign;
            coords[i] + normal * reach
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc() -> BSpline {
        BSpline::uniform(3, vec![Vec2::new(1.0, 0.0), Vec2::new(1.0, 0.55), Vec2::new(0.55, 1.0), Vec2::new(0.0, 1.0)]).unwrap()
    }

    #[test]
    fn gradient_matches_numpy_on_a_quadratic() {
        let x = [0.0, 0.1, 0.3, 0.6, 1.0];
        let f: Vec<f64> = x.iter().map(|v| v * v).collect();
        for (g, v) in gradient(&f, &x).iter().zip(x) {
            assert!((g - 2.0 * v).abs() < 1e-12);
        }
    }

    #[test]
    fn comb_teeth_point_inward_on_a_counterclockwise_arc() {
        let c = arc();
        let comb = comb_teeth(&[c], 0, 20);
        assert_eq!((comb.sections.len(), comb.sections[0].len()), (1, 20));
        let tooth = comb.sections[0][10];
        let tip = tooth.base + tooth.normal * (0.05 * tooth.value);
        // Positive curvature (counterclockwise) along the right normal: outward.
        assert!(tip.norm() > tooth.base.norm());
        // The arc is near a unit circle: its curvature, and the reference, near 1.
        assert!((comb.reference - 1.0).abs() < 0.1, "{}", comb.reference);
    }

    /// The compressed law keeps a small value and its sign, and grows as
    /// the logarithm of a large one.
    #[test]
    fn the_compressed_law_keeps_small_values() {
        let law = CombLaw::Compressed;
        assert!((law.length(0.01, 1.0) - 0.01).abs() < 1e-6);
        assert!((law.length(-0.01, 1.0) + 0.01).abs() < 1e-6);
        assert!(law.length(100.0, 1.0) < 6.0);
        assert_eq!(CombLaw::Linear.length(100.0, 1.0), 100.0);
    }

    /// A whisker beyond the tolerance longer than the cap is cut there and
    /// marked broken; one within it never is.
    #[test]
    fn long_misses_are_cut_at_the_cap() {
        let c = arc();
        let (coords, mut feet) = off_arc(&c, 1e-3);
        feet.distance[0] = 1e-2;
        let d = deviation(&coords, &feet, 1.0, Some(5e-3), 4e-3).unwrap();
        assert_eq!(d.broken.len(), 1);
        assert!((longest_whisker(&d) - 4e-3).abs() < 1e-12);
        let d = deviation(&coords, &feet, 10.0, Some(5e-2), 4e-3).unwrap();
        assert!(d.broken.is_empty() && (longest_whisker(&d) - 0.1).abs() < 1e-12);
    }

    /// The teeth of a comb as lines from the curve, each `0.05` long where
    /// its value is 1 (the linear law).
    fn teeth_drawn(comb: &CombTeeth) -> Vec<Vec<[Vec2; 2]>> {
        comb.sections.iter().map(|teeth| teeth.iter().map(|t| [t.base, t.base + t.normal * (0.05 * t.value)]).collect()).collect()
    }

    /// A cambered airfoil of two sections, its curvature and every
    /// derivative of it varying along it, listed counterclockwise.
    fn cambered() -> Vec<BSpline> {
        let curve = |points: &[(f64, f64)]| BSpline::uniform(5, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
        vec![
            curve(&[(1.0, 0.0), (0.7, 0.08), (0.4, 0.14), (0.1, 0.12), (0.0, 0.05), (0.0, 0.0)]),
            curve(&[(0.0, 0.0), (0.0, -0.03), (0.15, -0.05), (0.45, -0.02), (0.75, 0.0), (1.0, 0.0)]),
        ]
    }

    /// The same chain listed from the other end.
    fn reversed(chain: &[BSpline]) -> Vec<BSpline> {
        chain
            .iter()
            .rev()
            .map(|c| BSpline {
                knots: c.knots.iter().rev().map(|t| 1.0 - t).collect(),
                control_points: c.control_points.iter().rev().copied().collect(),
                ..c.clone()
            })
            .collect()
    }

    /// Every comb, κ to d³κ/ds³, is the same when the points are listed
    /// the other way: each tooth on the same side, of the same length, its
    /// value the same, sign included.
    #[test]
    fn combs_stay_on_their_side_when_the_curve_is_reversed() {
        let chain = cambered();
        let back = reversed(&chain);
        for quantity in 0..4 {
            let (forward_comb, reversed_comb) = (comb_teeth(&chain, quantity, 40), comb_teeth(&back, quantity, 40));
            let (forward, reversed) = (teeth_drawn(&forward_comb), teeth_drawn(&reversed_comb));
            let longest = forward.iter().flatten().map(|[a, b]| (b - a).norm()).fold(0.0, f64::max);
            assert!(longest > 1e-3, "{quantity}: {longest}");
            // Section 0 forward is section 1 reversed, its teeth in reverse.
            for (side, other) in [(0, 1), (1, 0)] {
                let (f, r) = (&forward[side], &reversed[other]);
                assert_eq!(f.len(), r.len());
                for ([fb, ft], [rb, rt]) in f.iter().zip(r.iter().rev()) {
                    assert!((fb - rb).norm() < 1e-9 && (ft - rt).norm() < 1e-6 * longest, "{quantity}: {fb} {ft} against {rb} {rt}");
                }
                let largest = forward_comb.sections.iter().flatten().map(|t| t.value.abs()).fold(0.0, f64::max);
                for (f, r) in forward_comb.sections[side].iter().zip(reversed_comb.sections[other].iter().rev()) {
                    assert!((f.value - r.value).abs() <= 1e-6 * largest, "{quantity}: {} against {}", f.value, r.value);
                    assert!((f.normal - r.normal).norm() < 1e-9, "{quantity}: the outward normal");
                }
            }
        }
    }

    /// κ is positive where the outline is convex, whichever way its points
    /// run: at the nose of the cambered airfoil, and all round a circle
    /// listed either way; its comb stands outside.
    #[test]
    fn convex_is_positive_either_way_round() {
        let chain = cambered();
        for curves in [chain.clone(), reversed(&chain)] {
            let comb = comb_teeth(&curves, 0, 40);
            // The tooth nearest the nose, (0, 0).
            let nose = comb.sections.iter().flatten().min_by(|a, b| a.base.norm().total_cmp(&b.base.norm())).unwrap();
            assert!(nose.value > 0.0 && nose.normal.x < -0.9, "{nose:?}");
        }
        let circle: Vec<Vec2> = (0..36)
            .map(|i| {
                let a = i as f64 * std::f64::consts::TAU / 36.0;
                Vec2::new(a.cos(), a.sin())
            })
            .collect();
        for points in [circle.clone(), circle.iter().rev().copied().collect()] {
            let kappa = data_curvature(&points, orientation(&points));
            assert_eq!(kappa.len(), 34);
            assert!(kappa.iter().all(|(_, k)| (k - 1.0).abs() < 1e-2), "{kappa:?}");
        }
    }

    /// The data's own curvature is the same at each point whichever end
    /// the points are listed from, exactly: the circle through a point and
    /// its neighbours does not depend on their order.
    #[test]
    fn the_datas_curvature_is_the_same_either_way_round() {
        use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
        let points = Naca4::new("6412", true).unwrap().points(41);
        let back: Vec<Vec2> = points.iter().rev().copied().collect();
        let (forward, reversed) = (data_curvature(&points, orientation(&points)), data_curvature(&back, orientation(&back)));
        assert_eq!(orientation(&points), -orientation(&back));
        assert_eq!(forward.len(), reversed.len());
        let n = points.len();
        for ((i, f), (j, r)) in forward.iter().zip(reversed.iter().rev()) {
            assert_eq!((*i, *f), (n - 1 - j, *r));
        }
        // The nose bends the outline toward its inside: positive.
        let nose = forward.iter().find(|(i, _)| *i == n / 2).unwrap().1;
        assert!(nose > 10.0, "{nose}");
    }

    /// A curve that encloses no area, as a point-symmetric S, has every
    /// comb on the same side either way round too: its signed area was
    /// rounding of the same sign both ways (-2.7e-16 and -3.3e-16 for the
    /// first S), so its dκ/ds and d³κ/ds³ combs switched sides.
    #[test]
    fn combs_of_an_s_stay_on_their_side_when_it_is_reversed() {
        let shapes = [
            [(0.0, 0.0), (1.0, 1.0), (2.0, -1.0), (3.0, 0.0)],
            [(-1.5, 0.0), (-0.5, 1.0), (0.5, -1.0), (1.5, 0.0)],
            [(0.0, 0.0), (0.3, 0.2), (0.7, -0.2), (1.0, 0.0)],
            [(0.0, 0.0), (1.0, 0.3), (-1.0, 0.7), (0.0, 1.0)],
        ];
        for points in shapes {
            let s = BSpline::uniform(3, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
            let back = BSpline { knots: s.knots.iter().rev().map(|t| 1.0 - t).collect(), control_points: s.control_points.iter().rev().copied().collect(), ..s.clone() };
            assert_eq!(orientation(&chain_samples(std::slice::from_ref(&s))), -orientation(&chain_samples(std::slice::from_ref(&back))), "{points:?}");
            for quantity in 0..4 {
                let forward = teeth_drawn(&comb_teeth(std::slice::from_ref(&s), quantity, 40));
                let reversed = teeth_drawn(&comb_teeth(std::slice::from_ref(&back), quantity, 40));
                let longest = forward[0].iter().map(|[a, b]| (b - a).norm()).fold(0.0, f64::max);
                assert!(longest > 1e-3, "{quantity}: {longest}");
                let (f, r) = (&forward[0], &reversed[0]);
                assert_eq!(f.len(), r.len());
                for ([fb, ft], [rb, rt]) in f.iter().zip(r.iter().rev()) {
                    assert!((fb - rb).norm() < 1e-9 && (ft - rt).norm() < 1e-6 * longest, "{points:?} {quantity}: {fb} {ft} against {rb} {rt}");
                }
            }
        }
    }

    #[test]
    fn higher_quantities_are_finite() {
        let c = arc();
        let t = comb_parameters(&c, 30);
        assert!(comb_values(&c, &t, 3).iter().all(|v| v.is_finite()));
    }

    /// Points 1e-3 outside a unit arc, as foot points at its parameters.
    fn off_arc(c: &BSpline, offset: f64) -> (Vec<Vec2>, FootPoints) {
        let u = linspace(0.0, 1.0, 9);
        let foot: Vec<Vec2> = u.iter().map(|&t| c.point(t)).collect();
        let normal: Vec<Vec2> = u
            .iter()
            .map(|&t| {
                let d = c.derivative(t, 1);
                Vec2::new(d.y, -d.x) / d.norm()
            })
            .collect();
        let coords = foot.iter().zip(&normal).map(|(f, n)| f + n * offset).collect();
        let n = u.len();
        (coords, FootPoints { distance: vec![offset; n], foot, normal, section: vec![0; n], curve: vec![0; n], parameter: u })
    }

    fn longest_whisker(d: &Deviation) -> f64 {
        d.strokes.iter().flat_map(|s| &s.teeth).map(|[a, b]| (b - a).norm()).fold(0.0, f64::max)
    }

    /// Points farther from the curve than the tolerance are beyond it,
    /// whichever their side; without a tolerance none is.
    #[test]
    fn points_beyond_the_tolerance_are_listed() {
        let c = arc();
        let (_, mut feet) = off_arc(&c, 1e-3);
        for (i, d) in feet.distance.iter_mut().enumerate() {
            *d = match i % 3 {
                0 => 1e-3,
                1 => -3e-3,
                _ => 2e-4,
            };
        }
        let coords: Vec<Vec2> = (0..feet.foot.len()).map(|i| feet.foot[i] + feet.normal[i] * feet.distance[i]).collect();
        let d = deviation(&coords, &feet, 50.0, Some(5e-4), f64::INFINITY).unwrap();
        let far = |k: usize| (0..coords.len()).filter(|i| i % 3 == k).count();
        assert_eq!((d.beyond[OUTSIDE].len(), d.beyond[INSIDE].len()), (far(0), far(1)));
        assert!(deviation(&coords, &feet, 50.0, None, f64::INFINITY).unwrap().beyond.iter().all(Vec::is_empty));
    }

    #[test]
    fn whiskers_are_the_real_distances_times_the_scale() {
        let c = arc();
        let (coords, feet) = off_arc(&c, 1e-3);
        for scale in [1.0, 2.0, 10.0] {
            let d = deviation(&coords, &feet, scale, None, f64::INFINITY).unwrap();
            assert!((longest_whisker(&d) - scale * 1e-3).abs() < 1e-12);
        }
    }

    /// The tolerance line needs the data only: each point moved out by the
    /// reach, in either direction of travel.
    #[test]
    fn tolerance_line_is_the_data_moved_out() {
        // A counterclockwise circle of radius 1.
        let circle: Vec<Vec2> = (0..36)
            .map(|i| {
                let a = i as f64 * std::f64::consts::TAU / 36.0;
                Vec2::new(a.cos(), a.sin())
            })
            .collect();
        for coords in [circle.clone(), circle.iter().rev().copied().collect()] {
            let line = tolerance_line(&coords, 0.01);
            assert_eq!(line.len(), coords.len());
            for (q, on_line) in coords.iter().zip(&line) {
                assert!(((on_line - q).norm() - 0.01).abs() < 1e-12);
                assert!(on_line.norm() > 1.0 + 0.009, "{q} -> {on_line}");
            }
        }
        assert!(tolerance_line(&circle, 0.0).is_empty());
    }

    #[test]
    fn whiskers_point_outward_and_take_the_color_of_their_side() {
        let c = arc();
        for (offset, side) in [(1e-3, OUTSIDE), (-1e-3, INSIDE)] {
            let (coords, feet) = off_arc(&c, offset);
            let d = deviation(&coords, &feet, 50.0, None, f64::INFINITY).unwrap();
            assert_eq!(d.strokes[side].teeth.len(), coords.len());
            assert!(d.strokes[1 - side].teeth.is_empty() && d.dots[1 - side].is_empty());
            for [foot, tip] in &d.strokes[side].teeth {
                assert!(tip.norm() > foot.norm() + 1e-3, "{offset}: {foot} -> {tip}");
            }
        }
        // The same points in clockwise order still draw outward.
        let (mut coords, mut feet) = off_arc(&c, -1e-3);
        coords.reverse();
        feet.foot.reverse();
        feet.normal = feet.normal.iter().rev().map(|n| -n).collect();
        feet.distance = feet.distance.iter().map(|d| -d).collect();
        let d = deviation(&coords, &feet, 50.0, None, f64::INFINITY).unwrap();
        assert_eq!(d.dots[INSIDE].len(), coords.len());
        for [foot, tip] in &d.strokes[INSIDE].teeth {
            assert!(tip.norm() > foot.norm() + 1e-3);
        }
    }

    #[test]
    fn envelope_meets_the_curve_where_the_deviation_changes_sign() {
        let c = arc();
        let (_, mut feet) = off_arc(&c, 1e-3);
        // Outside for the first four points, inside for the rest.
        for (i, d) in feet.distance.iter_mut().enumerate() {
            *d = if i < 4 { 1e-3 } else { -3e-3 };
        }
        let coords: Vec<Vec2> = (0..feet.foot.len()).map(|i| feet.foot[i] + feet.normal[i] * feet.distance[i]).collect();
        let d = deviation(&coords, &feet, 50.0, None, f64::INFINITY).unwrap();
        let (outside, inside) = (&d.strokes[OUTSIDE].envelopes, &d.strokes[INSIDE].envelopes);
        assert_eq!((outside.len(), inside.len()), (1, 1));
        let zero = *outside[0].last().unwrap();
        assert_eq!(zero, inside[0][0]);
        // A quarter of the way from foot 3 to foot 4: |1e-3| / (|1e-3| + |-3e-3|).
        assert!((zero - (feet.foot[3] + (feet.foot[4] - feet.foot[3]) * 0.25)).norm() < 1e-12);
        assert_eq!(outside[0].len(), 5);
        assert_eq!(inside[0].len(), 6);
    }
}
