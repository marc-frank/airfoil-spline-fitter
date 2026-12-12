//! The trace (Logbook, section 6): a recorder strip under the profile, as
//! wide as it, that unrolls the outline from the upper trailing edge round
//! the nose to the lower trailing edge on the comb's own station measure.
//! The deviation channel plots how far each data point lies from the
//! curve, the curvature channel how the curve bends; the station axis
//! under them names the sides, which zoom the trace to them.
//!
//! It reads what the profile already holds: the data, the curves on
//! screen (a finished fit's, or a running fit's last step) and their foot
//! points, so it is the same on the desktop and in the browser.

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2 as EVec2};
use web_time::Instant;

use spline_airfoil_designer::formatting::number;
use spline_airfoil_designer::bspline_varpro::airfoil::leading_edge;
use spline_airfoil_designer::geometry::{ChordFrame, Place};
use spline_airfoil_designer::{BSpline, Vec2};

use crate::overlays::{
    chain_orientation, chord_of_curves, comb_reference, comb_values, data_curvature, orientation, polyline_stations, shown_sign, unit_chord_factor,
    Stations,
};
use crate::plots::MainPlot;
use crate::theme::{size, typeface, Glyph, Line, Palette};

/// The deviation channel's one line before the first fit.
pub const NOT_FITTED: &str = "Fit the airfoil to measure each point's deviation along the outline.";
/// Each channel's one line after a failed fit.
pub const FAILED: &str = "The fit failed, so there is nothing to measure.";
/// The station axis's tooltip.
pub const AXIS_TIP: &str =
    "Stations along the outline. The nose is stretched so its curvature has room: half of the spacing follows the arc length, half the turning of the curve.";
/// The option of the Curvature points popover.
pub const DATA_CURVATURE: &str = "Also show each point's own curvature in the trace";
/// The context menu's entry.
pub const SHOW_ON_PROFILE: &str = "Show this place on the profile";
/// The tooltip of the curvature channel's title, which chooses the
/// quantity.
pub const QUANTITY_TIP: &str = "The quantity this channel and the curvature comb show";
/// The way back from a zoomed trace, at the axis row's right end.
pub const WHOLE_OUTLINE: &str = "Whole outline";
/// The side names, which are the zoom presets 1 to 3 (0 is the whole
/// outline).
pub const SIDE_NAMES: [&str; 3] = ["Upper side", "Nose", "Lower side"];
/// The quantities' symbols in the readout, as `overlays::QUANTITIES`.
const SYMBOLS: [&str; 4] = ["κ", "dκ/ds", "d²κ/ds²", "d³κ/ds³"];

/// The nose: where x/c is below this on both sides.
const NOSE_XC: f64 = 0.05;
/// Where on its side "Upper side" and "Lower side" stand: mid-chord.
const SIDE_NAME_XC: f64 = 0.5;
/// The x/c of the station axis's ticks on each side, with the rank its
/// label keeps under the 14-point rule (lower stays longer): the nose, 1
/// and 0.4 last, the finest first. The design's list (to 0.02) with the
/// mockup's 0.01 and 0.002, so the stretched nose keeps labels too.
const TICKS: [(f64, usize); 9] = [(0.4, 2), (0.2, 3), (0.6, 4), (0.8, 5), (0.1, 6), (0.05, 7), (0.02, 8), (0.01, 9), (0.002, 10)];
/// The least stretch of the outline the trace zooms to.
const LEAST_SPAN: f64 = 1e-4;
/// The outline's shape, and with it the curvature line, is measured anew
/// at most this often while a fit runs (ten times a second).
const LIVE_SHAPE_MS: u128 = 100;
/// The scale of the curvature channel: ticks at these values of the
/// quantity, and their negatives.
const CURVATURE_TICKS: [f64; 4] = [1.0, 10.0, 100.0, 1000.0];

/// A channel of the trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Deviation,
    Curvature,
}

impl Channel {
    /// Both, top to bottom.
    pub const ALL: [Channel; 2] = [Channel::Deviation, Channel::Curvature];
}

/// The channels a sheet `sheet` tall shows of those `wanted` (top to
/// bottom), each with its height: all of them at 64, 52 or 48 as the sheet
/// allows, else the one last chosen at 48 while the sheet is at least 280,
/// else none (section 5).
pub fn channels(sheet: f32, wanted: &[Channel], last: Channel) -> Vec<(Channel, f32)> {
    if wanted.is_empty() {
        return vec![];
    }
    if let Some(&(_, h)) = size::TRACE_CHANNELS.iter().find(|(at, _)| sheet >= *at) {
        return wanted.iter().map(|c| (*c, h)).collect();
    }
    if sheet >= size::TRACE_ONE_CHANNEL {
        let one = if wanted.contains(&last) { last } else { wanted[0] };
        return vec![(one, size::TRACE_CHANNELS[size::TRACE_CHANNELS.len() - 1].1)];
    }
    vec![]
}

/// The least and the most height of each of `n` channels in a sheet
/// `sheet` tall, as the rule above the trace drags it: the last step's
/// (48), and what leaves the sheet its minimum (`SHEET_MIN_HEIGHT`, the
/// title row, the legend strip and a profile) beside the axis row.
pub fn channel_range(sheet: f32, n: usize) -> (f32, f32) {
    let least = size::TRACE_CHANNELS[size::TRACE_CHANNELS.len() - 1].1;
    let most = ((sheet - size::SHEET_MIN_HEIGHT - size::TRACE_AXIS) / n.max(1) as f32).floor();
    (least, most.max(least))
}

/// The channels `channels` chose (which of them show) at the height the
/// user dragged, `chosen`, within what a sheet `sheet` tall allows; at
/// the steps' height where none was dragged.
pub fn dragged(sheet: f32, channels: Vec<(Channel, f32)>, chosen: Option<f32>) -> Vec<(Channel, f32)> {
    let Some(h) = chosen else { return channels };
    let (least, most) = channel_range(sheet, channels.len());
    channels.into_iter().map(|(c, _)| (c, h.clamp(least, most))).collect()
}

/// The trace's height with these channels: theirs and the axis row's.
pub fn height(channels: &[(Channel, f32)]) -> f32 {
    if channels.is_empty() {
        0.0
    } else {
        channels.iter().map(|(_, h)| h).sum::<f32>() + size::TRACE_AXIS
    }
}

/// What the shown run is, for the trace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    /// An airfoil and no fit.
    #[default]
    NotFitted,
    /// A fit runs: its steps arrive as they come.
    Fitting,
    Fitted,
    /// The run was cancelled: its curve is the step it ended on.
    Cancelled,
    /// The last fit failed.
    Failed,
}

/// The limits the deviation is drawn against.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Corridor {
    /// A fixed count: no corridor.
    #[default]
    None,
    /// A largest-deviation tolerance: phantom lines at plus and minus it.
    Max(f64),
    /// An RMS target: a dotted pair at plus and minus it, and a solid line
    /// at the fit's RMS deviation where there is one.
    Rms { tolerance: f64, rms: Option<f64> },
}

impl Corridor {
    fn tolerance(self) -> Option<f64> {
        match self {
            Corridor::None => None,
            Corridor::Max(t) | Corridor::Rms { tolerance: t, .. } => Some(t),
        }
    }
}

/// What the app tells the trace of the shown run beside its curve.
#[derive(Debug, Clone, Default)]
pub struct TraceFacts {
    pub state: State,
    pub corridor: Corridor,
    /// The data's rounding (the report's "Rounding error of the data").
    pub rounding: Option<f64>,
    /// Each junction's chip, in chain order: the profile's.
    pub junctions: Vec<crate::plots::JunctionChip>,
    /// A popup or a dialog is open: Esc is its, not the pinned hairline's.
    pub popup_open: bool,
    /// Data rows selected in the Points table (control rows are distinct).
    pub selected_points: Vec<usize>,
}

/// What the last frame drew (the tests read it).
#[derive(Debug, Clone, Default)]
pub struct Drawn {
    pub id: Option<egui::Id>,
    pub rect: Option<Rect>,
    /// Each channel's title line and plot area, top to bottom.
    pub channels: Vec<(Channel, Rect, Rect)>,
    pub axis: Option<Rect>,
    /// The channels' titles.
    pub titles: Vec<String>,
    /// The deviation channel's single stems, those of them beyond the
    /// tolerance, and the pixel columns drawn as bands where stems crowd.
    pub stems: usize,
    pub beyond: usize,
    pub bands: usize,
    /// The corridor's lines (screen y) and the legend's entries.
    pub corridor: Vec<f32>,
    pub legend: Vec<String>,
    /// The legend's entries the worst tag took the room of: the title's
    /// tooltip says them.
    pub legend_dropped: Vec<String>,
    pub rounding_band: bool,
    pub worst: Option<String>,
    pub worst_tag: Option<Rect>,
    /// The worst stem's x, which its tag stands over.
    pub worst_stem: Option<f32>,
    /// The curvature line's points, whether it is long-dashed, the data's
    /// own curvature dots, the curvature points (extrema, inflections).
    pub curvature_points: usize,
    /// The compared runs' lines drawn, both channels, and their labels.
    pub compared_lines: usize,
    pub compared_labels: Vec<Rect>,
    pub dashed: bool,
    pub data_dots: usize,
    pub extrema: usize,
    pub inflections: usize,
    pub junctions: Vec<(Rect, String, bool)>,
    /// The station axis's labels (x, text) and the side names (where, text,
    /// drawn in ink).
    pub labels: Vec<(f32, String)>,
    pub names: Vec<(Rect, String, bool)>,
    /// Each side name's anchor (x), in the order of `names`: where its
    /// side passes x/c 0.5, the nose's at the leading edge.
    pub anchors: Vec<f32>,
    pub whole: Option<Rect>,
    /// The one-line messages in the channels.
    pub messages: Vec<String>,
    /// The hairline's x and its readout; a pinned probe's triangle on
    /// the station axis; the pencil hairline under the pointer while the
    /// probe is pinned elsewhere.
    pub hairline: Option<f32>,
    pub readout: Option<String>,
    pub pin: Option<Rect>,
    /// Selected data stations visible in the trace.
    #[cfg(test)]
    pub selected_stations: Vec<(usize, f32)>,
    pub pointer_line: Option<f32>,
    /// The stretch of the outline in view, 0 to 1.
    pub view: (f64, f64),
    /// The profile's generation the stems are of, and the curvature
    /// channel's quantity.
    pub generation: u64,
    pub quantity: usize,
}

/// The station axis of an outline: its ticks, where the leading edge is
/// and the side names' stretches (none for an outline that is not a
/// two-sided airfoil).
#[derive(Debug, Clone, Default)]
struct Axis {
    /// Station, label and rank (the lower, the longer its label stays).
    ticks: Vec<(f64, String, usize)>,
    leading: Option<f64>,
    /// The upper side's, the nose's and the lower side's ([`SIDE_NAMES`]).
    stretches: Option<[(f64, f64); 3]>,
    /// The station each side name stands at, in the order of `stretches`:
    /// a side's where it passes x/c 0.5 (the crossing nearest the leading
    /// edge; the middle of its stretch where it never does), the nose's at
    /// the leading edge.
    anchors: Option<[f64; 3]>,
    /// The outline runs clockwise: the stations run from the trailing
    /// edge along the lower side, so the lower side comes first.
    clockwise: bool,
}

impl Axis {
    /// The side a station is on, as the readout says it: ", upper side",
    /// ", nose", or nothing on an outline without sides.
    fn side_at(&self, station: f64) -> &'static str {
        let (Some(le), Some(_)) = (self.leading, self.stretches) else { return "" };
        let (before, after) = if self.clockwise { (", lower side", ", upper side") } else { (", upper side", ", lower side") };
        match station.total_cmp(&le) {
            std::cmp::Ordering::Less => before,
            std::cmp::Ordering::Greater => after,
            std::cmp::Ordering::Equal => ", nose",
        }
    }
}

/// The station axis of an outline sampled in order: (station, point),
/// with its leading edge (station, point) as [`leading_on_curves`] or
/// [`leading_on_data`] finds it. The sides are named by the outline's
/// orientation ([`orientation`]): listed counterclockwise (Selig order)
/// the upper side comes first, listed clockwise the lower, so each side's
/// name stands over that side whichever end its points are listed from.
fn axis_of(samples: &[(f64, Vec2)], (le, leading): (f64, Vec2)) -> Axis {
    let n = samples.len();
    if n < 3 {
        return Axis::default();
    }
    axis_on(samples, le, leading, (samples[0].1 + samples[n - 1].1) / 2.0)
}

