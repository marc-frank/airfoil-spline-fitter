//! Python bindings of `bspline-varpro`: read an airfoil, fit it to a
//! tolerance or with fixed control-point counts, measure the fit and write
//! it to STEP, IGES or DXF, from scripts and notebooks.
//!
//! Points go in as any sequence of `(x, y)` rows (a NumPy array shaped
//! `(n, 2)` included) and come back as NumPy arrays (as lists without NumPy).

use std::path::Path;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use varpro::{
    airfoil, chain, diagnostics, export, ChainOptions, Continuity, FitOptions, Junction, KnotPlacement, Silent,
    ToleranceOptions, Vec2,
};

fn value_error(e: impl ToString) -> PyErr {
    PyValueError::new_err(e.to_string())
}

fn to_points(rows: Vec<[f64; 2]>) -> Vec<Vec2> {
    rows.into_iter().map(|[x, y]| Vec2::new(x, y)).collect()
}

/// A NumPy array of `rows` (a list when NumPy is not installed).
fn array<'py, T: IntoPyObject<'py> + Clone>(py: Python<'py>, rows: &[T]) -> PyResult<Bound<'py, PyAny>> {
    let list = PyList::new(py, rows.iter().cloned())?.into_any();
    match py.import("numpy") {
        Ok(numpy) => numpy.call_method1("asarray", (list,)),
        Err(_) => Ok(list),
    }
}

fn point_array<'py>(py: Python<'py>, points: &[Vec2]) -> PyResult<Bound<'py, PyAny>> {
    array(py, &points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>())
}

/// Continuity at the junctions: `"G2"` for all, or one entry per junction.
#[derive(FromPyObject)]
enum ContinuityArg {
    All(String),
    Each(Vec<String>),
}

impl ContinuityArg {
    fn parse(self) -> PyResult<Continuity> {
        let junction = |s: &str| s.trim().parse::<Junction>().map_err(value_error);
        Ok(match self {
            ContinuityArg::All(s) if s.contains(',') => {
                Continuity::Each(s.split(',').map(junction).collect::<PyResult<_>>()?)
            }
            ContinuityArg::All(s) => Continuity::All(junction(&s)?),
            ContinuityArg::Each(list) => Continuity::Each(list.iter().map(|s| junction(s)).collect::<PyResult<_>>()?),
        })
    }
}

/// Control points per section: one count for all, or one per section.
#[derive(FromPyObject)]
enum CountsArg {
    All(usize),
    Each(Vec<usize>),
}

fn placement(knots: &str) -> PyResult<KnotPlacement> {
    match knots {
        "uniform" => Ok(KnotPlacement::Uniform),
        "free" => Ok(KnotPlacement::Free),
        _ => Err(value_error(format!("knots must be 'uniform' or 'free', got {knots:?}."))),
    }
}

fn to_sections(sections: Vec<Vec<[f64; 2]>>) -> Vec<Vec<Vec2>> {
    sections.into_iter().map(to_points).collect()
}

/// A fitted chain of B-spline sections.
#[pyclass(name = "Fit", module = "bspline_varpro", frozen)]
struct Fit {
    inner: varpro::FitResult,
    /// Its errors are in chords of the airfoil (`fit_airfoil`), not in the
    /// units of its points.
    per_chord: bool,
}

impl Fit {
    fn curves(&self) -> Vec<varpro::BSpline> {
        self.inner.curves()
    }
}

