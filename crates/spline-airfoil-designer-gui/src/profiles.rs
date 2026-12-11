//! The airfoils' profiles drawn small in the log (Logbook section 7.4):
//! each airfoil's own outline as large as its 64 x 18 box holds, drawn
//! 1.5 times as tall as true, so the shape reads and no outline is ever
//! cut, however thick or broken. A broken file stands out before any
//! number is read: a spike, a doubled outline, an open trailing edge.
//!
//! Each outline is simplified once (Ramer-Douglas-Peucker, to a third of a
//! point) and kept, so a row draws one line of a few dozen points at most.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Pos2, Rect, Shape, Stroke};
use spline_airfoil_designer::project::{AirfoilKey, ProjectAirfoil, ProjectFile};
use spline_airfoil_designer::Vec2;

use crate::theme::{size, Line};

/// What a profile's tooltip says.
pub const TOOLTIP: &str = "Each outline as large as its box holds, 1.5 times as tall as true";

/// How far a simplified outline may stray from the drawn one, in points.
const TOLERANCE: f32 = 0.33;
/// How many outlines are kept; past it the half used longest ago goes.
const KEPT: usize = 4000;

/// An outline drawn in its box: points from the box's top left, y down.
pub type Outline = Arc<[Pos2]>;

/// The kept outlines, by the airfoil they were drawn from.
#[derive(Default)]
pub struct Profiles {
    /// By the airfoil's key and where it is, with the airfoil itself: kept,
    /// it cannot be freed and its place taken by another's.
    kept: HashMap<(u32, usize), (u64, Arc<ProjectAirfoil>, Outline)>,
    clock: u64,
}

/// The airfoil of a key in a project, as it holds it.
pub fn airfoil_of(file: &ProjectFile, key: AirfoilKey) -> Option<&Arc<ProjectAirfoil>> {
    file.airfoils.binary_search_by_key(&key, |a| a.key).ok().map(|i| &file.airfoils[i])
}

impl Profiles {
    /// The outline of `airfoil`, drawn once and kept. An airfoil of another
    /// project, or put back by undo, is another airfoil: drawn anew.
    pub fn of(&mut self, airfoil: &Arc<ProjectAirfoil>) -> Outline {
        let key = (airfoil.key.0, Arc::as_ptr(airfoil) as usize);
        self.clock += 1;
        let now = self.clock;
        if let Some((used, _, outline)) = self.kept.get_mut(&key).filter(|(_, kept, _)| Arc::ptr_eq(kept, airfoil)) {
            *used = now;
            return outline.clone();
        }
        if self.kept.len() >= KEPT {
            let mut uses: Vec<u64> = self.kept.values().map(|(used, _, _)| *used).collect();
            uses.sort_unstable();
            let cut = uses[uses.len() / 2];
            self.kept.retain(|_, (used, _, _)| *used > cut);
        }
        let outline: Outline = drawn(&airfoil.outline.coordinates).into();
        self.kept.insert(key, (now, airfoil.clone(), outline.clone()));
        outline
    }
}

/// An outline as the log draws it in its `PROFILE` box: `fitted` to the
/// box less `PROFILE_INSET` all round, so the line's ink is inside the
/// box too. Points from the box's top left.
pub fn drawn(coordinates: &[Vec2]) -> Vec<Pos2> {
    let inset = size::PROFILE_INSET;
    let [w, h] = size::PROFILE;
    let room = egui::vec2(w - 2.0 * inset, h - 2.0 * inset);
    fitted(coordinates, room).into_iter().map(|q| q + egui::vec2(inset, inset)).collect()
}

/// An outline turned and moved so its chord runs from the leading edge
/// (the point farthest from the trailing edge) to the trailing edge
/// (between the first and the last point) left to right, up stretched by
/// `PROFILE_STRETCH`, and scaled as large as fits in `room`: the largest
/// scale at which both its width and its height fit, whatever reaches
/// farthest (the nose, a cambered side, a spike). From the room's left,
/// its height centred; simplified. Points from the room's top left; the
/// log's profiles and the New NACA airfoil dialog's.
pub fn fitted(coordinates: &[Vec2], room: egui::Vec2) -> Vec<Pos2> {
    let points = on_chord(coordinates, 1.0);
    let Some(first) = points.first() else { return points };
    let (low, high) = points.iter().fold((*first, *first), |(l, h), q| (l.min(*q), h.max(*q)));
    let span = high - low;
    // A chord's points run at least from 0 to 1 along it, so the width is
    // never zero; a flat outline's height is, and only the width counts.
    let scale = (room.x / span.x).min(if span.y > 0.0 { room.y / span.y } else { f32::INFINITY });
    let middle = (low.y + high.y) / 2.0;
    let points: Vec<Pos2> = points.iter().map(|q| egui::pos2((q.x - low.x) * scale, (q.y - middle) * scale + room.y / 2.0)).collect();
    simplified(&points, TOLERANCE)
}