/// [`axis_of`] along a chord given, from `leading` (at station `le`) to
/// `trailing`: a fit's samples along the data's own chord, so the axis's
/// "0" is the data's leading edge, where the readout, the report and the
/// log measure places from and a cut puts its junction.
fn axis_on(samples: &[(f64, Vec2)], le: f64, leading: Vec2, trailing: Vec2) -> Axis {
    let n = samples.len();
    if n < 3 {
        return Axis::default();
    }
    let (first, last) = (samples[0].1, samples[n - 1].1);
    let chord = trailing - leading;
    let c2 = chord.norm_squared();
    if c2 <= 0.0 {
        return Axis::default();
    }
    let xc = |q: Vec2| (q - leading).dot(&chord) / c2;
    let x: Vec<f64> = samples.iter().map(|s| xc(s.1)).collect();
    let half = 0.5 * chord.norm();
    let two_sided = samples[0].0 < le && le < samples[n - 1].0 && (first - leading).norm() > half && (last - leading).norm() > half;
    let mut axis = Axis::default();
    // The ends, labelled with their x/c ("1" on an airfoil).
    for k in [0, n - 1] {
        axis.ticks.push((samples[k].0, number(x[k], ".2g"), 1));
    }
    // Wherever the outline passes each value, and x/c 0.5 (the sides'
    // names stand there; no tick).
    let crossing = |j: usize, v: f64| {
        let (a, b) = (x[j] - v, x[j + 1] - v);
        (a != 0.0 && a * b <= 0.0).then(|| samples[j].0 + a / (a - b) * (samples[j + 1].0 - samples[j].0))
    };
    let mut crossings: Vec<Vec<f64>> = vec![vec![]; TICKS.len()];
    let mut halves: Vec<f64> = vec![];
    for j in 0..n - 1 {
        for (k, (v, rank)) in TICKS.iter().enumerate() {
            if let Some(s) = crossing(j, *v) {
                crossings[k].push(s);
                axis.ticks.push((s, number(*v, "g"), *rank));
            }
        }
        halves.extend(crossing(j, SIDE_NAME_XC));
    }
    if two_sided {
        axis.ticks.push((le, "0".into(), 0));
        axis.leading = Some(le);
        let nose = TICKS.iter().position(|(v, _)| *v == NOSE_XC).unwrap();
        // The crossings of `v` nearest the leading edge, before and after it.
        let nearest = |of: &[f64]| {
            let before = of.iter().copied().filter(|s| *s < le).fold(None, |m: Option<f64>, s| Some(m.map_or(s, |m| m.max(s))));
            let after = of.iter().copied().filter(|s| *s > le).fold(None, |m: Option<f64>, s| Some(m.map_or(s, |m| m.min(s))));
            (before, after)
        };
        let (start, end) = (samples[0].0, samples[n - 1].0);
        let [first, nose, last] = match nearest(&crossings[nose]) {
            (Some(a), Some(b)) => [(start, a), (a, b), (b, end)],
            _ => [(start, le), (le, le), (le, end)],
        };
        let (half_before, half_after) = nearest(&halves);
        let anchors = [half_before.unwrap_or((first.0 + first.1) / 2.0), le, half_after.unwrap_or((last.0 + last.1) / 2.0)];
        let points: Vec<Vec2> = samples.iter().map(|s| s.1).collect();
        axis.clockwise = orientation(&points) < 0.0;
        axis.stretches = Some(if axis.clockwise { [last, nose, first] } else { [first, nose, last] });
        axis.anchors = Some(if axis.clockwise { [anchors[2], anchors[1], anchors[0]] } else { anchors });
    }
    axis
}

/// Points of `curves` on the stations' grid (station, point), every
/// fourth: what the station axis is read from.
fn curve_samples(stations: &Stations, curves: &[BSpline]) -> Vec<(f64, Vec2)> {
    stations
        .sections
        .iter()
        .zip(curves)
        .flat_map(|((t, s), c)| t.iter().zip(s).step_by(4).map(|(u, s)| (*s, c.point(*u))).collect::<Vec<_>>())
        .collect()
}

/// The leading edge of fitted curves (station, point): the chain point
/// farthest from the trailing-edge midpoint, a tie never broken by the order
/// of the points ([`leading_edge`]).
fn leading_on_curves(curves: &[BSpline], stations: &Stations) -> (f64, Vec2) {
    if curves.is_empty() {
        return (0.0, Vec2::zeros());
    }
    let le = leading_edge(curves);
    (stations.station(le.section, le.parameter), le.point)
}

/// The leading edge of the data on its own (station, point), as the cut
/// places it ([`spline_airfoil_designer::geometry::leading_edge`]): the farthest
/// point from the trailing-edge midpoint, or, where points tie, the point
/// between them, at its distance along the line between its neighbours.
fn leading_on_data(data: &[Vec2], station: &[f64]) -> (f64, Vec2) {
    match spline_airfoil_designer::geometry::leading_edge(data) {
        Ok(Place::Point(i)) => (station[i], data[i]),
        Ok(Place::Inserted { after, point }) => {
            let (a, b) = ((point - data[after]).norm(), (data[after + 1] - point).norm());
            let t = if a + b > 0.0 { a / (a + b) } else { 0.5 };
            (station[after] + t * (station[after + 1] - station[after]), point)
        }
        Err(_) => (station.first().copied().unwrap_or(0.0), data.first().copied().unwrap_or_else(Vec2::zeros)),
    }
}

/// What a measurement is of: the profile's generation, the comb's
/// quantity, whether the curvature points are shown and whether the
/// curvature channel is.
type Key = (u64, usize, bool, bool);

/// What the trace measures of the profile's data and curves. The points
/// (their stations and deviations) anew with every curve; the shape (the
/// stations, the curvature's reference, the axis, the curvature points)
/// too, but while a fit runs at most ten times a second: between, a step's
/// feet are placed on the stations last measured, so the deviation keeps
/// the live rate and a step costs no more than its foot points.
struct Measured {
    /// What the points are of, and what the shape is of and when it was
    /// measured.
    key: Key,
    shape: Key,
    shaped: Instant,
    /// Each data point's station (its foot on the curve, or along the
    /// data before a fit), deviation (outward positive, in chords; none
    /// before a fit) and x/c (along the chord, [`ChordFrame::along`]).
    station: Vec<f64>,
    deviation: Vec<f64>,
    x: Vec<f64>,
    /// The data's chord, which deviations are given in.
    frame: ChordFrame,
    /// The data points in station order.
    order: Vec<usize>,
    curves: Vec<BSpline>,
    stations: Option<Stations>,
    /// What a value of the quantity is multiplied by on a unit chord (with
    /// the sign it is shown with, [`shown_sign`]), and the compressed law's
    /// reference there.
    unit: f64,
    reference: f64,
    /// The data's own curvature on a unit chord, by point, signed as the
    /// curve's ([`data_curvature`]).
    data_kappa: Vec<(usize, f64)>,
    /// The curvature points: (section, station, κ on a unit chord) of each
    /// extremum, (section, station) of each inflection.
    extrema: Vec<(usize, f64, f64)>,
    inflections: Vec<(usize, f64)>,
    junctions: Vec<f64>,
    axis: Axis,
    /// The data on its own: no curve to measure against.
    data_only: bool,
}

impl Measured {
    /// Nothing measured yet, for `key`.
    fn empty(key: Key, x: Vec<f64>) -> Self {
        Measured {
            key,
            shape: key,
            shaped: Instant::now(),
            station: vec![],
            deviation: vec![],
            x,
            frame: ChordFrame::UNIT,
            order: vec![],
            curves: vec![],
            stations: None,
            unit: 1.0,
            reference: 1.0,
            data_kappa: vec![],
            extrema: vec![],
            inflections: vec![],
            junctions: vec![],
            axis: Axis::default(),
            data_only: true,
        }
    }

    /// The profile's data and curves measured for `key`. While `live` (a
    /// fit runs, or a held key steps) the shape of `previous` is kept for up to a tenth of a
    /// second where it is of as many curves and the same choices; the
    /// points are always placed anew. Whether the shape was measured anew.
    fn of(plot: &mut MainPlot, key: Key, previous: Option<Measured>, live: bool) -> (Self, bool) {
        let data = plot.data().to_vec();
        let n = data.len();
        let frame = ChordFrame::of(&data);
        let x: Vec<f64> = data.iter().map(|q| frame.along(*q)).collect();
        let curves = plot.curves().len();
        let feet = if curves == 0 { None } else { plot.feet().cloned().filter(|f| f.curve.len() == n) };
        let Some(feet) = feet else { return (Self::of_data(&data, key, x, frame), true) };
        let same = |p: &Measured| (p.shape.1, p.shape.2, p.shape.3) == (key.1, key.2, key.3);
        let kept = previous.filter(|p| {
            live && !p.data_only && same(p) && p.curves.len() == curves && p.shaped.elapsed().as_millis() < LIVE_SHAPE_MS
        });
        let fresh = kept.is_none();
        let mut m = kept.unwrap_or_else(|| Self::shape_of(plot, key, x.clone()));
        m.key = key;
        m.x = x;
        m.frame = frame;
        let stations = m.stations.as_ref().expect("a curve's shape has stations");
        m.station = (0..n).map(|i| stations.station(feet.curve[i], feet.parameter[i])).collect();
        // The axis along the data's own chord, as the readout, the report
        // and the log give places: its "0" at the station of the data's
        // leading edge (the point farthest from their trailing-edge
        // midpoint, where a cut puts its junction), not at the curve's own
        // farthest point, which a fit places a little elsewhere.
        let leading = match spline_airfoil_designer::geometry::leading_edge(&data) {
            Ok(Place::Point(i)) => Some((m.station[i], data[i])),
            Ok(Place::Inserted { after, point }) if after + 1 < n => {
                let (a, b) = (data[after], data[after + 1]);
                let t = if (b - a).norm() > 0.0 { (point - a).norm() / (b - a).norm() } else { 0.5 };
                Some((m.station[after] + t * (m.station[after + 1] - m.station[after]), point))
            }
            _ => None,
        };
        if let Some((le, point)) = leading.filter(|_| n >= 3) {
            let trailing = (data[0] + data[n - 1]) / 2.0;
            m.axis = axis_on(&curve_samples(stations, &m.curves), le, point, trailing);
        }
        let sign = orientation(&data);
        m.deviation = feet.distance.iter().map(|d| frame.per_chord(d * sign)).collect();
        m.order = (0..n).collect();
        m.order.sort_by(|a, b| m.station[*a].total_cmp(&m.station[*b]));
        (m, fresh)
    }

    /// The shape of the profile's curves: the stations, the axis and the
    /// junctions; for the curvature channel (where it is shown) the
    /// reference (the comb's, where the comb has measured it), the data's
    /// own curvature and the curvature points.
    fn shape_of(plot: &MainPlot, key: Key, x: Vec<f64>) -> Self {
        Self::shape_of_curves(plot.curves().to_vec(), plot.data(), plot.comb_reference(), key, x)
    }

    /// [`Self::shape_of`] of `curves` and `data`, with the comb's chord and
    /// reference where the comb has measured them. The quantity is the
    /// comb's, sign included ([`shown_sign`], by the curves' orientation,
    /// the data's own curvature too): the trace and the comb show the same
    /// value at the same place, whichever end the points are listed from.
    fn shape_of_curves(curves: Vec<BSpline>, data: &[Vec2], comb: Option<(f64, f64)>, key: Key, x: Vec<f64>) -> Self {
        let (_, quantity, points_on, curvature) = key;
        let mut m = Self::empty(key, x);
        let stations = Stations::of_curves(&curves);
        let (chord, reference) = match comb {
            _ if !curvature => (chord_of_curves(&curves), 1.0),
            Some(measured) => measured,
            None => comb_reference(&curves, quantity),
        };
        let turning = chain_orientation(&curves);
        m.unit = if curvature { shown_sign(turning, quantity) } else { 1.0 } * unit_chord_factor(chord, quantity);
        m.reference = if reference.is_finite() && reference > 0.0 { reference } else { 1.0 };
        // The axis from the curve, sampled on the stations' grid; along
        // the data's own chord once the data are placed on it ([`Self::of`]).
        m.axis = axis_of(&curve_samples(&stations, &curves), leading_on_curves(&curves, &stations));
        m.junctions = stations.junctions();
        if curvature && points_on && quantity == 0 {
            use spline_airfoil_designer::bspline_varpro::diagnostics::{curvature_extrema, curvature_inflections};
            let value = |k: usize, u: f64| comb_values(&curves[k], &[u], 0)[0] * m.unit;
            m.extrema = curvature_extrema(&curves).into_iter().map(|(k, u)| (k, stations.station(k, u), value(k, u))).collect();
            m.inflections = curvature_inflections(&curves).into_iter().map(|(k, u)| (k, stations.station(k, u))).collect();
        }
        if curvature {
            m.data_kappa = data_curvature(data, turning).into_iter().map(|(i, k)| (i, k * chord)).collect();
        }
        m.stations = Some(stations);
        m.curves = curves;
        m.data_only = false;
        m
    }

    /// The data on its own (before a fit): the stations along it and its
    /// own curvature on a unit chord (of `frame`, the data's), its median
    /// the reference.
    fn of_data(data: &[Vec2], key: Key, x: Vec<f64>, frame: ChordFrame) -> Self {
        let chord = frame.length;
        let mut m = Self::empty(key, x);
        m.frame = frame;
        m.station = polyline_stations(data);
        let samples: Vec<(f64, Vec2)> = m.station.iter().copied().zip(data.iter().copied()).collect();
        m.axis = axis_of(&samples, leading_on_data(data, &m.station));
        m.data_kappa = data_curvature(data, orientation(data)).into_iter().map(|(i, k)| (i, k * chord)).collect();
        let mut sizes: Vec<f64> = m.data_kappa.iter().map(|(_, k)| k.abs()).collect();
        sizes.sort_by(f64::total_cmp);
        m.reference = sizes.get(sizes.len() / 2).copied().filter(|r| r.is_finite() && *r > 0.0).unwrap_or(1.0);
        m.order = (0..data.len()).collect();
        m.order.sort_by(|a, b| m.station[*a].total_cmp(&m.station[*b]));
        m
    }

    /// The value of the quantity on a unit chord at `station`.
    fn value_at(&self, station: f64, quantity: usize) -> Option<f64> {
        let (k, u) = self.stations.as_ref()?.parameter(station)?;
        comb_values(&self.curves[k], &[u], quantity).first().map(|v| v * self.unit)
    }