#[pymethods]
impl Fit {
    /// Control points of every section, each shaped `(n, 2)`.
    #[getter]
    fn control_points<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.inner.control_points.iter().map(|p| point_array(py, p)).collect()
    }

    /// Clamped knot vector of every section.
    #[getter]
    fn knots<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.inner.knots.iter().map(|k| array(py, k)).collect()
    }

    #[getter]
    fn degree(&self) -> usize {
        self.inner.degree
    }

    /// Chain parameter of every data point, in `[0, sections]`: a point of
    /// section `k` between `k` and `k + 1`, a shared junction point at its
    /// integer.
    #[getter]
    fn parameters<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        array(py, &self.inner.parameters)
    }

    /// RMS distance of the data to their curve points: in the units of
    /// the points, of a fit of `fit_airfoil` in chords of the airfoil.
    #[getter]
    fn rms_error(&self) -> f64 {
        self.inner.rms_error
    }

    /// Largest orthogonal distance of a point to the chain, where measured:
    /// in the units of the points, of a fit of `fit_airfoil` in chords of
    /// the airfoil.
    #[getter]
    fn max_deviation(&self) -> Option<f64> {
        self.inner.max_deviation
    }

    /// Whether the solver converged (or the tolerance search met its tolerance).
    #[getter]
    fn success(&self) -> bool {
        self.inner.success
    }

    #[getter]
    fn message(&self) -> &str {
        &self.inner.message
    }

    /// Residual evaluations.
    #[getter]
    fn nfev(&self) -> usize {
        self.inner.nfev
    }

    /// Control points per section.
    #[getter]
    fn num_control_points(&self) -> Vec<usize> {
        self.inner.num_control_points()
    }

    /// The chord of the curve, `(leading_edge, trailing_edge)`: the
    /// trailing edge the midpoint of the chain's two ends, the leading edge
    /// the chain point farthest from it, found on the curve to rounding
    /// (not a data point). `None` for a chain with no such point (an arc).
    #[getter]
    fn chord<'py>(&self, py: Python<'py>) -> PyResult<Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>> {
        match airfoil::Chord::of_curves(&self.curves()) {
            Some(c) => Ok(Some((array(py, &[c.leading.x, c.leading.y])?, array(py, &[c.trailing.x, c.trailing.y])?))),
            None => Ok(None),
        }
    }

    /// The fit normalized and aligned on its own `chord`, as the
    /// application's Normalize and align to curve does for one run: one
    /// map, a turn about the leading edge, a move and a scale by one over
    /// the chord, puts the curve's leading edge on (0, 0) and its trailing
    /// edge on (1, 0) (to the rounding of floating point). The curve is mapped by
    /// its control points; its knots and parameters stay. Returns
    /// `(fit, points)`: the transformed fit, its errors scaled with it
    /// (those of `fit_airfoil`, in chords, as they are), and `points` (the
    /// data, say) mapped by the same map, or `None`.
    #[pyo3(signature = (points = None))]
    fn normalized_and_aligned<'py>(&self, py: Python<'py>, points: Option<Vec<[f64; 2]>>) -> PyResult<(Fit, Option<Bound<'py, PyAny>>)> {
        let chord = airfoil::Chord::of_curves(&self.curves()).ok_or_else(|| value_error("The curve has no chord: no point of it is farther from the midpoint of its ends than they are."))?;
        let mut inner = self.inner.clone();
        for p in inner.control_points.iter_mut().flatten() {
            *p = chord.place(*p);
        }
        // Warm-start values of the fit before, not of this one.
        inner.theta.clear();
        if !self.per_chord {
            let scale = 1.0 / chord.length();
            inner.rms_error *= scale;
            inner.max_deviation = inner.max_deviation.map(|d| d * scale);
        }
        let placed = points.map(|p| point_array(py, &to_points(p).into_iter().map(|q| chord.place(q)).collect::<Vec<_>>())).transpose()?;
        Ok((Fit { inner, per_chord: self.per_chord }, placed))
    }

    /// Points of the chain at chain parameters `u` in `[0, sections]`.
    fn evaluate<'py>(&self, py: Python<'py>, u: Vec<f64>) -> PyResult<Bound<'py, PyAny>> {
        let curves = self.curves();
        let points: Vec<Vec2> = u.iter().map(|&u| chain::evaluate_chain(&curves, u, 0)).collect();
        point_array(py, &points)
    }

    /// Selig-ordered points on the fitted airfoil, `n_per_side` per side
    /// with cosine spacing (the leading-edge point shared).
    #[pyo3(signature = (n_per_side = 100))]
    fn resample<'py>(&self, py: Python<'py>, n_per_side: usize) -> PyResult<Bound<'py, PyAny>> {
        point_array(py, &airfoil::resample(&self.curves(), n_per_side).map_err(value_error)?)
    }

    /// Orthogonal distance of every point to the nearest section.
    fn deviations<'py>(&self, py: Python<'py>, points: Vec<[f64; 2]>) -> PyResult<Bound<'py, PyAny>> {
        array(py, &diagnostics::distance_to_curves(&to_points(points), &self.curves()))
    }

    /// Quality measures of the fit, in the units of its points (where
    /// `fit_airfoil` and the application give them in chords): curvature
    /// fairness and the inflections
    /// (where the signed curvature changes sign), the junctions (each its
    /// gap, tangent angle and the jumps of the curvature and its slope, and
    /// `curvature` and `curvature_slope`, the larger of the two sides',
    /// what the application judges the jumps against), the
    /// leading-edge radius, maximum thickness and camber (for an airfoil,
    /// in chords, at chord positions, along the chord from the leading edge,
    /// the point farthest from the trailing-edge midpoint, to that
    /// midpoint, as XFOIL measures them), and with `points` the maximum and RMS
    /// deviation of those points and the index of the point of the maximum
    /// (`worst_point`, the first of equal ones). `curvature_extrema` counts
    /// along the chain, across junctions where the tangent is continuous and
    /// anew after a corner, so a peak on a junction counts; at a knot where
    /// the curvature may jump (every knot of a quadratic) both its limits are
    /// sampled. `inflections` counts the sign changes along the chain, each
    /// placed at the raw sign flip nearest the middle of the stretch where
    /// the curvature is within rounding of zero, so a fit gives the same
    /// inflections from either end. The leading edge is looked for along the
    /// chain as one curve: on a junction or a knot where the tangent turns (a
    /// sharp nose, a vertex of a degree-1 curve) `leading_edge_radius` is 0,
    /// on one where the tangent goes on it is the smaller of the two sides'
    /// radii. Where two tops are equally far from the trailing edge (a
    /// symmetric nose that is flat or bulges on both sides of its middle),
    /// both are the leading edge: the chord runs through their middle and
    /// the radius is the smaller of theirs. A camber within rounding of zero
    /// (1e-12 of the chord) is 0, at `max_camber_x` 0.5.
    #[pyo3(signature = (points = None))]
    fn measure<'py>(&self, py: Python<'py>, points: Option<Vec<[f64; 2]>>) -> PyResult<Bound<'py, PyDict>> {
        let curves = self.curves();
        let out = PyDict::new(py);
        let fairness = diagnostics::fairness(&curves);
        out.set_item("max_curvature", fairness.max_curvature)?;
        out.set_item("curvature_extrema", fairness.curvature_extrema)?;
        out.set_item("inflections", diagnostics::curvature_inflections(&curves).len())?;
        out.set_item("roughness", fairness.roughness)?;
        out.set_item("max_curvature_slope", fairness.max_curvature_slope)?;
        let junctions = PyList::empty(py);
        for (j, size) in diagnostics::junctions(&curves).into_iter().zip(app::analysis::junction_sizes(&curves, 1.0)) {
            let item = PyDict::new(py);
            item.set_item("gap", j.gap)?;
            item.set_item("tangent_angle", j.tangent_angle)?;
            item.set_item("curvature_jump", j.curvature_jump)?;
            item.set_item("curvature_slope_jump", j.curvature_slope_jump)?;
            item.set_item("curvature", size.curvature)?;
            item.set_item("curvature_slope", size.curvature_slope)?;
            junctions.append(item)?;
        }
        out.set_item("junctions", junctions)?;
        if curves.len() >= 2 {
            out.set_item("leading_edge_radius", airfoil::leading_edge_radius(&curves))?;
        }
        if let Ok(shape) = airfoil::thickness_and_camber(&curves) {
            out.set_item("chord", shape.chord)?;
            out.set_item("max_thickness", shape.max_thickness)?;
            out.set_item("max_thickness_x", shape.max_thickness_x)?;
            out.set_item("max_camber", shape.max_camber)?;
            out.set_item("max_camber_x", shape.max_camber_x)?;
        }
        if let Some(points) = points {
            let d = diagnostics::distance_to_curves(&to_points(points), &curves);
            if !d.is_empty() {
                let max = d.iter().cloned().fold(0.0, f64::max);
                out.set_item("max_deviation", max)?;
                if let Some(worst) = d.iter().position(|&v| v == max) {
                    out.set_item("worst_point", worst)?;
                }
                out.set_item("rms_deviation", (d.iter().map(|v| v * v).sum::<f64>() / d.len() as f64).sqrt())?;
            }
        }
        Ok(out)
    }

    /// Writes the curves to STEP (`.step`, `.stp`), IGES (`.igs`, `.iges`)
    /// or DXF (`.dxf`), by the path's suffix. `scale` multiplies the
    /// coordinates: for a fit at unit chord it is the chord in `units`; the
    /// application's Export CAD takes the chord of the exported airfoil
    /// and multiplies by it over the airfoil's chord. `merge` writes one
    /// curve instead of one per section; `close_trailing_edge` adds a
    /// straight segment across a blunt trailing edge. Returns the path
    /// written.
    #[pyo3(signature = (path, scale = 1.0, units = "mm", merge = false, close_trailing_edge = false))]
    fn export(&self, path: &str, scale: f64, units: &str, merge: bool, close_trailing_edge: bool) -> PyResult<String> {
        let units: export::Units = units.parse().map_err(value_error)?;
        let mut curves = self.curves();
        if merge {
            curves = vec![export::merge_curves(&curves).map_err(value_error)?];
        }
        if close_trailing_edge {
            curves.extend(airfoil::trailing_edge_segment(&curves));
        }
        let written = export::write(Path::new(path), &curves, scale, units).map_err(value_error)?;
        Ok(written.to_string_lossy().into_owned())
    }

    fn __repr__(&self) -> String {
        let deviation = self.inner.max_deviation.map(|d| format!(", max_deviation={d:.3e}")).unwrap_or_default();
        format!(
            "Fit(degree={}, control_points={:?}, rms_error={:.3e}{deviation}, success={})",
            self.inner.degree,
            self.inner.num_control_points(),
            self.inner.rms_error,
            if self.inner.success { "True" } else { "False" },
        )
    }
}

