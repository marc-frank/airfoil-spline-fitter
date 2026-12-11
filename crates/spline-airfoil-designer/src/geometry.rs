//! Airfoil data and its split into sections.

use bspline_varpro::centripetal_parameters;
use bspline_varpro::chain::shared_junctions;
use bspline_varpro::corners::{clear_corners, farthest_place, smoothest_between};
pub use bspline_varpro::airfoil::{chord_length, Chord};
pub use bspline_varpro::corners::{corners, Corner, Place};

use crate::models::SplineConfig;
use crate::{bail, Result, Vec2};

/// How a tie between two points for a junction is settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ties {
    /// As now: a point inserted between the two on the smoothest curve
    /// through the points ([`Place::Inserted`]), so that no index decides.
    Between,
    /// As formats 1 and 2 cut, which their runs were fitted on: the first
    /// listed of the two.
    First,
}

/// Where the leading edge of an outline is: the place farthest from the
/// trailing-edge midpoint ([`farthest_place`]). One point farthest is the
/// leading edge. Two exactly as far (the two mirror-image nose points of a
/// symmetric outline without a nose point) are a tie that no index breaks:
/// the leading edge is then a point inserted between them, the farthest
/// point of the smoothest curve through the points there, on the axis of a
/// symmetric outline.
pub fn leading_edge(points: &[Vec2]) -> Result<Place> {
    leading_edge_by(points, Ties::Between)
}

fn leading_edge_by(points: &[Vec2], ties: Ties) -> Result<Place> {
    if points.is_empty() {
        bail!("Cannot find leading edge in empty coordinate list");
    }
    let te = 0.5 * (points[0] + points[points.len() - 1]);
    Ok(match ties {
        Ties::Between => farthest_place(points, te).unwrap_or(Place::Point(0)),
        Ties::First => {
            let distances: Vec<f64> = points.iter().map(|p| (p - te).norm_squared()).collect();
            Place::Point((0..points.len()).fold(0, |best, i| if distances[i] > distances[best] { i } else { best }))
        }
    })
}

/// What the app gives an outline's lengths and places in: its chord, so a
/// tolerance or a deviation of 1e-5 means the same on any file, in any
/// units, wherever the outline lies and however it is turned. The fit runs
/// in the units of the points; every length the app takes or gives is
/// divided by [`Self::length`] (a curvature multiplied by it, its slope by
/// its square, the roughness by its cube), and a place along the outline is
/// given as x/c, along the chord from the leading edge ([`Self::along`]).
///
/// The chord is the true chord of the points, the one Normalize of the
/// reader scales by ([`crate::io::Placement`]): from the leading edge (the
/// point farthest from the trailing-edge midpoint, [`Chord`]) to the
/// trailing-edge midpoint, wherever the outline lies, at unit chord or not.
/// So the leading edge is always at x/c 0 and the trailing edge at 1, and
/// the measures of an outline are those it has loaded with Normalize.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChordFrame {
    /// The length of one chord, in the units of the points.
    pub length: f64,
    /// Where places are measured from: `None` where x is the place (points
    /// with no chord, divided by `length`).
    chord: Option<Chord>,
}

/// How near a unit chord, in its units, an outline lies whose axes say x/c
/// and y/c ([`ChordFrame::at_unit_chord`]). A matter of the titles only:
/// every measure is in the true chord ([`ChordFrame::of`]).
const UNIT_CHORD_TOLERANCE: f64 = 5e-3;

impl ChordFrame {
    /// The frame of points with no chord: every value as it is.
    pub const UNIT: ChordFrame = ChordFrame { length: 1.0, chord: None };

    /// The chord frame of `points`, an outline in Selig order (either way
    /// round). Points with no chord (too few, or all at the trailing-edge
    /// midpoint) are measured as they are.
    pub fn of(points: &[Vec2]) -> ChordFrame {
        match Chord::of(points) {
            Some(chord) => ChordFrame { length: chord.length(), chord: Some(chord) },
            None => ChordFrame::UNIT,
        }
    }

    /// Whether `points` lie at unit chord and level, so that their axes
    /// may say x/c and y/c: they have a chord, their trailing-edge midpoint
    /// is within 5e-3 of (1, 0), and either their leading edge (the point
    /// farthest from it) is within 5e-3 of (0, 0) or their foremost x is
    /// within 5e-3 of 0 (the frame their designer gave them: a cambered
    /// NACA 4424's farthest point lies 0.014 above its nose). A display
    /// matter only: the measures are in the true chord whatever this says.
    pub fn at_unit_chord(points: &[Vec2]) -> bool {
        let Some(chord) = Chord::of(points) else { return false };
        let near = |v: f64| v.abs() <= UNIT_CHORD_TOLERANCE;
        let foremost = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let trailing = near(chord.trailing.x - 1.0) && near(chord.trailing.y);
        trailing && ((near(chord.leading.x) && near(chord.leading.y)) || near(foremost))
    }

    /// Where `point` is along the chord, in chords from the leading edge
    /// (x/c): 0 at the leading edge, 1 at the trailing edge.
    pub fn along(&self, point: Vec2) -> f64 {
        match &self.chord {
            Some(chord) => chord.along(point),
            None => point.x / self.length,
        }
    }

    /// A length in the units of the points, in chords.
    pub fn per_chord(&self, length: f64) -> f64 {
        if self.length == 1.0 {
            length
        } else {
            length / self.length
        }
    }

    /// A length in chords, in the units of the points.
    pub fn in_units(&self, per_chord: f64) -> f64 {
        if self.length == 1.0 {
            per_chord
        } else {
            per_chord * self.length
        }
    }

    /// What a quantity of the curvature's `order` (0 for κ, 1 for dκ/ds,
    /// ..., in 1 over the units of the points to the power `order + 1`) is
    /// multiplied by to be the quantity on a unit chord: the chord to that
    /// power. The roughness ∫(dκ/ds)² ds, in 1 over the units cubed, is of
    /// order 2.
    pub fn curvature_factor(&self, order: usize) -> f64 {
        self.length.powi(order as i32 + 1)
    }
}

/// The leading edge where the cut at the nose places it: one at an end
/// moved in by one point, so that each side has two points.
fn nose(points: &[Vec2], ties: Ties) -> Result<Place> {
    Ok(match leading_edge_by(points, ties)? {
        Place::Point(i) if points.len() >= 3 => Place::Point(i.clamp(1, points.len() - 2)),
        place => place,
    })
}

/// A side of an airfoil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Upper,
    /// The leading-edge point, which both sides share.
    Nose,
    Lower,
}

/// +1 when the points run counterclockwise (the right-hand normal points
/// out of the shape they enclose; an airfoil listed in Selig order, from
/// the trailing edge over the upper side), else -1.
///
/// Points that enclose no area to within rounding (1e-12 of the square of
/// their size), as a straight line or a point-symmetric S, have no turning
/// sense: rounding gave the sum one sign or the other, often the same both
/// ways round. They count as counterclockwise when they run from left to
/// right (from bottom to top when they run straight up or down), so listed
/// the other way they turn round, as the right-hand normal does.
pub fn orientation(points: &[Vec2]) -> f64 {
    let n = points.len();
    if n == 0 {
        return 1.0;
    }
    let area: f64 = (0..n).map(|i| points[i].x * points[(i + 1) % n].y - points[(i + 1) % n].x * points[i].y).sum();
    let size = points.iter().fold(0.0, |m: f64, p| m.max(p.norm()));
    let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
    if area.abs() > 1e-12 * size * size {
        return sign(area);
    }
    let run = points[n - 1] - points[0];
    sign(if run.x.abs() > 1e-12 * size { run.x } else { run.y })
}

/// The side point `index` of `points` is on, by the rule that cuts an
/// outline into its sides at the nose ([`split_into_sections`] of two
/// sections): of points that run counterclockwise ([`orientation`], Selig
/// order), before the leading edge ([`leading_edge`]) the upper side and
/// after it the lower; of points that run clockwise, from the trailing
/// edge along the lower side, the other way round. A leading edge at an
/// end is moved in by one point, as that cut moves it, so that each side
/// has two points. A point is the nose only where the leading edge is on
/// it: an inserted leading edge is none of the points, which are all on a
/// side.
pub fn side_of(points: &[Vec2], index: usize) -> Side {
    side_of_place(points, &Place::Point(index))
}

/// The side a place on `points` is on ([`side_of`]): an inserted junction
/// by where it is inserted, the nose where it is the leading edge.
pub fn side_of_place(points: &[Vec2], place: &Place) -> Side {
    side_beside(points, &nose(points, Ties::Between).unwrap_or(Place::Point(0)), place)
}

/// The side a place on `points` is on, beside the nose as `cut`, the cut
/// of a layout of `layout` sections, places it ([`nose_of_cut`]); without a
/// cut, as [`side_of_place`]. What a run's place is described by, on the
/// cut it was fitted on.
pub fn side_on_cut(points: &[Vec2], cut: Option<&Cut>, layout: usize, place: &Place) -> Side {
    match cut {
        Some(cut) => side_beside(points, &nose_of_cut(points, &cut.junctions, &cut.seams, layout), place),
        None => side_of_place(points, place),
    }
}