    /// The curvature line over the stretch `lo..hi` drawn `width` wide: per
    /// section, (station, value on a unit chord), about two a pixel.
    fn line(&self, quantity: usize, (lo, hi): (f64, f64), width: f32) -> Vec<(usize, Vec<(f64, f64)>)> {
        let Some(stations) = &self.stations else { return vec![] };
        let mut out = vec![];
        for (k, (_, s)) in stations.sections.iter().enumerate() {
            let (a, b) = (s[0].max(lo), s[s.len() - 1].min(hi));
            if b <= a {
                continue;
            }
            let pixels = (b - a) / (hi - lo) * f64::from(width);
            let n = ((2.0 * pixels).ceil() as usize).clamp(2, 4000);
            let at: Vec<f64> = (0..n).map(|i| a + (b - a) * i as f64 / (n - 1) as f64).collect();
            let params: Vec<f64> = at.iter().map(|v| stations.parameter_in(k, *v)).collect();
            let values = comb_values(&self.curves[k], &params, quantity);
            out.push((k, at.into_iter().zip(values).map(|(s, v)| (s, v * self.unit)).filter(|(_, v)| v.is_finite()).collect()));
        }
        out
    }
}

/// The curvature line as last measured, and for what: the shape's
/// generation, the quantity, the stretch in view and the width.
struct Sampled {
    key: (u64, usize, u64, u64, u32),
    line: Vec<(usize, Vec<(f64, f64)>)>,
}

/// A compared run in the trace: its signed deviations through the data
/// points' stations (in station order) and its curvature on a unit chord
/// along them, each data point's foot on its curves mapped onto the shown
/// run's station of that point; its label.
struct ComparedLines {
    label: String,
    deviation: Vec<(f64, f64)>,
    curvature: Vec<(f64, f64)>,
}

/// Curvature samples between two neighbouring data points of a compared run.
const COMPARED_STEPS: usize = 8;

impl ComparedLines {
    fn of(run: &crate::plots::ComparedRun, m: &Measured, quantity: usize) -> Self {
        let n = m.station.len();
        let ok = run.feet.len() == n && run.deviation.len() == n;
        let deviation = if ok { m.order.iter().map(|&i| (m.station[i], m.frame.per_chord(run.deviation[i]))).collect() } else { vec![] };
        let mut curvature = vec![];
        if ok && !m.data_only {
            for w in m.order.windows(2) {
                let ((ci, ui), (cj, uj)) = (run.feet[w[0]], run.feet[w[1]]);
                let (si, sj) = (m.station[w[0]], m.station[w[1]]);
                let Some(curve) = run.curves.get(ci) else { continue };
                // Within one section, the stretch between them; across a
                // junction, the points alone.
                let steps = if ci == cj { COMPARED_STEPS } else { 1 };
                let t: Vec<f64> = (0..steps).map(|k| k as f64 / steps as f64).collect();
                let params: Vec<f64> = t.iter().map(|f| if ci == cj { ui + (uj - ui) * f } else { ui }).collect();
                let values = comb_values(curve, &params, quantity);
                curvature.extend(t.iter().zip(values).map(|(f, v)| (si + (sj - si) * f, v * m.unit)).filter(|(_, v)| v.is_finite()));
            }
            if let Some(&last) = m.order.last() {
                let (c, u) = run.feet[last];
                if let Some(v) = run.curves.get(c).map(|curve| comb_values(curve, &[u], quantity)[0] * m.unit).filter(|v| v.is_finite()) {
                    curvature.push((m.station[last], v));
                }
            }
        }
        ComparedLines { label: run.label.clone(), deviation, curvature }
    }
}

/// A glide of the stretch in view.
struct Glide {
    lo: crate::motion::GlideAxis,
    hi: crate::motion::GlideAxis,
    to: (f64, f64),
}

/// The probe: the one place along the outline that the profile, the
/// trace and the Points table show together. It stands at a data point:
/// the one under the pointer in any of the three, or the one pinned there
/// by a click (until a blank click or Esc). A pin keeps its station, the
/// place along the outline (0 to 1) as the trace measures it, and stands
/// at the data point nearest to it in whichever run is shown, so a place
/// can be compared from run to run.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Probe {
    /// The pinned data point and its station (none until the trace has
    /// measured it).
    pub pin: Option<(usize, Option<f64>)>,
    /// The data point under the pointer on the last frame.
    pub hover: Option<usize>,
    /// The same on this frame so far.
    hovering: Option<usize>,
    /// An explicit point action, consumed once by the app after drawing.
    selection: Option<ProbeSelection>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProbeSelection {
    Point(usize),
    Clear,
}

impl Probe {
    /// The data point it shows: the pinned one, else the one under the
    /// pointer (this frame's where it is known yet).
    pub fn shown(&self) -> Option<usize> {
        self.pin.map(|p| p.0).or(self.hovering).or(self.hover)
    }

    pub fn pinned(&self) -> Option<usize> {
        self.pin.map(|p| p.0)
    }

    /// The pointer is over data point `i` (in the profile, the trace or
    /// the Points table).
    pub fn hovered(&mut self, i: usize) {
        self.hovering = Some(i);
    }

    /// The frame is drawn: what was under the pointer is the hover.
    pub fn settle(&mut self) {
        self.hover = self.hovering.take();
    }

    /// A plot click or a keyboard step also selects a whole row. Table
    /// clicks set the pin directly, preserving the cells selected there.
    pub fn choose(&mut self, at: Option<(usize, Option<f64>)>) {
        self.pin = at;
        self.selection = Some(at.map_or(ProbeSelection::Clear, |(i, _)| ProbeSelection::Point(i)));
    }

    pub fn take_selection(&mut self) -> Option<ProbeSelection> {
        self.selection.take()
    }
}

/// The trace's state.
pub struct Trace {
    /// The channels chosen in View > Trace, and the one chosen last (the
    /// one a short sheet keeps).
    pub deviation: bool,
    pub curvature: bool,
    pub last: Channel,
    /// With a fit: also draw the data's own curvature.
    pub data_curvature: bool,
    /// The stretch of the outline in view, 0 to 1.
    view: (f64, f64),
    glide: Option<Glide>,
    /// Where the context menu was opened: its station.
    menu_at: Option<f64>,
    measured: Option<Measured>,
    sampled: Option<Sampled>,
    /// The compared runs' lines, and what they were measured for: the
    /// compared runs, the shape and the quantity.
    compared: Option<((usize, Key, usize), Vec<ComparedLines>)>,
    /// How often the outline's shape was measured (the tests read it).
    pub shapes: usize,
    pub drawn: Drawn,
}

impl Default for Trace {
    fn default() -> Self {
        Trace {
            deviation: true,
            curvature: true,
            last: Channel::Deviation,
            data_curvature: false,
            view: (0.0, 1.0),
            glide: None,
            menu_at: None,
            measured: None,
            sampled: None,
            compared: None,
            shapes: 0,
            drawn: Drawn::default(),
        }
    }
}

/// `(lo, hi)` moved into 0 to 1, as wide as it is (at most 1, at least the
/// least span).
fn clamp_view((lo, hi): (f64, f64)) -> (f64, f64) {
    let span = (hi - lo).clamp(LEAST_SPAN, 1.0);
    let lo = lo.clamp(0.0, 1.0 - span);
    (lo, lo + span)
}

impl Trace {
    /// Whether the shape drawn is the one measured for the curves shown,
    /// not one kept from an earlier run (the tests read it).
    #[cfg(test)]
    pub fn shape_is_current(&self) -> bool {
        self.measured.as_ref().is_some_and(|m| m.shape == m.key)
    }

    /// The channels wanted, top to bottom.
    pub fn wanted(&self) -> Vec<Channel> {
        Channel::ALL.into_iter().filter(|c| self.is_on(*c)).collect()
    }

    pub fn is_on(&self, channel: Channel) -> bool {
        match channel {
            Channel::Deviation => self.deviation,
            Channel::Curvature => self.curvature,
        }
    }

    /// Turns a channel on or off in View > Trace; one turned on is the
    /// one chosen last.
    pub fn set(&mut self, channel: Channel, on: bool) {
        match channel {
            Channel::Deviation => self.deviation = on,
            Channel::Curvature => self.curvature = on,
        }
        if on {
            self.last = channel;
        }
    }

    /// The stretch in view, or the one a glide is heading for.
    fn target(&self) -> (f64, f64) {
        self.glide.as_ref().map_or(self.view, |g| g.to)
    }

    /// Whether the trace shows less than the whole outline.
    pub fn zoomed(&self) -> bool {
        let (lo, hi) = self.target();
        lo > 1e-9 || hi < 1.0 - 1e-9
    }

    /// Glides to the stretch `to` over `motion_ms` (at once at 0).
    fn go(&mut self, to: (f64, f64), motion_ms: u64) {
        let to = clamp_view(to);
        if motion_ms == 0 {
            self.view = to;
            self.glide = None;
        } else if let Some(g) = &mut self.glide {
            g.lo.push(to.0 - g.to.0);
            g.hi.push(to.1 - g.to.1);
            g.to = to;
        } else {
            let mut lo = crate::motion::GlideAxis::default();
            let mut hi = crate::motion::GlideAxis::default();
            lo.push(to.0 - self.view.0);
            hi.push(to.1 - self.view.1);
            if lo.active() || hi.active() {
                self.glide = Some(Glide { lo, hi, to });
            }
        }
    }

    /// The stretch in view (or that a glide heads for), to put back.
    pub fn view_back(&self) -> (f64, f64) {
        self.target()
    }

    /// Puts back a stretch [`Self::view_back`] took.
    pub fn put_back(&mut self, stretch: (f64, f64), motion_ms: u64) {
        self.go(stretch, motion_ms);
    }