/// The points of an outline on a chord `width` long from the origin,
/// up stretched by `PROFILE_STRETCH`, y down.
fn on_chord(coordinates: &[Vec2], width: f32) -> Vec<Pos2> {
    let (Some(first), Some(last)) = (coordinates.first(), coordinates.last()) else { return Vec::new() };
    let trailing = Vec2::new((first.x + last.x) / 2.0, (first.y + last.y) / 2.0);
    let distance = |q: &Vec2| (q.x - trailing.x).hypot(q.y - trailing.y);
    let Some(leading) = coordinates.iter().copied().max_by(|a, b| distance(a).total_cmp(&distance(b))) else { return Vec::new() };
    let chord = Vec2::new(trailing.x - leading.x, trailing.y - leading.y);
    let length2 = chord.x * chord.x + chord.y * chord.y;
    if !(length2 > 0.0 && length2.is_finite()) {
        return Vec::new();
    }
    coordinates
        .iter()
        .map(|q| {
            let (dx, dy) = (q.x - leading.x, q.y - leading.y);
            let along = (dx * chord.x + dy * chord.y) / length2;
            let up = (chord.x * dy - chord.y * dx) / length2;
            egui::pos2(along as f32 * width, -(up as f32) * width * size::PROFILE_STRETCH)
        })
        .filter(|q| q.x.is_finite() && q.y.is_finite())
        .collect()
}