/// The nose of `points` cut at `junctions` (with their `seams`) for a
/// layout of `layout` sections: of an even layout its junction at the
/// leading edge (the middle one of the layout), which is where that cut
/// put the leading edge (the first listed of two points that tie, of a run
/// imported from formats 1 and 2); else the leading edge as an outline is
/// cut at it now ([`side_of_place`]).
pub fn nose_of_cut(points: &[Vec2], junctions: &[Place], seams: &[Seam], layout: usize) -> Place {
    let middle = (layout % 2 == 0).then(|| (layout / 2).checked_sub(1)).flatten();
    let at_nose = middle.and_then(|k| seams.iter().position(|s| s.layout == Some(k)));
    match at_nose.and_then(|j| junctions.get(j)) {
        Some(place) => *place,
        None => nose(points, Ties::Between).unwrap_or(Place::Point(0)),
    }
}

/// The side a place is on of an outline of `points` whose nose is at
/// `nose`: before it in the listing the upper side where the points run
/// counterclockwise, the lower where they run clockwise.
fn side_beside(points: &[Vec2], nose: &Place, place: &Place) -> Side {
    let (before, after) = if orientation(points) < 0.0 { (Side::Lower, Side::Upper) } else { (Side::Upper, Side::Lower) };
    match place.order().cmp(&nose.order()) {
        std::cmp::Ordering::Less => before,
        std::cmp::Ordering::Equal => Side::Nose,
        std::cmp::Ordering::Greater => after,
    }
}

/// Chord-length parameters in `[0, 1]` of a polyline.
pub fn arc_length_parameters(points: &[Vec2]) -> Vec<f64> {
    centripetal_parameters(points, 1.0)
}

/// Places splitting a polyline into `count` pieces of about equal chord
/// length, each at least one step long: for each, the point whose chord
/// parameter is nearest `i / count`, measured with [`Ties::Between`] so
/// that it is the same listed either way ([`length_offsets`]). Two points
/// exactly as near (one each side) are a tie: with [`Ties::Between`] the
/// place is then the point of
/// the smoothest curve through the polyline halfway between them in
/// parameter ([`smoothest_between`]), which is where `i / count` is. A
/// place's order ([`Place::order`]) is at least `least` and at most
/// `most`; one out of order, or out of them, is moved to the nearest point
/// that keeps the places in order, as far as the points allow.
fn junctions(points: &[Vec2], count: usize, ties: Ties, least: usize, most: usize) -> Vec<Place> {
    let u = arc_length_parameters(points);
    let mut places: Vec<Place> = (1..count)
        .map(|i| {
            if ties == Ties::First {
                let target = i as f64 / count as f64;
                let off: Vec<f64> = u.iter().map(|v| (v - target).abs()).collect();
                return Place::Point((0..u.len()).fold(0, |best, k| if off[k] < off[best] { k } else { best }));
            }
            let signed = length_offsets(points, i, count);
            let off: Vec<f64> = signed.iter().map(|d| d.abs()).collect();
            let nearest = (0..off.len()).fold(0, |best, k| if off[k] < off[best] { k } else { best });
            let tied: Vec<usize> = (0..off.len()).filter(|&k| off[k] == off[nearest]).collect();
            // The last before the target and the first after it.
            let below = tied.iter().copied().filter(|&k| signed[k] < 0.0).last();
            let above = tied.iter().copied().find(|&k| signed[k] > 0.0);
            match (below, above) {
                (Some(b), Some(a)) if a == b + 1 && points[a] != points[b] => Place::Inserted { after: b, point: smoothest_between(points, b) },
                _ => Place::Point(nearest),
            }
        })
        .collect();
    for k in 0..places.len() {
        let low = if k == 0 { least } else { places[k - 1].order() + 1 };
        if places[k].order() < low {
            places[k] = Place::Point(low.div_ceil(2));
        }
    }
    for k in (0..places.len()).rev() {
        let high = if k + 1 == places.len() { most } else { places[k + 1].order().saturating_sub(1) };
        if places[k].order() > high {
            places[k] = Place::Point(high / 2);
        }
    }
    places
}

/// How far along a polyline each point is from the place `i / count` of its
/// chord length (negative before it), so that the points listed the other
/// way round have the same offsets bit for bit, negated: a place up to
/// halfway is measured by the length summed from the first point, one past
/// halfway by the length summed from the last point against
/// `(count - i) / count`, halfway by half the difference of the two; the
/// whole length is the sum of the halves summed from each end. (Lengths
/// summed from one end and divided by a total summed the same way are not
/// exact under reversal: two points exactly as near a place would be a tie
/// listed one way and not the other.) Coincident points give each step the
/// same length, as [`arc_length_parameters`] does.
fn length_offsets(points: &[Vec2], i: usize, count: usize) -> Vec<f64> {
    let mut steps: Vec<f64> = points.windows(2).map(|w| (w[1] - w[0]).norm()).collect();
    let summed = |steps: &[f64]| {
        let g = steps.len();
        let half = g / 2;
        let front: f64 = steps[..half].iter().sum();
        let back: f64 = steps[g - half..].iter().rev().sum();
        (front + back) + if g % 2 == 1 { steps[half] } else { 0.0 }
    };
    let mut total = summed(&steps);
    if !(total > 0.0) {
        steps.iter_mut().for_each(|s| *s = 1.0);
        total = summed(&steps);
    }
    let n = points.len();
    // Summed from the first point, and from the last.
    let mut from_first = vec![0.0; n];
    for k in 1..n {
        from_first[k] = from_first[k - 1] + steps[k - 1];
    }
    let mut from_last = vec![0.0; n];
    for k in (0..n.saturating_sub(1)).rev() {
        from_last[k] = from_last[k + 1] + steps[k];
    }
    (0..n)
        .map(|k| match (2 * i).cmp(&count) {
            std::cmp::Ordering::Less => from_first[k] - (i as f64 / count as f64) * total,
            std::cmp::Ordering::Greater => ((count - i) as f64 / count as f64) * total - from_last[k],
            std::cmp::Ordering::Equal => 0.5 * (from_first[k] - from_last[k]),
        })
        .collect()
}

/// The places of `places` on the part of an outline that begins at its
/// point `base`: of points `base + i`.
fn offset(places: Vec<Place>, base: usize) -> Vec<Place> {
    places
        .into_iter()
        .map(|p| match p {
            Place::Point(i) => Place::Point(base + i),
            Place::Inserted { after, point } => Place::Inserted { after: base + after, point },
        })
        .collect()
}

/// Sections of ordered points cut at `places` (in order, inside the
/// points): a junction on a point ends one section and starts the next on
/// it; an inserted junction ends one section on the point before it and
/// starts the next on the point after it, so they share no point. The
/// sections hold the points alone; a fit joins them at an inserted point
/// as at a shared one.
pub fn split_at(points: &[Vec2], places: &[Place]) -> Vec<Vec<Vec2>> {
    // No points, no sections (and no last point to end one at).
    if points.is_empty() {
        return Vec::new();
    }
    let mut sections = Vec::with_capacity(places.len() + 1);
    let mut start = 0;
    for place in places {
        let (end, next) = match *place {
            Place::Point(j) => (j, j),
            Place::Inserted { after, .. } => (after, after + 1),
        };
        sections.push(points[start..=end].to_vec());
        start = next;
    }
    sections.push(points[start..].to_vec());
    sections
}

/// Splits Selig-ordered coordinates into `count` sections; returns the
/// sections and where the junctions are.
///
/// The layout of a section count, whatever the data: two sections split at
/// the leading edge; an odd count splits evenly by arc length; an even
/// count splits each side of the leading edge evenly. A junction is on a
/// point, which both its sections share, except where two points tie for
/// it: then it is a point inserted between them ([`leading_edge`],
/// [`junctions`]), which neither section holds. [`cut_into_sections`] says
/// which of the junctions sit on a corner of the data.
pub fn split_into_sections(coords: &[Vec2], count: usize) -> Result<(Vec<Vec<Vec2>>, Vec<Place>)> {
    split_by(coords, count, Ties::Between)
}

fn split_by(coords: &[Vec2], count: usize, ties: Ties) -> Result<(Vec<Vec<Vec2>>, Vec<Place>)> {
    if count < 1 {
        bail!("num_sections must be >= 1, got {count}");
    }
    let n = coords.len();
    if n < count + 1 {
        bail!("Need at least {} points for {count} sections, got {n}", count + 1);
    }
    let places = match count {
        1 => vec![],
        2 => vec![nose(coords, ties)?],
        _ if count % 2 == 1 => junctions(coords, count, ties, 1, 2 * n - 3),
        _ => {
            let le = leading_edge_by(coords, ties)?;
            // Each side ends on the leading edge, an inserted one too.
            let (upper, lower, base) = match le {
                Place::Point(i) => (coords[..=i].to_vec(), coords[i..].to_vec(), i),
                Place::Inserted { after, point } => {
                    let upper: Vec<Vec2> = coords[..=after].iter().copied().chain([point]).collect();
                    let lower: Vec<Vec2> = [point].into_iter().chain(coords[after + 1..].iter().copied()).collect();
                    (upper, lower, after)
                }
            };
            let half = count / 2;
            if upper.len() < half + 1 || lower.len() < half + 1 {
                bail!(
                    "Need at least {} points on each side of the leading edge for {count} sections, got {} and {}",
                    half + 1,
                    upper.len(),
                    lower.len()
                );
            }
            // A junction next to an inserted leading edge is on a point, not
            // inserted between it and the leading edge.
            let inserted = matches!(le, Place::Inserted { .. });
            let mut places = junctions(&upper, half, ties, 1, 2 * upper.len() - 3 - usize::from(inserted));
            places.push(le);
            places.extend(offset(junctions(&lower, half, ties, 1 + usize::from(inserted), 2 * lower.len() - 3), base));
            places
        }
    };
    Ok((split_at(coords, &places), places))
}