/// Reads a Selig or Lednicer airfoil file: `(name, points, precision)`,
/// the points in Selig order without the file's mistakes, and the decimal
/// places of the coordinates. The points are where the file has them, in
/// its units, unless `align` turns them about the leading edge (the point
/// farthest from the trailing-edge midpoint) until the trailing-edge
/// midpoint is exactly level with it, and `normalize` moves the leading
/// edge exactly to (0, 0) and scales the chord to exactly 1 (data in
/// percent of the chord divided by 100 first), the decimals scaled with
/// them: with both, the chord runs from (0, 0) to (1, 0) to the rounding
/// of floating point, whatever the file.
#[pyfunction]
#[pyo3(signature = (path, normalize = false, align = false))]
fn read_airfoil<'py>(py: Python<'py>, path: &str, normalize: bool, align: bool) -> PyResult<(Option<String>, Bound<'py, PyAny>, i32)> {
    let parsed = app::io::parse_airfoil_file(Path::new(path))
        .map_err(value_error)?
        .ok_or_else(|| value_error(format!("No coordinates in {path}.")))?;
    let (points, precision) = parsed.corrected(app::io::LoadFrame { normalize, align });
    Ok((parsed.name, point_array(py, &points)?, precision))
}

/// Writes the runs table of the project file at `project` (any format the
/// application opens) to the Parquet file `parquet`, as the application's
/// File > Export runs as Parquet writes it: a row a run, a column a column
/// of the run log in its first order, named as the log names it, with
/// real types (null where a run did not use a setting or a measure is not
/// measured). Returns the table read back as a `pyarrow.Table` when
/// pyarrow can be imported, else `None`: the file is there either way, for
/// `pandas.read_parquet` or `polars.read_parquet`.
#[pyfunction]
fn runs_table<'py>(py: Python<'py>, project: &str, parquet: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
    py.detach(|| app::runs_parquet::project_to_parquet(Path::new(project), Path::new(parquet))).map_err(value_error)?;
    match py.import("pyarrow.parquet") {
        Ok(pq) => pq.call_method1("read_table", (parquet,)).map(Some),
        Err(_) => Ok(None),
    }
}