/// Ramer-Douglas-Peucker: the points of `line` that keep it within
/// `tolerance` of itself, the ends always.
fn simplified(line: &[Pos2], tolerance: f32) -> Vec<Pos2> {
    if line.len() < 3 {
        return line.to_vec();
    }
    let mut keep = vec![false; line.len()];
    keep[0] = true;
    keep[line.len() - 1] = true;
    let mut spans = vec![(0, line.len() - 1)];
    while let Some((a, b)) = spans.pop() {
        let (p, q) = (line[a], line[b]);
        let d = q - p;
        let length = d.length();
        let off = |r: Pos2| if length > 0.0 { (d.x * (r.y - p.y) - d.y * (r.x - p.x)).abs() / length } else { r.distance(p) };
        let farthest = (a + 1..b).map(|k| (k, off(line[k]))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((k, _)) = farthest.filter(|(_, far)| *far > tolerance) {
            keep[k] = true;
            spans.push((a, k));
            spans.push((k, b));
        }
    }
    line.iter().zip(keep).filter(|(_, k)| *k).map(|(q, _)| *q).collect()
}

/// How wide an outline drawn in its box stands, its insets included: the
/// box's width for most, less for one its height limits (a thick or a
/// spiked section). Centred over a name, an outline is centred by this,
/// not by its box.
pub fn width(outline: &[Pos2]) -> f32 {
    outline.iter().map(|q| q.x).fold(0.0, f32::max) + size::PROFILE_INSET
}

/// Draws an outline in `rect` (the profile's box). It lies inside the box,
/// its line too, so nothing cuts it.
pub fn paint(painter: &egui::Painter, rect: Rect, outline: &[Pos2], color: egui::Color32) {
    if outline.len() < 2 {
        return;
    }
    let origin = rect.min;
    let points: Vec<Pos2> = outline.iter().map(|q| origin + q.to_vec2()).collect();
    painter.add(Shape::line(points, Stroke::new(Line::Thin.width(), color)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A NACA 2412 is as long as its box holds inside its line (12 % of
    /// the chord, 1.5 times as tall, is less than the box's height), about
    /// 11.5 points thick, its height centred, its upper side up, in far
    /// fewer points.
    #[test]
    fn an_outline_is_as_large_as_its_box_holds() {
        let [w, h] = size::PROFILE;
        let m = size::PROFILE_INSET;
        let points = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(161);
        let drawn = drawn(&points);
        let xs = drawn.iter().map(|q| q.x);
        let (left, right) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
        assert!((left - m).abs() < 0.01 && (right - (w - m)).abs() < 0.05, "{left} {right}");
        let ys = drawn.iter().map(|q| q.y);
        let (top, bottom) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
        assert!((bottom - top - 0.1235 * 1.5 * (w - 2.0 * m)).abs() < 1.0, "{top} {bottom}");
        assert!(((top + bottom) / 2.0 - h / 2.0).abs() < 0.01, "centred: {top} {bottom}");
        let nose = drawn.iter().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
        assert!(nose.y > h / 2.0 + 0.5, "the upper side is up: the nose {} is below the middle", nose.y);
        assert!(drawn.len() < 40 && drawn.len() >= 10, "{} points", drawn.len());
        // Scaled, moved and turned, an outline draws the same.
        let turned: Vec<Vec2> = points.iter().map(|q| Vec2::new(3.0 + 2.0 * (q.x * 0.8 - q.y * 0.6), -1.0 + 2.0 * (q.x * 0.6 + q.y * 0.8))).collect();
        let again = super::drawn(&turned);
        assert_eq!(again.len(), drawn.len());
        assert!(again.iter().zip(&drawn).all(|(a, b)| a.distance(*b) < 1e-3));
    }

    /// Each outline has its own scale, the largest at which it fits: a
    /// thin, a cambered, a thick and a spiked outline (up, and out past
    /// the trailing edge) all lie inside the box with their line, and
    /// each reaches across the box or from its top to its bottom.
    #[test]
    fn every_outline_and_its_line_lie_inside_the_box() {
        let [w, h] = size::PROFILE;
        let m = size::PROFILE_INSET;
        let naca = |code: &str| spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new(code, true).unwrap().points(161);
        let mut spiked = naca("0012");
        spiked[40].y += 0.4;
        let mut long = naca("2412");
        long[20].x += 0.3;
        let outlines = [("0012", naca("0012")), ("4415", naca("4415")), ("0021", naca("0021")), ("spiked up", spiked), ("spiked out", long)];
        for (name, points) in outlines {
            let d = drawn(&points);
            assert!(d.len() >= 3, "{name}");
            let e = 1e-3;
            assert!(d.iter().all(|q| q.x - m >= -e && q.x + m <= w + e && q.y - m >= -e && q.y + m <= h + e), "{name}: {d:?}");
            let (low, high) = d.iter().fold((d[0], d[0]), |(l, hi), q| (l.min(*q), hi.max(*q)));
            assert!((low.x - m).abs() < 0.35, "{name} starts at the box's left: {}", low.x);
            assert!(((low.y + high.y) / 2.0 - h / 2.0).abs() < 0.35, "{name} is centred: {} {}", low.y, high.y);
            let across = (high.x - (w - m)).abs() < 0.35;
            let tall = (low.y - m).abs() < 0.35 && (high.y - (h - m)).abs() < 0.35;
            assert!(across || tall, "{name} is as large as fits: {low:?} {high:?}");
        }
        // The thick one fills the height, so it is shorter than the box;
        // its width, insets included, says how much of the box it takes,
        // with as much room at its right as at its left.
        let thick = drawn(&naca("0021"));
        assert!(thick.iter().all(|q| q.x < w - m - 2.0), "0021 is fitted by its height");
        let right = thick.iter().map(|q| q.x).fold(0.0, f32::max);
        assert!((width(&thick) - right - m).abs() < 1e-4 && width(&thick) < w - 2.0, "{}", width(&thick));
        assert!((width(&drawn(&naca("2412"))) - w).abs() < 0.05, "a 2412 takes the whole box");
    }

    /// An airfoil of a project opened after another is drawn as itself,
    /// though it has the key and the size of one drawn before and the
    /// other project is gone (its memory free to be used again).
    #[test]
    fn another_projects_airfoil_is_drawn_anew() {
        let airfoil = |code: &str| {
            let points = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new(code, true).unwrap().points(61);
            let mut file = ProjectFile::default();
            file.add_airfoil(spline_airfoil_designer::geometry::Outline { coordinates: points, filename: String::new(), name: code.into(), precision: 6 });
            file
        };
        let mut profiles = Profiles::default();
        for _ in 0..50 {
            let first = airfoil("2412");
            let a = profiles.of(airfoil_of(&first, AirfoilKey(1)).unwrap());
            drop(first);
            let second = airfoil("0012");
            let b = profiles.of(airfoil_of(&second, AirfoilKey(1)).unwrap());
            assert_ne!(a, b, "naca0012 is not drawn as naca2412");
        }
    }

    /// Nothing to draw: no points, or all of them in one place.
    #[test]
    fn a_degenerate_outline_draws_nothing() {
        assert!(drawn(&[]).is_empty());
        assert!(drawn(&[Vec2::new(1.0, 1.0); 4]).is_empty());
    }
}
