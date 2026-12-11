# bspline_varpro

The fitting library is also a Python module, `bspline_varpro`, built from
the same Rust code ([`crates/bspline-varpro-py`](https://github.com/marc-frank/SplineAirfoilDesigner/tree/main/crates/bspline-varpro-py)).
Install it into the active Python with [maturin](https://www.maturin.rs):

```bash
pip install maturin
cd crates/bspline-varpro-py
maturin develop --release
```

or build a wheel with `maturin build --release`. One wheel serves Python
3.9 and every later version.

```python
import bspline_varpro as bv

name, points, decimals = bv.read_airfoil("naca2412.dat")
fit = bv.fit_airfoil(points, decimals=decimals)   # as the app fits it
print(fit)                       # control points, RMS error, max deviation
report = fit.measure(points)     # deviation and worst point, curvature and
                                 # inflections, junctions (with the size of
                                 # the curvature and its slope there), LE
                                 # radius, max thickness and camber
fit.export("naca2412.step", scale=100.0, units="mm", merge=True)
```

| Function | Does |
|---|---|
| `read_airfoil(path, normalize=False, align=False)` | `(name, points, decimals)` of a Selig or Lednicer file, where the file has the points (`align`: turned about the leading edge until the chord is level; `normalize`: moved and scaled to a unit chord from (0, 0)) |
| `naca4(code, n_per_side=81)` | Points of a NACA 4-digit section |
| `split_sections(points, count=2)` | Sections sharing their junction points, as the app cuts an airfoil (where two points tie for a junction, both sections end on a point between them) |
| `corners(points, decimals=None)` | `(index, turn, clear)` of every corner of any ordered points (give the decimals of points turned or scaled after they were rounded) |
| `split_at_corners(points, decimals=None)` | Any ordered points cut at their clear corners, for a `"G0"` fit |
| `smoothest_through(points, count)` | At least `count` points on the smoothest curve through a few |
| `default_tolerance(points, decimals=None, per_chord=False)` | The tolerance the data support, in the units of the points (as `fit` and `fit_to_tolerance` take it) or, with `per_chord`, in chords of the airfoil (as `fit_airfoil` takes it) |
| `fit_airfoil(points, tolerance=None, ...)` | The app's tolerance search with its defaults (`corners=True`: G0 at a junction on a corner of the data; `bezier=True`: one Bézier curve a section, the search from `degree` to the lowest degree within the tolerance); a search that misses the tolerance returns its closest fit with `success` false and the search's message. Points in any units, place and tilt; as in the app, its tolerance (by default the data's own), `rms_error`, `max_deviation` and the message's place are in chords of the airfoil |
| `fit(sections, control_points, ...)` | A fit with fixed control-point counts |
| `fit_to_tolerance(sections, tolerance, ...)` | The library's free-knot tolerance search |
| `runs_table(project, parquet)` | Writes the runs table of a project file (any format the app opens) to a Parquet file as File > Export runs as Parquet does, in the log's first order; returns it as a `pyarrow.Table` when pyarrow is installed, else `None` (read the file with `pandas.read_parquet` or `polars.read_parquet`) |

A `Fit` holds `control_points`, `knots`, `degree`, `rms_error`,
`max_deviation`, `success`, `message` and `chord` (the curve's leading
edge, its point farthest from the midpoint of its ends, and that
midpoint), and has `evaluate(u)`, `resample(n)`, `deviations(points)`,
`measure(points)`, `normalized_and_aligned(points=None)` (the fit and
the points mapped by the one map that puts the curve's chord from (0, 0)
to (1, 0), as the app's Normalize and align to curve does for one
run) and
`export(path, ...)`;
`deviations` and `measure` are in the units of the points, and `export`'s `scale` multiplies the coordinates (for a fit at
unit chord, the chord in `units`). Points come back as NumPy arrays;
`continuity` is one spec for all junctions (`"G2"`) or one per junction
(`["G2", "C1"]` or `"G2, C1"`). Tests: `pytest crates/bspline-varpro-py/tests` after
`maturin develop`.
