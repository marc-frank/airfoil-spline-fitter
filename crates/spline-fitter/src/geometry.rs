//! Airfoil data and its split into sections.

use bspline_varpro::centripetal_parameters;
use bspline_varpro::corners::{clear_corners, split_at};
pub use bspline_varpro::corners::{corners, Corner};

use crate::{bail, Result, Vec2};

/// Index of the point farthest from the trailing-edge midpoint (the first
/// on ties).
pub fn find_leading_edge_index(points: &[Vec2]) -> Result<usize> {
    if points.is_empty() {
        bail!("Cannot find leading edge in empty coordinate list");
    }
    let te = 0.5 * (points[0] + points[points.len() - 1]);
    let distances: Vec<f64> = points.iter().map(|p| (p - te).norm_squared()).collect();
    Ok((0..points.len()).fold(0, |best, i| if distances[i] > distances[best] { i } else { best }))
}

/// Chord-length parameters in `[0, 1]` of a polyline.
pub fn arc_length_parameters(points: &[Vec2]) -> Vec<f64> {
    centripetal_parameters(points, 1.0)
}

/// Indices splitting a polyline with parameters `u` into `count` pieces of
/// about equal parameter length, each at least one step long.
fn junctions(u: &[f64], count: usize) -> Vec<usize> {
    let mut j: Vec<usize> = (1..count)
        .map(|i| {
            let target = i as f64 / count as f64;
            (0..u.len()).fold(0, |best, k| if (u[k] - target).abs() < (u[best] - target).abs() { k } else { best })
        })
        .collect();
    for k in 0..j.len() {
        j[k] = j[k].max(if k == 0 { 1 } else { j[k - 1] + 1 });
    }
    for k in (0..j.len()).rev() {
        j[k] = j[k].min(if k + 1 == j.len() { u.len() - 2 } else { j[k + 1] - 1 });
    }
    j
}