    /// Glides to the stations of the data points `points` (as last
    /// measured), with a point's spacing round them; nothing where none
    /// is measured.
    pub fn zoom_to_points(&mut self, points: &[usize], motion_ms: u64) {
        let Some(m) = &self.measured else { return };
        let stations: Vec<f64> = points.iter().filter_map(|&i| m.station.get(i).copied()).collect();
        let (lo, hi) = stations.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), s| (l.min(*s), h.max(*s)));
        if lo > hi {
            return;
        }
        let pad = (1.0 / m.station.len().max(1) as f64).max((hi - lo) * 0.05);
        self.go((lo - pad, hi + pad), motion_ms);
    }

    /// Zoom preset `k`: 0 the whole outline, 1 to 3 the upper side, the
    /// nose and the lower side (where the outline has sides).
    pub fn preset(&mut self, k: usize, motion_ms: u64) {
        let stretch = match k {
            0 => Some((0.0, 1.0)),
            _ => self.measured.as_ref().and_then(|m| m.axis.stretches).and_then(|s| s.get(k - 1).copied()),
        };
        if let Some((a, b)) = stretch.filter(|(a, b)| b > a) {
            self.go((a, b), motion_ms);
        }
    }

    fn step(&mut self, ctx: &egui::Context, motion_ms: u64) {
        let Some(g) = &mut self.glide else { return };
        let dt = crate::motion::step_dt(ctx, g.lo.fresh() || g.hi.fresh());
        let d0 = g.lo.advance(dt, motion_ms, crate::motion::UNIT_SETTLE);
        let d1 = g.hi.advance(dt, motion_ms, crate::motion::UNIT_SETTLE);
        if g.lo.active() || g.hi.active() {
            self.view = clamp_view((self.view.0 + d0, self.view.1 + d1));
            ctx.request_repaint();
        } else {
            self.view = g.to;
            self.glide = None;
        }
    }

    /// The data point next to `i` in station order, `by` steps on.
    fn neighbour(&self, i: Option<usize>, by: isize) -> Option<usize> {
        let order = &self.measured.as_ref()?.order;
        let at = i.and_then(|i| order.iter().position(|j| *j == i));
        let k = match at {
            Some(k) => (k as isize + by).clamp(0, order.len() as isize - 1) as usize,
            None if by < 0 => order.len().checked_sub(1)?,
            None => 0,
        };
        order.get(k).copied()
    }

    /// The trace is not drawn (hidden, in another tab, or no room). A
    /// pinned probe stays: the profile and the Points table still show it.
    pub fn hide(&mut self) {
        self.drawn = Drawn::default();
    }

    /// Data point `i`'s station, where the trace has measured the curve
    /// on the profile now.
    pub fn station_of(&self, i: usize, plot: &MainPlot) -> Option<f64> {
        self.measured.as_ref().filter(|m| m.key.0 == plot.generation()).and_then(|m| m.station.get(i).copied())
    }

    /// The data point nearest to `station`, of the measured curve.
    fn nearest(&self, station: f64) -> Option<usize> {
        let m = self.measured.as_ref()?;
        m.order.iter().copied().min_by(|a, b| (m.station[*a] - station).abs().total_cmp(&(m.station[*b] - station).abs()))
    }

    /// Even with the trace folded, the profile and table need the
    /// nearest point when a pinned station moves to a different curve.
    pub fn measure(&mut self, ui: &Ui, plot: &mut MainPlot, probe: &mut Probe, fitting: bool, curvature: bool) {
        let quantity = plot.comb.quantity.min(SYMBOLS.len() - 1);
        let key = (plot.generation(), quantity, plot.show_extrema, curvature);
        // Measured anew with every curve; a shape kept while a fit runs, or
        // while a held key steps through the runs (a key repeating comes
        // faster than a shape is measured), is measured anew once its tenth
        // of a second is up, and so after the key is let go.
        let held = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, repeat: true, .. })));
        let shape_due = self.measured.as_ref().is_some_and(|m| m.shape != key && m.shaped.elapsed().as_millis() >= LIVE_SHAPE_MS);
        if self.measured.as_ref().is_none_or(|m| m.key != key) || shape_due {
            let (fresh, shaped) = Measured::of(plot, key, self.measured.take(), fitting || held);
            self.shapes += usize::from(shaped);
            self.measured = Some(fresh);
        }
        // A pin stands at the data point nearest its station in the curve
        // shown; one pinned before its station was measured takes its
        // point's.
        probe.pin = match probe.pin {
            // Several points can share a foot. Keep the chosen row when
            // it is already exactly at the station.
            Some((i, Some(s))) if self.station_of(i, plot) == Some(s) => probe.pin,
            Some((_, Some(station))) => self.nearest(station).map(|i| (i, Some(station))),
            Some((i, None)) => self.measured.as_ref().and_then(|m| m.station.get(i)).map(|s| (i, Some(*s))),
            None => None,
        };
        if self.measured.as_ref().is_some_and(|m| m.shape != m.key) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(LIVE_SHAPE_MS as u64));
        }
    }

    /// Draws the trace in `rect` with `channels`, reading the profile's
    /// data and curves, and handles the pointer and the keys. The profile
    /// rings the point the hairline stands at. Whether "Show this place on
    /// the profile" was chosen (the profile then shows it).
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        p: &Palette,
        rect: Rect,
        channels: &[(Channel, f32)],
        plot: &mut MainPlot,
        probe: &mut Probe,
        facts: &TraceFacts,
        motion_ms: u64,
    ) -> bool {
        // The plot areas share the profile's gutters; a trace narrower
        // than them (a narrow page in the browser) is not drawn.
        let [_, right, _, _] = size::PROFILE_GUTTER;
        let left = plot.left_gutter();
        let (x0, x1) = (rect.left() + left, rect.right() - right);
        if !plot.has_data() || channels.is_empty() || x1 - x0 < 1.0 {
            ui.painter_at(rect).rect_filled(rect, 0.0, p.sheet);
            self.hide();
            return false;
        }
        let id = egui::Id::unique("trace");
        let background = ui.interact(rect, id.with("background"), Sense::CLICK);
        let mut drawn = Drawn { id: Some(id), rect: Some(rect), ..Drawn::default() };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, p.sheet);
        let fitting = facts.state == State::Fitting;
        let quantity = plot.comb.quantity.min(SYMBOLS.len() - 1);
        let curvature = channels.iter().any(|c| c.0 == Channel::Curvature);
        self.measure(ui, plot, probe, fitting, curvature);
        // The rectangles: each channel's title line and plot area, then the
        // axis row.
        let mut y = rect.top();
        for (channel, h) in channels {
            let title = Rect::from_min_max(Pos2::new(rect.left(), y), Pos2::new(rect.right(), y + size::TRACE_TITLE));
            let area = Rect::from_min_max(Pos2::new(x0, title.bottom()), Pos2::new(x1, y + h));
            drawn.channels.push((*channel, title, area));
            y += h;
        }
        let axis = Rect::from_min_max(Pos2::new(rect.left(), y), Pos2::new(rect.right(), rect.bottom()));
        drawn.axis = Some(axis);
        let body = Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x1, axis.top()));
        // The pointer: hover, click, drag, wheel and the keys.
        // Over the plot areas only: the gutters stay clear of the settings
        // column's resize edge.
        let response = ui.interact(body, id, Sense::click_and_drag());
        let width = x1 - x0;
        let (lo, hi) = self.view;
        let station_at = |x: f32| lo + f64::from((x.clamp(x0, x1) - x0) / width) * (hi - lo);
        let touch = crate::widgets::touch_gesture(ui, body);
        if response.hovered() || ui.rect_contains_pointer(axis) {
            let notches = crate::widgets::wheel_notches(ui.ctx());
            if notches != 0.0 {
                let at = ui.ctx().input(|i| i.pointer.hover_pos()).map_or((lo + hi) / 2.0, |q| station_at(q.x));
                let factor = crate::widgets::wheel_log_zoom(notches).exp();
                let (a, b) = self.target();
                self.go((at - (at - a) / factor, at + (b - at) / factor), motion_ms);
                crate::motion::cancel_scroll_y(ui.ctx());
            }
            if touch.is_none() {
                let dx = crate::widgets::wheel_pan(ui.ctx());
                if dx != 0.0 {
                    let pan = |(a, b): (f64, f64)| {
                        let shift = -f64::from(dx / width) * (b - a);
                        clamp_view((a + shift, b + shift))
                    };
                    let old_view = self.view;
                    self.view = pan(self.view);
                    if let Some(g) = &mut self.glide {
                        let old_to = g.to;
                        g.to = pan(g.to);
                        g.lo.shift_remaining((g.to.0 - old_to.0) - (self.view.0 - old_view.0));
                        g.hi.shift_remaining((g.to.1 - old_to.1) - (self.view.1 - old_view.1));
                    }
                }
            }
        }
        if let Some((pos, factor)) = crate::widgets::pinch(&response, touch) {
            let at = station_at(pos.x);
            self.go((at - (at - lo) / f64::from(factor), at + (hi - at) / f64::from(factor)), 0);
        }
        if response.dragged() && touch.is_none() {
            let dx = f64::from(response.drag_delta().x);
            let span = hi - lo;
            self.glide = None;
            self.view = clamp_view((lo - dx / f64::from(width) * span, hi - dx / f64::from(width) * span));
        }
        if response.double_clicked() {
            self.go((0.0, 1.0), motion_ms);
        }
        self.step(ui.ctx(), motion_ms);
        let measured = self.measured.as_ref().expect("measured above");
        let (lo, hi) = self.view;
        let to_x = |s: f64| x0 + ((s - lo) / (hi - lo)) as f32 * width;
        let nearest = |x: f32| self.nearest(lo + f64::from((x - x0) / width) * (hi - lo));
        let hovered = response.hover_pos().filter(|q| body.contains(*q)).and_then(|q| nearest(q.x));
        if let Some(i) = hovered {
            probe.hovered(i);
        }
        let at_station = |i: usize| (i, measured.station.get(i).copied());
        if response.clicked() {
            response.request_focus();
            if let Some(pos) = response.interact_pointer_pos() {
                probe.choose(nearest(pos.x).map(at_station));
            }
        }
        if response.secondary_clicked() {
            self.menu_at = response.interact_pointer_pos().map(|q| station_at(q.x));
        }
        let mut show_on_profile = None;
        response.context_menu(|ui| {
            let entries = [(SHOW_ON_PROFILE, "")];
            let m = crate::app::MenuLayout::of(ui, &entries);
            if m.item(ui, p, entries[0], self.menu_at.is_some(), None) {
                show_on_profile = self.menu_at;
                ui.close();
            }
        });
        // The keys, while the trace has them (F6). Esc lets go of a pinned
        // hairline (egui keeps the focus for it then); with nothing
        // pinned it leaves the trace, as from any widget.
        let mut preset = None;
        if response.has_focus() {
            let escape = probe.pin.is_some() && !facts.popup_open;
            let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: false, escape, ..Default::default() };
            ui.ctx().memory_mut(|m| m.set_focus_lock_filter(id, arrows));
            let key = |k: egui::Key| ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
            let from = probe.pinned().or(hovered);
            let mut step = None;
            if key(egui::Key::ArrowLeft) {
                step = Some(self.neighbour(from, -1));
            }
            if key(egui::Key::ArrowRight) {
                step = Some(self.neighbour(from, 1));
            }
            if key(egui::Key::Home) {
                step = Some(self.neighbour(None, 1));
            }
            if key(egui::Key::End) {
                step = Some(self.neighbour(None, -1));
            }
            if let Some(to) = step {
                probe.choose(to.map(at_station));
            }
            for (k, digit) in [egui::Key::Num0, egui::Key::Num1, egui::Key::Num2, egui::Key::Num3].into_iter().enumerate() {
                if key(digit) {
                    preset = Some(k);
                }
            }
            if probe.pin.is_some() && !facts.popup_open && key(egui::Key::Escape) {
                probe.choose(None);
            }
        }
        let measured = self.measured.as_ref().expect("measured above");
        // The curvature line, measured anew for the stretch in view and
        // with the shape (at most ten times a second while a fit runs).
        let line_key = (measured.shape.0, quantity, lo.to_bits(), hi.to_bits(), width as u32);
        if !curvature {
            self.sampled = None;
        } else if self.sampled.as_ref().is_none_or(|s| s.key != line_key) {
            self.sampled = Some(Sampled { key: line_key, line: measured.line(quantity, (lo, hi), width) });
        }
        // The compared runs' lines, measured anew with them or the shape.
        let compared_key = (std::rc::Rc::as_ptr(&plot.compared) as usize, measured.key, quantity);
        if plot.compared.is_empty() {
            self.compared = None;
        } else if self.compared.as_ref().is_none_or(|(k, _)| *k != compared_key) {
            let lines = plot.compared.iter().map(|run| ComparedLines::of(run, measured, quantity)).collect();
            self.compared = Some((compared_key, lines));
        }
        let line = self.sampled.as_ref().map(|s| s.line.as_slice()).unwrap_or_default();
        // A pinned hairline stays where it is pinned; else it follows the
        // pointer (here, or on the profile or the Points table).
        let shown = probe.shown();
        let cancelled = facts.state == State::Cancelled;
        let failed = facts.state == State::Failed;
        let provisional = fitting || cancelled;
        // Before a fit the data's own curvature is the one quantity there
        // is to show.
        let quantity = if measured.data_only { 0 } else { quantity };
        drawn.quantity = quantity;
        drawn.generation = measured.key.0;
        let font = FontId::proportional(typeface::MICRO);
        // The title lines and the channels.
        let mut title_tip = None;
        for (channel, title, area) in drawn.channels.clone() {
            let clipped = painter.with_clip_rect(area.expand2(EVec2::new(0.0, 1.0)));
            match channel {
                Channel::Deviation => {
                    let text = deviation_title(facts.state);
                    let at = painter.text(Pos2::new(x0, title.center().y), Align2::LEFT_CENTER, text, font.clone(), p.pencil);
                    drawn.titles.push(text.into());
                    title_tip = Some(at);
                    if failed {
                        message(&painter, p, area, FAILED, &mut drawn);
                        continue;
                    }
                    if measured.data_only && !fitting {
                        message(&painter, p, area, NOT_FITTED, &mut drawn);
                        continue;
                    }
                    self.paint_deviation(&painter, &clipped, p, (title, area), measured, facts, plot.compared_ink, to_x, &mut drawn);
                }
                Channel::Curvature => {
                    let text = crate::overlays::QUANTITIES[quantity];
                    let at = painter.text(Pos2::new(x0, title.center().y), Align2::LEFT_CENTER, text, font.clone(), p.pencil);
                    painter.text(Pos2::new(x1, title.center().y), Align2::RIGHT_CENTER, "Compressed scale", font.clone(), p.pencil);
                    drawn.titles.push(text.into());
                    // With a curve the title chooses the quantity, the
                    // comb's: changing it here changes both.
                    if !measured.data_only && !failed {
                        if let Some(k) = quantity_menu(ui, p, id, title, at, quantity) {
                            plot.comb.quantity = k;
                            if plot.comb_on {
                                plot.refresh_comb();
                            }
                            ui.ctx().request_repaint();
                        }
                    }
                    if failed {
                        message(&painter, p, area, FAILED, &mut drawn);
                        continue;
                    }
                    let dots = measured.data_only || (self.data_curvature && quantity == 0);
                    let compared: Vec<(&str, &[(f64, f64)], bool)> = self
                        .compared
                        .iter()
                        .flat_map(|(_, l)| l.iter().enumerate())
                        .map(|(k, l)| (l.label.as_str(), l.curvature.as_slice(), plot.compared_ink == Some(k)))
                        .collect();
                    paint_curvature(&painter, &clipped, p, area, measured, (line, &compared), dots, provisional, (lo, hi), to_x, &mut drawn);
                }
            }
        }
        // The deviation's title says what the channel shows, and the
        // legend entries the worst tag took the room of.
        if let Some(at) = title_tip {
            let mut tip = DEVIATION_TIP.to_string();
            if !drawn.legend_dropped.is_empty() {
                let dropped: Vec<String> =
                    drawn.legend_dropped.iter().enumerate().map(|(k, t)| if k == 0 { t.clone() } else { crate::messages::lower_first(t) }).collect();
                tip += &format!(" {}.", dropped.join("; "));
            }
            let r = ui.interact(at, id.with("deviation_title"), Sense::hover());
            r.on_hover_text(tip);
        }
        // The junctions: a line through both channels, the chip in the
        // curvature channel's title line (else the deviation's).
        if !measured.data_only && !failed {
            let top = drawn.channels.first().map_or(body.top(), |c| c.2.top());
            let bottom = drawn.channels.last().map_or(body.bottom(), |c| c.2.bottom());
            let chip_line = drawn.channels.iter().find(|c| c.0 == Channel::Curvature).or(drawn.channels.first()).map(|c| c.1);
            for (k, s) in measured.junctions.iter().enumerate() {
                if *s < lo || *s > hi {
                    continue;
                }
                let x = to_x(*s).round() + 0.5;
                painter.vline(x, top..=bottom, Stroke::new(Line::Thin.width(), p.pencil));
                let (Some(line), Some(crate::plots::JunctionChip { text, tip, caution })) = (chip_line, facts.junctions.get(k)) else { continue };
                let galley = painter.layout_no_wrap(text.clone(), font.clone(), p.ink);
                let w = galley.size().x + 2.0 * size::CONTROL_GAP;
                let chip = Rect::from_center_size(Pos2::new(x, line.center().y), EVec2::new(w, size::CHIP_HEIGHT - 1.0));
                let chip = chip.translate(EVec2::new((x0 - chip.left()).max(0.0) + (x1 - chip.right()).min(0.0), 0.0));
                // An alert border where a jump contradicts the continuity fitted.
                let border = if *caution { p.alert } else { p.rule };
                painter.rect(chip, egui::CornerRadius::same(size::CONTROL_RADIUS), p.sheet, Stroke::new(Line::Thin.width(), border), egui::StrokeKind::Inside);
                painter.galley(Pos2::new(chip.left() + size::CONTROL_GAP, chip.center().y - galley.size().y / 2.0), galley, p.ink);
                let r = ui.interact(chip, id.with(("chip", k)), Sense::hover());
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
                r.on_hover_text(tip);
                drawn.junctions.push((chip, text.clone(), *caution));
            }
        }
        // The axis row.
        if let Some(k) = self.paint_axis(ui, &painter, p, axis, (x0, x1), to_x, &mut drawn) {
            preset = Some(k);
        }
        // The hairline and its readout; pinned, a triangle on the station
        // axis points down to it, and the pointer's place elsewhere is a
        // pencil hairline.
        let (top, bottom) = (drawn.channels[0].2.top(), drawn.channels[drawn.channels.len() - 1].2.bottom());
        let in_view = |i: &usize| measured.station.get(*i).is_some_and(|s| (lo..=hi).contains(s));
        // The table's selected set is shared with the profile. A range
        // keeps its cells and shows each of its stations, with one active
        // pinned hairline for the keyboard and readout.
        for &i in facts.selected_points.iter().filter(|i| in_view(i)) {
            let x = to_x(measured.station[i]).round() + 0.5;
            #[cfg(test)]
            drawn.selected_stations.push((i, x));
            if shown != Some(i) {
                painter.vline(x, top..=bottom, Stroke::new(Line::Thin.width(), p.ink));
            }
        }
        if let Some(i) = hovered.filter(|i| probe.pinned().is_some_and(|pin| pin != *i)).filter(in_view) {
            let x = to_x(measured.station[i]).round() + 0.5;
            painter.vline(x, top..=bottom, Stroke::new(Line::Thin.width(), p.pencil));
            drawn.pointer_line = Some(x);
        }
        if let Some(i) = shown.filter(in_view) {
            let x = to_x(measured.station[i]).round() + 0.5;
            painter.vline(x, top..=bottom, Stroke::new(Line::Thin.width(), p.ink));
            drawn.hairline = Some(x);
            if probe.pinned() == Some(i) {
                let [w, h] = size::PROBE_TRIANGLE;
                let tip = Pos2::new(x, axis.top());
                let triangle = vec![tip, Pos2::new(x - w / 2.0, tip.y - h), Pos2::new(x + w / 2.0, tip.y - h)];
                painter.add(egui::Shape::convex_polygon(triangle, p.ink, Stroke::NONE));
                drawn.pin = Some(Rect::from_min_max(Pos2::new(x - w / 2.0, tip.y - h), Pos2::new(x + w / 2.0, tip.y)));
            }
            let side = measured.axis.side_at(measured.station[i]);
            // After a failed fit only the place: there is nothing to
            // measure.
            let mut parts = vec![];
            if let Some(d) = measured.deviation.get(i).filter(|_| !failed) {
                let sign = if *d > 0.0 { "+" } else { "" };
                parts.push(format!("deviation {sign}{}", number(*d, ".2e")));
            }
            let value = if failed {
                None
            } else if measured.data_only {
                measured.data_kappa.iter().find(|(j, _)| *j == i).map(|(_, k)| *k)
            } else {
                measured.value_at(measured.station[i], quantity)
            };
            if let Some(v) = value {
                parts.push(format!("{} {}", SYMBOLS[quantity], number(v, ".2g")));
            }
            let text = format!("x {}{side}{}{}", number(measured.x[i], ".3f"), if parts.is_empty() { "" } else { ": " }, parts.join("; "));
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), p.ink);
            let pad = EVec2::new(size::CONTROL_GAP, 1.0);
            let box_size = galley.size() + 2.0 * pad;
            let y = top + 1.0;
            let fits_right = x + size::CONTROL_GAP + box_size.x <= x1;
            let left_x = if fits_right { x + size::CONTROL_GAP } else { (x - size::CONTROL_GAP - box_size.x).max(rect.left()) };
            let tag = Rect::from_min_size(Pos2::new(left_x, y), box_size);
            painter.rect_filled(tag, 0.0, p.sheet);
            painter.galley(tag.min + pad, galley, p.ink);
            drawn.readout = Some(text);
        }
        if background.clicked() {
            probe.choose(None);
        }
        if let Some(k) = preset {
            self.preset(k, motion_ms);
            ui.ctx().request_repaint();
        }
        let mut shown_on_profile = false;
        if let Some(s) = show_on_profile {
            if let Some(i) = self.nearest(s) {
                plot.show_place(i, 0.1);
                shown_on_profile = true;
            }
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "Trace"));
        drawn.view = self.view;
        self.drawn = drawn;
        shown_on_profile
    }

    /// The deviation channel: the rounding band, the wash beyond the
    /// limit, the corridor, the zero line, the stems (a band per pixel
    /// column where they crowd), the worst stem's tag and the legend.
    #[allow(clippy::too_many_arguments)]
    fn paint_deviation(
        &self,
        painter: &egui::Painter,
        clipped: &egui::Painter,
        p: &Palette,
        (title, area): (Rect, Rect),
        m: &Measured,
        facts: &TraceFacts,
        ink: Option<usize>,
        to_x: impl Fn(f64) -> f32,
        drawn: &mut Drawn,
    ) {
        let fitting = facts.state == State::Fitting;
        let tolerance = facts.corridor.tolerance().filter(|t| t.is_finite() && *t > 0.0);
        let largest = m.deviation.iter().fold(0.0f64, |a, d| a.max(d.abs()));
        // While a fit runs the corridor stays where it is and the stems
        // come and go inside it; else the scale takes the larger of the
        // largest deviation and the corridor.
        let range = match tolerance {
            Some(t) if fitting => 1.6 * t,
            Some(t) => (1.15 * largest).max(1.6 * t),
            None => 1.15 * largest,
        };
        let range = if range.is_finite() && range > 0.0 { range } else { 1.0 };
        let zero = area.center().y;
        let half = area.height() / 2.0 - 1.0;
        let to_y = |d: f64| zero - ((d / range).clamp(-1.0, 1.0) as f32) * half;
        let thin = Line::Thin.width();
        let font = FontId::proportional(typeface::MICRO);
        // The data's rounding: a 45° hatch.
        if let Some(r) = facts.rounding.filter(|r| r.is_finite() && *r > 0.0) {
            let band = Rect::from_min_max(Pos2::new(area.left(), to_y(r)), Pos2::new(area.right(), to_y(-r))).intersect(area);
            if band.height() > 0.0 {
                let hatch = painter.with_clip_rect(band);
                let stroke = Stroke::new(thin, p.grid);
                let mut x = band.left() - band.height();
                while x < band.right() {
                    hatch.line_segment([Pos2::new(x, band.bottom()), Pos2::new(x + band.height(), band.top())], stroke);
                    x += size::HATCH;
                }
                drawn.rounding_band = true;
            }
        }
        // The stems in view, in station order, with their x. Alert marks a
        // miss once the run has ended: a step of a running fit needs
        // nothing of the user, so its stems beyond the corridor stay
        // pencil, clipped at the edge, with no wash.
        let beyond = |d: f64| !fitting && matches!(facts.corridor, Corridor::Max(t) if d.abs() > t);
        let (lo, hi) = (area.left() - 1.0, area.right() + 1.0);
        let measured = if m.deviation.len() == m.station.len() { m.order.as_slice() } else { &[] };
        let stems: Vec<(usize, f32, f64)> = measured
            .iter()
            .map(|&i| (i, to_x(m.station[i]), m.deviation[i]))
            .filter(|(_, x, _)| (lo..=hi).contains(x))
            .collect();
        // The wash where stems cross the limit.
        for (k, (_, x, d)) in stems.iter().enumerate() {
            if !beyond(*d) {
                continue;
            }
            let before = k.checked_sub(1).map_or(*x - size::WASH_REACH, |j| (stems[j].1 + x) / 2.0).max(x - size::WASH_REACH);
            let after = stems.get(k + 1).map_or(*x + size::WASH_REACH, |s| (s.1 + x) / 2.0).min(x + size::WASH_REACH);
            clipped.rect_filled(Rect::from_min_max(Pos2::new(before.min(x - 1.0), area.top()), Pos2::new(after.max(x + 1.0), area.bottom())), 0.0, p.alert_tint);
        }
        // The corridor.
        match facts.corridor {
            Corridor::Max(t) => {
                for y in [to_y(t), to_y(-t)] {
                    Line::Phantom.draw(clipped, &[Pos2::new(area.left(), y + 0.5), Pos2::new(area.right(), y + 0.5)], Stroke::new(thin, p.pencil), 0.0);
                    drawn.corridor.push(y);
                }
            }
            Corridor::Rms { tolerance: t, rms } => {
                for y in [to_y(t), to_y(-t)] {
                    Line::Dotted.draw(clipped, &[Pos2::new(area.left(), y + 0.5), Pos2::new(area.right(), y + 0.5)], Stroke::new(thin, p.pencil), 0.0);
                    drawn.corridor.push(y);
                }
                if let Some(r) = rms.filter(|r| r.is_finite() && *r > 0.0) {
                    for y in [to_y(r), to_y(-r)] {
                        clipped.hline(area.x_range(), y + 0.5, Stroke::new(thin, p.pencil));
                        drawn.corridor.push(y);
                    }
                }
            }
            Corridor::None => {}
        }
        // The zero line and the scale's side names.
        painter.hline(area.x_range(), zero.round() + 0.5, Stroke::new(thin, p.rule));
        painter.vline(area.left() + 0.5, area.y_range(), Stroke::new(thin, p.rule));
        let gutter = area.left() - size::CONTROL_GAP - 2.0;
        painter.text(Pos2::new(gutter, area.top() + area.height() / 4.0), Align2::RIGHT_CENTER, "outside", font.clone(), p.pencil);
        painter.text(Pos2::new(gutter, area.bottom() - area.height() / 4.0), Align2::RIGHT_CENTER, "inside", font.clone(), p.pencil);
        // The compared runs: a phantom polyline each through their stems'
        // tips (no stems), labelled at the right end.
        let compared: Vec<(&str, Vec<Pos2>, bool)> = self
            .compared
            .iter()
            .flat_map(|(_, l)| l.iter().enumerate())
            .map(|(k, l)| (l.label.as_str(), l.deviation.iter().map(|(s, d)| Pos2::new(to_x(*s), to_y(*d))).collect(), ink == Some(k)))
            .collect();
        let labels = paint_compared_lines(clipped, p, area, &compared, drawn);
        // The stems, or a band per pixel column where they crowd.
        let crowded = |k: usize| {
            let x = stems[k].1;
            k.checked_sub(1).is_some_and(|j| x - stems[j].1 < size::STEM_CROWD) || stems.get(k + 1).is_some_and(|s| s.1 - x < size::STEM_CROWD)
        };
        let mut columns: std::collections::BTreeMap<i32, (f64, f64, bool)> = std::collections::BTreeMap::new();
        for (k, (_, x, d)) in stems.iter().enumerate() {
            if crowded(k) {
                let c = columns.entry(x.floor() as i32).or_insert((0.0, 0.0, false));
                c.0 = c.0.min(*d);
                c.1 = c.1.max(*d);
                c.2 |= beyond(*d);
                continue;
            }
            let miss = beyond(*d);
            let (color, width, dot) = if miss { (p.alert, Line::Thick.width(), size::MISS_DOT) } else { (p.pencil, thin, size::STEM_DOT) };
            let x = x.round() + 0.5;
            let tip = Pos2::new(x, to_y(*d));
            clipped.line_segment([Pos2::new(x, zero), tip], Stroke::new(width, color));
            clipped.circle_filled(tip, dot / 2.0, color);
            drawn.stems += 1;
            drawn.beyond += usize::from(miss);
        }
        for (x, (low, high, miss)) in &columns {
            let color = if *miss { p.alert } else { p.pencil };
            let band = Rect::from_min_max(Pos2::new(*x as f32, to_y(*high).min(zero)), Pos2::new(*x as f32 + 1.0, to_y(*low).max(zero)));
            clipped.rect_filled(band, 0.0, color);
            drawn.beyond += usize::from(*miss);
        }
        drawn.bands = columns.len();
        // The compared runs' labels over the stems and the lines.
        paint_compared_labels(painter, p, area, &labels, drawn);
        // The legend at the right of the title line: what the lines are,
        // the rounding rightmost.
        #[derive(Clone, Copy, PartialEq)]
        enum Swatch {
            Rounding,
            Phantom,
            Solid,
            Dotted,
        }
        let mut items: Vec<(String, Swatch)> = vec![];
        if let Some(r) = facts.rounding.filter(|r| r.is_finite() && *r > 0.0) {
            items.push((format!("Data rounding {}", number(r, ".1e")), Swatch::Rounding));
        }
        match facts.corridor {
            Corridor::Max(t) => items.push((format!("Tolerance {}", number(t, ".3g")), Swatch::Phantom)),
            Corridor::Rms { tolerance: t, rms } => {
                if let Some(r) = rms.filter(|r| r.is_finite() && *r > 0.0) {
                    items.push((format!("RMS deviation {}", number(r, ".2e")), Swatch::Solid));
                }
                items.push((format!("RMS tolerance {}", number(t, ".3g")), Swatch::Dotted));
            }
            Corridor::None => {}
        }
        let [sw, sh] = size::SWATCH;
        let width = |text: &str| painter.layout_no_wrap(text.to_string(), font.clone(), p.pencil).size().x + size::CONTROL_GAP + sw;
        // Where the legend of `items` begins.
        let left_of = |items: &[(String, Swatch)]| area.right() - items.iter().map(|(t, _)| width(t) + size::LABEL_GAP).sum::<f32>() + if items.is_empty() { 0.0 } else { size::LABEL_GAP };
        // The worst stem's tag: its size and its x, on a halo in the title
        // line with a leader to the tip; at the end of a fit, not during.
        let worst = (!fitting && !m.deviation.is_empty())
            .then(|| (0..m.deviation.len()).max_by(|a, b| m.deviation[*a].abs().total_cmp(&m.deviation[*b].abs())))
            .flatten()
            .map(|w| (w, to_x(m.station[w]).round() + 0.5))
            .filter(|(_, x)| (area.left() - 0.5..=area.right() + 0.5).contains(x));
        let title_text = deviation_title(facts.state);
        let title_end = area.left() + painter.layout_no_wrap(title_text.into(), font.clone(), p.pencil).size().x + size::LABEL_GAP;
        let pad = EVec2::new(size::CONTROL_GAP, 1.0);
        let tag_text = worst.map(|(w, _)| format!("{} at x {}", number(m.deviation[w].abs(), ".2e"), number(m.x[w], ".3f")));
        let box_size = tag_text.as_ref().map(|t| painter.layout_no_wrap(t.clone(), font.clone(), p.ink).size() + 2.0 * pad);
        // The tag wins the lane (the collision order of the plot kit): it
        // stands centred over its stem, clamped inside the lane, and the
        // legend gives way, the data's rounding first, then all of it.
        if let (Some((_, x)), Some(b)) = (worst, box_size) {
            // A lane narrower than the title and the tag: the tag's right
            // end at the lane's (f32::clamp needs its bounds in order).
            let wanted = (x + b.x / 2.0).clamp((title_end + b.x).min(area.right()), area.right());
            let collides = |items: &[(String, Swatch)]| !items.is_empty() && left_of(items) - size::LABEL_GAP < wanted;
            if collides(&items) {
                if let Some(k) = items.iter().position(|(_, s)| *s == Swatch::Rounding) {
                    drawn.legend_dropped.push(items.remove(k).0);
                }
            }
            if collides(&items) {
                drawn.legend_dropped.extend(items.drain(..).map(|(t, _)| t));
            }
        }
        let mut right = area.right();
        for (text, swatch) in &items {
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), p.pencil);
            let at = Pos2::new(right - galley.size().x, title.center().y - galley.size().y / 2.0);
            painter.galley(at, galley, p.pencil);
            let s = Rect::from_min_size(Pos2::new(at.x - size::CONTROL_GAP - sw, title.center().y - sh / 2.0), EVec2::new(sw, sh));
            let line = [Pos2::new(s.left(), s.center().y), Pos2::new(s.right(), s.center().y)];
            match swatch {
                Swatch::Rounding => {
                    let b = Rect::from_center_size(s.center(), EVec2::splat(8.0));
                    painter.rect_stroke(b, 0.0, Stroke::new(thin, p.rule), egui::StrokeKind::Inside);
                    let h = painter.with_clip_rect(b);
                    let mut x = b.left() - b.height();
                    while x < b.right() {
                        h.line_segment([Pos2::new(x, b.bottom()), Pos2::new(x + b.height(), b.top())], Stroke::new(thin, p.rule));
                        x += size::HATCH;
                    }
                }
                Swatch::Phantom => {
                    Line::Phantom.draw(painter, &line, Stroke::new(thin, p.pencil), 0.0);
                }
                Swatch::Solid => {
                    painter.hline(s.x_range(), s.center().y, Stroke::new(thin, p.pencil));
                }
                Swatch::Dotted => {
                    Line::Dotted.draw(painter, &line, Stroke::new(thin, p.pencil), 0.0);
                }
            }
            right = s.left() - size::LABEL_GAP;
            drawn.legend.push(text.clone());
        }
        let (Some((w, x)), Some(text), Some(box_size)) = (worst, tag_text, box_size) else { return };
        let d = m.deviation[w];
        let miss = beyond(d);
        let color = if miss { p.alert } else { p.ink };
        let galley = painter.layout_no_wrap(text.clone(), font.clone(), color);
        // In the title line, between the title drawn and the legend: over
        // its stem, or as near it as that room allows, the leader slanting
        // down to the tip, so it covers no stem. Only where the line has no
        // room for it at all, beside the stem at the top of the channel.
        let room = (title_end, if items.is_empty() { area.right() } else { right });
        let in_row = room.1 - room.0 >= box_size.x;
        let tag = if in_row {
            let left = (x - box_size.x / 2.0).clamp(room.0, room.1 - box_size.x);
            Rect::from_min_size(Pos2::new(left, title.center().y - box_size.y / 2.0), box_size)
        } else {
            let gap = size::CONTROL_GAP;
            let left = if x + gap + box_size.x <= area.right() { x + gap } else { x - gap - box_size.x };
            Rect::from_min_size(Pos2::new(left, area.top() + 1.0), box_size)
        };
        let tip = Pos2::new(x, to_y(d));
        let inset = size::CONTROL_RADIUS as f32;
        let from = if in_row {
            Pos2::new(x.clamp(tag.left() + inset, tag.right() - inset), tag.bottom())
        } else {
            Pos2::new(if tag.left() > x { tag.left() } else { tag.right() }, tag.center().y)
        };
        if !tag.contains(tip) {
            painter.line_segment([from, tip], Stroke::new(thin, p.pencil));
        }
        painter.rect(tag, egui::CornerRadius::same(size::CONTROL_RADIUS), p.sheet, Stroke::new(thin, p.rule), egui::StrokeKind::Inside);
        painter.galley(tag.min + pad, galley, color);
        drawn.worst = Some(text);
        drawn.worst_tag = Some(tag);
        drawn.worst_stem = Some(x);
    }

    /// The axis row: the rule, the ticks and their labels (thinned by the
    /// 14-point rule), the side names (presets) and, while zoomed, "Whole
    /// outline". The preset clicked.
    #[allow(clippy::too_many_arguments)]
    fn paint_axis(
        &self,
        ui: &mut Ui,
        painter: &egui::Painter,
        p: &Palette,
        axis: Rect,
        (x0, x1): (f32, f32),
        to_x: impl Fn(f64) -> f32,
        drawn: &mut Drawn,
    ) -> Option<usize> {
        let m = self.measured.as_ref()?;
        let thin = Stroke::new(Line::Thin.width(), p.rule);
        painter.hline(axis.x_range(), axis.top() + 0.5, thin);
        let font = FontId::proportional(typeface::MICRO);
        let label_y = axis.top() + size::AXIS_TICK + 1.0;
        let x_title = if m.axis.leading.is_some() { "x/c" } else { "x" };
        painter.text(Pos2::new(x0 - size::CONTROL_GAP - 2.0, label_y), Align2::RIGHT_TOP, x_title, font.clone(), p.pencil);
        // The ticks in view, then their labels by rank, each kept clear of
        // those placed.
        let ticks: Vec<(f32, &String, usize)> =
            m.axis.ticks.iter().map(|(s, l, r)| (to_x(*s), l, *r)).filter(|(x, _, _)| (x0 - 0.5..=x1 + 0.5).contains(x)).collect();
        for (x, _, _) in &ticks {
            painter.vline(x.round() + 0.5, axis.top()..=axis.top() + size::AXIS_TICK, thin);
        }
        // Each label's extent (the ends' stand inside the axis); while two
        // are closer than 14, the finest of those that crowd goes.
        let mut labels: Vec<(f32, f32, &String, usize)> = ticks
            .iter()
            .map(|(x, label, rank)| {
                let w = painter.layout_no_wrap((*label).clone(), font.clone(), p.pencil).size().x;
                let left = (x - w / 2.0).clamp(x0, (x1 - w).max(x0));
                (*x, left, *label, *rank)
            })
            .collect();
        labels.sort_by(|a, b| a.1.total_cmp(&b.1));
        let width = |l: &(f32, f32, &String, usize)| painter.layout_no_wrap(l.2.clone(), font.clone(), p.pencil).size().x;
        loop {
            let crowded: Vec<usize> = (0..labels.len())
                .filter(|&k| {
                    let close = |j: usize| labels[j].1 + width(&labels[j]) + size::TRACE_LABEL_GAP > labels[j + 1].1;
                    (k > 0 && close(k - 1)) || (k + 1 < labels.len() && close(k))
                })
                .collect();
            let Some(&worst) = crowded.iter().max_by_key(|&&k| (labels[k].3, k)) else { break };
            labels.remove(worst);
        }
        for (x, left, label, _) in labels {
            painter.text(Pos2::new(left, label_y), Align2::LEFT_TOP, label, font.clone(), p.pencil);
            drawn.labels.push((x, label.clone()));
        }
        // The axis's tooltip, over its label line.
        let tip = ui.interact(Rect::from_min_max(Pos2::new(x0, axis.top()), Pos2::new(x1, axis.top() + size::TRACE_AXIS / 2.0)), egui::Id::unique("trace_axis"), Sense::hover());
        tip.on_hover_text(AXIS_TIP);
        // The side names: each centred at its anchor (a side at x/c 0.5, the
        // nose at the leading edge), as near it as the part of its stretch
        // in view, left of Whole outline, holds the word; none where that
        // part is narrower than the word.
        let names_y = axis.top() + size::TRACE_AXIS * 0.72;
        let base = FontId::proportional(typeface::BASE);
        let mut clicked = None;
        let zoomed = self.zoomed();
        let whole = zoomed.then(|| {
            let w = painter.layout_no_wrap(WHOLE_OUTLINE.into(), base.clone(), p.pencil).size().x;
            Rect::from_min_max(Pos2::new(x1 - w, axis.top()), Pos2::new(x1, axis.bottom()))
        });
        let (vlo, vhi) = self.target();
        let centre = (vlo + vhi) / 2.0;
        if let (Some(stretches), Some(anchors)) = (m.axis.stretches, m.axis.anchors) {
            for (k, (a, b)) in stretches.iter().enumerate() {
                if b <= a {
                    continue;
                }
                let (l, r) = (to_x(*a).max(x0), to_x(*b).min(x1));
                let room = whole.map_or(r, |wr| r.min(wr.left() - size::LABEL_GAP));
                let w = painter.layout_no_wrap(SIDE_NAMES[k].into(), base.clone(), p.pencil).size().x;
                if r - l < w || room - l < w {
                    continue;
                }
                let hit = Rect::from_min_max(Pos2::new(l, axis.top()), Pos2::new(r, axis.bottom()));
                let anchor = to_x(anchors[k]);
                let at = name_centre(anchor, l, room, w);
                let text = Rect::from_center_size(Pos2::new(at, names_y), EVec2::new(w, typeface::BASE_LINE));
                let ink = zoomed && (*a..=*b).contains(&centre);
                painter.text(text.center(), Align2::CENTER_CENTER, SIDE_NAMES[k], base.clone(), if ink { p.ink } else { p.pencil });
                let r = ui.interact(hit, egui::Id::unique(("trace_side", k)), Sense::click());
                if r.has_focus() {
                    keys_line(&painter, p, text, hit);
                }
                // A preset, as a tab is: the one in view selected.
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, ink, SIDE_NAMES[k]));
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clicked = Some(k + 1);
                }
                drawn.names.push((text, SIDE_NAMES[k].into(), ink));
                drawn.anchors.push(anchor);
            }
        }
        if let Some(wr) = whole {
            painter.text(Pos2::new(wr.right(), names_y), Align2::RIGHT_CENTER, WHOLE_OUTLINE, base, p.pencil);
            let r = ui.interact(wr, egui::Id::unique("trace_whole"), Sense::click());
            if r.has_focus() {
                let text = Rect::from_center_size(Pos2::new(wr.center().x, names_y), EVec2::new(wr.width(), typeface::BASE_LINE));
                keys_line(&painter, p, text, wr);
            }
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, WHOLE_OUTLINE));
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(0);
            }
            drawn.whole = Some(wr);
        }
        clicked
    }
}