/// How an outline is cut into sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split {
    /// Sections of the layout ([`split_into_sections`]).
    pub sections: usize,
    /// A junction that sits on a corner of the data is a corner: joined
    /// with G0.
    pub corners: bool,
    /// Of an airfoil of a project written while corners cut the outline
    /// themselves: the points a section beside a corner had to have. 0 for
    /// a cut of now, which this does not change.
    pub least: usize,
}

impl Split {
    /// The layout of a section count, its junctions on corners of the data
    /// as corners. (`least`: of projects written before, else 0.)
    pub fn at_corners(sections: usize, least: usize) -> Self {
        Split { sections, corners: true, least }
    }
}

impl From<usize> for Split {
    /// The layout of a section count alone.
    fn from(sections: usize) -> Self {
        Split { sections, corners: false, least: 0 }
    }
}

/// What a junction between two sections is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seam {
    /// It sits on a corner of the data: the sections meet there with G0
    /// (C0), whatever the continuity set for the junction.
    pub corner: bool,
    /// The junction of the layout it is (counted from 0): its continuity
    /// is that junction's, unless it is a corner. None only in an airfoil
    /// of a project written while corners cut the outline themselves: a
    /// corner beside the layout's junctions.
    pub layout: Option<usize>,
}

/// Cuts Selig-ordered coordinates into sections sharing their end points;
/// returns the sections, the junction indices and what each junction is.
///
/// The junctions are those of the layout ([`split_into_sections`]): the
/// section count alone places them. With `split.corners`, a junction that
/// sits on a point that is a clear corner of the data ([`corners`]) is a
/// corner, to be joined with G0: for two sections, the nose when it is
/// sharp. A corner without a junction on it (a ridge, a flap's hinge, a
/// sharp nose under one section or an odd count) is not cut at, and is
/// fitted like the rest of its side. `decimals` are the places the
/// coordinates were rounded to, which tell what rounding can make of a bend
/// ([`corners`]): an outline's [`Outline::precision`]. Without them they are
/// read from the points, which a turned outline, or one scaled by other
/// than a power of ten, no longer shows.
pub fn cut_into_sections(coords: &[Vec2], split: Split, decimals: Option<i32>) -> Result<(Vec<Vec<Vec2>>, Vec<Place>, Vec<Seam>)> {
    cut_into_sections_by(coords, split, Ties::Between, decimals)
}

/// [`cut_into_sections`] with ties settled as `ties` says: [`Ties::First`]
/// is the cut of formats 1 and 2, which the import gives the runs it finds
/// no cut of their own for (with the decimals read from the points, as
/// those versions read them).
pub fn cut_into_sections_by(coords: &[Vec2], split: Split, ties: Ties, decimals: Option<i32>) -> Result<(Vec<Vec<Vec2>>, Vec<Place>, Vec<Seam>)> {
    let (sections, places) = split_by(coords, split.sections, ties)?;
    let found = if split.corners { clear_corners(coords, decimals) } else { vec![] };
    let seams = places
        .iter()
        .enumerate()
        .map(|(k, place)| Seam { corner: matches!(place, Place::Point(j) if found.contains(j)), layout: Some(k) })
        .collect();
    Ok((sections, places, seams))
}

/// What a file name and a first line call an airfoil: the file name (a
/// file is named after its airfoil; its first line, the name, says anything
/// about it), else the name, else `Airfoil`.
fn display_name<'a>(filename: &'a str, name: &'a str) -> &'a str {
    [filename, name].into_iter().find(|s| !s.is_empty()).unwrap_or("Airfoil")
}

/// The file name, else the name: what default file names are made from.
fn file_base<'a>(filename: &'a str, name: &'a str) -> &'a str {
    if filename.is_empty() {
        name
    } else {
        filename
    }
}

/// The first line of a file, where that says more than its file name does.
fn description<'a>(filename: &str, name: &'a str) -> Option<&'a str> {
    Some(name).filter(|n| !n.is_empty() && !filename.is_empty() && *n != filename)
}

/// An airfoil's outline: its points and what names them, uncut. A project
/// keeps its airfoils as outlines, and every run the cut it was fitted on.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub coordinates: Vec<Vec2>,
    /// File name without directory and suffix ("" for pasted or created data).
    pub filename: String,
    pub name: String,
    /// Decimal places of the coordinates.
    pub precision: i32,
}

impl Outline {
    /// The outline cut as `split` says ([`cut_into_sections`]).
    pub fn cut(&self, split: impl Into<Split>) -> Result<AirfoilData> {
        AirfoilData::new(self.coordinates.clone(), split, &self.filename, &self.name, self.precision)
    }

    /// The outline cut where `cut` says, as it was cut for `split`. The
    /// junctions are taken as they are: a cut that was stored is what the
    /// fit had, and is never placed again, which could move it.
    pub fn with_cut(&self, cut: &Cut, split: Split) -> Result<AirfoilData> {
        cut.check_points(&self.coordinates)?;
        Ok(AirfoilData {
            coordinates: self.coordinates.clone(),
            sections: split_at(&self.coordinates, &cut.junctions),
            junctions: cut.junctions.clone(),
            seams: cut.seams.clone(),
            split,
            filename: self.filename.clone(),
            name: self.name.clone(),
            precision: self.precision,
        })
    }

    /// The chord its lengths and places are given in ([`ChordFrame`]).
    pub fn chord_frame(&self) -> ChordFrame {
        ChordFrame::of(&self.coordinates)
    }

    /// What the airfoil is called ([`AirfoilData::display_name`]).
    pub fn display_name(&self) -> &str {
        display_name(&self.filename, &self.name)
    }

    /// The file name, else the name ([`AirfoilData::file_base`]).
    pub fn file_base(&self) -> &str {
        file_base(&self.filename, &self.name)
    }

    /// The first line of its file, where that says more than its file
    /// name does.
    pub fn description(&self) -> Option<&str> {
        description(&self.filename, &self.name)
    }
}

/// Where an outline was cut into sections: where each junction is and what
/// it is. A run keeps the cut it was fitted on, so that it is drawn and
/// measured on its own sections whatever is fitted after it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cut {
    pub junctions: Vec<Place>,
    pub seams: Vec<Seam>,
}

impl Cut {
    /// A cut whose junctions are on the points of these indices.
    pub fn on_points(indices: Vec<usize>, seams: Vec<Seam>) -> Self {
        Cut { junctions: indices.into_iter().map(Place::Point).collect(), seams }
    }

    /// The cut of the outline's points placed by `map`: an inserted
    /// junction's point goes with them, one on a point keeps its index.
    pub fn place(&mut self, map: impl Fn(Vec2) -> Vec2) {
        for junction in &mut self.junctions {
            if let Place::Inserted { point, .. } = junction {
                *point = map(*point);
            }
        }
    }

    /// Checks the junctions against an outline of these points: one seam
    /// each, each inside the outline (on a point that is not its first or
    /// last, or inserted between two of its points that are not one, at a
    /// finite point), in order along it.
    fn check_points(&self, coordinates: &[Vec2]) -> Result<()> {
        let points = coordinates.len();
        if self.seams.len() != self.junctions.len() {
            bail!("it has {} junctions but {} seams", self.junctions.len(), self.seams.len());
        }
        for (k, place) in self.junctions.iter().enumerate() {
            match *place {
                // Not j + 1 >= points: a file may give the largest index,
                // which has no successor where usize is 32 bits (the browser).
                Place::Point(j) if j == 0 || j >= points.saturating_sub(1) => {
                    bail!("junction {} is at point {j}, not inside an outline of {points} points", k + 1)
                }
                Place::Inserted { after, .. } if after >= points.saturating_sub(1) => {
                    bail!("junction {} is inserted after point {after}, not inside an outline of {points} points", k + 1)
                }
                Place::Inserted { point, .. } if !(point.x.is_finite() && point.y.is_finite()) => {
                    bail!("junction {} is inserted at a point that is not finite", k + 1)
                }
                _ => {}
            }
            // Orders below 2^31 points cannot overflow; a larger index is
            // outside every outline and refused above.
            if k > 0 && place.order() <= self.junctions[k - 1].order() {
                bail!("its junctions are not increasing");
            }
        }
        // Two points a fit takes for one (equal to rounding, as a shared
        // junction point is found): sections that end and start on them
        // share it, and are fitted and measured so, where the cut says that
        // they share none.
        let shared = shared_junctions(&split_at(coordinates, &self.junctions));
        if let Some(k) = (0..self.junctions.len()).find(|&k| shared[k] && matches!(self.junctions[k], Place::Inserted { .. })) {
            let Place::Inserted { after, .. } = self.junctions[k] else { unreachable!() };
            bail!("junction {} is inserted between points {after} and {}, which are one point", k + 1, after + 1);
        }
        Ok(())
    }