/// Selig-ordered points of a NACA 4-digit section, `n_per_side` per side
/// with cosine spacing; `closed_te` gives a sharp trailing edge.
#[pyfunction]
#[pyo3(signature = (code, n_per_side = 81, closed_te = true))]
fn naca4<'py>(py: Python<'py>, code: &str, n_per_side: usize, closed_te: bool) -> PyResult<Bound<'py, PyAny>> {
    let naca = airfoil::Naca4::new(code, closed_te).map_err(value_error)?;
    point_array(py, &naca.points(n_per_side))
}

/// Splits Selig-ordered points into `count` sections that share their
/// junction points, as the application cuts an airfoil: two split at the
/// leading edge, an odd count evenly by arc length, an even count each
/// side of the leading edge evenly. The count alone places the junctions;
/// `fit_airfoil` joins with G0 those that sit on a corner of the points
/// (`corners` says where the corners are). Where points tie for a junction
/// (the two points either side of the axis of a symmetric outline without
/// a nose point, as far from the trailing edge as each other), the
/// junction is a point between them on the smoothest curve through the
/// points, the point farthest from the trailing edge or halfway along: it
/// is none of the given points, and both sections end on it.
#[pyfunction]
#[pyo3(signature = (points, count = 2))]
fn split_sections<'py>(py: Python<'py>, points: Vec<[f64; 2]>, count: usize) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let (sections, junctions, _) = app::geometry::cut_into_sections(&to_points(points), count.into(), None).map_err(value_error)?;
    app::geometry::joined(&sections, &junctions).iter().map(|s| point_array(py, s)).collect()
}