/// The deviation channel's title's tooltip.
pub const DEVIATION_TIP: &str = "Deviation of each data point from the curve, along the outline: up for a point outside the curve, down for one inside.";

/// The deviation channel's title: of a cancelled run, its last step's.
fn deviation_title(state: State) -> &'static str {
    if state == State::Cancelled {
        "Deviation of the last step"
    } else {
        "Deviation"
    }
}

/// A channel's one line, in its middle.
fn message(painter: &egui::Painter, p: &Palette, area: Rect, text: &str, drawn: &mut Drawn) {
    crate::plots::centred_hint(painter, area, text, p.pencil, size::CONTROL_GAP);
    drawn.messages.push(text.into());
}

/// How a side's name or Whole outline, words of the axis that take the
/// keys over the whole of their stretch `hit`, shows them: the tick labels
/// stand just over the word and leave no room for a border round it, so a
/// 1-point line in the edge grey under it (the focus border's foot), under
/// its descenders and inside the control, covering nothing.
fn keys_line(painter: &egui::Painter, p: &Palette, text: Rect, hit: Rect) {
    let y = text.bottom().min(hit.bottom() - Line::Thin.width()).round() + 0.5;
    painter.hline((text.left() - size::CONTROL_GAP)..=(text.right() + size::CONTROL_GAP), y, Stroke::new(Line::Thin.width(), p.edge));
}

