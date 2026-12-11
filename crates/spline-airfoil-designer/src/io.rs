//! Airfoil coordinate files and spline files.
//!
//! Airfoil files come in Selig order (a name line, then the points from the
//! upper trailing edge over the leading edge to the lower trailing edge) or
//! Lednicer order (point counts, then both surfaces from the leading edge),
//! with many number formats. The reader removes the mistakes files often
//! hold ([`clean_outline`]; the user picks which corrections to take) and
//! points far off the rest ([`filter_coordinate_outliers`]), and keeps the
//! coordinates as the file has them: in its own units, where it puts them.
//! A [`LoadFrame`] can ask for more: turned about the leading edge so the
//! chord is level (Align), and moved and scaled to a unit chord from (0, 0)
//! to (1, 0) (Normalize). The leading edge is the point farthest from the
//! trailing-edge midpoint (the midpoint of the first and last point), as
//! everywhere else ([`Chord`]); a [`Placement`] maps every point of the file
//! to where it loads.

use std::collections::BTreeMap;
use std::path::Path;

use bspline_varpro::numfmt::{fixed, shortest};
use bspline_varpro::open_uniform_knots;

use crate::geometry::Chord;
use crate::{bail, Error, Result, Vec2};

/// The text of a data file: UTF-8 (with or without byte order mark),
/// UTF-16 (with a byte order mark, or told by its zero bytes), or else
/// Windows-1252, so no character of a name is lost.
pub fn read_text(path: &Path) -> Result<String> {
    let data = std::fs::read(path).map_err(|e| Error::new(e.to_string()))?;
    Ok(decode(&data))
}

/// Decodes file bytes by the rules of [`read_text`].
pub fn decode(data: &[u8]) -> String {
    use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252};
    if data.starts_with(&[0xFF, 0xFE]) {
        return UTF_16LE.decode_with_bom_removal(&data[2..]).0.into_owned();
    }
    if data.starts_with(&[0xFE, 0xFF]) {
        return UTF_16BE.decode_with_bom_removal(&data[2..]).0.into_owned();
    }
    let head = &data[..data.len().min(200)];
    if head.contains(&0) {
        let even = head.iter().step_by(2).filter(|&&b| b == 0).count();
        let odd = head.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
        let encoding = if even > odd { UTF_16BE } else { UTF_16LE };
        return encoding.decode_without_bom_handling(data).0.into_owned();
    }
    let body = data.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(data);
    match std::str::from_utf8(body) {
        Ok(text) => text.to_string(),
        Err(_) => WINDOWS_1252.decode_without_bom_handling(data).0.into_owned(),
    }
}

/// Lines as Python's `str.splitlines` splits them.
pub fn split_lines(text: &str) -> Vec<&str> {
    let breaks = |c: char| matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}');
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if breaks(c) {
            lines.push(&text[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' && chars.peek().is_some_and(|&(_, n)| n == '\n') {
                chars.next();
                end += 1;
            }
            start = end;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// A number as written: digits with `_` only between digits are accepted
/// (Python's float syntax); only finite values count.
fn parse_number(text: &str) -> Option<f64> {
    if !text.contains('_') {
        return text.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    }
    let bytes = text.as_bytes();
    let underscores_ok = bytes
        .iter()
        .enumerate()
        .all(|(i, &b)| b != b'_' || (i > 0 && i + 1 < bytes.len() && bytes[i - 1].is_ascii_digit() && bytes[i + 1].is_ascii_digit()));
    if !underscores_ok {
        return None;
    }
    let cleaned: String = text.chars().filter(|&c| c != '_').collect();
    cleaned.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The fields of a coordinate line as number texts.
///
/// Fields are separated by whitespace, commas or semicolons, or by nothing
/// before a sign (fixed-width columns, `0.95000-0.01200`). A line without a
/// dot whose fields hold commas uses the decimal comma (`0,5 0,01`).
/// Fortran `D` exponents become `e`; parentheses and quotes are dropped.
pub fn number_fields(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.replace(';', " ").chars().collect();
    let numeric = |c: char| c.is_ascii_digit() || c == '.';
    let mut glued = String::with_capacity(chars.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        if (c == '+' || c == '-') && i > 0 && numeric(chars[i - 1]) && chars.get(i + 1).is_some_and(|&n| numeric(n)) {
            glued.push(' ');
        }
        glued.push(c);
    }
    let line = if glued.contains(',') {
        if glued.split_whitespace().count() >= 2 && !glued.contains('.') {
            glued.replace(',', ".")
        } else {
            glued.replace(',', " ")
        }
    } else {
        glued
    };
    line.split_whitespace().map(|field| fortran_exponent(field.trim_matches(['(', ')', '"', '\'']))).collect()
}

/// `1.0D-03` -> `1.0e-03`.
fn fortran_exponent(field: &str) -> String {
    let chars: Vec<char> = field.chars().collect();
    let mut out = String::with_capacity(field.len());
    for (i, &c) in chars.iter().enumerate() {
        let after_number = i > 0 && (chars[i - 1].is_ascii_digit() || chars[i - 1] == '.');
        let rest = &chars[i + 1..];
        let digit_follows = match rest.first() {
            Some('+' | '-') => rest.get(1).is_some_and(|d| d.is_ascii_digit()),
            Some(d) => d.is_ascii_digit(),
            None => false,
        };
        out.push(if (c == 'd' || c == 'D') && after_number && digit_follows { 'e' } else { c });
    }
    out
}

/// Decimal places of a number as written: `0.0123` has 4, `1.2346e-03`
/// has 7 and `1.23e+01` has 1.
pub fn get_precision(text: &str) -> i32 {
    let lower = text.to_lowercase().replace('d', "e");
    let (mantissa, exponent) = lower.split_once('e').unwrap_or((&lower, ""));
    let decimals = mantissa.split_once('.').map_or(0, |(_, frac)| frac.chars().count() as i32);
    if exponent.is_empty() {
        return decimals;
    }
    exponent.trim().parse::<i32>().map_or(decimals, |e| decimals - e)
}

/// Decimal places of a file's coordinates: the most any number uses,
/// without trailing zeros. A zero at a decimal place that another number
/// fills is a digit of the data; one at a place no number fills is padding.
/// Numbers in e-notation are written to a number of significant digits, so
/// their grid is the coarser the larger they are: the file has at most the
/// fewest decimals any of them writes.
#[cfg(test)]
fn file_precision(texts: &[&str]) -> i32 {
    precision_of(texts.iter().map(|t| Written::of(t)))
}

/// [`file_precision`] of the numbers written as `written` says.
fn precision_of(written: impl Iterator<Item = Written>) -> i32 {
    let (mut used, mut sci) = (None::<i32>, None::<i32>);
    for w in written {
        used = Some(used.map_or(w.used, |u| u.max(w.used)));
        if let Some(p) = w.scientific {
            sci = Some(sci.map_or(p, |s| s.min(p)));
        }
    }
    used.into_iter().chain(sci).min().map_or(0, |p| p.max(0))
}

/// How a number is written, as far as its decimals go. Worked out once,
/// as the number is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Written {
    /// The decimal places it uses: those written, less its trailing zeros,
    /// which a writer pads with (`0.99956000` uses 5, `1.0000` none,
    /// `1.2300e-01` 3).
    used: i32,
    /// In e-notation, the decimal places written ([`get_precision`]).
    scientific: Option<i32>,
}

impl Written {
    fn of(text: &str) -> Self {
        // As `get_precision` reads it, without copies of the text.
        let exponent_at = text.bytes().position(|b| matches!(b, b'e' | b'E' | b'd' | b'D'));
        let (mantissa, exponent) = match exponent_at {
            Some(at) => (&text[..at], &text[at + 1..]),
            None => (text, ""),
        };
        let fraction = mantissa.split_once('.').map(|(_, f)| f);
        let written = fraction.map_or(0, |f| f.chars().count() as i32);
        let used = fraction.map_or(0, |f| f.trim_end_matches('0').chars().count() as i32);
        let power = exponent.trim().parse::<i32>().ok();
        Written {
            used: used - power.unwrap_or(0),
            scientific: exponent_at.map(|_| if exponent.is_empty() { written } else { power.map_or(written, |e| written - e) }),
        }
    }
}

/// Points without the outliers far from the median point (unless that would
/// drop more than a fifth of them).
pub fn filter_coordinate_outliers(coords: Vec<Vec2>) -> Vec<Vec2> {
    if coords.len() < 4 {
        return coords;
    }
    let mut sorted = coords.clone();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let median = sorted[sorted.len() / 2];
    let distances: Vec<f64> = coords.iter().map(|p| (p - median).norm()).collect();
    let mut sd = distances.clone();
    sd.sort_by(f64::total_cmp);
    let (q1, q3) = (sd[sd.len() / 4], sd[3 * sd.len() / 4]);
    let threshold = q3 + 5.0 * (q3 - q1);
    let kept: Vec<Vec2> = coords.iter().zip(&distances).filter(|(_, &d)| d <= threshold).map(|(p, _)| *p).collect();
    if (kept.len() as f64) < coords.len() as f64 * 0.8 {
        coords
    } else {
        kept
    }
}

/// A mistake [`clean_outline`] found in a point list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mistake {
    /// The point before written again, `times` more times.
    Repeated { times: usize },
    /// The whole outline written again from here: `points` more points.
    RepeatedOutline { points: usize },
    /// A stray point after the outline came back to the trailing edge.
    AfterTrailingEdge,
    /// A single point far off the line through its neighbours, which the
    /// outline turns out to and back from: mistyped.
    Spike,
}

/// A mistake and where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub mistake: Mistake,
    /// Index of its (first) point in the list given to [`clean_outline`].
    pub index: usize,
    /// That point as read.
    pub point: Vec2,
    /// Its line in the text, from 1, when read by [`parse_airfoil_text`].
    pub line: Option<usize>,
    /// Indices of the points it removes, in the list given to [`clean_outline`].
    pub removes: Vec<usize>,
}