/// The corners of ordered points, read from the points alone: a list of
/// `(index, turn, clear)`, the turn in degrees. A corner is a point where
/// the points turn at least 20 degrees and six times as much as at either
/// neighbour, beyond what their rounding can make of it (to `decimals`
/// places, or as read from the values: give them for points turned or
/// scaled after they were rounded); `clear` is false where the points are
/// too far apart to tell it from a tight bend (more than 1 % of the chord,
/// from the midpoint of the ends to the point farthest from it, or of the
/// largest extent of points whose ends are their farthest points, as an
/// arc's are). Any ordered points: no chord line is assumed.
#[pyfunction]
#[pyo3(signature = (points, decimals = None))]
fn corners(points: Vec<[f64; 2]>, decimals: Option<i32>) -> Vec<(usize, f64, bool)> {
    varpro::corners::corners(&to_points(points), decimals).iter().map(|c| (c.index, c.turn, !c.sparse)).collect()
}

/// Ordered points cut into sections at their clear corners (one section
/// without any; `decimals` as `corners` takes them). The sections share the
/// corner points: fit them with `continuity="G0"`.
#[pyfunction]
#[pyo3(signature = (points, decimals = None))]
fn split_at_corners<'py>(py: Python<'py>, points: Vec<[f64; 2]>, decimals: Option<i32>) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let (sections, _) = varpro::corners::split_at_corners(&to_points(points), decimals);
    sections.iter().map(|s| point_array(py, s)).collect()
}

/// At least `count` points on the smoothest curve through `points` (a
/// natural cubic spline over their chord lengths; the straight line through
/// two), the given points among them. The added points go where the
/// spacing is widest, and gaps of the same spacing get one each, so more
/// than `count` can come back. A section with fewer points than control
/// points is fitted to these, so that its points decide every control
/// point (`fit_airfoil` does so for sections that end at a corner).
#[pyfunction]
fn smoothest_through<'py>(py: Python<'py>, points: Vec<[f64; 2]>, count: usize) -> PyResult<Bound<'py, PyAny>> {
    point_array(py, &varpro::corners::smoothest_through(&to_points(points), count))
}