/// The curvature channel's title as a dropdown: the title (drawn at
/// `text` in the title line `title`) with a chevron after it opens a menu
/// of the quantities, the one shown checked. The one chosen.
fn quantity_menu(ui: &mut Ui, p: &Palette, id: egui::Id, title: Rect, text: Rect, quantity: usize) -> Option<usize> {
    let chevron = Rect::from_center_size(Pos2::new(text.right() + size::GLYPH / 2.0, title.center().y), EVec2::splat(size::GLYPH));
    // A little room either side of the words, so the focus border on the
    // control's edge stays clear of them.
    let hit = Rect::from_min_max(Pos2::new(text.left() - size::CONTROL_GAP, title.top()), Pos2::new(chevron.right() + size::CONTROL_GAP, title.bottom()));
    let response = ui.interact(hit, id.with("quantity"), Sense::click());
    if response.has_focus() {
        ui.painter().add(crate::widgets::focus_border(p, hit, crate::widgets::control_radius()));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, crate::overlays::QUANTITIES[quantity]));
    let response = response.on_hover_text(QUANTITY_TIP).on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::widgets::alt_down_opens(ui, &response);
    let mut chosen = None;
    egui::Popup::menu(&response).style(crate::app::menu_items_style(p)).show(|ui| {
        let entries: Vec<(&str, &str)> = crate::overlays::QUANTITIES.iter().map(|q| (*q, "")).collect();
        let m = crate::app::MenuLayout::of(ui, &entries);
        for (k, entry) in entries.iter().enumerate() {
            if m.item(ui, p, *entry, true, Some(k == quantity)) {
                chosen = Some(k);
            }
        }
    });
    // The chevron once the menu is placed: egui's menu place, below, above
    // where there is no room.
    let popup_id = egui::Popup::default_response_id(&response);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let place = crate::widgets::MenuPlace::below(crate::widgets::MenuPlace::menu_rows(crate::overlays::QUANTITIES.len()));
    let glyph = Glyph::drop_down(crate::widgets::menu_above(popup_id, open, &response, place), open);
    glyph.paint(ui.painter(), chevron.center(), size::GLYPH, if response.hovered() { p.ink } else { p.pencil });
    chosen
}