impl Finding {
    /// Points the mistake removed.
    pub fn removed(&self) -> usize {
        self.removes.len()
    }

    /// The mistake in words, for a report.
    pub fn description(&self) -> String {
        match self.mistake {
            Mistake::Repeated { times: 1 } => "Written twice in a row".into(),
            Mistake::Repeated { times } => format!("Written {} times in a row", times + 1),
            Mistake::RepeatedOutline { points } => format!("The whole outline again, {points} more points"),
            Mistake::AfterTrailingEdge => "A stray point after the closing trailing edge".into(),
            Mistake::Spike => "Sticks out of the outline: mistyped".into(),
        }
    }
}

/// What [`clean_outline`] removed from a point list, in the list's order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cleanup {
    pub findings: Vec<Finding>,
}

impl Cleanup {
    /// Whether anything was removed.
    pub fn any(&self) -> bool {
        !self.findings.is_empty()
    }

    /// Points removed in all.
    pub fn removed(&self) -> usize {
        self.findings.iter().map(Finding::removed).sum()
    }

    /// Points removed by the mistakes `kind` picks.
    pub fn removed_by(&self, kind: impl Fn(&Mistake) -> bool) -> usize {
        self.findings.iter().filter(|f| kind(&f.mistake)).map(Finding::removed).sum()
    }
}

/// At most this many points after the last trailing-edge point are taken
/// for strays (after repeated points are merged); more are an outline part.
const MAX_STRAY_TAIL: usize = 2;

/// A spike stands off the line through its neighbours by more than this
/// fraction of the outline's size.
const SPIKE_OFFSET: f64 = 1e-3;

/// Points without the mistakes airfoil files often hold, each of which makes
/// a fitted curve loop: a point written twice in a row (the fit has to stop
/// and turn back to pass it twice), the outline written twice, stray points
/// after the closing trailing-edge point (`0 0` lines, padding rows), and a
/// single mistyped point that sticks out of the outline, to either side.
pub fn clean_outline(coords: Vec<Vec2>) -> (Vec<Vec2>, Cleanup) {
    let mut report = Cleanup::default();
    if coords.len() < 4 {
        return (coords, report);
    }
    let (lo, hi) = coords.iter().fold((Vec2::repeat(f64::INFINITY), Vec2::repeat(f64::NEG_INFINITY)), |(l, h), p| (l.inf(p), h.sup(p)));
    let size = (hi - lo).max();
    if !(size > 0.0) {
        return (coords, report);
    }
    let same = |a: usize, b: usize| (coords[a] - coords[b]).norm() <= 1e-9 * size;
    let found = |report: &mut Cleanup, mistake: Mistake, removes: Vec<usize>| {
        let index = removes[0];
        report.findings.push(Finding { mistake, index, point: coords[index], line: None, removes });
    };
    // The points kept, as indices into `coords`; repeats merge into the first.
    let dedup = |keep: &mut Vec<usize>, report: &mut Cleanup| {
        let mut kept: Vec<usize> = Vec::with_capacity(keep.len());
        let mut run: Vec<usize> = Vec::new();
        for &i in keep.iter() {
            if kept.last().is_some_and(|&last| same(last, i)) {
                run.push(i);
                continue;
            }
            if !run.is_empty() {
                found(report, Mistake::Repeated { times: run.len() }, std::mem::take(&mut run));
            }
            kept.push(i);
        }
        if !run.is_empty() {
            found(report, Mistake::Repeated { times: run.len() }, run);
        }
        *keep = kept;
    };
    let mut keep: Vec<usize> = (0..coords.len()).collect();
    dedup(&mut keep, &mut report);

    // The outline twice: the points from the first return to the start on repeat the start.
    let n = keep.len();
    if let Some(p) = (2..n.saturating_sub(2)).find(|&p| same(keep[p], keep[0]) && (0..n - p).all(|i| same(keep[i + p], keep[i]))) {
        // Where the copies share the point they meet at (a closed outline,
        // its seam merged above) the first one ends with it. An outline
        // whose ends differ is whole before it: the point there is the
        // second copy's first, and would close the open trailing edge.
        let first = if n == 2 * p { p } else { p + 1 };
        found(&mut report, Mistake::RepeatedOutline { points: n - first }, keep[first..].to_vec());
        keep.truncate(first);
    }

    // Strays after the trailing edge: the last surface ends at its largest x,
    // or comes back from there towards the first point (closing a blunt
    // edge); a stray `0 0` is no leading edge, so the last points are not
    // searched for it.
    let pts: Vec<Vec2> = keep.iter().map(|&i| coords[i]).collect();
    let n = pts.len();
    let le = (0..n.saturating_sub(MAX_STRAY_TAIL).max(1)).fold(0, |b, i| if pts[i].x < pts[b].x { i } else { b });
    let te = (le..n).fold(le, |b, i| if pts[i].x >= pts[b].x { i } else { b });
    let tail = n - 1 - te;
    let te_gap = (pts[te] - pts[0]).norm();
    if n > MAX_STRAY_TAIL + 2 && tail > 0 && tail <= MAX_STRAY_TAIL && te > le && pts[te + 1..].iter().all(|p| (p - pts[0]).norm() > te_gap) {
        for &i in &keep[te + 1..] {
            found(&mut report, Mistake::AfterTrailingEdge, vec![i]);
        }
        keep.truncate(te + 1);
    }

    // Spikes: a mistyped point is one the outline leaves the line for and
    // comes back from, to whichever side. The outline turns out to it at
    // the point before, sharply round it, and back into line at the point
    // after: the turn at it goes against the turns at both points beside
    // it. Or it leaves and comes back to the same place. A corner of the
    // shape (a sharp nose, the corner of a blunt trailing edge) turns the
    // outline one way only; the side the outline turns to all round (the
    // sign of its area) does not tell them apart, since a mistyped point
    // can stick out as well as in.
    let pts: Vec<Vec2> = keep.iter().map(|&i| coords[i]).collect();
    // The turn between two steps of the outline, signed; none where one of
    // them has no length (the points beside a point written between two
    // copies of another).
    let turn = |u: Vec2, v: Vec2| if u.norm() > 0.0 && v.norm() > 0.0 { (u.x * v.y - u.y * v.x).atan2(u.dot(&v)) } else { 0.0 };
    let sharp = std::f64::consts::FRAC_PI_3;
    let is_spike = |i: usize| {
        let (before, a, p, b, after) = (pts[i - 2], pts[i - 1], pts[i], pts[i + 1], pts[i + 2]);
        let (ab, ap, pb) = (b - a, p - a, b - p);
        let base = ab.norm();
        let offset = if base > 0.0 { (ab.x * ap.y - ab.y * ap.x).abs() / base } else { ap.norm() };
        if offset <= SPIKE_OFFSET * size {
            return false;
        }
        let out_and_back = ap.norm().min(pb.norm()) > 10.0 * base;
        let at = turn(ap, pb);
        let turns_back = at.abs() > sharp && turn(a - before, ap) * at < 0.0 && turn(pb, after - b) * at < 0.0;
        out_and_back || turns_back
    };
    // A mistyped point is one the outline does without: taken out, the
    // outline runs on smoothly through the points beside it. A point of
    // the shape is one it does not do without: taken out, the points
    // beside it are left as corners (the sharp nose of a thin wedge, whose
    // sides would be joined by a blunt front, or a sharp nose whose sides
    // bend in a little just behind it, so the points beside it turn
    // slightly the other way).
    let smooth_without = |i: usize| {
        let (before, a, b, after) = (pts[i - 2], pts[i - 1], pts[i + 1], pts[i + 2]);
        turn(a - before, b - a).abs() < sharp && turn(b - a, after - b).abs() < sharp
    };
    // The points next to the ends shape a blunt trailing edge and are kept.
    let spikes: Vec<usize> = (2..pts.len().saturating_sub(2)).filter(|&i| is_spike(i) && smooth_without(i)).collect();
    // Only lone ones: two spikes side by side are a feature of the shape.
    let lone: Vec<usize> = spikes.iter().copied().filter(|i| !spikes.contains(&(i + 1)) && !spikes.contains(&(i.wrapping_sub(1)))).collect();
    if !lone.is_empty() {
        for &k in &lone {
            found(&mut report, Mistake::Spike, vec![keep[k]]);
        }
        keep = keep.iter().enumerate().filter(|(k, _)| !lone.contains(k)).map(|(_, &i)| i).collect();
        dedup(&mut keep, &mut report);
    }
    report.findings.sort_by_key(|f| f.index);
    (keep.iter().map(|&i| coords[i]).collect(), report)
}