/// The tolerance the data support: their rounding error (from `decimals`,
/// or as read from the values), or their noise level for scanned data, and
/// at least 1e-6 of their size (the chord, or the largest extent of points
/// without one). In the units of the points, as `fit` and
/// `fit_to_tolerance` take it; with `per_chord`, in chords of the airfoil,
/// as `fit_airfoil` takes it and uses it by default.
#[pyfunction]
#[pyo3(signature = (points, decimals = None, per_chord = false))]
fn default_tolerance(points: Vec<[f64; 2]>, decimals: Option<i32>, per_chord: bool) -> f64 {
    let points = to_points(points);
    let tolerance = airfoil::default_tolerance(&points, decimals);
    if per_chord {
        app::geometry::ChordFrame::of(&points).per_chord(tolerance)
    } else {
        tolerance
    }
}

fn chain_options(
    continuity: ContinuityArg,
    smoothing: f64,
    fix_junctions: bool,
    fix_ends: bool,
    defaults: ChainOptions,
) -> PyResult<ChainOptions> {
    Ok(ChainOptions { continuity: continuity.parse()?, smoothing, fix_junctions, fix_ends, ..defaults })
}

/// Least-squares fit with fixed control-point counts: `control_points` is
/// one count for every section or one per section. `continuity` is one
/// spec for all junctions (`"G2"`, `"C1"`) or one per junction (a list or
/// `"G2, C1"`). `knots` is `"uniform"` or `"free"` (knot positions become
/// unknowns). `fix_junctions` pins each junction to the point its two
/// sections share; sections that share no point have none to pin it to,
/// and their junction is fitted either way. A section whose points all
/// coincide is an error. `smoothing` weighs the
/// chain's parametric bending (as one curve over the points' centripetal
/// parameter) against the mean squared distance of the points: it has no
/// unit and means the same at any scale, knots, control-point count and
/// number of points. It measures how the curve is run as well as its
/// shape, so it is not the geometric bending of the curve.
#[pyfunction]
#[pyo3(signature = (
    sections, control_points, degree = 5, continuity = ContinuityArg::All("G2".into()),
    smoothing = 5e-12, knots = "uniform", fix_junctions = true, fix_ends = true,
    max_nfev = None,
))]
#[allow(clippy::too_many_arguments)]
fn fit(
    py: Python<'_>,
    sections: Vec<Vec<[f64; 2]>>,
    control_points: CountsArg,
    degree: usize,
    continuity: ContinuityArg,
    smoothing: f64,
    knots: &str,
    fix_junctions: bool,
    fix_ends: bool,
    max_nfev: Option<usize>,
) -> PyResult<Fit> {
    let sections = to_sections(sections);
    let counts = match control_points {
        CountsArg::All(n) => vec![n; sections.len()],
        CountsArg::Each(list) => list,
    };
    let options = FitOptions {
        chain: chain_options(continuity, smoothing, fix_junctions, fix_ends, ChainOptions::default())?,
        knot_placement: placement(knots)?,
        max_nfev,
        ..FitOptions::default()
    };
    let result = py.detach(|| varpro::fit(&sections, &counts, degree, &options, &mut Silent));
    Ok(Fit { inner: result.map_err(value_error)?, per_chord: false })
}