    /// Checks that it is a cut of an outline of these points for
    /// `config`: its junctions inside the outline and increasing; corners
    /// only where the settings look for them; each junction the layout's
    /// own, in order, or, of a project written while corners cut the
    /// outline themselves, a corner beside the layout's junctions. A cut
    /// of now has the layout's junctions exactly: one fewer than the
    /// sections.
    pub fn check(&self, points: &[Vec2], config: &SplineConfig) -> Result<()> {
        self.check_points(points)?;
        if !config.split_at_corners {
            if let Some(k) = self.seams.iter().position(|s| s.corner) {
                bail!("junction {} is a corner, but the settings do not look for corners", k + 1);
            }
        }
        // A corner is one of the points.
        if let Some(k) = (0..self.seams.len()).find(|&k| self.seams[k].corner && matches!(self.junctions[k], Place::Inserted { .. })) {
            bail!("junction {} is a corner, but is inserted between points", k + 1);
        }
        let layout = config.num_sections.saturating_sub(1);
        let of_now = self.seams.iter().enumerate().all(|(k, s)| s.layout == Some(k));
        if of_now && self.seams.len() == layout {
            return Ok(());
        }
        let mut last = None;
        for (k, seam) in self.seams.iter().enumerate() {
            match seam.layout {
                None if !seam.corner => bail!("junction {} is neither a junction of the layout nor a corner", k + 1),
                None => {}
                Some(i) if i >= layout => bail!("junction {} is junction {} of a layout of {} sections", k + 1, i + 1, config.num_sections),
                Some(i) if last.is_some_and(|l| i <= l) => bail!("its junctions of the layout are not in order"),
                Some(i) => last = Some(i),
            }
        }
        Ok(())
    }
}

/// Airfoil coordinates with their split into sections.
#[derive(Debug, Clone, PartialEq)]
pub struct AirfoilData {
    pub coordinates: Vec<Vec2>,
    /// The points of each section ([`split_at`]): sections share the point
    /// of a junction on a point, and none at an inserted junction.
    pub sections: Vec<Vec<Vec2>>,
    /// Where each junction is.
    pub junctions: Vec<Place>,
    /// What each junction is: whether it sits on a corner.
    pub seams: Vec<Seam>,
    /// How the sections were cut.
    pub split: Split,
    /// File name without directory and suffix ("" for pasted or created data).
    pub filename: String,
    pub name: String,
    /// Decimal places of the coordinates.
    pub precision: i32,
}

/// `sections` cut at `junctions` ([`split_at`]) as a fit joins them: an
/// inserted junction's point ends one section and starts the next, as a
/// shared point does.
pub fn joined(sections: &[Vec<Vec2>], junctions: &[Place]) -> Vec<Vec<Vec2>> {
    let mut sections = sections.to_vec();
    for (k, place) in junctions.iter().enumerate() {
        if let (Place::Inserted { point, .. }, true) = (place, k + 1 < sections.len()) {
            sections[k].push(*point);
            sections[k + 1].insert(0, *point);
        }
    }
    sections
}

impl AirfoilData {
    /// The coordinates cut as `split` says: a section count for its layout
    /// alone, or a [`Split`] (a configuration's: `SplineConfig::split`). The
    /// corners are read with the coordinates' `precision`.
    pub fn new(coordinates: Vec<Vec2>, split: impl Into<Split>, filename: &str, name: &str, precision: i32) -> Result<Self> {
        let split = split.into();
        let (sections, junctions, seams) = cut_into_sections(&coordinates, split, Some(precision))?;
        Ok(AirfoilData { coordinates, sections, junctions, seams, split, filename: filename.into(), name: name.into(), precision })
    }

    /// The sections as a fit joins them: an inserted junction's point ends
    /// one section and starts the next, as a shared point does. It is none
    /// of the airfoil's points.
    pub fn joined_sections(&self) -> Vec<Vec<Vec2>> {
        joined(&self.sections, &self.junctions)
    }

    /// The nose as the airfoil is cut: of an even layout its junction at
    /// the leading edge (the middle one of the layout), which is where the
    /// cut it was fitted on put the leading edge (the first listed of two
    /// points that tie, of a run imported from formats 1 and 2); else the
    /// leading edge as an outline is cut at it now ([`side_of_place`]).
    pub fn nose(&self) -> Place {
        nose_of_cut(&self.coordinates, &self.junctions, &self.seams, self.split.sections)
    }

    /// The side a place of the outline is on, beside the nose as the
    /// airfoil is cut ([`Self::nose`]): a junction at the nose is the
    /// nose, whichever rule placed it. The upper side is before the nose
    /// of points listed counterclockwise, after it of points listed
    /// clockwise ([`side_of`]).
    pub fn side_of(&self, place: &Place) -> Side {
        side_beside(&self.coordinates, &self.nose(), place)
    }

    /// The point junction `k` is on.
    pub fn junction_point(&self, k: usize) -> Option<Vec2> {
        let place = self.junctions.get(k)?;
        match *place {
            Place::Point(i) => self.coordinates.get(i).copied(),
            Place::Inserted { point, .. } => Some(point),
        }
    }

    /// Sections of the airfoil: those of the layout (in an airfoil of a
    /// project written while corners cut the outline themselves, one more
    /// for every corner beside the layout's junctions).
    pub fn num_sections(&self) -> usize {
        self.sections.len()
    }

    /// The same airfoil cut another way.
    pub fn resplit(&self, split: impl Into<Split>) -> Result<Self> {
        Self::new(self.coordinates.clone(), split, &self.filename, &self.name, self.precision)
    }

    /// Whether each section has a corner at one of its ends.
    pub fn at_corner(&self) -> Vec<bool> {
        let corner = |j: Option<&Seam>| j.is_some_and(|s| s.corner);
        (0..self.sections.len()).map(|i| corner(i.checked_sub(1).and_then(|k| self.seams.get(k))) || corner(self.seams.get(i))).collect()
    }

    /// The airfoil normalized and aligned on `chord` ([`Chord::place`]):
    /// its points, its sections and its inserted junctions mapped by the
    /// one similarity that puts the chord's leading edge on (0, 0) and its
    /// trailing edge on (1, 0); the cut keeps its indices. The decimals
    /// scale with the points ([`crate::io::scaled_precision`]), as
    /// Normalize scales them. What a run whose curve is transformed is
    /// shown and measured on ([`crate::project::Run::transform`]).
    pub fn transformed(&self, chord: &Chord) -> AirfoilData {
        let map = |p: &Vec2| chord.place(*p);
        let mut cut = self.cut();
        cut.place(|p| chord.place(p));
        AirfoilData {
            coordinates: self.coordinates.iter().map(map).collect(),
            sections: self.sections.iter().map(|s| s.iter().map(map).collect()).collect(),
            junctions: cut.junctions,
            seams: cut.seams,
            split: self.split,
            filename: self.filename.clone(),
            name: self.name.clone(),
            precision: crate::io::scaled_precision(self.precision, 1.0 / chord.length()),
        }
    }

    /// The outline, uncut.
    pub fn outline(&self) -> Outline {
        Outline { coordinates: self.coordinates.clone(), filename: self.filename.clone(), name: self.name.clone(), precision: self.precision }
    }

    /// The chord its lengths and places are given in ([`ChordFrame`]).
    pub fn chord_frame(&self) -> ChordFrame {
        ChordFrame::of(&self.coordinates)
    }

    /// Where it is cut.
    pub fn cut(&self) -> Cut {
        Cut { junctions: self.junctions.clone(), seams: self.seams.clone() }
    }

    /// The file name, else the name ("" without either): what default
    /// file names are made from.
    pub fn file_base(&self) -> &str {
        file_base(&self.filename, &self.name)
    }

    /// What the airfoil is called: its file name (a file is named after
    /// its airfoil; its first line, the `name`, says anything about it),
    /// else its name, else `Airfoil`.
    pub fn display_name(&self) -> &str {
        display_name(&self.filename, &self.name)
    }

    /// The first line of its file, where that says more than its file
    /// name does.
    pub fn description(&self) -> Option<&str> {
        description(&self.filename, &self.name)
    }