/// Where an airfoil that is read is put. Both false (the default): where
/// the file has it, in its units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoadFrame {
    /// Moved and scaled to a unit chord: the leading edge (the point
    /// farthest from the trailing-edge midpoint) exactly to (0, 0), the
    /// chord exactly 1 long, whatever the data (to the rounding of f64).
    /// Data most of whose values exceed 2 are taken to be in percent of the
    /// chord and divided by 100 first.
    pub normalize: bool,
    /// Turned about the leading edge until the trailing-edge midpoint is
    /// exactly level with it, in the file's units. With Normalize too, the
    /// chord then runs exactly from (0, 0) to (1, 0).
    pub align: bool,
}

/// Where the points of an outline go when it loads in a [`LoadFrame`]: a
/// map of the plane that divides, turns about the leading edge, and moves
/// and scales, the same for every point. Computed from the points that are
/// kept, it maps every point of the file, so that what loads can be shown
/// beside the points it was read from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Lengths are divided by this first: 100 for data in percent of the
    /// chord (Normalize), else 1.
    pub divisor: f64,
    /// The leading edge, after that division: the point the outline is
    /// turned about, and (normalized) moved to (0, 0).
    pub leading: Vec2,
    /// The direction of the chord before the turn, which the turn brings
    /// onto x (Align): a unit vector, (1, 0) where the outline is not
    /// turned.
    pub direction: Vec2,
    /// The chord lengths are divided by last, with the leading edge moved
    /// to (0, 0) (Normalize); `None` where the outline is not moved.
    pub chord: Option<f64>,
}

impl Placement {
    /// Every point where it is.
    pub const IDENTITY: Placement = Placement { divisor: 1.0, leading: Vec2::new(0.0, 0.0), direction: Vec2::new(1.0, 0.0), chord: None };

    /// Where `points` (an outline in Selig order) go in `frame`. A frame
    /// without either step, or points too few or too degenerate to have a
    /// chord, leave every point where it is (Normalize still divides data
    /// in percent by 100).
    pub fn of(points: &[Vec2], frame: LoadFrame) -> Placement {
        let mut placement = Placement::IDENTITY;
        if points.len() < 3 || !(frame.normalize || frame.align) {
            return placement;
        }
        if frame.normalize && points.iter().filter(|p| p.x.abs() > 2.0 || p.y.abs() > 2.0).count() as f64 > points.len() as f64 / 2.0 {
            placement.divisor = 100.0;
        }
        let divided: Vec<Vec2> = points.iter().map(|&p| placement.divided(p)).collect();
        let Some(chord) = Chord::of(&divided) else { return placement };
        placement.leading = chord.leading;
        if frame.align {
            placement.direction = chord.direction();
        }
        if frame.normalize {
            placement.chord = Some(chord.length());
        }
        placement
    }

    /// Where `point` goes.
    pub fn apply(&self, point: Vec2) -> Vec2 {
        self.placed(self.divided(point))
    }

    /// The factor every length is multiplied by.
    pub fn scale(&self) -> f64 {
        let divided = 1.0 / self.divisor;
        self.chord.map_or(divided, |c| divided / c)
    }

    /// Whether every point stays where it is.
    pub fn is_identity(&self) -> bool {
        self.divisor == 1.0 && self.direction == Vec2::new(1.0, 0.0) && self.chord.is_none()
    }

    fn divided(&self, point: Vec2) -> Vec2 {
        if self.divisor == 1.0 {
            point
        } else {
            point / self.divisor
        }
    }

    /// A point after the division, turned and moved and scaled.
    fn placed(&self, point: Vec2) -> Vec2 {
        let turned = self.direction != Vec2::new(1.0, 0.0);
        if !turned && self.chord.is_none() {
            return point;
        }
        let d = point - self.leading;
        let e = self.direction;
        let d = if turned { Vec2::new(d.x * e.x + d.y * e.y, e.x * d.y - e.y * d.x) } else { d };
        match self.chord {
            Some(c) => d / c,
            None => self.leading + d,
        }
    }
}

/// Decimal places of data written with `precision` decimals once its
/// lengths are multiplied by `scale`, rounded down unless within a few
/// percent of a whole number.
pub fn scaled_precision(precision: i32, scale: f64) -> i32 {
    if !scale.is_finite() || scale <= 0.0 {
        return precision;
    }
    let value = precision as f64 - scale.log10();
    let nearest = value.round_ties_even();
    let result = if (value - nearest).abs() < 0.05 { nearest } else { value.floor() };
    (result as i32).max(0)
}

/// A coordinate line read as numbers, with how they are written.
struct Row {
    point: Vec2,
    written: [Written; 2],
    /// Line in the text, from 1.
    line: usize,
}

/// Whether a pair is a Lednicer header: two whole point counts.
fn is_point_counts(p: Vec2) -> bool {
    p.x >= 2.0 && p.y >= 2.0 && p.x == p.x.trunc() && p.y == p.y.trunc()
}

/// Point counts that roughly match the rows after them, which start at the
/// leading edge (a Selig file starts at the trailing edge).
fn is_lednicer(rows: &[Row]) -> bool {
    if rows.len() <= 4 || !is_point_counts(rows[0].point) {
        return false;
    }
    let n = rows.len() - 1;
    if (rows[0].point.x + rows[0].point.y - n as f64).abs() > (n / 10).max(2) as f64 {
        return false;
    }
    let xs: Vec<f64> = rows[1..].iter().map(|r| r.point.x).collect();
    let (lo, hi) = xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &x| (l.min(x), h.max(x)));
    xs[0] - lo < hi - xs[0]
}

/// A first row far outside the box of the others: a name that reads as
/// numbers (`0012 64`), not a point.
fn is_stray_first_row(rows: &[Row]) -> bool {
    if rows.len() <= 4 {
        return false;
    }
    let rest: Vec<Vec2> = rows[1..].iter().map(|r| r.point).collect();
    let lo = rest.iter().fold(Vec2::repeat(f64::INFINITY), |m, p| m.inf(p));
    let hi = rest.iter().fold(Vec2::repeat(f64::NEG_INFINITY), |m, p| m.sup(p));
    let margin = 0.5 * (hi.x - lo.x).max(hi.y - lo.y);
    let p = rows[0].point;
    !(lo.x - margin <= p.x && p.x <= hi.x + margin && lo.y - margin <= p.y && p.y <= hi.y + margin)
}

/// Lednicer surfaces (upper then lower, both from the leading edge) in
/// Selig order; the leading-edge point once.
fn lednicer_to_selig(coords: &[Vec2], n_upper: usize, n_lower: usize) -> Vec<usize> {
    let mut n_upper = n_upper;
    if n_upper + n_lower != coords.len() {
        let steps: Vec<f64> = coords.windows(2).map(|w| w[1].x - w[0].x).collect();
        n_upper = (0..steps.len()).fold(0, |b, i| if steps[i] < steps[b] { i } else { b }) + 1;
    }
    let n_upper = n_upper.min(coords.len());
    let mut lower_start = n_upper;
    if n_upper > 0 && n_upper < coords.len() && coords[n_upper] == coords[0] {
        lower_start += 1;
    }
    (0..n_upper).rev().chain(lower_start..coords.len()).collect()
}