/// The fewest control points whose curve keeps every point within
/// `tolerance` (maximum orthogonal deviation). Arguments as in `fit`;
/// `initial_control_points` starts the search from that count per section,
/// `max_control_points` limits it. No section goes first: counts and knots
/// are lowered in rounds from one common fit, and sections or knot spans
/// whose deviations tie are refined or lowered together, so a symmetric
/// outline gets a symmetric result as far as its fits are symmetric (a fit
/// that rounding turns to one side, as G1 to G3 junctions at the weak
/// default smoothing can, leaves the search lopsided).
#[pyfunction]
#[pyo3(signature = (
    sections, tolerance, degree = 5, continuity = ContinuityArg::All("G2".into()),
    smoothing = 5e-16, knots = "free", initial_control_points = None, max_control_points = None,
    fix_junctions = true, fix_ends = true,
))]
#[allow(clippy::too_many_arguments)]
fn fit_to_tolerance(
    py: Python<'_>,
    sections: Vec<Vec<[f64; 2]>>,
    tolerance: f64,
    degree: usize,
    continuity: ContinuityArg,
    smoothing: f64,
    knots: &str,
    initial_control_points: Option<usize>,
    max_control_points: Option<usize>,
    fix_junctions: bool,
    fix_ends: bool,
) -> PyResult<Fit> {
    let sections = to_sections(sections);
    let defaults = ToleranceOptions::default();
    let options = ToleranceOptions {
        chain: chain_options(continuity, smoothing, fix_junctions, fix_ends, defaults.chain.clone())?,
        knot_placement: placement(knots)?,
        initial_control_points,
        max_control_points,
        ..defaults
    };
    let result = py.detach(|| varpro::fit_to_tolerance(&sections, tolerance, degree, &options, &mut Silent));
    Ok(Fit { inner: result.map_err(value_error)?, per_chord: false })
}

impl ContinuityArg {
    /// One entry per junction of `sections` sections.
    fn per_junction(self, sections: usize) -> Vec<String> {
        match self {
            ContinuityArg::All(s) if s.contains(',') => s.split(',').map(|j| j.trim().to_string()).collect(),
            ContinuityArg::All(s) => vec![s; sections.saturating_sub(1)],
            ContinuityArg::Each(list) => list,
        }
    }
}