    /// Point counts per section in Python list form: `[81, 81]`.
    pub fn section_sizes(&self) -> String {
        let sizes: Vec<String> = self.sections.iter().map(|s| s.len().to_string()).collect();
        format!("[{}]", sizes.join(", "))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An airfoil is called by its file; the first line of the file is
    /// what the file says of it, and the name of an airfoil without a file.
    #[test]
    fn an_airfoil_is_called_by_its_file() {
        let points = bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(11);
        let named = |filename: &str, name: &str| AirfoilData::new(points.clone(), 2, filename, name, 6).unwrap();
        let read = named("as5045", "AS5045 (15%) | Ref: http://www.krnet.org/as504x/");
        assert_eq!((read.display_name(), read.description()), ("as5045", Some("AS5045 (15%) | Ref: http://www.krnet.org/as504x/")));
        assert_eq!(read.file_base(), "as5045");
        // A file without a first line of its own says nothing more.
        assert_eq!((named("as5045", "as5045").display_name(), named("as5045", "as5045").description()), ("as5045", None));
        assert_eq!((named("as5045", "").display_name(), named("as5045", "").description()), ("as5045", None));
        // Pasted: no file.
        assert_eq!((named("", "Pasted airfoil").display_name(), named("", "Pasted airfoil").description()), ("Pasted airfoil", None));
        assert_eq!(named("", "").display_name(), "Airfoil");
    }
    use bspline_varpro::airfoil::Naca4;

    /// An outline is at unit chord (x is x/c) where it lies from (0, 0) to
    /// (1, 0) within 5e-3: as written, or after Normalize and Align; not
    /// scaled, in percent, moved, normalized but turned, or without a chord.
    #[test]
    fn an_outline_is_at_unit_chord_only_from_0_0_to_1_0() {
        use crate::io::{LoadFrame, Placement};
        let unit = Naca4::new("2412", true).unwrap().points(41);
        let (sin, cos) = 5f64.to_radians().sin_cos();
        let map = |f: &dyn Fn(Vec2) -> Vec2| unit.iter().map(|&p| f(p)).collect::<Vec<_>>();
        let turned = map(&|p| Vec2::new(250.0 * (p.x * cos - p.y * sin) + 40.0, 250.0 * (p.x * sin + p.y * cos) - 15.0));
        assert!(ChordFrame::at_unit_chord(&unit));
        assert!(ChordFrame::at_unit_chord(&map(&|p| p + Vec2::new(0.002, -0.001))), "within 5e-3");
        for (what, points) in [("percent", map(&|p| p * 100.0)), ("moved", map(&|p| p + Vec2::new(0.1, 0.0))), ("turned", turned.clone())] {
            assert!(!ChordFrame::at_unit_chord(&points), "{what}");
        }
        let placed = |frame: LoadFrame| {
            let placement = Placement::of(&turned, frame);
            turned.iter().map(|&p| placement.apply(p)).collect::<Vec<_>>()
        };
        assert!(!ChordFrame::at_unit_chord(&placed(LoadFrame { normalize: true, align: false })), "normalized, still turned");
        assert!(ChordFrame::at_unit_chord(&placed(LoadFrame { normalize: true, align: true })));
        // An arc has no chord.
        let arc: Vec<Vec2> = (0..=20).map(|k| f64::from(k) * std::f64::consts::PI / 20.0).map(|t| Vec2::new(t.cos(), t.sin())).collect();
        assert!(!ChordFrame::at_unit_chord(&arc));
        // A cambered section as its designer drew it: its farthest point
        // lies more than 5e-3 above (0, 0), but its foremost x is 0 and its
        // trailing edge at (1, 0), so its axes say x/c; moved by 0.1, not.
        let cambered = Naca4::new("4424", true).unwrap().points(61);
        assert!(Chord::of(&cambered).unwrap().leading.y > 5e-3, "{:?}", Chord::of(&cambered));
        assert!(ChordFrame::at_unit_chord(&cambered));
        let moved: Vec<Vec2> = cambered.iter().map(|p| p + Vec2::new(0.1, 0.0)).collect();
        assert!(!ChordFrame::at_unit_chord(&moved));
    }

    /// Places are along the true chord, at unit chord too: the leading edge
    /// (the point farthest from the trailing-edge midpoint) is at x/c 0
    /// exactly and the trailing edge at 1, on a cambered section whose
    /// farthest point lies off its designer's (0, 0), whatever its units.
    /// Its lengths are per that chord.
    #[test]
    fn places_are_along_the_true_chord() {
        for code in ["0012", "2412", "4415", "4424", "6418"] {
            let unit = Naca4::new(code, true).unwrap().points(61);
            for points in [unit.clone(), unit.iter().map(|p| p * 250.0 + Vec2::new(30.0, -5.0)).collect()] {
                let chord = Chord::of(&points).unwrap();
                let frame = ChordFrame::of(&points);
                assert_eq!(frame.along(chord.leading), 0.0, "{code}");
                assert!((frame.along(chord.trailing) - 1.0).abs() < 1e-15, "{code}");
                assert_eq!(frame.length, chord.length(), "{code}");
                assert_eq!(frame.per_chord(chord.length()), 1.0, "{code}");
            }
        }
    }

    /// The points junctions are on; none is inserted.
    pub fn indices(places: &[Place]) -> Vec<usize> {
        places
            .iter()
            .map(|p| match *p {
                Place::Point(i) => i,
                Place::Inserted { .. } => panic!("an inserted junction: {places:?}"),
            })
            .collect()
    }

    /// An airfoil cut at every clear corner of its points, wherever it is:
    /// as projects written while corners cut the outline themselves keep
    /// theirs. A layout junction gave way to the nearest corner (the first
    /// of two as near) within two points of it, or so near that the section
    /// between them would have had fewer than `split.least` points; every
    /// other corner was one section more.
    pub fn cut_at_every_corner(points: Vec<Vec2>, split: Split, filename: &str, name: &str) -> AirfoilData {
        let found = clear_corners(&points, None);
        let (_, layout) = split_by(&points, split.sections, Ties::First).unwrap();
        let gives_way = |distance: usize| distance <= 2 || distance + 1 < split.least;
        let mut seams: std::collections::BTreeMap<usize, Seam> = found.iter().map(|&c| (c, Seam { corner: true, layout: None })).collect();
        for (k, place) in layout.iter().enumerate() {
            let Place::Point(j) = *place else { unreachable!("the first of tied points") };
            match found.iter().copied().filter(|c| gives_way(c.abs_diff(j))).min_by_key(|c| c.abs_diff(j)) {
                Some(corner) => {
                    seams.get_mut(&corner).unwrap().layout.get_or_insert(k);
                }
                None => {
                    seams.insert(j, Seam { corner: false, layout: Some(k) });
                }
            }
        }
        let junctions: Vec<Place> = seams.keys().map(|&j| Place::Point(j)).collect();
        let sections = split_at(&points, &junctions);
        let seams = seams.into_values().collect();
        AirfoilData { coordinates: points, sections, junctions, seams, split, filename: filename.into(), name: name.into(), precision: 5 }
    }

    /// A diamond: four straight sides, a corner at the nose and one in the
    /// middle of each side of it (x 0.5). (Its heights have decimals enough
    /// to show the corners: rounding explains none of the turn.)
    pub fn diamond() -> Vec<Vec2> {
        let xs: Vec<f64> = (0..=200).map(|i| 1.0 - i as f64 * 0.005).collect();
        let half = |x: f64| 0.2071 * x.min(1.0 - x);
        xs.iter().map(|&x| Vec2::new(x, half(x))).chain(xs.iter().rev().skip(1).map(|&x| Vec2::new(x, -half(x)))).collect()
    }

    /// A wedge outline: straight sides meeting at the nose, `step` apart in x,
    /// with a flap-like kink at x = `kink` on the lower side when given.
    pub fn wedge(step: f64, kink: Option<f64>) -> Vec<Vec2> {
        let xs: Vec<f64> = (0..=(1.0 / step).round() as usize).map(|i| 1.0 - i as f64 * step).collect();
        let half = |x: f64| 0.1 * x.min(1.0 - x) + 0.02 * x;
        let lower = |x: f64| -half(x) - kink.map_or(0.0, |k| 0.5 * (x - k).max(0.0));
        xs.iter().map(|&x| Vec2::new(x, half(x))).chain(xs.iter().rev().skip(1).map(|&x| Vec2::new(x, lower(x)))).collect()
    }

    /// Saratov: 29 points, a round nose and a ridge at x 0.4 on the lower
    /// side.
    pub fn saratov() -> Vec<Vec2> {
        let xs = [1.0, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.15, 0.1, 0.05, 0.025, 0.0125, 0.0];
        let top = [0.0, 0.0285, 0.055, 0.0775, 0.097, 0.1135, 0.125, 0.1175, 0.097, 0.08275, 0.0675, 0.04625, 0.03063, 0.02031, 0.0];
        let bottom = [-0.01469, -0.01938, -0.02175, -0.0205, -0.00925, 0.005, 0.0355, 0.07, 0.0625, 0.05, 0.0375, 0.025, 0.0125, 0.0];
        let lower_xs = [0.0125, 0.025, 0.05, 0.1, 0.15, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
        xs.iter().zip(top).map(|(&x, y)| Vec2::new(x, y)).chain(lower_xs.iter().zip(bottom).map(|(&x, y)| Vec2::new(x, y))).collect()
    }

    /// A nose cut off straight (as rc0864c): smooth surfaces ending in a
    /// short face of three points, a corner at each end of it.
    pub fn cut_nose() -> Vec<Vec2> {
        let xs: Vec<f64> = (0..=125).map(|i| 1.0 - i as f64 * 0.008).collect();
        let half = |x: f64| 0.004 * (1.0 - x) + 0.1 * x * (1.0 - x);
        let upper = xs.iter().map(|&x| Vec2::new(x, half(x)));
        let lower = xs.iter().rev().map(|&x| Vec2::new(x, -half(x)));
        upper.chain([Vec2::new(-0.0002, 0.0)]).chain(lower).collect()
    }

    #[test]
    fn splits() {
        let pts = Naca4::new("2412", true).unwrap().points(81);
        let (s, j) = split_into_sections(&pts, 2).unwrap();
        assert_eq!((s[0].len(), s[1].len(), j), (81, 81, vec![Place::Point(80)]));
        let (s, j) = split_into_sections(&pts, 3).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s.iter().map(Vec::len).sum::<usize>(), 161 + 2);
        assert!(indices(&j)[0] < indices(&j)[1]);
        let (s, j) = split_into_sections(&pts, 4).unwrap();
        assert_eq!(s.len(), 4);
        assert_eq!(j[1], Place::Point(80));
        assert_eq!(split_into_sections(&pts, 1).unwrap().0.len(), 1);
        assert_eq!(split_into_sections(&pts[..3], 3).unwrap_err().0, "Need at least 4 points for 3 sections, got 3");
    }

    /// The section count alone places the junctions. With corners, a
    /// junction that sits on a corner of the data is a corner; a corner
    /// without a junction on it changes nothing.
    #[test]
    fn a_junction_on_a_corner_is_a_corner() {
        let cut = |pts: &[Vec2], sections: usize| {
            let (s, j, seams) = cut_into_sections(pts, Split::at_corners(sections, 0), None).unwrap();
            assert_eq!((s.len(), seams.len()), (sections, sections - 1));
            assert!(s.windows(2).all(|w| w[0].last() == w[1].first()));
            // The junctions of the count, each the layout's own.
            assert_eq!(j, split_into_sections(pts, sections).unwrap().1);
            assert!(seams.iter().enumerate().all(|(k, s)| s.layout == Some(k)));
            (indices(&j), seams.iter().map(|s| s.corner).collect::<Vec<bool>>())
        };
        // A sharp nose: the leading-edge junction of two sections sits on
        // it. One section has no junction, three have none there.
        let sharp = wedge(0.005, None);
        let le = sharp.iter().position(|p| p.x == 0.0).unwrap();
        assert_eq!((leading_edge(&sharp).unwrap(), clear_corners(&sharp, None)), (Place::Point(le), vec![le]));
        assert_eq!(cut(&sharp, 2), (vec![le], vec![true]));
        assert_eq!(cut(&sharp, 1), (vec![], vec![]));
        assert_eq!(cut(&sharp, 3).1, [false, false]);
        assert_eq!(cut(&sharp, 4).1, [false, true, false]);
        // Any corner a junction sits on, not the nose alone: a diamond's
        // four sections meet at its three corners.
        let diamond = diamond();
        assert_eq!(clear_corners(&diamond, None), [100, 200, 300]);
        assert_eq!(cut(&diamond, 4), (vec![100, 200, 300], vec![true, true, true]));
        assert_eq!(cut(&diamond, 2), (vec![200], vec![true]));
        assert_eq!(cut(&diamond, 3).1, [false, false]);
        // A corner without a junction on it: a flap's kink and a step
        // behind a sharp nose, a ridge behind a round one (Saratov; with
        // four sections a junction is a point from the ridge, not on it), a
        // nose cut off straight (a corner a point each side of the nose).
        for kink in [0.75, 0.02] {
            let kinked = wedge(0.005, Some(kink));
            assert_eq!(clear_corners(&kinked, None).len(), 2, "{kink}");
            assert_eq!(cut(&kinked, 2), (vec![le], vec![true]), "{kink}");
        }
        let saratov = saratov();
        let (nose, ridge) = (14, 22);
        assert_eq!(clear_corners(&saratov, None), [ridge]);
        assert_eq!(cut(&saratov, 2), (vec![nose], vec![false]));
        let four = cut(&saratov, 4);
        assert_eq!((four.0[1], four.0[2].abs_diff(ridge), four.1), (nose, 1, vec![false, false, false]));
        let blunt = cut_nose();
        let le = indices(&[leading_edge(&blunt).unwrap()])[0];
        assert_eq!((blunt[le].x, clear_corners(&blunt, None)), (-0.0002, vec![le - 1, le + 1]));
        assert_eq!(cut(&blunt, 2), (vec![le], vec![false]));
        // Any count: a junction is a corner exactly when it sits on one.
        for pts in [&sharp, &diamond, &saratov, &blunt, &wedge(0.005, Some(0.02)), &wedge(0.005, Some(0.75))] {
            let found = clear_corners(pts, None);
            for sections in 1..=8 {
                let (j, corner) = cut(pts, sections);
                assert!(j.iter().zip(&corner).all(|(i, c)| *c == found.contains(i)), "{sections}: {j:?} {found:?}");
            }
        }
        // Without asking for corners: none is one.
        for sections in 1..=5 {
            let plain = split_into_sections(&sharp, sections).unwrap();
            let seams: Vec<Seam> = (0..sections - 1).map(|k| Seam { corner: false, layout: Some(k) }).collect();
            assert_eq!(cut_into_sections(&sharp, sections.into(), None).unwrap(), (plain.0, plain.1, seams));
        }
    }

    /// An outline cut where a cut says is the airfoil that cut was taken
    /// from, of now or of a project written while corners cut the outline
    /// themselves: the stored junctions are used as they are.
    #[test]
    fn with_cut_equals_cut_into_sections() {
        let naca = Naca4::new("2412", true).unwrap().points(81);
        for points in [naca, wedge(0.005, None), wedge(0.005, Some(0.75)), diamond(), saratov(), cut_nose()] {
            let outline = Outline { coordinates: points.clone(), filename: "f".into(), name: "n".into(), precision: 5 };
            for sections in 1..=6 {
                for split in [Split::from(sections), Split::at_corners(sections, 0)] {
                    let a = outline.cut(split).unwrap();
                    assert_eq!(a.outline(), outline);
                    assert_eq!(outline.with_cut(&a.cut(), split).unwrap(), a, "{sections} {split:?}");
                    let config = SplineConfig { num_sections: sections, split_at_corners: split.corners, ..Default::default() };
                    assert_eq!(a.cut().check(&points, &config), Ok(()), "{sections} {split:?}");
                }
            }
            for sections in 1..=4 {
                let legacy = cut_at_every_corner(points.clone(), Split::at_corners(sections, 0), "f", "n");
                assert_eq!(outline.with_cut(&legacy.cut(), legacy.split).unwrap(), legacy, "{sections}");
                let config = SplineConfig { num_sections: sections, ..Default::default() };
                assert_eq!(legacy.cut().check(&points, &config), Ok(()), "{sections}");
            }
        }
    }

    /// A cut that is none of an outline for its settings is refused, and
    /// is not used.
    #[test]
    fn cuts_are_checked() {
        let outline = Outline { coordinates: wedge(0.005, None), filename: "".into(), name: "".into(), precision: 5 };
        let n = outline.coordinates.len();
        let (plain, corner) = (|k| Seam { corner: false, layout: Some(k) }, |k| Seam { corner: true, layout: k });
        let cut = |junctions: Vec<usize>, seams: Vec<Seam>| Cut { junctions: junctions.into_iter().map(Place::Point).collect(), seams };
        let config = |sections: usize, corners: bool| SplineConfig { num_sections: sections, split_at_corners: corners, ..Default::default() };
        let said = |c: &Cut, sections: usize, corners: bool| c.check(&outline.coordinates, &config(sections, corners)).map_err(|e| e.0);
        assert_eq!(said(&cut(vec![200], vec![corner(Some(0))]), 2, true), Ok(()));
        assert_eq!(said(&cut(vec![], vec![]), 1, false), Ok(()));
        let out = cut(vec![n - 1], vec![plain(0)]);
        assert_eq!(said(&out, 2, true), Err(format!("junction 1 is at point {}, not inside an outline of {n} points", n - 1)));
        assert_eq!(outline.with_cut(&out, Split::from(2)).unwrap_err().0, format!("junction 1 is at point {}, not inside an outline of {n} points", n - 1));
        assert_eq!(said(&cut(vec![0], vec![plain(0)]), 2, true).unwrap_err(), format!("junction 1 is at point 0, not inside an outline of {n} points"));
        assert_eq!(said(&cut(vec![200, 100], vec![plain(0), plain(1)]), 3, true).unwrap_err(), "its junctions are not increasing");
        assert_eq!(said(&cut(vec![200], vec![]), 2, true).unwrap_err(), "it has 1 junctions but 0 seams");
        assert_eq!(said(&cut(vec![200], vec![corner(Some(0))]), 2, false).unwrap_err(), "junction 1 is a corner, but the settings do not look for corners");
        assert_eq!(said(&cut(vec![200], vec![plain(1)]), 2, true).unwrap_err(), "junction 1 is junction 2 of a layout of 2 sections");
        assert_eq!(said(&cut(vec![200], vec![corner(Some(0))]), 3, true), Ok(()), "one corner took two junctions of the layout");
        assert_eq!(said(&cut(vec![100, 200], vec![plain(1), corner(Some(0))]), 3, true).unwrap_err(), "its junctions of the layout are not in order");
        assert_eq!(said(&cut(vec![100, 200], vec![plain(0), Seam { corner: false, layout: None }]), 3, true).unwrap_err(), "junction 2 is neither a junction of the layout nor a corner");
        assert_eq!(said(&cut(vec![100, 200, 300], vec![plain(0), corner(None), plain(1)]), 3, true), Ok(()));
        // An inserted junction: between two points inside the outline that
        // are not one, at a finite point, in order with the rest, never a
        // corner.
        let inserted = |after: usize, x: f64| Place::Inserted { after, point: Vec2::new(x, 0.0) };
        let with = |junctions: Vec<Place>, seams: Vec<Seam>| Cut { junctions, seams };
        assert_eq!(said(&with(vec![inserted(199, 0.0)], vec![plain(0)]), 2, true), Ok(()));
        assert_eq!(said(&with(vec![inserted(0, 0.0)], vec![plain(0)]), 2, false), Ok(()));
        assert_eq!(said(&with(vec![inserted(n - 2, 0.0)], vec![plain(0)]), 2, false), Ok(()));
        assert_eq!(
            said(&with(vec![inserted(n - 1, 0.0)], vec![plain(0)]), 2, false).unwrap_err(),
            format!("junction 1 is inserted after point {}, not inside an outline of {n} points", n - 1)
        );
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(said(&with(vec![inserted(199, x)], vec![plain(0)]), 2, false).unwrap_err(), "junction 1 is inserted at a point that is not finite");
        }
        // Between two points that are one (a point listed twice, or two a
        // fit takes for one): the sections would share it, and a fit and its
        // report would count the points past it one off.
        let mut twice = outline.clone();
        twice.coordinates.insert(150, twice.coordinates[150]);
        let refused = "junction 2 is inserted between points 150 and 151, which are one point";
        let one = with(vec![Place::Point(100), inserted(150, 0.0)], vec![plain(0), plain(1)]);
        assert_eq!(one.check(&twice.coordinates, &config(3, false)).unwrap_err().0, refused);
        assert_eq!(twice.with_cut(&one, Split::from(3)).unwrap_err().0, refused);
        twice.coordinates[151].y += 1e-15;
        assert_eq!(one.check(&twice.coordinates, &config(3, false)).unwrap_err().0, refused);
        twice.coordinates[151].y += 1e-6;
        assert_eq!(one.check(&twice.coordinates, &config(3, false)), Ok(()));
        assert_eq!(said(&with(vec![inserted(199, 0.0)], vec![corner(Some(0))]), 2, true).unwrap_err(), "junction 1 is a corner, but is inserted between points");
        let order = |a: Place, b: Place| said(&with(vec![a, b], vec![plain(0), plain(1)]), 3, false);
        assert_eq!(order(Place::Point(199), inserted(199, 0.0)), Ok(()));
        assert_eq!(order(inserted(199, 0.0), Place::Point(200)), Ok(()));
        assert_eq!(order(inserted(199, 0.0), Place::Point(199)).unwrap_err(), "its junctions are not increasing");
        assert_eq!(order(inserted(199, 0.0), inserted(199, 0.0)).unwrap_err(), "its junctions are not increasing");
        let sections = outline.with_cut(&with(vec![inserted(199, 0.0)], vec![plain(0)]), Split::from(2)).unwrap().sections;
        assert_eq!((sections[0].len(), sections[1].len()), (200, n - 200));
    }