/// Splits Selig-ordered coordinates into `count` sections sharing their end
/// points; returns the sections and the junction indices.
///
/// The layout of a section count, whatever the data: two sections split at
/// the leading edge; an odd count splits evenly by arc length; an even
/// count splits each side of the leading edge evenly. [`cut_into_sections`]
/// says which of the junctions sit on a corner of the data.
pub fn split_into_sections(coords: &[Vec2], count: usize) -> Result<(Vec<Vec<Vec2>>, Vec<usize>)> {
    if count < 1 {
        bail!("num_sections must be >= 1, got {count}");
    }
    if coords.len() < count + 1 {
        bail!("Need at least {} points for {count} sections, got {}", count + 1, coords.len());
    }
    let indices = match count {
        1 => vec![],
        2 => vec![find_leading_edge_index(coords)?.clamp(1, coords.len() - 2)],
        _ if count % 2 == 1 => junctions(&arc_length_parameters(coords), count),
        _ => {
            let le = find_leading_edge_index(coords)?;
            let (upper, lower) = (&coords[..=le], &coords[le..]);
            let half = count / 2;
            if upper.len() < half + 1 || lower.len() < half + 1 {
                bail!(
                    "Need at least {} points on each side of the leading edge for {count} sections, got {} and {}",
                    half + 1,
                    upper.len(),
                    lower.len()
                );
            }
            let mut indices = junctions(&arc_length_parameters(upper), half);
            indices.push(le);
            indices.extend(junctions(&arc_length_parameters(lower), half).iter().map(|i| i + le));
            indices
        }
    };
    Ok((split_at(coords, &indices), indices))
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
/// fitted like the rest of its side.
pub fn cut_into_sections(coords: &[Vec2], split: Split) -> Result<(Vec<Vec<Vec2>>, Vec<usize>, Vec<Seam>)> {
    let (sections, indices) = split_into_sections(coords, split.sections)?;
    let found = if split.corners { clear_corners(coords) } else { vec![] };
    let seams = indices.iter().enumerate().map(|(k, j)| Seam { corner: found.contains(j), layout: Some(k) }).collect();
    Ok((sections, indices, seams))
}

/// Airfoil coordinates with their split into sections.
#[derive(Debug, Clone, PartialEq)]
pub struct AirfoilData {
    pub coordinates: Vec<Vec2>,
    pub sections: Vec<Vec<Vec2>>,
    pub junction_indices: Vec<usize>,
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

impl AirfoilData {
    /// The coordinates cut as `split` says: a section count for its layout
    /// alone, or a [`Split`] (a configuration's: `SplineConfig::split`).
    pub fn new(coordinates: Vec<Vec2>, split: impl Into<Split>, filename: &str, name: &str, precision: i32) -> Result<Self> {
        let split = split.into();
        let (sections, junction_indices, seams) = cut_into_sections(&coordinates, split)?;
        Ok(AirfoilData { coordinates, sections, junction_indices, seams, split, filename: filename.into(), name: name.into(), precision })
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

    /// The file name, else the name ("" without either): what default
    /// file names are made from.
    pub fn file_base(&self) -> &str {
        if self.filename.is_empty() {
            &self.name
        } else {
            &self.filename
        }
    }

    /// What the airfoil is called: its file name (a file is named after
    /// its airfoil; its first line, the `name`, says anything about it),
    /// else its name, else `Airfoil`.
    pub fn display_name(&self) -> &str {
        [&self.filename, &self.name].into_iter().find(|s| !s.is_empty()).map_or("Airfoil", |s| s.as_str())
    }

    /// The first line of its file, where that says more than its file
    /// name does.
    pub fn description(&self) -> Option<&str> {
        Some(self.name.as_str()).filter(|n| !n.is_empty() && !self.filename.is_empty() && *n != self.filename)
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

    /// An airfoil cut at every clear corner of its points, wherever it is:
    /// as projects written while corners cut the outline themselves keep
    /// theirs. A layout junction gave way to the nearest corner (the first
    /// of two as near) within two points of it, or so near that the section
    /// between them would have had fewer than `split.least` points; every
    /// other corner was one section more.
    pub fn cut_at_every_corner(points: Vec<Vec2>, split: Split, filename: &str, name: &str) -> AirfoilData {
        let found = clear_corners(&points);
        let (_, layout) = split_into_sections(&points, split.sections).unwrap();
        let gives_way = |distance: usize| distance <= 2 || distance + 1 < split.least;
        let mut seams: std::collections::BTreeMap<usize, Seam> = found.iter().map(|&c| (c, Seam { corner: true, layout: None })).collect();
        for (k, &j) in layout.iter().enumerate() {
            match found.iter().copied().filter(|c| gives_way(c.abs_diff(j))).min_by_key(|c| c.abs_diff(j)) {
                Some(corner) => {
                    seams.get_mut(&corner).unwrap().layout.get_or_insert(k);
                }
                None => {
                    seams.insert(j, Seam { corner: false, layout: Some(k) });
                }
            }
        }
        let junction_indices: Vec<usize> = seams.keys().copied().collect();
        let sections = split_at(&points, &junction_indices);
        let seams = seams.into_values().collect();
        AirfoilData { coordinates: points, sections, junction_indices, seams, split, filename: filename.into(), name: name.into(), precision: 5 }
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
        assert_eq!((s[0].len(), s[1].len(), j), (81, 81, vec![80]));
        let (s, j) = split_into_sections(&pts, 3).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s.iter().map(Vec::len).sum::<usize>(), 161 + 2);
        assert!(j[0] < j[1]);
        let (s, j) = split_into_sections(&pts, 4).unwrap();
        assert_eq!(s.len(), 4);
        assert_eq!(j[1], 80);
        assert_eq!(split_into_sections(&pts, 1).unwrap().0.len(), 1);
        assert_eq!(split_into_sections(&pts[..3], 3).unwrap_err().0, "Need at least 4 points for 3 sections, got 3");
    }

    /// The section count alone places the junctions. With corners, a
    /// junction that sits on a corner of the data is a corner; a corner
    /// without a junction on it changes nothing.
    #[test]
    fn a_junction_on_a_corner_is_a_corner() {
        let cut = |pts: &[Vec2], sections: usize| {
            let (s, j, seams) = cut_into_sections(pts, Split::at_corners(sections, 0)).unwrap();
            assert_eq!((s.len(), seams.len()), (sections, sections - 1));
            assert!(s.windows(2).all(|w| w[0].last() == w[1].first()));
            // The junctions of the count, each the layout's own.
            assert_eq!(j, split_into_sections(pts, sections).unwrap().1);
            assert!(seams.iter().enumerate().all(|(k, s)| s.layout == Some(k)));
            (j, seams.iter().map(|s| s.corner).collect::<Vec<bool>>())
        };
        // A sharp nose: the leading-edge junction of two sections sits on
        // it. One section has no junction, three have none there.
        let sharp = wedge(0.005, None);
        let le = sharp.iter().position(|p| p.x == 0.0).unwrap();
        assert_eq!((find_leading_edge_index(&sharp).unwrap(), clear_corners(&sharp)), (le, vec![le]));
        assert_eq!(cut(&sharp, 2), (vec![le], vec![true]));
        assert_eq!(cut(&sharp, 1), (vec![], vec![]));
        assert_eq!(cut(&sharp, 3).1, [false, false]);
        assert_eq!(cut(&sharp, 4).1, [false, true, false]);
        // Any corner a junction sits on, not the nose alone: a diamond's
        // four sections meet at its three corners.
        let diamond = diamond();
        assert_eq!(clear_corners(&diamond), [100, 200, 300]);
        assert_eq!(cut(&diamond, 4), (vec![100, 200, 300], vec![true, true, true]));
        assert_eq!(cut(&diamond, 2), (vec![200], vec![true]));
        assert_eq!(cut(&diamond, 3).1, [false, false]);
        // A corner without a junction on it: a flap's kink and a step
        // behind a sharp nose, a ridge behind a round one (Saratov; with
        // four sections a junction is a point from the ridge, not on it), a
        // nose cut off straight (a corner a point each side of the nose).
        for kink in [0.75, 0.02] {
            let kinked = wedge(0.005, Some(kink));
            assert_eq!(clear_corners(&kinked).len(), 2, "{kink}");
            assert_eq!(cut(&kinked, 2), (vec![le], vec![true]), "{kink}");
        }
        let saratov = saratov();
        let (nose, ridge) = (14, 22);
        assert_eq!(clear_corners(&saratov), [ridge]);
        assert_eq!(cut(&saratov, 2), (vec![nose], vec![false]));
        let four = cut(&saratov, 4);
        assert_eq!((four.0[1], four.0[2].abs_diff(ridge), four.1), (nose, 1, vec![false, false, false]));
        let blunt = cut_nose();
        let le = find_leading_edge_index(&blunt).unwrap();
        assert_eq!((blunt[le].x, clear_corners(&blunt)), (-0.0002, vec![le - 1, le + 1]));
        assert_eq!(cut(&blunt, 2), (vec![le], vec![false]));
        // Any count: a junction is a corner exactly when it sits on one.
        for pts in [&sharp, &diamond, &saratov, &blunt, &wedge(0.005, Some(0.02)), &wedge(0.005, Some(0.75))] {
            let found = clear_corners(pts);
            for sections in 1..=8 {
                let (j, corner) = cut(pts, sections);
                assert!(j.iter().zip(&corner).all(|(i, c)| *c == found.contains(i)), "{sections}: {j:?} {found:?}");
            }
        }
        // Without asking for corners: none is one.
        for sections in 1..=5 {
            let plain = split_into_sections(&sharp, sections).unwrap();
            let seams: Vec<Seam> = (0..sections - 1).map(|k| Seam { corner: false, layout: Some(k) }).collect();
            assert_eq!(cut_into_sections(&sharp, sections.into()).unwrap(), (plain.0, plain.1, seams));
        }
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
}