/// Compared runs' lines in a channel: thin phantom pencil lines (ink for
/// the one whose row is under the pointer), under the channel's own marks.
/// Their labels, each at its line's right end in view, to draw over the
/// marks ([`paint_compared_labels`]).
fn paint_compared_lines<'a>(clipped: &egui::Painter, p: &Palette, area: Rect, lines: &[(&'a str, Vec<Pos2>, bool)], drawn: &mut Drawn) -> Vec<(f32, &'a str, egui::Color32)> {
    let mut labels = vec![];
    for (label, points, ink) in lines {
        let color = if *ink { p.ink } else { p.pencil };
        Line::Phantom.draw(clipped, points, Stroke::new(size::COMPARED_LINE, color), 0.0);
        if let Some(end) = points.iter().filter(|q| q.x <= area.right() + 0.5 && q.x >= area.left() - 0.5).last() {
            labels.push((end.y, *label, color));
        }
        drawn.compared_lines += 1;
    }
    labels
}

/// The compared runs' labels over a channel's marks, in Micro on a sheet
/// halo at the right end of their lines, 13 apart in the order of their
/// ends and kept inside the channel with a gap above and below, so no
/// label meets the next channel's title line. A channel too short for them
/// all has none (the profile names them).
fn paint_compared_labels(painter: &egui::Painter, p: &Palette, area: Rect, labels: &[(f32, &str, egui::Color32)], drawn: &mut Drawn) {
    if labels.is_empty() {
        return;
    }
    let font = FontId::proportional(typeface::MICRO);
    let galleys: Vec<_> = labels.iter().map(|(_, text, color)| painter.layout_no_wrap(text.to_string(), font.clone(), *color)).collect();
    let half = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max) / 2.0;
    let (top, bottom) = (area.top() + size::CONTROL_GAP + half, area.bottom() - size::CONTROL_GAP - half);
    if bottom < top || (labels.len() - 1) as f32 * size::COMPARED_LABEL_STACK > bottom - top {
        return;
    }
    let mut order: Vec<usize> = (0..labels.len()).collect();
    order.sort_by(|a, b| labels[*a].0.total_cmp(&labels[*b].0));
    let mut ys: Vec<f32> = order.iter().map(|&k| labels[k].0.clamp(top, bottom)).collect();
    for k in 1..ys.len() {
        ys[k] = ys[k].max(ys[k - 1] + size::COMPARED_LABEL_STACK);
    }
    let over = ys.last().map_or(0.0, |y| (y - bottom).max(0.0));
    for (k, y) in order.into_iter().zip(ys) {
        let galley = galleys[k].clone();
        let y = (y - over).max(top);
        let rect = Rect::from_min_size(Pos2::new(area.right() - galley.size().x - 4.0, y - galley.size().y / 2.0), galley.size() + EVec2::new(4.0, 0.0));
        painter.rect_filled(rect, 0.0, p.sheet);
        painter.galley(rect.min + EVec2::new(2.0, 0.0), galley, labels[k].2);
        drawn.compared_labels.push(rect);
    }
}

/// The curvature channel: the zero line, the scale, the line in the
/// sections' colours (long-dashed while provisional), the data's own
/// curvature and the curvature points.
#[allow(clippy::too_many_arguments)]
fn paint_curvature(
    painter: &egui::Painter,
    clipped: &egui::Painter,
    p: &Palette,
    area: Rect,
    m: &Measured,
    (line, compared): (&[(usize, Vec<(f64, f64)>)], &[(&str, &[(f64, f64)], bool)]),
    dots: bool,
    provisional: bool,
    (lo, hi): (f64, f64),
    to_x: impl Fn(f64) -> f32,
    drawn: &mut Drawn,
) {
    let law = |v: f64| (v / m.reference).asinh();
    let in_view = |s: f64| (lo..=hi).contains(&s);
    let data: Vec<(f64, f64)> =
        if dots { m.data_kappa.iter().map(|(i, k)| (m.station[*i], *k)).filter(|(s, _)| in_view(*s)).collect() } else { vec![] };
    // The range fits what is in view, zero included.
    let values = line.iter().flat_map(|(_, l)| l.iter().map(|(_, v)| law(*v))).chain(data.iter().map(|(_, v)| law(*v)));
    // The compared runs' lines count too, in view.
    let values = values.chain(compared.iter().flat_map(|(_, l, _)| l.iter().filter(|(s, _)| in_view(*s)).map(|(_, v)| law(*v))));
    let (mut low, mut high) = values.fold((0.0f64, 0.0f64), |(l, h), v| (l.min(v), h.max(v)));
    if high - low <= 0.0 {
        (low, high) = (-1.0, 1.0);
    }
    let pad = 0.06 * (high - low);
    let (low, high) = (low - if low < 0.0 { pad } else { 0.0 }, high + if high > 0.0 { pad } else { 0.0 });
    let to_y = |v: f64| area.bottom() - 1.0 - ((v - low) / (high - low)) as f32 * (area.height() - 2.0);
    let thin = Line::Thin.width();
    let font = FontId::proportional(typeface::MICRO);
    // The zero line and the scale: ticks at 0, ±1, ±10, ±100 of the
    // quantity, each label kept clear of those placed.
    let zero = to_y(0.0).round() + 0.5;
    painter.hline(area.x_range(), zero, Stroke::new(thin, p.rule));
    painter.vline(area.left() + 0.5, area.y_range(), Stroke::new(thin, p.rule));
    let mut placed: Vec<f32> = vec![];
    let candidates = std::iter::once(0.0).chain(CURVATURE_TICKS.iter().flat_map(|v| [*v, -*v]));
    for v in candidates {
        let y = to_y(law(v));
        if y < area.top() - 0.5 || y > area.bottom() + 0.5 || placed.iter().any(|q| (q - y).abs() < size::TRACE_LABEL_GAP) {
            continue;
        }
        placed.push(y);
        let y = y.round() + 0.5;
        painter.hline(area.left() - size::AXIS_TICK..=area.left(), y, Stroke::new(thin, p.rule));
        painter.text(Pos2::new(area.left() - size::CONTROL_GAP - 2.0, y), Align2::RIGHT_CENTER, number(v, "g"), font.clone(), p.pencil);
    }
    // The compared runs' lines under the shown one.
    let lines: Vec<(&str, Vec<Pos2>, bool)> =
        compared.iter().map(|(label, l, ink)| (*label, l.iter().map(|(s, v)| Pos2::new(to_x(*s), to_y(law(*v)))).collect(), *ink)).collect();
    let labels = paint_compared_lines(clipped, p, area, &lines, drawn);
    // The line.
    for (k, l) in line {
        let points: Vec<Pos2> = l.iter().map(|(s, v)| Pos2::new(to_x(*s), to_y(law(*v)))).collect();
        let stroke = Stroke::new(Line::Medium.width(), p.section(*k));
        if provisional {
            Line::LongDashed.draw(clipped, &points, Stroke::new(Line::Medium.width(), stroke.color), 0.0);
        } else {
            clipped.add(egui::Shape::line(points.clone(), stroke));
        }
        drawn.curvature_points += points.len();
    }
    drawn.dashed = provisional && !line.is_empty();
    // The data's own curvature.
    for (s, v) in &data {
        clipped.circle_filled(Pos2::new(to_x(*s), to_y(law(*v))), size::DATA_CURVATURE_DOT / 2.0, p.edge);
        drawn.data_dots += 1;
    }
    // The curvature points: extrema as dots, inflections as rings on zero.
    for (k, s, v) in m.extrema.iter().filter(|e| in_view(e.1)) {
        clipped.circle_filled(Pos2::new(to_x(*s), to_y(law(*v))), size::EXTREMUM_DOT / 2.0, p.section(*k));
        drawn.extrema += 1;
    }
    for (k, s) in m.inflections.iter().filter(|e| in_view(e.1)) {
        let r = size::INFLECTION_RING / 2.0 - Line::Medium.width() / 2.0;
        clipped.circle(Pos2::new(to_x(*s), zero), r, p.sheet, Stroke::new(Line::Medium.width(), p.section(*k)));
        drawn.inflections += 1;
    }
    // The compared runs' labels over it all.
    paint_compared_labels(painter, p, area, &labels, drawn);
}