/// A name line of an airfoil or spline file: one that starts with `#`
/// (after any backslashes) gets one backslash more, so it is no comment.
pub fn name_line(name: &str) -> String {
    let name = name.trim();
    if name.trim_start_matches('\\').starts_with('#') {
        format!("\\{name}")
    } else {
        name.to_string()
    }
}

/// The name a header line holds: undoes [`name_line`].
pub fn name_of_line(line: &str) -> String {
    let escaped = line.starts_with('\\') && line.trim_start_matches('\\').starts_with('#');
    if escaped {
        line[1..].to_string()
    } else {
        line.to_string()
    }
}

/// An airfoil read from text.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedAirfoil {
    /// The name the text holds, or the file name.
    pub name: Option<String>,
    /// The coordinates in Selig order without the file's mistakes (every
    /// correction) and outliers, where the file has them (the default
    /// [`LoadFrame`]).
    pub coords: Vec<Vec2>,
    /// Decimal places of `coords`: those the values kept use.
    pub precision: i32,
    /// Mistakes in the file that were removed, with their lines.
    pub cleanup: Cleanup,
    /// The points as the file has them (in Selig order, every point read);
    /// the findings' indices point into it.
    pub read_points: Vec<Vec2>,
    /// How the x and y of each of `read_points` are written.
    read_written: Vec<[Written; 2]>,
    /// Decimal places the file's values use.
    read_precision: i32,
}

impl ParsedAirfoil {
    /// The coordinates and their decimal places with only the corrections
    /// `accept` picks (one entry per finding; all true gives `coords`, all
    /// false the points as read), without outliers, placed in `frame`
    /// ([`Self::placement`]). The decimals are those of the points kept (a
    /// mistyped point that is removed is no digit of the data), scaled with
    /// them where they are normalized; turning leaves them as they are.
    pub fn with_corrections(&self, accept: &[bool], frame: LoadFrame) -> (Vec<Vec2>, i32) {
        let (points, _, decimals) = self.placed(accept, frame);
        (points, decimals)
    }

    /// [`Self::with_corrections`] with the placement that places them, in
    /// one go: the points that load, where they go, their decimals.
    pub fn placed(&self, accept: &[bool], frame: LoadFrame) -> (Vec<Vec2>, Placement, i32) {
        let removed = self.removed(accept);
        let points = self.kept_points(&removed);
        let placement = Placement::of(&points, frame);
        let decimals = scaled_precision(self.kept_precision(&removed), placement.scale());
        (points.iter().map(|&p| placement.apply(p)).collect(), placement, decimals)
    }

    /// Every correction taken, in `frame`.
    pub fn corrected(&self, frame: LoadFrame) -> (Vec<Vec2>, i32) {
        self.with_corrections(&vec![true; self.cleanup.findings.len()], frame)
    }

    /// The points as read, without outliers, in `frame`.
    pub fn as_read(&self, frame: LoadFrame) -> (Vec<Vec2>, i32) {
        self.with_corrections(&[], frame)
    }

    /// Where the points go with the corrections `accept` picks in `frame`:
    /// computed from the points [`Self::with_corrections`] keeps, it maps
    /// every one of `read_points`, those removed too, to where it loads.
    pub fn placement(&self, accept: &[bool], frame: LoadFrame) -> Placement {
        Placement::of(&self.kept_points(&self.removed(accept)), frame)
    }

    /// The decimal places the file's values use (of all `read_points`).
    pub fn read_precision(&self) -> i32 {
        self.read_precision
    }

    /// The points the corrections `accept` picks remove.
    fn removed(&self, accept: &[bool]) -> std::collections::HashSet<usize> {
        self.cleanup.findings.iter().zip(accept).filter(|(_, &a)| a).flat_map(|(f, _)| f.removes.iter().copied()).collect()
    }

    /// The points kept where `removed` are removed, without outliers.
    fn kept_points(&self, removed: &std::collections::HashSet<usize>) -> Vec<Vec2> {
        let points = (0..self.read_points.len()).filter(|i| !removed.contains(i)).map(|i| self.read_points[i]).collect();
        filter_coordinate_outliers(points)
    }

    /// The decimals of the values kept where `removed` are removed, as
    /// written.
    fn kept_precision(&self, removed: &std::collections::HashSet<usize>) -> i32 {
        precision_of((0..self.read_written.len()).filter(|i| !removed.contains(i)).flat_map(|i| self.read_written[i]))
    }
}

/// Reads an airfoil file; `None` when it holds no coordinates.
pub fn parse_airfoil_file(path: &Path) -> Result<Option<ParsedAirfoil>> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned());
    Ok(parse_airfoil_text(&read_text(path)?, stem.as_deref()))
}

/// The point a coordinate line gives, its first two fields
/// ([`number_fields`]) where both are numbers, with how they are written.
/// A line of plain numbers between spaces, as most files are, is split
/// where it stands, without copying it.
fn coordinate_pair(content: &str) -> Option<(Vec2, [Written; 2])> {
    let pair = |x: &str, y: &str| Some((Vec2::new(parse_number(x)?, parse_number(y)?), [Written::of(x), Written::of(y)]));
    if is_plain(content) {
        let mut fields = content.split_whitespace();
        return pair(fields.next()?, fields.next()?);
    }
    let fields = number_fields(content);
    pair(fields.first()?, fields.get(1)?)
}

/// Whether [`number_fields`] would only split `line` at its spaces: it
/// holds digits, points, signs, `e` and spaces only, and no sign between
/// two numbers without a space (`0.95000-0.01200`).
fn is_plain(line: &str) -> bool {
    let bytes = line.as_bytes();
    let numeric = |b: u8| b.is_ascii_digit() || b == b'.';
    bytes.iter().enumerate().all(|(i, &b)| match b {
        b'0'..=b'9' | b'.' | b'e' | b'E' | b' ' | b'\t' => true,
        b'+' | b'-' => !(i > 0 && numeric(bytes[i - 1]) && bytes.get(i + 1).is_some_and(|&n| numeric(n))),
        _ => false,
    })
}

/// Reads airfoil coordinates from text (for example copied from a web
/// page); `file_name` is the name when the text has none.
pub fn parse_airfoil_text(text: &str, file_name: Option<&str>) -> Option<ParsedAirfoil> {
    let lines: Vec<(&str, &str, usize)> = split_lines(text.trim_start_matches('\u{feff}'))
        .into_iter()
        .enumerate()
        .filter_map(|(number, line)| {
            // The whole line is kept for a name, which may hold a # ("NACA 0012 #2").
            let content = line.split('#').next().unwrap().trim();
            (!content.is_empty()).then(|| (content, line.trim(), number + 1))
        })
        .collect();
    let first_line = lines.first()?.1;
    let mut name = file_name.map(str::to_string);
    let mut rows: Vec<Row> = Vec::new();
    let mut first_is_row = false;
    for (i, (content, _, line)) in lines.iter().enumerate() {
        match coordinate_pair(content) {
            Some((point, written)) => {
                rows.push(Row { point, written, line: *line });
                first_is_row |= i == 0;
            }
            None if i == 0 => name = Some(name_of_line(first_line)),
            None => {}
        }
    }
    if first_is_row && !is_lednicer(&rows) && (is_lednicer(&rows[1..]) || is_stray_first_row(&rows)) {
        name = Some(first_line.to_string());
        rows.remove(0);
    }
    let order: Vec<usize> = if is_lednicer(&rows) {
        let header = rows.remove(0).point;
        let points: Vec<Vec2> = rows.iter().map(|r| r.point).collect();
        lednicer_to_selig(&points, header.x as usize, header.y as usize)
    } else {
        (0..rows.len()).collect()
    };
    if order.is_empty() {
        return None;
    }
    let coords: Vec<Vec2> = order.iter().map(|&i| rows[i].point).collect();
    let read_written: Vec<[Written; 2]> = order.iter().map(|&i| rows[i].written).collect();
    let read_precision = precision_of(read_written.iter().flatten().copied());
    let (_, mut cleanup) = clean_outline(coords.clone());
    for f in &mut cleanup.findings {
        f.line = Some(rows[order[f.index]].line);
    }
    let mut parsed = ParsedAirfoil { name, coords: vec![], precision: 0, cleanup, read_points: coords, read_written, read_precision };
    // Every correction: the points the cleanup keeps, with their decimals,
    // where the file has them.
    (parsed.coords, parsed.precision) = parsed.corrected(LoadFrame::default());
    Some(parsed)
}