    /// NACA 0012 without its nose point: the two points beside the nose are
    /// exactly as far from the trailing edge, mirror images of each other.
    pub fn naca0012_without_nose() -> Vec<Vec2> {
        let mut points = Naca4::new("0012", true).unwrap().points(81);
        points.remove(80);
        assert_eq!((points[79].x, points[79].y), (points[80].x, -points[80].y));
        points
    }

    /// Points that tie for a junction meet between them: the sides of a
    /// symmetric outline without a nose point at a point inserted on its
    /// axis, which neither side holds and every point is beside. The cut is
    /// the same listed either way and mirrored, and a cut that keeps it
    /// is taken as it is; formats 1 and 2 cut at the first listed.
    #[test]
    fn points_that_tie_for_a_junction_meet_between_them() {
        let points = naca0012_without_nose();
        let n = points.len();
        let le = leading_edge(&points).unwrap();
        let Place::Inserted { after: 79, point } = le else { panic!("{le:?}") };
        assert!(point.y == 0.0 && 0.0 < point.x && point.x < points[79].x, "{point:?}");
        assert_eq!(leading_edge_by(&points, Ties::First).unwrap(), Place::Point(79));
        // Two sections: 80 points each, joined at the inserted point.
        let (sections, junctions) = split_into_sections(&points, 2).unwrap();
        assert_eq!((sections[0].len(), sections[1].len(), &junctions), (80, 80, &vec![le]));
        let joined = joined(&sections, &junctions);
        assert_eq!((joined[0].len(), joined[0][80], joined[1][0]), (81, point, point));
        assert_eq!(&joined[1][1..], &points[80..]);
        let a = AirfoilData::new(points.clone(), 2, "", "", 6).unwrap();
        assert_eq!((a.joined_sections(), a.junction_point(0)), (joined, Some(point)));
        // Every point is on a side; the inserted point is the nose.
        assert_eq!((side_of(&points, 79), side_of(&points, 80)), (Side::Upper, Side::Lower));
        assert!((0..n).all(|i| side_of(&points, i) != Side::Nose));
        assert_eq!(side_of_place(&points, &le), Side::Nose);
        // Listed the other way round and mirrored: the same cut, for any
        // count, at the same points.
        let back: Vec<Vec2> = points.iter().rev().copied().collect();
        let mirror: Vec<Vec2> = points.iter().map(|p| Vec2::new(p.x, -p.y)).collect();
        for count in 1..=6 {
            let (_, j) = split_into_sections(&points, count).unwrap();
            assert_eq!(j.iter().filter(|p| matches!(p, Place::Inserted { .. })).count(), usize::from(count % 2 == 0), "{count}");
            let (_, r) = split_into_sections(&back, count).unwrap();
            let r: Vec<Place> = r.iter().rev().map(|p| p.reversed(n)).collect();
            assert_eq!(r, j, "{count}");
            let (_, m) = split_into_sections(&mirror, count).unwrap();
            let unmirror = |p: &Place| match *p {
                Place::Inserted { after, point } => Place::Inserted { after, point: Vec2::new(point.x, -point.y) },
                p => p,
            };
            assert_eq!(m.iter().map(unmirror).collect::<Vec<_>>(), j, "{count}");
            // The sections hold every point once.
            let (s, _) = split_into_sections(&points, count).unwrap();
            let shared = j.iter().filter(|p| matches!(p, Place::Point(_))).count();
            assert_eq!(s.iter().map(Vec::len).sum::<usize>(), n + shared, "{count}");
            // A cut with an inserted junction is taken as it is.
            let outline = a.outline();
            for split in [Split::from(count), Split::at_corners(count, 0)] {
                let cut = outline.cut(split).unwrap();
                assert_eq!(outline.with_cut(&cut.cut(), split).unwrap(), cut, "{count}");
                let config = SplineConfig { num_sections: count, split_at_corners: split.corners, ..Default::default() };
                assert_eq!(cut.cut().check(&points, &config), Ok(()), "{count}");
            }
        }
        // Formats 1 and 2 cut at the first listed of the two.
        let (_, first, seams) = cut_into_sections_by(&points, 2.into(), Ties::First, None).unwrap();
        assert_eq!(first, [Place::Point(79)]);
        // An airfoil cut so (a run imported from them) has its nose there:
        // its junction is the nose, not a point of the upper side, and the
        // points beside it are on their sides of it. An airfoil cut now has
        // its nose between the two; so has one of an odd layout, whose cut
        // has no junction at the nose.
        let imported = a.outline().with_cut(&Cut { junctions: first.clone(), seams: seams.clone() }, Split::from(2)).unwrap();
        assert_eq!(imported.nose(), Place::Point(79));
        assert_eq!((imported.side_of(&first[0]), imported.side_of(&Place::Point(80))), (Side::Nose, Side::Lower));
        assert_eq!((a.nose(), a.side_of(&Place::Point(79)), side_of_place(&points, &first[0])), (le, Side::Upper, Side::Upper));
        for count in [4, 6] {
            let (_, first, seams) = cut_into_sections_by(&points, count.into(), Ties::First, None).unwrap();
            let imported = a.outline().with_cut(&Cut { junctions: first, seams }, Split::from(count)).unwrap();
            assert_eq!(imported.nose(), Place::Point(79), "{count}");
            assert_eq!(a.resplit(count).unwrap().nose(), le, "{count}");
        }
        assert_eq!(a.resplit(3).unwrap().nose(), le);
    }