/// Where a side name `w` wide is centred: on its anchor's x, as near it
/// as the room from `l` to `room` holds the word. Not `clamp`, which
/// panics where rounding leaves its bounds a hair crossed (the room just
/// the word's width): then at the left.
fn name_centre(anchor: f32, l: f32, room: f32, w: f32) -> f32 {
    anchor.min(room - w / 2.0).max(l + w / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channels_follow_the_sheet() {
        let both = [Channel::Deviation, Channel::Curvature];
        assert_eq!(channels(471.0, &both, Channel::Deviation), vec![(Channel::Deviation, 64.0), (Channel::Curvature, 64.0)]);
        assert_eq!(height(&channels(471.0, &both, Channel::Deviation)), 158.0);
        assert_eq!(height(&channels(377.0, &both, Channel::Deviation)), 134.0);
        assert_eq!(height(&channels(342.0, &both, Channel::Deviation)), 126.0);
        assert_eq!(channels(300.0, &both, Channel::Curvature), vec![(Channel::Curvature, 48.0)]);
        assert_eq!(channels(300.0, &[Channel::Deviation], Channel::Curvature), vec![(Channel::Deviation, 48.0)]);
        assert!(channels(253.0, &both, Channel::Deviation).is_empty());
        assert!(channels(900.0, &[], Channel::Deviation).is_empty());
        // A dragged height, within what the sheet allows: at least 48, at
        // most what leaves the sheet its 140 beside the axis row.
        assert_eq!(channel_range(471.0, 2), (48.0, 150.0));
        assert_eq!(channel_range(300.0, 1), (48.0, 130.0));
        assert_eq!(channel_range(200.0, 2), (48.0, 48.0));
        assert_eq!(dragged(471.0, channels(471.0, &both, Channel::Deviation), None), channels(471.0, &both, Channel::Deviation));
        assert_eq!(dragged(471.0, channels(471.0, &both, Channel::Deviation), Some(94.0)), vec![(Channel::Deviation, 94.0), (Channel::Curvature, 94.0)]);
        assert_eq!(dragged(471.0, channels(471.0, &both, Channel::Deviation), Some(400.0)), vec![(Channel::Deviation, 150.0), (Channel::Curvature, 150.0)]);
        assert_eq!(dragged(300.0, channels(300.0, &both, Channel::Curvature), Some(10.0)), vec![(Channel::Curvature, 48.0)]);
        assert!(dragged(253.0, channels(253.0, &both, Channel::Deviation), Some(94.0)).is_empty());
    }

    /// An outline from the upper trailing edge round the nose to the lower
    /// one: ticks where it passes each x/c, the nose at the leading edge,
    /// and the three stretches meeting where x/c is 0.05.
    #[test]
    fn a_name_stands_at_its_anchor_as_near_as_its_room_holds() {
        assert_eq!(name_centre(500.0, 400.0, 700.0, 60.0), 500.0);
        assert_eq!(name_centre(900.0, 400.0, 700.0, 60.0), 670.0);
        assert_eq!(name_centre(100.0, 400.0, 700.0, 60.0), 430.0);
        // Room just the word's width, its bounds crossed by rounding
        // (l + w/2 > room - w/2 although room - l >= w): no panic.
        let (l, w, room) = (3.445_241_2_f32, 34.283_86_f32, 37.729_1_f32);
        assert!(room - l >= w && l + w / 2.0 > room - w / 2.0, "the rounding case");
        assert!((name_centre(0.0, l, room, w) - (l + w / 2.0)).abs() < 1e-4);
    }

    #[test]
    fn the_axis_names_the_sides_of_an_airfoil() {
        let n = 201;
        let samples: Vec<(f64, Vec2)> = (0..n)
            .map(|i| {
                let t = i as f64 / (n - 1) as f64;
                let a = std::f64::consts::PI * 2.0 * t;
                // x from 1 down to 0 and back, y above then below.
                (t, Vec2::new(0.5 + 0.5 * a.cos(), 0.1 * a.sin()))
            })
            .collect();
        let axis = axis_of(&samples, (0.5, Vec2::new(0.0, 0.0)));
        let le = axis.leading.expect("two-sided");
        assert!((le - 0.5).abs() < 1e-9, "{le}");
        let [upper, nose, lower] = axis.stretches.unwrap();
        assert_eq!((upper.0, lower.1), (0.0, 1.0));
        assert!(nose.0 < le && le < nose.1 && (upper.1, lower.0) == nose);
        let fours: Vec<f64> = axis.ticks.iter().filter(|t| t.1 == "0.4").map(|t| t.0).collect();
        assert_eq!(fours.len(), 2);
        assert!(fours[0] < le && fours[1] > le);
        assert_eq!(axis.ticks.iter().filter(|t| t.1 == "1").count(), 2, "the ends");
        assert_eq!((axis.side_at(0.2), axis.side_at(le), axis.side_at(0.8)), (", upper side", ", nose", ", lower side"));
        // The names' anchors: each side where it passes x/c 0.5, the nose
        // at the leading edge.
        let anchors = axis.anchors.unwrap();
        assert!((anchors[0] - 0.25).abs() < 1e-4 && anchors[1] == le && (anchors[2] - 0.75).abs() < 1e-4, "{anchors:?}");
        // Listed clockwise, from the trailing edge along the lower side:
        // the stations run along the lower side first, and each name
        // stands over its own side.
        let back: Vec<(f64, Vec2)> = samples.iter().map(|s| s.0).zip(samples.iter().rev().map(|s| s.1)).collect();
        let axis = axis_of(&back, (0.5, Vec2::new(0.0, 0.0)));
        let [upper_back, nose_back, lower_back] = axis.stretches.unwrap();
        assert_eq!((lower_back.0, upper_back.1), (0.0, 1.0));
        assert!((lower_back.1, upper_back.0) == nose_back && nose_back.0 < 0.5 && 0.5 < nose_back.1, "{nose_back:?}");
        assert!((nose_back.1 - nose.1).abs() < 1e-9 && (nose_back.0 - nose.0).abs() < 1e-9, "{nose_back:?} {nose:?}");
        assert_eq!((axis.side_at(0.2), axis.side_at(0.8)), (", lower side", ", upper side"));
        let back_anchors = axis.anchors.unwrap();
        assert!((back_anchors[0] - 0.75).abs() < 1e-4 && back_anchors[1] == 0.5 && (back_anchors[2] - 0.25).abs() < 1e-4, "{back_anchors:?}");
        // Sides that never reach x/c 0.5 (a wedge to x/c 0.45 on a chord
        // to (1, 0)): each name at the middle of its stretch.
        let short: Vec<(f64, Vec2)> = (0..n)
            .map(|i| {
                let t = i as f64 / (n - 1) as f64;
                let d = (2.0 * t - 1.0).abs();
                (t, Vec2::new(0.45 * d, if t < 0.5 { 0.3 * d } else { -0.3 * d }))
            })
            .collect();
        let axis = axis_on(&short, 0.5, Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0));
        let ([upper, _, lower], anchors) = (axis.stretches.unwrap(), axis.anchors.unwrap());
        assert_eq!(anchors, [(upper.0 + upper.1) / 2.0, axis.leading.unwrap(), (lower.0 + lower.1) / 2.0]);
    }

    /// On a cambered section at unit chord, whose point farthest from the
    /// trailing edge lies off (0, 0) (0.014 above it on a NACA 4424), the
    /// nose is at x/c 0 exactly, where the axis puts its "0": the places
    /// are along the true chord, not x.
    #[test]
    fn the_nose_is_at_x_over_c_0_on_a_cambered_section() {
        let data = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("4424", true).unwrap().points(61);
        let Ok(Place::Point(i)) = spline_airfoil_designer::geometry::leading_edge(&data) else { panic!("a nose point") };
        assert!(data[i].norm() > 5e-3, "{:?}", data[i]);
        let mut plot = MainPlot::default();
        plot.set_data(&data);
        let (m, _) = Measured::of(&mut plot, (1, 0, false, false), None, false);
        assert_eq!(m.x[i], 0.0);
        assert_eq!(m.axis.leading, Some(m.station[i]));
        let trailing = ChordFrame::of(&data).along((data[0] + data[data.len() - 1]) / 2.0);
        assert!((trailing - 1.0).abs() < 1e-15, "{trailing}");
    }

    /// A curve that is not a two-sided outline keeps its ticks and drops
    /// the side names.
    #[test]
    fn an_open_curve_has_no_sides() {
        let samples: Vec<(f64, Vec2)> = (0..50).map(|i| (i as f64 / 49.0, Vec2::new(i as f64 / 49.0, 0.0))).collect();
        let axis = axis_of(&samples, (0.0, samples[0].1));
        assert!(axis.leading.is_none() && axis.stretches.is_none());
        assert!(!axis.ticks.is_empty());
    }

    /// The trace shows the comb's quantity: at each tooth its value is the
    /// tooth's, sign included, whichever end the points are listed from
    /// (dκ/ds and d³κ/ds³ take the chain's orientation in both).
    #[test]
    fn the_trace_shows_the_combs_value_either_way_round() {
        use crate::overlays::{comb_parameters, comb_teeth};
        let curve = |points: &[(f64, f64)]| BSpline::uniform(5, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
        // The cambered two-section airfoil of the comb's reversal test.
        let chain = vec![
            curve(&[(1.0, 0.0), (0.7, 0.08), (0.4, 0.14), (0.1, 0.12), (0.0, 0.05), (0.0, 0.0)]),
            curve(&[(0.0, 0.0), (0.0, -0.03), (0.15, -0.05), (0.45, -0.02), (0.75, 0.0), (1.0, 0.0)]),
        ];
        let back: Vec<BSpline> = chain
            .iter()
            .rev()
            .map(|c| BSpline {
                knots: c.knots.iter().rev().map(|t| 1.0 - t).collect(),
                control_points: c.control_points.iter().rev().copied().collect(),
                ..c.clone()
            })
            .collect();
        for curves in [chain, back] {
            for quantity in 0..4 {
                let teeth = comb_teeth(&curves, quantity, 40);
                let m = Measured::shape_of_curves(curves.clone(), &[], None, (0, quantity, false, true), vec![]);
                let stations = m.stations.as_ref().unwrap();
                let mut compared = 0;
                for (k, section) in teeth.sections.iter().enumerate() {
                    for (u, tooth) in comb_parameters(&curves[k], 40).into_iter().zip(section) {
                        // Away from the ends, where a station may name the
                        // neighbouring section.
                        if !(0.05..=0.95).contains(&u) || tooth.value.abs() < 1e-3 * teeth.reference {
                            continue;
                        }
                        let v = m.value_at(stations.station(k, u), quantity).unwrap();
                        assert!(
                            (v - tooth.value).abs() <= 1e-3 * tooth.value.abs().max(teeth.reference),
                            "quantity {quantity}, section {k}, u {u}: trace {v}, comb {}",
                            tooth.value
                        );
                        compared += 1;
                    }
                }
                assert!(compared > 40, "{quantity}: {compared}");
            }
        }
    }

    /// The same airfoil listed from either end shows the same curvature in
    /// the trace, sign included, at the same place of the outline: the
    /// line of each quantity, the curvature points and the data's own
    /// curvature, κ positive where the outline is convex. Listed the other
    /// way the trace runs the other way: the place at station s is at 1 - s.
    #[test]
    fn the_trace_shows_the_same_curvature_either_way_round() {
        use spline_airfoil_designer::bspline_varpro::basis::linspace;
        let curve = |points: &[(f64, f64)]| BSpline::uniform(5, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
        // The cambered two-section airfoil of the comb's reversal test.
        let chain = vec![
            curve(&[(1.0, 0.0), (0.7, 0.08), (0.4, 0.14), (0.1, 0.12), (0.0, 0.05), (0.0, 0.0)]),
            curve(&[(0.0, 0.0), (0.0, -0.03), (0.15, -0.05), (0.45, -0.02), (0.75, 0.0), (1.0, 0.0)]),
        ];
        let back: Vec<BSpline> = chain
            .iter()
            .rev()
            .map(|c| BSpline {
                knots: c.knots.iter().rev().map(|t| 1.0 - t).collect(),
                control_points: c.control_points.iter().rev().copied().collect(),
                ..c.clone()
            })
            .collect();
        // Data on the curves, the junction once.
        let data: Vec<Vec2> =
            chain.iter().enumerate().flat_map(|(k, c)| linspace(0.0, 1.0, 30).into_iter().skip(usize::from(k > 0)).map(|u| c.point(u))).collect();
        let data_back: Vec<Vec2> = data.iter().rev().copied().collect();
        let n = data.len();
        for quantity in 0..4 {
            let key = (0, quantity, true, true);
            let f = Measured::shape_of_curves(chain.clone(), &data, None, key, vec![]);
            let b = Measured::shape_of_curves(back.clone(), &data_back, None, key, vec![]);
            let junction = f.junctions[0];
            assert!((junction - (1.0 - b.junctions[0])).abs() < 1e-9);
            let mut compared = 0;
            for s in linspace(0.01, 0.99, 99).into_iter().filter(|s| (s - junction).abs() > 0.01) {
                let (vf, vb) = (f.value_at(s, quantity).unwrap(), b.value_at(1.0 - s, quantity).unwrap());
                assert!((vf - vb).abs() <= 1e-3 * vf.abs().max(f.reference), "quantity {quantity} at {s}: {vf} against {vb}");
                compared += usize::from(vf.abs() > 1e-3 * f.reference);
            }
            assert!(compared > 80, "{quantity}: {compared}");
            if quantity > 0 {
                assert!(f.extrema.is_empty(), "the curvature points are of κ");
                continue;
            }
            // The curvature points: the same places, the same values.
            assert!(!f.extrema.is_empty() && f.extrema.len() == b.extrema.len(), "{:?} against {:?}", f.extrema, b.extrema);
            let largest = f.extrema.iter().map(|e| e.2.abs()).fold(0.0, f64::max);
            for ((kf, sf, vf), (kb, sb, vb)) in f.extrema.iter().zip(b.extrema.iter().rev()) {
                assert!(*kf == 1 - kb && (sf - (1.0 - sb)).abs() < 1e-6 && (vf - vb).abs() <= 1e-6 * largest, "{sf} {vf} against {sb} {vb}");
            }
            assert_eq!(f.inflections.len(), b.inflections.len());
            for ((kf, sf), (kb, sb)) in f.inflections.iter().zip(b.inflections.iter().rev()) {
                assert!(*kf == 1 - kb && (sf - (1.0 - sb)).abs() < 1e-6, "{sf} against {sb}");
            }
            // The data's own curvature, point by point.
            assert_eq!(f.data_kappa.len(), n - 2);
            for ((i, kf), (j, kb)) in f.data_kappa.iter().zip(b.data_kappa.iter().rev()) {
                assert!(*i == n - 1 - j && (kf - kb).abs() <= 1e-12 * kf.abs(), "{i}: {kf} against {kb}");
            }
            // Convex at the nose: positive, both ways round.
            let nose = f.value_at(junction - 0.02, 0).unwrap();
            assert!(nose > 0.0 && b.value_at(1.0 - junction + 0.02, 0).unwrap() > 0.0, "{nose}");
            let data_nose = f.data_kappa.iter().find(|(i, _)| *i == 29).map(|(_, k)| *k).unwrap();
            assert!(data_nose > 0.0, "{data_nose}");
        }
    }

    #[test]
    fn a_view_stays_on_the_outline() {
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-12 && (a.1 - b.1).abs() < 1e-12;
        assert!(near(clamp_view((-0.2, 0.3)), (0.0, 0.5)));
        assert!(near(clamp_view((0.9, 1.4)), (0.5, 1.0)));
        let (lo, hi) = clamp_view((0.5, 0.5));
        assert!((hi - lo - LEAST_SPAN).abs() < 1e-12);
    }
}