/// Fits Selig-ordered airfoil points to a tolerance as the application
/// does, with its defaults: split into `sections` (two split at the leading
/// edge), then fixed-count fits with the same count in every section, from
/// `start_control_points` one fewer while the tolerance holds (or one more
/// until it does). Without a `tolerance`, the one the data support
/// (`default_tolerance` with `per_chord=True`, with the data's `decimals`
/// when given). A search
/// that misses the tolerance returns its closest fit with `success` false,
/// and `message` says how the search ended, as `fit_to_tolerance` does.
///
/// The points may be in any units, placed and turned anyhow (as
/// `read_airfoil` gives them): the fit runs in their units, and as in the
/// application every length it takes and gives is in chords of the
/// airfoil, from the leading edge (the point farthest from the
/// trailing-edge midpoint) to that midpoint, so `tolerance` 1e-5 means the
/// same on any file. So are the result's `rms_error` and `max_deviation`
/// and the place the message names (x along the chord); `deviations` and
/// `measure` measure in the units of the points. Points at unit chord
/// are measured by that chord too: on a cambered section whose farthest
/// point lies off (0, 0), x is along the chord from that point.
///
/// With `corners` (the default) a junction that sits on a point that is
/// a clear corner of the data is joined with G0, whatever `continuity`
/// says of it (one entry per junction of `sections`): with two sections,
/// a sharp nose. `sections` alone places the junctions: a corner without
/// a junction on it (a ridge behind a round nose, a flap's hinge) is
/// fitted like the rest of its side. A section that ends at a corner
/// takes of the count what its points determine.
///
/// With `bezier`, every section is one Bezier curve: the search starts at
/// `degree` (with `degree + 1` control points, whatever
/// `start_control_points` says) and raises and lowers the degree with the
/// count, to the lowest degree within the tolerance. The result's `degree`
/// is the one it ended on.
#[pyfunction]
#[pyo3(signature = (
    points, tolerance = None, degree = 5, sections = 2, continuity = ContinuityArg::All("G3".into()),
    smoothing = 5e-12, knots = "uniform", start_control_points = 10, decimals = None, corners = true,
    bezier = false,
))]
#[allow(clippy::too_many_arguments)]
fn fit_airfoil(
    py: Python<'_>,
    points: Vec<[f64; 2]>,
    tolerance: Option<f64>,
    degree: usize,
    sections: usize,
    continuity: ContinuityArg,
    smoothing: f64,
    knots: &str,
    start_control_points: usize,
    decimals: Option<i32>,
    corners: bool,
    bezier: bool,
) -> PyResult<Fit> {
    let points = to_points(points);
    // Lengths in chords of the airfoil.
    let frame = app::geometry::ChordFrame::of(&points);
    // As `default_tolerance(points, decimals, per_chord=True)`.
    let tolerance = tolerance.unwrap_or_else(|| frame.per_chord(airfoil::default_tolerance(&points, decimals)));
    let config = app::models::SplineConfig {
        degree,
        num_control_points: if bezier { degree + 1 } else { start_control_points },
        bezier,
        num_sections: sections,
        junction_continuity: continuity.per_junction(sections),
        split_at_corners: corners,
        ..app::models::SplineConfig::default()
    }
    .validated()
    .map_err(value_error)?;
    // The corners with the data's decimals, or those read from the values
    // (none for unrounded points).
    let decimals = decimals.or_else(|| airfoil::decimal_places(&points));
    let (sections, junctions, seams) = app::geometry::cut_into_sections(&points, config.split(), decimals).map_err(value_error)?;
    let data = app::geometry::AirfoilData {
        coordinates: points.clone(),
        sections,
        junctions,
        seams,
        split: config.split(),
        filename: String::new(),
        name: String::new(),
        precision: decimals.unwrap_or(0),
    };
    let options = app::models::OptimizationConfig {
        tolerance: Some(tolerance),
        smoothing_weight: smoothing,
        knot_placement: placement(knots)?,
        ..app::models::OptimizationConfig::default()
    };
    let raw = py
        .detach(|| app::optimize::run_optimization(&config, &options, &data, &mut app::optimize::Unmonitored))
        .map_err(value_error)?;
    // The degree of the curves: of a Bezier search, the one it ended on.
    let degree = raw.degree;
    let knots = match raw.section_knots {
        Some(knots) => knots,
        None => raw
            .section_control_points
            .iter()
            .map(|c| varpro::open_uniform_knots(degree, c.len()))
            .collect::<varpro::Result<_>>()
            .map_err(value_error)?,
    };
    // As the library's search reports it: a fit that misses the tolerance
    // is not a success, and the message says how the search ended.
    let (success, message) = match raw.search {
        Some(search) => (raw.success && search.met, search.message),
        None => (raw.success, raw.message),
    };
    let mut inner = varpro::FitResult {
        control_points: raw.section_control_points,
        parameters: vec![],
        knots,
        degree,
        rms_error: raw.rms_error,
        nfev: raw.evaluations,
        success,
        message,
        stopped: false,
        theta: vec![],
        max_deviation: None,
    };
    let deviations = diagnostics::distance_to_curves(&points, &inner.curves());
    inner.max_deviation = Some(frame.per_chord(deviations.iter().cloned().fold(0.0, f64::max)));
    Ok(Fit { inner, per_chord: true })
}

#[pymodule]
fn bspline_varpro(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", varpro::VERSION)?;
    m.add_class::<Fit>()?;
    m.add_function(wrap_pyfunction!(read_airfoil, m)?)?;
    m.add_function(wrap_pyfunction!(runs_table, m)?)?;
    m.add_function(wrap_pyfunction!(naca4, m)?)?;
    m.add_function(wrap_pyfunction!(split_sections, m)?)?;
    m.add_function(wrap_pyfunction!(corners, m)?)?;
    m.add_function(wrap_pyfunction!(split_at_corners, m)?)?;
    m.add_function(wrap_pyfunction!(smoothest_through, m)?)?;
    m.add_function(wrap_pyfunction!(default_tolerance, m)?)?;
    m.add_function(wrap_pyfunction!(fit, m)?)?;
    m.add_function(wrap_pyfunction!(fit_to_tolerance, m)?)?;
    m.add_function(wrap_pyfunction!(fit_airfoil, m)?)?;
    Ok(())
}