    /// A tie for a junction by arc length is settled the same way: the
    /// point of the smoothest curve halfway between the two points.
    #[test]
    fn points_that_tie_by_arc_length_meet_between_them() {
        // A line bent symmetrically: halfway along it the second and third
        // points are each as near, the junction of two pieces.
        let points: Vec<Vec2> = [[0.0, 0.0], [1.0, 0.0], [2.0, 2.0], [2.0, 3.0]].iter().map(|p| Vec2::new(p[0], p[1])).collect();
        let u = arc_length_parameters(&points);
        assert_eq!((u[2] - 0.5).abs(), (0.5 - u[1]).abs(), "{u:?}");
        let places = junctions(&points, 2, Ties::Between, 1, 2 * points.len() - 3);
        assert_eq!(places, [Place::Inserted { after: 1, point: smoothest_between(&points, 1) }]);
        assert_eq!(junctions(&points, 2, Ties::First, 1, 2 * points.len() - 3), [Place::Point(1)]);
        let back: Vec<Vec2> = points.iter().rev().copied().collect();
        assert_eq!(junctions(&back, 2, Ties::Between, 1, 2 * points.len() - 3)[0].reversed(4), places[0]);
    }

    /// A tie by arc length is a tie whichever end the points are listed
    /// from, and so is every place: straight lines of steps a, b, c, d with
    /// a = c + d, halfway along exactly between the second and third point,
    /// were seen tied one way only in 2707 of 20000 while the lengths were
    /// summed from the first point and divided by their sum. Cut into 2 to
    /// 5 pieces, each is cut at the same places listed either way.
    #[test]
    fn a_tie_by_arc_length_is_one_listed_either_way() {
        let line = |x: &[f64]| x.iter().map(|&x| Vec2::new(x, 0.0)).collect::<Vec<_>>();
        let cut = |points: &[Vec2], count: usize| junctions(points, count, Ties::Between, 1, 2 * points.len() - 3);
        let both_ways = |points: &[Vec2], count: usize| {
            let n = points.len();
            let back: Vec<Vec2> = points.iter().rev().copied().collect();
            let (forward, reversed) = (cut(points, count), cut(&back, count));
            assert_eq!(reversed.iter().rev().map(|p| p.reversed(n)).collect::<Vec<_>>(), forward, "{points:?} {count}");
            forward
        };
        // Seen tied listed forward only, it was cut between the two points
        // one way and at the third the other.
        let points = line(&[0.0, 0.757758025125092, 1.3447174459173774, 1.7542308754150382, 2.1024754710424696]);
        both_ways(&points, 2);
        // A generator of steps in (0.1, 1.1).
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut step = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            0.1 + (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut inserted = 0;
        for _ in 0..20000 {
            let (b, c, d) = (step(), step(), step());
            let points = line(&[0.0, c + d, c + d + b, c + d + b + c, c + d + b + c + d]);
            for count in 2..=4 {
                inserted += both_ways(&points, count).iter().filter(|p| matches!(p, Place::Inserted { .. })).count();
            }
        }
        assert!(inserted > 1000, "{inserted}");
    }

    /// An airfoil remembers how it was cut and which sections end at a
    /// corner.
    #[test]
    fn airfoils_keep_their_cut() {
        let a = AirfoilData::new(wedge(0.005, None), Split::at_corners(4, 0), "wedge", "Wedge", 5).unwrap();
        assert_eq!((a.num_sections(), a.split), (4, Split::at_corners(4, 0)));
        assert_eq!(a.at_corner(), [false, true, true, false]);
        assert_eq!(a.sections.iter().map(Vec::len).sum::<usize>(), 401 + 3);
        let plain = a.resplit(4).unwrap();
        assert_eq!((plain.num_sections(), plain.split, plain.at_corner()), (4, Split::from(4), vec![false; 4]));
        assert_eq!(a.resplit(Split::at_corners(1, 0)).unwrap().num_sections(), 1);
    }

    /// A point's side is where the outline is cut into its sides: before
    /// the leading edge the upper side, after it the lower, the leading
    /// edge itself the nose; also where the nose is not the point of least
    /// x (the cut-off nose).
    #[test]
    fn a_point_is_on_the_side_the_nose_cuts_it_to() {
        let pts = Naca4::new("2412", true).unwrap().points(81);
        let (sections, junctions) = split_into_sections(&pts, 2).unwrap();
        let nose = indices(&junctions)[0];
        assert_eq!(sections[0].len(), nose + 1);
        assert_eq!(
            (side_of(&pts, 0), side_of(&pts, nose - 1), side_of(&pts, nose), side_of(&pts, nose + 1)),
            (Side::Upper, Side::Upper, Side::Nose, Side::Lower)
        );
        assert_eq!(side_of(&pts, pts.len() - 1), Side::Lower);
        let blunt = cut_nose();
        let le = indices(&[leading_edge(&blunt).unwrap()])[0];
        assert_eq!((side_of(&blunt, le - 1), side_of(&blunt, le), side_of(&blunt, le + 1)), (Side::Upper, Side::Nose, Side::Lower));
        // An outline whose ends are the farthest from the trailing edge
        // (always both, as far from their middle): no place between them is
        // farther, and the nose is the middle of the points, where the cut
        // and the side put it whichever end is listed first. (The first of
        // the two was the nose, which the cut moved in to the second point,
        // and listed the other way round to the last but one.) Formats 1
        // and 2 still cut there.
        let d: Vec<Vec2> = [[0.0, 0.0], [0.5, 0.3], [0.8, 0.2], [0.6, -0.2], [1.0, 0.0]].iter().map(|p| Vec2::new(p[0], p[1])).collect();
        assert_eq!(leading_edge(&d).unwrap(), Place::Point(2));
        let (sections, junctions) = split_into_sections(&d, 2).unwrap();
        assert_eq!((junctions[0], sections[0].len()), (Place::Point(2), 3));
        // It runs clockwise: its first points are on the lower side (to the
        // left of the chord from the trailing edge to the nose, as an
        // airfoil's lower side is).
        assert_eq!(orientation(&d), -1.0);
        assert_eq!((side_of(&d, 1), side_of(&d, 2), side_of(&d, 3)), (Side::Lower, Side::Nose, Side::Upper));
        let back: Vec<Vec2> = d.iter().rev().copied().collect();
        assert_eq!(split_into_sections(&back, 2).unwrap().1, [Place::Point(2)]);
        assert_eq!((side_of(&back, 1), side_of(&back, 2), side_of(&back, 3)), (Side::Upper, Side::Nose, Side::Lower));
        assert_eq!(super::nose(&d, Ties::First).unwrap(), Place::Point(1));
    }

    /// A point is on the same side whichever end the points are listed
    /// from: of an airfoil listed clockwise (from the trailing edge along
    /// the lower side) the points before the nose are on the lower side.
    /// So too beside the nose of a cut, a run's ([`side_on_cut`]), and of
    /// an airfoil cut so ([`AirfoilData::side_of`]).
    #[test]
    fn a_point_is_on_its_side_listed_either_way() {
        for pts in [Naca4::new("6412", true).unwrap().points(81), naca0012_without_nose(), cut_nose()] {
            let n = pts.len();
            let back: Vec<Vec2> = pts.iter().rev().copied().collect();
            assert_eq!((orientation(&pts), orientation(&back)), (1.0, -1.0));
            let sides: Vec<Side> = (0..n).map(|i| side_of(&pts, i)).collect();
            assert_eq!(sides[0], Side::Upper);
            assert!((0..n).all(|i| side_of(&back, n - 1 - i) == sides[i]), "{sides:?}");
            for count in [2, 3, 4] {
                let a = AirfoilData::new(pts.clone(), count, "", "", 6).unwrap();
                let b = AirfoilData::new(back.clone(), count, "", "", 6).unwrap();
                let (ca, cb) = (a.cut(), b.cut());
                for i in 0..n {
                    let (here, there) = (Place::Point(i), Place::Point(n - 1 - i));
                    assert_eq!(b.side_of(&there), a.side_of(&here), "{count} {i}");
                    assert_eq!(side_on_cut(&back, Some(&cb), count, &there), a.side_of(&here), "{count} {i}");
                    assert_eq!(side_on_cut(&pts, Some(&ca), count, &here), a.side_of(&here), "{count} {i}");
                    assert_eq!(side_on_cut(&back, None, count, &there), side_of(&pts, i), "{count} {i}");
                }
            }
        }
        // A cut of formats 1 and 2, its nose on the first listed of two
        // points that tie: the nose of the run, listed either way.
        let pts = naca0012_without_nose();
        let (_, first, seams) = cut_into_sections_by(&pts, 2.into(), Ties::First, None).unwrap();
        let cut = Cut { junctions: first, seams };
        assert_eq!((side_on_cut(&pts, Some(&cut), 2, &Place::Point(79)), side_on_cut(&pts, None, 2, &Place::Point(79))), (Side::Nose, Side::Upper));
        let back: Vec<Vec2> = pts.iter().rev().copied().collect();
        let reversed = Cut { junctions: vec![Place::Point(pts.len() - 1 - 79)], seams: cut.seams.clone() };
        assert_eq!(side_on_cut(&back, Some(&reversed), 2, &Place::Point(pts.len() - 1 - 80)), Side::Lower);
    }
}