/// Number of decimals written: 8 by default, at most 16.
fn decimals(precision: Option<i32>) -> usize {
    precision.unwrap_or(8).clamp(0, 16) as usize
}

fn point_line(p: Vec2, d: usize) -> String {
    format!("{} {}\n", fixed(p.x, d), fixed(p.y, d))
}

fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| Error::new(e.to_string()))?;
    }
    std::fs::write(path, text).map_err(|e| Error::new(e.to_string()))
}

/// Writes coordinates in Selig format with an optional name line.
pub fn export_airfoil_data(path: &Path, coords: &[Vec2], name: Option<&str>, precision: Option<i32>) -> Result<()> {
    write_file(path, &airfoil_data_text(coords, name, precision)?)
}

/// The text [`export_airfoil_data`] writes.
pub fn airfoil_data_text(coords: &[Vec2], name: Option<&str>, precision: Option<i32>) -> Result<String> {
    if coords.is_empty() {
        bail!("No coordinates to export.");
    }
    let d = decimals(precision);
    let mut text = String::new();
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        text += &name_line(name);
        text.push('\n');
    }
    for &p in coords {
        text += &point_line(p, d);
    }
    Ok(text)
}

/// First line of the comment header of a spline file.
pub const SPLINE_FORMAT_TAG: &str = "spline-fitter B-spline v2";

/// A spline file: degree, control points and knots of every section.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SplineFile {
    pub name: String,
    pub degree: Option<usize>,
    pub control_points: Vec<Vec<Vec2>>,
    /// One knot vector per section (open uniform when absent).
    pub knots: Option<Vec<Vec<f64>>>,
    /// Junction continuity labels (`G2`, `C1`, ...).
    pub continuity: Option<Vec<String>>,
}

/// Writes the control points of all sections (each junction point once)
/// with the degree, counts, knots and continuity in `#` comment lines, so
/// the file still reads as a plain point list.
pub fn export_spline_data(path: &Path, spline: &SplineFile, precision: Option<i32>) -> Result<()> {
    write_file(path, &spline_data_text(spline, precision)?)
}

/// The text [`export_spline_data`] writes.
pub fn spline_data_text(spline: &SplineFile, precision: Option<i32>) -> Result<String> {
    let sections = &spline.control_points;
    if sections.iter().all(Vec::is_empty) {
        bail!("No control points to export.");
    }
    let Some(degree) = spline.degree else { bail!("The spline has no degree.") };
    let knots = match &spline.knots {
        Some(k) => k.clone(),
        None => sections.iter().map(|c| open_uniform_knots(degree, c.len())).collect::<Result<_>>()?,
    };
    if knots.len() != sections.len() {
        bail!("Need one knot vector per section.");
    }
    if knots.iter().zip(sections).any(|(k, c)| k.len() != c.len() + degree + 1) {
        bail!("Knot vector length must be control points + degree + 1.");
    }
    let d = decimals(precision);
    let mut text = String::new();
    if !spline.name.is_empty() {
        text += &format!("{}\n", name_line(&spline.name));
    }
    text += &format!("# {SPLINE_FORMAT_TAG}\n# degree {degree}\n# sections {}\n", sections.len());
    if let Some(labels) = spline.continuity.as_ref().filter(|c| !c.is_empty()) {
        text += &format!("# continuity {}\n", labels.join(" "));
    }
    for (i, (control, k)) in sections.iter().zip(&knots).enumerate() {
        let values: Vec<String> = k.iter().map(|&v| shortest(v)).collect();
        text += &format!("# section {} control_points {}\n# knots {} {}\n", i + 1, control.len(), i + 1, values.join(" "));
    }
    for (i, control) in sections.iter().enumerate() {
        for &p in &control[usize::from(i > 0)..] {
            text += &point_line(p, d);
        }
    }
    Ok(text)
}

/// Reads a file written by [`export_spline_data`]. Files from before the
/// header was written hold only points: one section, with the degree from
/// a `.deg{N}.` part of the file name if there is one.
pub fn parse_spline_data(path: &Path) -> Result<SplineFile> {
    let text = read_text(path)?;
    let mut spline = SplineFile::default();
    let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
    let mut knots: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
    let mut points: Vec<Vec2> = Vec::new();
    let mut first_line: Option<String> = None;
    for line in split_lines(&text) {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        let is_first = first_line.is_none();
        if is_first {
            first_line = Some(text.to_string());
        }
        if let Some(comment) = text.strip_prefix('#') {
            let words: Vec<&str> = comment.split_whitespace().collect();
            let int = |w: &str| w.parse::<i64>().ok();
            match words.as_slice() {
                ["degree", d, ..] => spline.degree = d.parse().ok(),
                ["section", i, "control_points", n, ..] => {
                    if let (Some(i), Some(n)) = (int(i), n.parse().ok()) {
                        counts.insert(i, n);
                    }
                }
                ["knots", i, values @ ..] if !values.is_empty() => {
                    let parsed: Option<Vec<f64>> = values.iter().map(|v| v.parse().ok()).collect();
                    if let (Some(i), Some(parsed)) = (int(i), parsed) {
                        knots.insert(i, parsed);
                    }
                }
                ["continuity", labels @ ..] if !labels.is_empty() => {
                    spline.continuity = Some(labels.iter().map(|s| s.to_string()).collect());
                }
                _ => {}
            }
            continue;
        }
        let parts: Vec<&str> = text.split_whitespace().collect();
        match (parts.first().and_then(|v| parse_number(v)), parts.get(1).and_then(|v| parse_number(v))) {
            (Some(x), Some(y)) => points.push(Vec2::new(x, y)),
            _ if is_first => spline.name = name_of_line(text),
            _ => {}
        }
    }
    if spline.degree.is_none() {
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let re = regex::Regex::new(r"\.deg(\d+)\.").unwrap();
        spline.degree = re.captures(&file_name).and_then(|c| c[1].parse().ok());
    }
    if counts.is_empty() {
        spline.control_points = vec![points];
        return Ok(spline);
    }
    let expected = counts.values().sum::<usize>() + 1 - counts.len();
    let first_line = first_line.unwrap_or_default();
    if spline.name.is_empty() && points.len() == expected + 1 && !first_line.starts_with('#') {
        // A name that reads as a point, like "0012 64": one point too many.
        spline.name = first_line;
        points.remove(0);
    }
    let mut offset = 0;
    for (k, &n) in counts.values().enumerate() {
        let take = if k == 0 { n } else { n.saturating_sub(1) };
        let end = (offset + take).min(points.len());
        let mut section: Vec<Vec2> = match spline.control_points.last() {
            Some(previous) if k > 0 => vec![previous[previous.len() - 1]],
            _ => vec![],
        };
        section.extend_from_slice(&points[offset..end]);
        spline.control_points.push(section);
        offset += take;
    }
    if offset != points.len() {
        bail!("{}: expected {offset} control points, found {}.", path.display(), points.len());
    }
    if knots.len() == counts.len() && knots.keys().eq(counts.keys()) {
        spline.knots = Some(knots.into_values().collect());
    }
    Ok(spline)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    #[test]
    fn precision_and_fields() {
        assert_eq!(get_precision("0.0123"), 4);
        assert_eq!(get_precision("1.2346e-03"), 7);
        assert_eq!(get_precision("1.23e+01"), 1);
        assert_eq!(get_precision("5"), 0);
        assert_eq!(number_fields("0.95000-0.01200"), ["0.95000", "-0.01200"]);
        assert_eq!(number_fields("0,5 0,01"), ["0.5", "0.01"]);
        assert_eq!(number_fields("1.0, 0.5"), ["1.0", "0.5"]);
        assert_eq!(number_fields("1.0D-03 2.5d+00"), ["1.0e-03", "2.5e+00"]);
        assert_eq!(number_fields("(1.0; \"2.0\")"), ["1.0", "2.0"]);
        assert_eq!(number_fields("() 1"), ["", "1"]);
        assert_eq!(scaled_precision(4, 0.01), 6);
        assert_eq!(scaled_precision(5, 0.5), 5);
        assert_eq!(scaled_precision(6, 1.0 / 0.98), 6);
    }

    /// A line of plain numbers between spaces is read as `number_fields`
    /// reads any line: the same point, written the same way.
    #[test]
    fn plain_lines_read_as_any_line() {
        let slow = |line: &str| {
            let fields = number_fields(line);
            let (x, y) = (fields.first().and_then(|f| parse_number(f))?, fields.get(1).and_then(|f| parse_number(f))?);
            Some((Vec2::new(x, y), [Written::of(&fields[0]), Written::of(&fields[1])]))
        };
        for line in [
            "1.00000 0.00126",
            "  0.5\t-0.0500  ",
            "1.2346E-01 -4.1e+2 7",
            "0.95000-0.01200",
            "1.0 -0.5",
            "+.5 -.25",
            "1.0 e",
            "-",
            "1e5 2",
            "1.0D-03 2.5d+00",
            "0,5 0,01",
            "x y",
            "1.0",
        ] {
            assert_eq!(coordinate_pair(line), slow(line), "{line:?}");
            assert_eq!(is_plain(line), !["0.95000-0.01200", "1.0D-03 2.5d+00", "0,5 0,01", "x y"].contains(&line), "{line:?}");
        }
        assert_eq!(Written::of("1.2300e-01"), Written { used: 3, scientific: Some(5) });
        assert_eq!(Written::of("0.99956000"), Written { used: 5, scientific: None });
        assert_eq!(Written::of("1.0D-03"), Written { used: 3, scientific: Some(4) });
    }

    /// Trailing zeros are padding unless another number fills that place:
    /// the file has the most decimals any number uses.
    #[test]
    fn decimals_are_those_the_values_use() {
        assert_eq!(file_precision(&["0.99956000", "0.01230000", "1.00000000"]), 5);
        assert_eq!(file_precision(&["0.99956000", "0.01234560", "0.50000000"]), 7);
        assert_eq!(file_precision(&["1.0000", "0.0000"]), 0);
        assert_eq!(file_precision(&["1.", "0.5", "0.250"]), 2);
        assert_eq!(file_precision(&["-0.0500", "0.0010"]), 3);
        // E-notation: the decimals used too, but no more than the coarsest
        // number's significant digits give.
        assert_eq!(file_precision(&["1.2300e-01", "4.5000e-01"]), 3);
        assert_eq!(file_precision(&["1.0000E+00", "1.2346E-01", "4.1234E-03"]), 4);
        // Mixed: a padded plain number does not hide what the others fill.
        assert_eq!(file_precision(&["0.12000", "1.2300e-01"]), 3);
        assert_eq!(file_precision(&["1.00000", "0.00000", "1.2346E-01", "9.8765E-01"]), 5);
    }

    /// A mistyped point the reader removes is no digit of the data: the
    /// decimals are those of the points kept.
    #[test]
    fn a_removed_point_does_not_set_the_decimals() {
        let mut text = String::from("t\n");
        for (i, q) in naca0012_of(15).iter().enumerate() {
            let y = if i == 6 { q.y - 0.2 } else { q.y };
            if i == 6 {
                text += &format!("{:.5} {:.7}\n", q.x, y + 0.0000012);
            } else {
                text += &format!("{:.5} {:.5}\n", q.x, y);
            }
        }
        let a = parse(&text);
        assert_eq!(a.cleanup.findings.len(), 1, "{:?}", a.cleanup.findings);
        assert_eq!((a.read_precision(), a.precision), (7, 5));
        assert_eq!(a.as_read(LoadFrame::default()).1, 7);
    }

    fn parse(text: &str) -> ParsedAirfoil {
        parse_airfoil_text(text, Some("f")).unwrap()
    }

    const NORMALIZE: LoadFrame = LoadFrame { normalize: true, align: false };
    const ALIGN: LoadFrame = LoadFrame { normalize: false, align: true };
    const BOTH: LoadFrame = LoadFrame { normalize: true, align: true };

    #[test]
    fn acceptance_parsing() {
        let unit = vec![p(1.0, 0.0), p(0.5, 0.05), p(0.0, 0.0), p(0.5, -0.05), p(1.0, 0.0)];
        let a = parse("NACA test\n1.0000 0.0000\n0.5000 0.0500\n0.0000 0.0000\n0.5000 -0.0500\n1.0000 0.0000\n");
        // Written with 4 decimals, but no value fills more than 2.
        assert_eq!((a.name.as_deref(), &a.coords, a.precision), (Some("NACA test"), &unit, 2));
        // At unit chord already, from (0, 0) to (1, 0): the map leaves
        // the values as written, whatever the frame.
        for frame in [NORMALIZE, ALIGN, BOTH] {
            assert_eq!(a.corrected(frame), (unit.clone(), 2));
        }
        // In percent of the chord: where the file has it, in whole numbers,
        // unless normalized.
        let b = parse("NACA test\n100 0\n50 5\n0 0\n50 -5\n100 0\n");
        let percent = vec![p(100.0, 0.0), p(50.0, 5.0), p(0.0, 0.0), p(50.0, -5.0), p(100.0, 0.0)];
        assert_eq!((&b.coords, b.precision), (&percent, 0));
        assert_eq!(b.corrected(NORMALIZE), (unit.clone(), 2));
        let c = parse("T\n3 3\n0 0\n0.5 0.06\n1 0\n0 0\n0.5 -0.05\n1 0\n");
        assert_eq!(c.name.as_deref(), Some("T"));
        assert_eq!(c.coords, vec![p(1.0, 0.0), p(0.5, 0.06), p(0.0, 0.0), p(0.5, -0.05), p(1.0, 0.0)]);
        assert_eq!(c.precision, 2);
        let d = parse("0012 64\n1 0\n0.5 0.06\n0 0\n0.5 -0.06\n1 0\n");
        assert_eq!((d.name.as_deref(), d.coords.len(), d.precision), (Some("0012 64"), 5, 2));
        let e = parse("#c\n\\#name\n1 0\n0.5 0.06\n0 0\n0.5 -0.06\n1 0\n");
        assert_eq!(e.name.as_deref(), Some("#name"));
        let f = parse("x\n2 0.2\n1 0.1\n0 0\n1 -0.1\n2 -0.2\n");
        assert_eq!(f.coords, vec![p(2.0, 0.2), p(1.0, 0.1), p(0.0, 0.0), p(1.0, -0.1), p(2.0, -0.2)]);
        assert_eq!(f.precision, 1);
        assert_eq!(f.corrected(NORMALIZE), (vec![p(1.0, 0.1), p(0.5, 0.05), p(0.0, 0.0), p(0.5, -0.05), p(1.0, -0.1)], 1));
        assert!(parse_airfoil_text("# nothing\n\n", None).is_none());
    }

    /// The text of an outline written with `decimals` decimals.
    fn text_of(points: &[Vec2], decimals: usize) -> String {
        points.iter().fold(String::from("t\n"), |t, q| t + &format!("{:.*} {:.*}\n", decimals, q.x, decimals, q.y))
    }

    /// A NACA 0012 of `chord` in the file's units, turned by `angle` about
    /// its leading edge, which is at `at`, written with 3 decimals.
    fn tilted(chord: f64, angle: f64, at: Vec2) -> (ParsedAirfoil, Vec<Vec2>) {
        let (sin, cos) = angle.sin_cos();
        let points: Vec<Vec2> = naca0012_of(30).iter().map(|q| at + chord * p(cos * q.x - sin * q.y, sin * q.x + cos * q.y)).collect();
        let text = text_of(&points, 3);
        let parsed = parse(&text);
        let rounded = parsed.read_points.clone();
        (parsed, rounded)
    }

    /// Align turns an outline about its leading edge, the point farthest
    /// from the trailing-edge midpoint, until the chord is level; its units
    /// and decimals stay.
    #[test]
    fn align_levels_the_chord() {
        let (a, read) = tilted(250.0, 0.2, p(40.0, -12.0));
        assert_eq!((&a.coords, a.precision), (&read, 3));
        let (points, precision) = a.corrected(ALIGN);
        assert_eq!(precision, 3);
        let chord = Chord::of(&points).unwrap();
        let before = Chord::of(&read).unwrap();
        assert_eq!(chord.leading, before.leading);
        assert!((chord.trailing.y - chord.leading.y).abs() < 1e-12 * 250.0, "{chord:?}");
        assert!(chord.trailing.x > chord.leading.x && (chord.length() - before.length()).abs() < 1e-12 * 250.0);
        // Lengths are kept: a turn.
        for (q, r) in points.iter().zip(&read) {
            assert!((((q - chord.leading).norm()) - (r - before.leading).norm()).abs() < 1e-12 * 250.0);
        }
    }

    /// A checked box is applied exactly, whatever the outline: tilted and
    /// moved, in millimetres, in percent, cambered (a NACA 4424's point
    /// farthest from the trailing edge lies 0.014 chords above its
    /// designer's (0, 0), 0.8 degree off its designer's chord line), or at
    /// unit chord already. With both boxes that farthest point lands on
    /// (0, 0) and the trailing-edge midpoint on (1, 0); Align alone levels
    /// them about that point, and Normalize alone puts it on (0, 0) with
    /// the chord 1 long; to the rounding of f64.
    #[test]
    fn a_checked_box_places_the_chord_exactly() {
        for code in ["0012", "2412", "4415", "4424", "6418"] {
            let unit = bspline_varpro::airfoil::Naca4::new(code, true).unwrap().points(61);
            let map = |f: &dyn Fn(Vec2) -> Vec2| unit.iter().map(|&q| f(q)).collect::<Vec<_>>();
            let (sin, cos) = 0.3f64.sin_cos();
            let cases = [
                ("as drawn", map(&|q| q), 1.0),
                ("tilted and moved", map(&|q| p(0.4, -0.12) + p(cos * q.x - sin * q.y, sin * q.x + cos * q.y)), 1.0),
                ("millimetres", map(&|q| q * 250.0 + p(30.0, 5.0)), 250.0),
                ("tilted millimetres", map(&|q| p(40.0, -12.0) + 250.0 * p(cos * q.x - sin * q.y, sin * q.x + cos * q.y)), 250.0),
                ("percent", map(&|q| q * 100.0), 100.0),
            ];
            for (what, points, size) in cases {
                let a = parse(&text_of(&points, 6));
                let read = Chord::of(&a.coords).unwrap();
                let (both, _) = a.corrected(BOTH);
                let chord = Chord::of(&both).unwrap();
                assert!(chord.leading.norm() < 1e-12 && (chord.trailing - p(1.0, 0.0)).norm() < 1e-12, "{code} {what}: {chord:?}");
                let (aligned, _) = a.corrected(ALIGN);
                let chord = Chord::of(&aligned).unwrap();
                assert_eq!(chord.leading, read.leading, "{code} {what}");
                assert!((chord.trailing.y - chord.leading.y).abs() < 1e-12 * size && chord.trailing.x > chord.leading.x, "{code} {what}: {chord:?}");
                let (normalized, _) = a.corrected(NORMALIZE);
                let chord = Chord::of(&normalized).unwrap();
                assert!(chord.leading.norm() < 1e-12 && (chord.length() - 1.0).abs() < 1e-12, "{code} {what}: {chord:?}");
            }
        }
    }

    /// Normalize moves the leading edge to (0, 0) and scales the chord to
    /// 1; on a tilted outline it keeps the tilt, and with Align the chord
    /// runs from (0, 0) to (1, 0). The decimals scale with the points.
    #[test]
    fn normalize_gives_a_unit_chord_turned_or_not() {
        let (a, read) = tilted(250.0, 0.2, p(40.0, -12.0));
        let (points, precision) = a.corrected(NORMALIZE);
        // 3 decimals of a chord of 250: 5.4 at unit chord.
        assert_eq!(precision, scaled_precision(3, 1.0 / Chord::of(&read).unwrap().length()));
        assert_eq!(precision, 5);
        let chord = Chord::of(&points).unwrap();
        assert_eq!(chord.leading, p(0.0, 0.0));
        assert!((chord.length() - 1.0).abs() < 1e-14, "{chord:?}");
        assert!((chord.direction() - p(0.2f64.cos(), 0.2f64.sin())).norm() < 1e-4, "{chord:?}");
        let (points, both) = a.corrected(BOTH);
        let chord = Chord::of(&points).unwrap();
        assert_eq!((chord.leading, both), (p(0.0, 0.0), precision));
        assert!((chord.trailing - p(1.0, 0.0)).norm() < 1e-14, "{chord:?}");
        // The same outline level, in percent: divided by 100 first; its
        // farthest point is at (0, 0) and its trailing edge at (1, 0)
        // then, so the map leaves the values as divided.
        let (b, read) = tilted(100.0, 0.0, p(0.0, 0.0));
        let (points, precision) = b.corrected(NORMALIZE);
        assert_eq!(precision, 5);
        assert!(points.iter().zip(&read).all(|(q, r)| *q == r / 100.0));
    }

    /// A file listed from the nose has its first and last point beside the
    /// nose: the trailing-edge midpoint is there, and the farthest point
    /// from it the trailing edge. Normalize scales it by its length, not
    /// by the gap at the nose.
    #[test]
    fn a_file_that_starts_at_the_nose_keeps_its_size() {
        let naca: Vec<Vec2> = naca0012_of(30).iter().map(|q| q * 100.0).collect();
        let le = naca.len() / 2;
        let nose_first: Vec<Vec2> = naca[le..].iter().chain(&naca[1..le]).copied().collect();
        let a = parse(&text_of(&nose_first, 4));
        let (points, _) = a.corrected(NORMALIZE);
        let size = points.iter().fold(0.0f64, |m, q| m.max(q.norm()));
        assert!((0.9..1.1).contains(&size), "{size}");
        assert_eq!(Chord::of(&points).unwrap().leading, p(0.0, 0.0));
    }

    /// The placement maps every point read, a removed one too, to where it
    /// loads: the points kept go where they load.
    #[test]
    fn the_placement_maps_every_point_read() {
        let (_, read) = tilted(250.0, 0.2, p(40.0, -12.0));
        let mut points = read.clone();
        points.push(p(0.0, 0.0));
        let a = parse(&text_of(&points, 3));
        assert_eq!(a.cleanup.findings.len(), 1, "{:?}", a.cleanup.findings);
        for frame in [LoadFrame::default(), NORMALIZE, ALIGN, BOTH] {
            for accept in [[true], [false]] {
                let placement = a.placement(&accept, frame);
                let (loaded, _) = a.with_corrections(&accept, frame);
                let kept = if accept[0] { &a.read_points[..read.len()] } else { &a.read_points[..] };
                assert_eq!(loaded, kept.iter().map(|&q| placement.apply(q)).collect::<Vec<_>>(), "{frame:?} {accept:?}");
            }
            assert_eq!(a.placement(&[true], frame).is_identity(), frame == LoadFrame::default());
        }
    }

    /// A NACA 0012 outline in Selig order, the leading edge once.
    fn naca0012() -> Vec<Vec2> {
        naca0012_of(15)
    }

    /// A NACA 0012 outline of `n` steps a side, spaced finer at the ends.
    fn naca0012_of(n: usize) -> Vec<Vec2> {
        let half = |x: f64| 0.6 * (0.2969 * x.sqrt() - 0.126 * x - 0.3516 * x * x + 0.2843 * x.powi(3) - 0.1036 * x.powi(4));
        let xs: Vec<f64> = (0..=n).map(|i| 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / n as f64).cos())).collect();
        sides(&xs, half, |x| -half(x))
    }

    /// An outline in Selig order with its sides at `xs` (from 0 to 1).
    fn sides(xs: &[f64], upper: impl Fn(f64) -> f64, lower: impl Fn(f64) -> f64) -> Vec<Vec2> {
        xs.iter().rev().map(|&x| p(x, upper(x))).chain(xs[1..].iter().map(|&x| p(x, lower(x)))).collect()
    }

    #[test]
    fn clean_outline_removes_file_mistakes() {
        let good = naca0012();
        let le = good.len() / 2;
        assert_eq!(clean_outline(good.clone()), (good.clone(), Cleanup::default()));
        let with = |edit: &dyn Fn(&mut Vec<Vec2>)| {
            let mut pts = good.clone();
            edit(&mut pts);
            clean_outline(pts)
        };
        // The leading edge written twice (BigFoil files).
        let (pts, c) = with(&|v| v.insert(le, v[le]));
        assert_eq!((pts, c.removed_by(|m| matches!(m, Mistake::Repeated { .. }))), (good.clone(), 1));
        // A stray `0 0` after the closing trailing edge (hn374): only the
        // stray goes, and a closing point back at the trailing edge stays.
        let (pts, c) = with(&|v| v.push(p(0.0, 0.0)));
        assert_eq!((pts, c.removed_by(|m| *m == Mistake::AfterTrailingEdge)), (good.clone(), 1));
        // Padding rows after it, left of the leading edge (rs001t).
        let (pts, c) = with(&|v| v.extend([p(-0.1, 0.0); 30]));
        assert_eq!((pts, c.removed_by(|m| *m == Mistake::AfterTrailingEdge), c.removed_by(|m| matches!(m, Mistake::Repeated { .. }))), (good.clone(), 1, 29));
        // A stray `0 0` and a point stepping back (nm26-3), the nose just off x = 0.
        let shifted: Vec<Vec2> = good.iter().map(|q| q + p(1e-5, 0.0)).collect();
        let mut v = shifted.clone();
        v.extend([p(0.0, 0.0), p(0.9999, -1e-4)]);
        assert_eq!(clean_outline(v).0, shifted);
        // The whole outline twice (mh28).
        let (pts, c) = with(&|v| v.extend(good.clone()));
        assert_eq!((pts, c.removed_by(|m| matches!(m, Mistake::RepeatedOutline { .. }))), (good.clone(), good.len() - 1));
        // Twice, with an open trailing edge: the one outline, still open.
        let mut open = good.clone();
        let last = open.len() - 1;
        (open[0].y, open[last].y) = (0.001, -0.001);
        let twice: Vec<Vec2> = open.iter().chain(&open).copied().collect();
        let (pts, c) = clean_outline(twice);
        assert_eq!((pts, c.removed_by(|m| matches!(m, Mistake::RepeatedOutline { .. }))), (open.clone(), open.len()));
        // A far point between two copies of the leading edge (e850).
        let (pts, c) = with(&|v| v.splice(le + 1..le + 1, [p(1.006, -0.0015), v[le]]).for_each(drop));
        assert_eq!((pts, c.removed_by(|m| *m == Mistake::Spike), c.removed_by(|m| matches!(m, Mistake::Repeated { .. }))), (good.clone(), 1, 1));
        // A mistyped upper point near the nose (goe451: y written as 0).
        let (pts, c) = with(&|v| v[le - 2].y = 0.0);
        let mut expected = good.clone();
        expected.remove(le - 2);
        assert_eq!((pts, c.removed_by(|m| *m == Mistake::Spike)), (expected, 1));
        // The sharp nose of a thin wedge is its nose, not a mistyped
        // point: without it the sides would be joined by a blunt front.
        let wedge: Vec<Vec2> = (0..=100).rev().map(|i| i as f64 / 100.0).map(|x| p(x, 0.04 * x.min(1.0 - x)))
            .chain((1..=100).map(|i| i as f64 / 100.0).map(|x| p(x, -0.04 * x.min(1.0 - x))))
            .collect();
        assert_eq!(clean_outline(wedge.clone()), (wedge, Cleanup::default()));
        // A blunt trailing edge closed back to its middle keeps its closing point.
        let mut blunt = good.clone();
        let (first, last) = (blunt.len() - 1, 0);
        blunt[first].y = -0.005;
        blunt[last].y = 0.005;
        blunt.push(p(1.0, 0.0));
        assert_eq!(clean_outline(blunt.clone()).0, blunt);
        // The parser cleans what it reads, tells the lines, and keeps the
        // points as read.
        let a = parse("t\n1 0\n0.5 0.06\n0 0\n# c\n0 0\n0.5 -0.06\n1 0\n0 0\n");
        assert_eq!(a.coords.len(), 5);
        let found: Vec<(Mistake, Option<usize>)> = a.cleanup.findings.iter().map(|f| (f.mistake, f.line)).collect();
        assert_eq!(found, [(Mistake::Repeated { times: 1 }, Some(6)), (Mistake::AfterTrailingEdge, Some(9))]);
        assert_eq!(a.cleanup.findings[1].description(), "A stray point after the closing trailing edge");
        let file = LoadFrame::default();
        assert_eq!(a.as_read(file).0.len(), 7);
        assert_eq!(a.with_corrections(&[true, false], file).0.len(), 6);
        assert_eq!(a.with_corrections(&[false, true], file).0.len(), 6);
        assert_eq!(a.with_corrections(&[true, true], file), (a.coords.clone(), a.precision));
        assert_eq!(a.cleanup.findings.iter().map(|f| f.removes.clone()).collect::<Vec<_>>(), [vec![3], vec![6]]);
        // Lednicer files tell the lines too (upper surface read backwards).
        let l = parse("t\n3 3\n0 0\n0.5 0.06\n1 0\n0 0\n0.5 -0.05\n0.5 -0.05\n1 0\n");
        assert_eq!(l.cleanup.findings.iter().map(|f| f.line).collect::<Vec<_>>(), [Some(8)]);
    }

    #[test]
    fn clean_outline_finds_spikes_to_either_side() {
        // 40 steps a side, as airfoil files often have.
        let good = naca0012_of(40);
        let le = 40;
        let spikes = |pts: Vec<Vec2>| {
            let (kept, c) = clean_outline(pts);
            (kept, c.findings.iter().map(|f| (f.mistake, f.index)).collect::<Vec<_>>())
        };
        let without = |k: usize| good.iter().enumerate().filter(|&(i, _)| i != k).map(|(_, q)| *q).collect::<Vec<_>>();
        // The point and the y written for it.
        let cases = [
            // Out of the outline: a lower point near the nose written
            // -0.249854 for -0.049854, and an upper one at mid-chord.
            ("out of the lower side", le + 9, good[le + 9].y - 0.2),
            ("out of the upper side", le - 20, good[le - 20].y + 0.2),
            // Into it: a digit dropped (-0.0053 for -0.0529), and a
            // nose point's y written as 0 (goe451).
            ("into the lower side", le + 20, good[le + 20].y / 10.0),
            ("into the upper side", le - 3, 0.0),
        ];
        for (what, k, y) in cases {
            let mut pts = good.clone();
            pts[k].y = y;
            assert_eq!(spikes(pts), (without(k), vec![(Mistake::Spike, k)]), "{what}");
        }

        // Corners of the shape turn the outline one way only, however
        // sharply, and are kept on either side of the outline.
        let xs: Vec<f64> = (0..=50).map(|i| i as f64 / 50.0).collect();
        // A sharp nose turning the outline a quarter turn.
        let lens = sides(&xs, |x| x * (1.0 - x), |x| -x * (1.0 - x));
        assert_eq!(spikes(lens.clone()), (lens, vec![]));
        // The corners of a blunt trailing edge closed through its middle.
        let blunt: Vec<Vec2> = [p(1.0, 0.0), p(1.0, 0.01)]
            .into_iter()
            .chain(sides(&xs, |x| 0.2 * x * (1.0 - x) + 0.02 * x, |x| -0.2 * x * (1.0 - x) - 0.02 * x))
            .chain([p(1.0, -0.01), p(1.0, 0.0)])
            .collect();
        assert_eq!(spikes(blunt.clone()), (blunt, vec![]));
        // A sharp nose whose sides bend in a little behind it: the points
        // beside it turn slightly the other way, but without it they would
        // be corners, so it is a point of the shape.
        let hollow = sides(&xs, |x| x * (1.0 - x) * (0.2 + 0.5 * x), |x| -x * (1.0 - x) * (0.1 + 0.4 * x));
        assert_eq!(spikes(hollow.clone()), (hollow, vec![]));
    }

    #[test]
    fn name_lines_round_trip() {
        assert_eq!(name_line("#name"), "\\#name");
        assert_eq!(name_line("\\#x"), "\\\\#x");
        assert_eq!(name_of_line("\\\\#x"), "\\#x");
        assert_eq!(name_of_line("plain"), "plain");
    }

    #[test]
    fn spline_file_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.deg5.spline.dat");
        let knots = vec![bspline_varpro::clamped_knots(3, &[0.3]), open_uniform_knots(3, 4).unwrap()];
        let spline = SplineFile {
            name: "0012 64".into(),
            degree: Some(3),
            control_points: vec![
                vec![p(1.0, 0.0), p(0.7, 0.1), p(0.3, 0.1), p(0.1, 0.05), p(0.0, 0.0)],
                vec![p(0.0, 0.0), p(0.3, -0.1), p(0.7, -0.1), p(1.0, 0.0)],
            ],
            knots: Some(knots),
            continuity: Some(vec!["G2".into()]),
        };
        export_spline_data(&path, &spline, Some(6)).unwrap();
        assert_eq!(parse_spline_data(&path).unwrap(), spline);
    }
}
