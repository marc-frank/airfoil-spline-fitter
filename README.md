# Spline Fitter

B-spline fitting of airfoil coordinates for CAD: the fewest control points
that keep every point within a tolerance, with geometric G0-G3 continuity
where sections meet, written exactly to STEP, IGES or DXF.

## Features

- **Tolerance mode** (VarPro LM): the fewest control points, with non-uniform
  knots, whose curve stays within a maximum orthogonal deviation of every
  point. The automatic tolerance follows the file's decimals (or the noise
  level of scanned data).
- **Continuity per junction**: geometric G0-G3 or parametric C0-C3, one
  setting for all junctions or a list such as `G2, C1, G3`.
- **Whole-chain fitting**: the sections are fitted to all points at once.
  Each point stays on its section and slides along it as the curve fits it;
  a point two sections share is their junction, the end of the one and the
  start of the other. With Optimize positions the junction is fitted to
  that point instead of passing through it.
- **Two methods**: VarPro Levenberg-Marquardt (variable projection with the
  exact reduced Jacobian; tolerance search, free knots as unknowns of the
  same loop, geometric continuity) and Direct LSQ (a single constrained
  least-squares solve).
- **CAD export**: STEP AP214, IGES 5.3 and DXF R2000, per section or merged
  into one curve, optionally closing a blunt trailing edge.
- **Fit report**: maximum and RMS deviation, control points and knots,
  curvature extrema, junction continuity, leading-edge radius, maximum
  thickness and camber with a chart along the chord.
- **Plots**: knots, a curvature comb (κ to d³κ/ds³) and the deviation of every
  point magnified along the normal with the tolerance band, live while a fit
  runs; convergence; and a comparison of the project's runs along any column.
- **Projects**: every fit is kept as a run in an `.asfproj` file (standard
  JSON), each refit of a tolerance search too; the explorer filters, sorts
  and lays out the runs as rows, as columns or as a chart, and applies a run's settings. A project holds any
  number of airfoils: each one opened joins it, and the runs of all of them
  compare in one table, which File > Export runs as Parquet writes as a data
  frame for pandas or polars (desktop and Python).
- **Sweeps** of degree, control points, sections and smoothing, and **Fit
  all airfoils** (or the selected ones) of a project, a sweep each where
  one is on; the airfoils of a folder open together and join the project.
- Reads Selig and Lednicer files in many number formats (decimal commas,
  Fortran exponents, fixed-width columns), keeping the airfoil where the
  file has it, in its units (a drawing in millimetres stays one), and
  drops common file mistakes that make a fit loop: a point written twice,
  the outline written twice, stray points after the closing trailing edge,
  and a single mistyped point sticking out of the outline to either side.
  Every airfoil opened, dropped or pasted waits in a load window with a
  preview of where its points will load, and two check boxes that place
  it: Normalize (to a unit chord from (0, 0), data in percent divided by
  100) and Align (the chord turned level with the x axis). A file with
  mistakes lists each with its line and a check box (all checked), rings
  the points the checked corrections remove, and loads corrected or as
  read. Several airfoils open at once (several files chosen,
  File > Open folder of airfoils, or files or a folder dropped) in one
  load window that lists them, each with its own corrections, the two
  boxes placing them all.
- Tolerances and measures are in chords of the airfoil, whatever its units,
  place and tilt: 1e-5 means the same on a file in millimetres as at unit
  chord, and a worst point "at x 0.570" is 57 % of the way along the
  chord.
- Joins sections with G0 at a junction that sits on a corner of the data:
  a point where the points turn far more than beside it. With two
  sections that is a sharp nose. One smooth curve squeezes a corner into
  a curvature spike. The Sections setting alone places the junctions, and
  the others keep their Continuity; a corner without a junction on it (a
  ridge, a flap's hinge) is fitted like the rest of its side. Corners are
  read from the points alone, of any curve (`bspline_varpro::corners`).
  Where the points are over 1 % of the chord apart, a corner counts only
  when its sides, extended, meet at it (a sparsely sampled round nose
  passes the turn test but its sides meet well ahead). A turn counts only
  by as much as the coordinates' rounding cannot explain, so a round nose
  written with three decimals shows no corner. The Corners row of the
  sidebar says where a junction sits on one; clearing its Join with G0
  box gives every junction the Continuity set.

## Building and running

Requires a Rust toolchain (1.80 or later).

```bash
cargo run --release
```

The binary is `target/release/spline-fitter`. Tests:

```bash
cargo test --workspace
```

The free-knot and tolerance-search reference fits take from seconds to
minutes and are ignored by default:

```bash
cargo test --release -p bspline-varpro -- --ignored
```

Projects of your own are imported, saved and opened again by ignored tests
named by environment variables (the files are only read):
`SPLINE_FITTER_LIBRARY` names a project of format 1 or 2 (also opened and
saved, as a copy, in the window) and `SPLINE_FITTER_AG25` one whose runs
used retired optimizers; `SPLINE_FITTER_AIRFOILS` names a folder of `.dat`
files for the zoom to every mistake in them.

```bash
SPLINE_FITTER_LIBRARY=library.asfproj cargo test --release -p spline-fitter -p spline-fitter-gui -- --ignored real_project --nocapture
```

Building the workspace needs Python 3.9 or later installed, for the Python
module's crate.

## Packages and the browser version

The release workflow ([`.github/workflows/release.yml`](.github/workflows/release.yml))
builds every package when the `release` branch is pushed and attaches them
to a draft GitHub release:

| Platform | Files, each `airfoil-spline-fitter-<version>-<system>-<arch>` |
| --- | --- |
| Windows x64, x86, arm64 | `.msi` installer and `.exe` that runs as it is |
| macOS (universal) | `.dmg` (ad-hoc signed: first launch with right-click > Open) |
| Linux x86_64, aarch64 | AppImage and `.deb` |

Twelve files with the checksums; the browser version is not one of them (it
is published on GitHub Pages, see below).

Each package can also be built locally with its script in
[`packaging/`](packaging), for example
`powershell -File packaging/windows/package.ps1 -Arch x64` (needs WiX 5) or
`packaging/linux/package.sh`; the files land in `dist/release/`.

The same app runs in the browser: [Trunk](https://trunkrs.dev) builds it to
WebAssembly (`cd crates/spline-fitter-gui && trunk serve` for a local copy),
and the Pages workflow ([`.github/workflows/pages.yml`](.github/workflows/pages.yml))
publishes it on GitHub Pages with every release: after the release workflow
has built a push to `release`, from that commit (once Settings > Pages >
Source is set to GitHub Actions). In the browser:

- Fits run in a web worker ([`crates/spline-fitter-worker`](crates/spline-fitter-worker)),
  so the page stays responsive with the live preview. One worker is kept
  between fits and started with the page (starting one takes 30 to 300 ms,
  as long as a fit); Cancel ends it, keeps its last step and starts the
  next. Fits use one thread there, so free-knot fits are slower than on the
  desktop, and the Detailed live mode draws as often as it can instead of
  after every step. The worker also measures each fit's report (and the
  reports of a search's earlier fits) and sends them with the fit, so the
  page does not measure them. What an opened project's runs lack is
  measured by the page itself, a few milliseconds of each frame, as it has
  no threads of its own.
- The mouse wheel is read as on the desktop: a browser reports a notch as
  100 pixels (Chrome, Edge, Safari) or 3 lines (Firefox), and the page
  counts either as one notch, so a notch zooms a plot, steps a number and
  scrolls a list as far as in the desktop app.
- In Chrome and Edge, files are opened and saved through the File System
  Access API: Save writes over the opened project, recent files reopen,
  a folder of airfoils opens, and the splines of the selected runs are
  saved into a folder. Other
  browsers open with the file picker (several files at once) or by
  dropping files or a folder on the page and save as downloads.
- Save project as asks where to save before it writes, while the click
  still lets the page show the picker. Chrome and Edge empty the chosen file
  as soon as it is chosen, so a Save as that is then cancelled or fails
  leaves that file empty, and the status line says so. Save over the opened
  project leaves it as it was when cancelled, as on the desktop.
- File > Export runs as Parquet is not in the browser version's menu: the
  page leaves the Parquet writer out (it is desktop code, as is the Python
  module's `runs_table`).
- The page asks before it is closed with unsaved runs, works offline after
  one visit, and can be installed as an app. It carries the same typeface as
  the desktop app, B612 (SIL Open Font License), so it looks the same.

## Python

The fitting library is also a Python module, `bspline_varpro`, built from
the same Rust code ([`crates/bspline-varpro-py`](crates/bspline-varpro-py)).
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

## Workspace

| Crate | Purpose |
|---|---|
| [`bspline-varpro`](crates/bspline-varpro) | The fitting library: knots and basis, variable projection, Levenberg-Marquardt, tolerance search, free knots, diagnostics, airfoil helpers, STEP/IGES/DXF export. No GUI. |
| [`spline-fitter`](crates/spline-fitter) | The application core: airfoil and spline files, section splitting, fit settings, the VarPro and Direct LSQ adapters, the fit report, project files, spline file naming, optimizer logs, the runs table (the log's columns) and its Parquet export. |
| [`spline-fitter-gui`](crates/spline-fitter-gui) | The desktop application (egui): sidebar, plots, explorer, dialogs. |
| [`bspline-varpro-py`](crates/bspline-varpro-py) | The Python module `bspline_varpro` (PyO3): reading, fitting, measuring and exporting from scripts and notebooks. |

## Spline file format

`.spline.dat` files start with the airfoil name, followed by comment lines
that describe the curves exactly:

```
NACA 2412
# spline-fitter B-spline v2
# degree 5
# sections 2
# continuity G2
# section 1 control_points 13
# knots 1 0.0 0.0 0.0 0.0 0.0 0.0 0.259864810632751 ... 1.0 1.0 1.0 1.0 1.0 1.0
# section 2 control_points 12
# knots 2 0.0 0.0 0.0 0.0 0.0 0.0 0.43274513071260046 ... 1.0 1.0 1.0 1.0 1.0 1.0
1.000000000000 0.000000000000
...
```

The coordinate lines hold the control points of all sections in order, each
shared junction point once, so tools that only read coordinates still work.
Older files without the header load as one section on uniform knots.

## Behaviour

[docs/spec.md](docs/spec.md) specifies the behaviour in full: algorithms,
constants, file formats, messages and the window, with the design changes
D1 to D24 of its revision 3. It was written for the earlier Python version,
which this workspace replaces. The Rust version follows it, reproduces its
reference fits and file outputs (the tests in `crates/*/tests` hold the
Python results), and differs on purpose where the behaviour was a defect:

- The application starts its own version numbering at 0.1.0 (the Python
  version was 2.0.0); project files record the version that last saved
  them as `app`.
- The side bar's Open button opens any file the app opens, an airfoil
  or a project, as the line beside it says (Python's opened airfoils
  only). The menu's Open airfoil and Open project each ask for their
  kind.
- The version of the running copy stands at the right end of the menu
  bar (`v0.2.0`); in the desktop app a click on it checks for a newer
  release.
- The desktop app looks for a newer release when it starts and offers it
  at the right end of the menu bar, left of the version (`Update to
  0.3.0`). Its window shows
  the release's notes and downloads the file of this copy: the installer
  is run when the app was installed, the disk image or package opened,
  the standalone program shown in the Downloads folder. The check asks
  GitHub for the latest release through the system's `curl` and sends
  nothing about you or your files; Help > Check when the app starts
  turns it off, Help > Check for updates asks now.
- Sections can be Bézier curves (Curve > Bézier, `SplineConfig.bezier`):
  a single span each, the control points one more than the degree. The
  window then sets degree and control points together, of the values and
  of a sweep, and a tolerance search raises and lowers the degree with the
  count, to the lowest degree within the tolerance; each fit of the search
  is saved with its own degree. Python had no such option.
- A junction that sits on a corner of the data is joined with G0 (C0 by
  Direct LSQ and with parametric continuity), whatever continuity is set
  for it (`SplineConfig.split_at_corners`, on in a new window;
  `geometry::cut_into_sections`): with two sections, a sharp nose. Python
  joined every junction alike. Round the sharp nose of a 401-point wedge
  a smooth curve took a minute to fit; two sections joined there with G0
  take a quarter of a second.
  - The section count alone places the junctions; a corner only decides
    how the junction on it is joined. A corner is a clear one of
    `bspline_varpro::corners`, and the junction has to sit on that very
    point. So the setting is one thing, the continuity of a junction, and
    a corner without a junction on it (a ridge, a flap's hinge, a sharp
    nose under one section or an odd count) is fitted like the rest of its
    side. The library still finds and cuts at the corners of any curve
    (`corners`, `split_at_corners`).
  - Of 12,407 library files 1,010 have a clear corner. In 987 it is the
    nose point, where the junction of two sections sits: joined. In the
    other 23 no junction of two sections sits on it: 17 with the corner a
    point or two beside the nose point, and two files each of GOE 777
    (four points behind a round nose), rc0864c (a nose cut off straight,
    a corner a point each side of it) and Saratov (a ridge at 40 % of the
    chord).
  - A run keeps the settings as they were set and the cut it was fitted
    on; the continuity its curve has is derived from the two by the
    function the fit sets its junctions up with
    (`optimize::fitted_junctions`): G0 for two sections at a sharp nose,
    per junction with more (`G3, G0, G3` for four). The table's Per
    junction column, the report and spline files show that; Load
    settings (also by opening a project, whose last run's settings show)
    gives back what was set, G3 at the nose included. Runs of 2.0 files
    that saved the continuity as fitted keep it as their setting.
  - A section that ends at a corner takes of the control-point count what
    its points determine: one fewer than it has, and at least what its
    ends need. With fewer points than that needs, it is fitted to its
    points and more on the smoothest curve through them
    (`corners::smoothest_through`). A tolerance search raises the count as
    far as the other sections' points allow.
  - Spline files name every junction as it is joined (`G0`), and spline
    file names (`naming`) say `no-corners` when corners are left alone.
  - Project files and settings written without `split_at_corners` are
    read as they were made, without it. Each run stores its cut: the
    junction indices and which of them are corners. Earlier versions of
    this application cut the outline at every corner themselves, one
    section more for each beside the count's junctions: a run of such a
    project keeps that cut (with its `layout`) and shows as it was fitted;
    a new fit cuts the outline by its settings.
- A geometric junction is written so that neither section is the reference
  (`constraints.rs`): both are reparameterized towards each other by the
  same amounts. They are the same junctions, but listing the points from
  the other end now only changes signs of the junction's parameters, so a
  fit does not depend on the direction of its points and a symmetric
  outline gets a symmetric curve without a rule for it (NACA 0010, G3, 25
  control points a side, the default smoothing: control points mirror
  within 3.4e-12; with one section the reference, 1e-7 at the smoothing of
  that time). With a smoothing below about 1e-15 a G3 fit of a symmetric
  outline can still come out lopsided (5.4e-7 at 1e-15, 2.2e-2 at 1e-16,
  2.9e-2 without smoothing; 8e-10 at 1e-14): there the points no longer
  decide the curve (its RMS error, 1.6e-7 to 2.2e-7, is below the
  rounding of the points to 1e-6), and the solver, on its way through
  hundreds to thousands of steps, turns to one side. So does a fit whose
  symmetric form is unstable: a symmetric wedge in four sections, G1,
  ends 7.7e-8 off its mirror image in its control points with the
  junctions pinned and 5.3e-7 with them fitted (G2 and G3 within 1e-8),
  rounding of about 1e-12 after ten evaluations growing about twofold
  each evaluation.
- Nothing at a junction is taken from one section's side. The point two
  sections share has its integer as its parameter, no unknown, and is a
  point of both sections (in the fit, in the knot gaps, insertions and
  removals of a tolerance search and in the per-section deviation of the
  report); the other points' parameters are unknowns of their own section,
  spread between its ends. In the source that point's parameter was an
  unknown, its column the derivative of the section starting there, and
  one normalization spread all parameters over the whole chain, so points
  crossed into the next section and a fit listed from the other end
  differed (NACA 2412, two sections of 25 control points, G1 to G3, pinned
  or fitted junction: control points 5.6e-9 to 1.9e-6 apart, now 1e-12 to
  3e-11; a wedge in four sections, G3: control points 1.2e-2 off its
  mirror image, now 3e-10 pinned and 8e-9 fitted). The reference fit
  took 39 evaluations for Python's 33 (31 with the junction point's
  parameter free); it takes 32 since the smoothing weighs the curve's
  bending (below).
- A parametric junction (C1 to C3, and every junction of Direct LSQ) is
  the join of one curve over the points' parameter, cut where the
  sections meet: `C_a^(r)(1) / T_a^r = C_b^(r)(0) / T_b^r` with
  `T_s = Σ |ΔD|^e` the interval of section `s`'s points in their
  parameterization (centripetal, `e` = 0.5, for VarPro; Direct LSQ's own),
  the geometric junction with its speed ratio fixed at `T_a / T_b`
  (`constraints.rs`); a geometric junction's speed ratio is pulled
  towards the same `T_a / T_b`. Python equated the derivatives per unit
  of each section's own parameter, which asked the section of the shorter
  interval to cross the junction as fast as the other, so where the cut
  fell shaped the curve, and took the speed ratio of a geometric junction
  from the sections' lengths, which centripetal points do not imply.
  A section whose points all coincide is refused: it takes no interval.
  Python gave it the length 1, in the data's unit, for a geometric
  junction's speed ratio, so such a fit changed with the scale.
  Sections of equal intervals are joined as before, and reversing the
  points asks for the same curve. NACA 2412 cut at points 70 and 80 (15,
  8 and 15 control points, the nose section 1/19 as long as the upper
  one), VarPro: RMS 7.48e-6, 8.08e-6, 6.63e-6 at C1, C2, C3, now 3.39e-6,
  3.48e-6, 3.64e-6 (4.85e-6, 5.26e-6, 5.70e-6 with the lengths' ratio);
  Direct LSQ, centripetal: 4.90e-5, 5.43e-5, 7.70e-5 (6.42e-5, 2.17e-4,
  3.35e-4 with the lengths' ratio). The reference Direct LSQ C2 fit is
  1.893e-5, max deviation 4.313e-5, RMS deviation 8.747e-6 (Python
  1.897e-5, 4.722e-5, 8.807e-6).
- A junction between sections that share no point (the library and the
  Python module take such chains; the application always cuts at a
  point) is fitted, pinned or not (`ChainConstraints`): there is no data
  point on it to pin it to. Python pinned it to the last point of the
  ending section and evaluated that point on the next one, so listed the
  other way round the other section's first point was the reference
  (NACA 2412 cut as points `[..80]` and `[80..]`, G2: pinned at
  (4.1e-5, 3.49e-3) one way and (0, 0) the other, control points 1.0e-2
  apart). Both end points now start half a step off the junction, each
  on its own section (`chain_parameters`).
- Open uniform knots are mirror-exact (`open_uniform_knots`): the upper
  half is `i / m` and each lower knot `1 -` its mirror image, so the
  vector reversed is itself bit for bit. Python's `i * (1 / m)` left a
  knot an ulp off its mirror image for most counts.
- The airfoil reader drops repeated points, a repeated outline, stray points
  after the closing trailing edge and lone mistyped points
  (`io::clean_outline`); Python kept them, and the fit had to loop or stop
  and turn back to pass them (half of a 12,400-file library repeats its
  leading-edge point).
- A file's decimals are those its values use: trailing zeros are the
  writer's padding unless another value fills that place, so the file has
  the most decimals any value fills (`io::file_precision`). Python counted
  the decimals written, so a file that pads every value to 8 decimals but
  fills only 5 (bigfoil writes `0.99956000`) read as 8 decimals and got a
  rounding, and from it an automatic tolerance, a thousand times too
  small; of the 12,407 original files of the library, 3,631 write more
  decimals than they use. Numbers in e-notation, written to a number of
  significant digits, cap the count at the fewest decimals any of them
  writes; Python took the fewest of plain and e-notation numbers, so an
  integer row among e-notation numbers (a "999 999" end mark) gave the
  file no decimals at all. Only the points kept count: a mistyped point the
  reader removes sets no decimals. A file read again keeps the airfoil a
  project holds, whatever decimals it now reads as (the points and names
  decide).
- The reader keeps an airfoil where the file has it, in its units
  (`io::LoadFrame`, both steps off by default); Python normalized every
  file. Normalize (the spec's 3.7) and Align, a step Python did not have,
  are two check boxes of the load window, which every airfoil read now
  passes through (opened, dropped or pasted, in the browser too; Python
  had no such window, and this app's showed only for a file with
  mistakes). They keep the user's last choice, off at first
  (`load/normalize` and `load/align` in the settings, in the browser its
  local storage), and the preview shows the points where they will load.
  Align turns the outline about its leading edge until the trailing-edge
  midpoint is level with it, in its units; Normalize divides data in
  percent by 100, moves the leading edge to (0, 0) and scales the chord
  to 1; with both the chord runs from (0, 0) to (1, 0). A checked box is
  applied exactly, always (to the rounding of f64): Python kept data
  within 5e-3 of a unit chord as written, and so a cambered NACA section,
  whose point farthest from the trailing edge lies up to 0.014 chords
  above its designer's (0, 0) and 0.8 degree off its chord line (4424),
  now moves and turns that little. The leading edge is the point farthest
  from the trailing-edge midpoint, as everywhere else in the app
  (`Chord`), where
  Python took the smallest x, measured the chord along x and moved y by
  the trailing edge's: its leading edge stayed off (0, 0) where it was not
  level with the trailing edge, a tilted outline got a chord of 1/cos θ,
  and a file listed from the nose round to the nose was scaled up by the
  short x distance from its ends to its nose (1400 times in one). Of the
  parity test's 599 fuzzed files 81 normalize otherwise than in Python,
  each by that rule alone (with no shortcut for those within 5e-3). The decimals scale only with Normalize, so a
  drawing in millimetres keeps its whole numbers. The corner test and the
  default tolerance take the airfoil's decimals and its chord instead of
  reading the decimals from the points and taking the larger of the x and
  y ranges, so neither changes when the outline is turned (a level
  unit-chord airfoil gets the values it got).
- Several airfoils load at once (new; Python opened one file at a time):
  File > Open airfoil, the side bar's Open and the browser's picker take
  several files, File > Open folder of airfoils takes every airfoil file
  of a folder (`.dat`, not `*.spline.*`, not its subfolders, sorted by
  name; in the browser in Chrome and Edge),
  and a drop of several files or of folders opens them all, where Qt
  opened the first file dropped (a project among them still opens alone).
  They wait together in the load window for several files, titled Open
  airfoils: the list of the files at its left (name, points, the count of
  mistakes in alert, "Not read" with why for a file that could not be
  read), the file selected in it as the load window shows one, with its
  own corrections, and Normalize and Align placing every file; Load {n}
  airfoils adds each to the project (one it holds is not added twice),
  opens its folder in the log and shows the first: "Loaded 12 airfoils,
  normalized | 1 could not be read", the message log saying why.
- Every length the app takes or gives is in chords of the airfoil
  (`geometry::ChordFrame`), so a tolerance of 1e-5, typed or derived,
  means the same on a file in millimetres, in percent or at unit chord;
  the fit itself runs in the file's units. The deviations, the RMS error,
  the rounding of the data, the leading-edge radius and the junction gaps
  are divided by the chord, the curvature and its jumps multiplied by it,
  the slope of the curvature and its jumps by its square and the
  roughness by its cube; a place ("at x 0.570", the run table's Worst
  point, the search's message, the Corners row, the trace) is x/c, along
  the chord from the leading edge, which is at x/c 0 and the trailing
  edge at 1 everywhere. The chord is always the true one, at unit chord
  too: on a cambered section whose farthest point lies off (0, 0) the
  values per chord differ from those of x by up to about 0.15 % (a NACA
  4424's chord is 1.0012 long). Runs store these values, and runs stored
  before (which measured an airfoil within 5e-3 of a unit chord by x)
  keep the values they stored; a new run measures by the true chord.
  Python measured in the units of the points. An outline whose ends are its farthest
  points from their midpoint (an arc, an S) has no chord apart from its
  trailing edge: it is measured as it is, and Normalize and Align leave it
  where it is. The profile's axes say x/c and y/c only for an airfoil at
  unit chord and level within 5e-3 (by its farthest point, or as its
  designer drew it, with its foremost x at 0, so that a cambered NACA
  section the app makes reads x/c), x and y otherwise: a matter of the
  titles alone.
  - Export CAD's Scale is the chord of the exported airfoil in its units:
    the coordinates are multiplied by Scale over the airfoil's chord, as
    the dialog says, so a remembered 250 makes a 250 mm chord of a file in
    millimetres too (Python multiplied the coordinates by it).
  - Save fitted airfoil writes where the airfoil was loaded, in its units,
    with at least the decimals that resolve a millionth of the chord (6 at
    unit chord, 4 at a chord of 250).
  - The `tol` part of spline file names (`naming::output_name`) is in
    chords, and `.normalized` and `.aligned` are added only for a file
    read so, so the default names are as they were.
  - The Python module's `read_airfoil` takes `normalize` and `align` (both
    false), and `fit_airfoil` takes and gives its lengths in chords.
- A text or file of whole numbers keeps its 0 decimals, which it has: a
  drawing in millimetres gets an automatic tolerance of one unit of its
  last decimal (in chords). Python loaded and pasted with `precision or
  6`, which read where the file has the points would ask such a drawing
  for 1e-6 mm.
- An airfoil a project holds is the one with the same points and names.
  Projects written by the Python version or by earlier builds hold every
  airfoil normalized; a file the old rule moved or scaled (one in percent,
  of another chord, or with its leading edge off (0, 0)) opened now with
  the boxes off, or with other boxes, has other points, and the project
  gets a second airfoil of that name, without the runs of the first, which
  stays. Accepted: the project format does not record the choice and stays
  3, and files at unit chord open as the airfoils the projects hold
  with the boxes off (with Normalize, a file within 5e-3 of a unit chord
  is now placed exactly, where Python kept it as written).

- Progress goes through typed observers, not process-global counters and
  callback signature inspection; a stopped fit is a flag, not a message
  comparison.
- Direct LSQ builds its junction constraints with the library's chain
  constraints instead of a second hand-written copy.
- Direct LSQ solves for the control points' offsets from the data
  centroid, and a fairing term, the chain's bending at a weight of 1e-15
  (in the Smoothing weight's units), takes the place of Python's ridge
  `1e-10·|P|²`. The ridge pulled the control points towards the
  coordinate origin: NACA 2412 moved by 1e5 gave control points 1.05e-5
  apart, now 3.1e-11; with more control points than the points determine
  (30 to 21 points a side) a shift of 1 moved the curve by 0.10, and the
  curve left the airfoil by 2.2e-3 between the points. Of the curves that
  fit the points equally well the fit now takes the one that bends least
  (7.2e-5 from the airfoil), whatever the points' position and direction
  (to the rounding of a solve the points leave ill-conditioned: 4e-8 at
  worst for the points moved by 1e5 or reversed).
  A fit the points determine changes by less than 1e-6 of its RMS (the
  reference C2 fit by 4e-10). A chain of degree 1, which does not bend,
  takes the one that stretches least (weight 1e-11): control points the
  points leave open lie on the line between their neighbours, 1.46e-3
  from the airfoil at 30 control points to 21 points a side, where the
  smallest offsets dipped towards the centroid, 2e-2. Counts the points do
  not determine are fitted rather than refused: Direct LSQ is the method
  that always gives a curve from one solve.
- The KKT solver (`KktSolver`) scales every constraint row to unit norm
  before its regularity test, its LU and its fallback, and scales the
  multipliers back. A G3 row's entries grow as the cube of the control
  points, so Python's unscaled matrix had a condition number of 5.5e7 at
  25 control points a section and 3.0e9 at 60 (NACA 2412), 1.3e2 and
  1.8e2 with the rows scaled, and its pivots could fail the test on a
  regular problem. A singular system is solved on the null space of the
  constraints, at the smallest norm of the control points' offsets from
  the data centroid. Python's pseudo-inverse of the whole matrix gives the
  same offsets where the constraints are consistent (the norm of the
  multipliers does not pull on them) and differs only where they
  conflict; its fault was that its cutoff, like the regularity test, was
  relative to the unscaled rows. The fallback's factorizations are
  rank-revealing QR (complete orthogonal decompositions), not an SVD:
  nalgebra's SVD came back wrong without an error on such a matrix (a
  degree-1 fit with more control points than points), and the fit was no
  minimizer and moved by 1.6e-3 with the listing.
- Changes the window makes as one action (applying a run, the best values
  of a sweep) are one undo step because the settings settle once per frame,
  not through an explicit history group.
- The fit report is a native table, not HTML.
- The deviation overlay draws every whisker outward, its length the size of
  the deviation, in pencil, its tip a dot for a point outside the curve and
  a ring for one inside, and in alert beyond the tolerance (the Logbook
  entry on the profile below); Python drew signed whiskers on both sides in
  the section colors. The tolerance is one dashed line outside the data
  points, not one on each side, shown from the sidebar's tolerance as soon
  as the goal is one. Python's Height (a share of the chord the tolerance
  was stretched to) is a Scale: whiskers and the tolerance line are that
  many times the real distance (Auto by default, below), so the line shows
  how far the tolerance really is.
- A deviation whisker runs on the line from the point's foot to the point.
  Where the foot is a junction, it is on both sections, and its side is
  that of both; Python took the first-listed section's normal, so at a
  corner the whisker pointed along one section's normal, another one when
  the points were listed the other way, and reached the point in neither.
  Beyond an open end of the chain it now reaches the point too.
  Where two curves are as near (the first and the last at a closed
  trailing edge), a point's foot is on the one the chain has reached, so
  the last point stands on the last curve in the trace; Python put it on
  the first.
- The live deviation searches the foot points on each step's curve instead
  of refining the previous step's: the solver's steps move a point's
  parameter anywhere on the curve, and the refined feet then joined points to
  the wrong part of it (whiskers across the airfoil).
- The Smoothing weight weighs the chain's parametric bending as one
  curve, `Σ_s (T/T_s)³ ∫|C_s''|² du` with `T_s` the interval of section
  `s`'s points in their centripetal parameterization and `T` the chain's
  (`problem::bending_weights`): the same for the same curve on any knots
  and at any count, and cut anywhere the points' parameters are in step
  with their measure. It is parametric, as Python's was: it measures how
  the curve is run as well as its shape, equals `L³ ∫κ² ds` only at a
  steady speed, and the fit, which moves the points' parameters, lowers it
  mostly by running the curve more evenly (NACA 2412, two sections of 25,
  G2: the default smoothing lowers it 45 times from the fit without
  smoothing, RMS 1.64e-7 to 8.79e-7, the geometric bending the same to
  five digits). Python divided each section's
  `∫|C''|² du` by the trace of its matrix, a property of the knots, so the
  weight acted per knot span (per unit of smoothing 8.3e-4 at 8 control
  points, 8.3e-6 at 25, 8.8e-7 at 60 on NACA 2412) and per section length
  cubed, and free knots lowered the penalty by packing onto the gap floor
  without changing the curve (NACA 0012, two sections of 12, G2: both
  sections' first knots at 0.05, 0.10, 0.15, RMS 5.04e-7 against 4.55e-7
  on uniform knots; now none on the floor, 2.76e-7 against 2.94e-7). The
  weight now has no unit and means the same at any scale, knots and
  control-point count. It weighs the bending against the mean
  squared distance of the points (the penalty times the point count),
  where Python weighed it against their sum, so more points of the same
  outline turned the smoothing down: NACA 2412, G3, 15 control points, 81
  and 161 points a side (the parameter's midpoints interleaved), curves
  2.6e-6 apart in Python's way, 4.1e-8 now. The reported errors and the
  loss history stay per point (RMS and maximum distance), without the
  penalty. Its default 5e-12 is the 1-2-5 value nearest the one that
  gives the default fit (25 control points, G3, 161 points) of NACA 0012
  and 2412 the bending weight Python's 1e-3 gave it (6.46e-12); the
  library's tolerance search takes 5e-16 for Python's 1e-7. Smoothing
  values quoted in this list from earlier measurements are of Python's
  weight. The window keeps the sidebar's weight under a new name, so a
  smoothing kept by an earlier version is not read. Smoothing values
  stored before 0.3 meant something else: project files keep the weights
  their runs were fitted with, of Python's kind, as they were written (no
  rescaling on load), so an old run refitted with its stored value gives
  a differently smoothed curve (on the default fit above, a 1e-3 now
  weighs the bending about 150 million times as much as it did then; as
  the old weight acted per knot span and per point, the factor depends on
  the run's control-point count, knots and points, about a hundred times
  smaller at 8 control points).
  - The reference fit is 8.889e-7 in 32 evaluations (Python 8.978e-7 in
    33), max deviation 4.509e-6 (Python 4.587e-6).
  - The reference tolerance search (1e-6, G2, free knots) ends at 9 and
    10 control points after 8 refits, max deviation 9.32e-7 (Python 11
    and 11 after 9, 7.93e-7); on uniform knots at 11 and 12 (19 and 18
    with the old penalty, which weighed the bending far more at few
    control points).
  - A short section's bending counts like any part of the curve's, where
    the trace all but exempted it: the three-point face of a cut nose,
    between two corners, is flattened by 5.2e-5 at its middle point by the
    default smoothing (1.1e-6 before), and fits of few control points are
    smoothed far less than before (Saratov at 8: RMS 1.6e-4, was 2.9e-4).
- A free-knot fit has no preferred end. The penalty's square root is its
  own quadrature, a row of weighted second derivatives at every Gauss node
  of every knot span, from which the penalty matrix is built too; Python
  took its Cholesky factor, which is triangular in the order of the control
  points, so the points listed the other way ran another model once the
  knots moved. The knot columns of the Jacobian are exact, the derivatives
  of the basis, the penalty rows and the junction rows passed through the
  same KKT sensitivity as the other columns; Python took forward
  differences of fresh solves, a step in the direction the points run, whose
  rounding differed between mirror-image knots and stopped fits early. A
  symmetric outline now gets mirror-image free knots and control points
  (NACA 0012, 21 and 31 points a side, 7 and 8 control points: 1e-12 to
  3e-10 apart, were 2.3e-6 to 0.29; at 81 points a side a G3 fit can
  still stop lopsided in a flat valley above the symmetric fit, spec 8.11), and a
  cambered one the same fit from either end (NACA 2412, 15 of the same 16
  fits: 3e-12 to 7.9e-9 apart, were 4.8e-7 to 7.2e-5; G3 at 7 control
  points and 31 points a side, in a flat valley, 3.9e-5, and with the
  junction fitted at 21 a side 1.2e-5, as far as the same points moved
  by a quarter end from the first, 5.8e-6: rounding grown along a flat
  valley, spec 8.11). The fits follow flat valleys to the optimizer's own
  test instead of stopping on the noise: more evaluations (25 control
  points a side: 1111 to 2566, were 49 to 422), each a third to a fourth
  of the time, and lower errors (NACA 2412 at 25: RMS 2.46e-7 to 2.57e-7,
  were 3.06e-7 to 3.43e-7).
- The library's tolerance search (`fit_to_tolerance`, also in the Python
  module) has no section order, and a tie in it is a tie. It lowers the
  counts, or removes free knots, in rounds from one common fit: every
  section tries a step down, the trial of least deviation is kept, and
  trials tied with it (deviations within 1e-4 of each other, what the
  fits' stopping test resolves) are taken together, the search ending if
  together they miss the tolerance.
  Free knots go into every span tied for the worst deviation, one knot per
  peak of the deviation (neighbouring tied points are one peak, at their
  middle), tied knots are removed together, and a point on a knot is in
  both its spans. Python lowered section 0 as far as the tolerance allowed
  before it tried section 1, and broke ties by index, so a symmetric
  outline got a lopsided result that changed sides with the listing (NACA
  0012, 61 points a side, G3, 1e-5: 6 and 8 control points on uniform
  knots, now 8 and 8; free knots 6 and 7, now 7 and 7 with mirror-image
  knots; one section holding both surfaces, 1e-4: 10 control points, every
  interior knot on one surface, now 8 with mirror-image knots and a lower
  deviation, 2.35e-5 against 2.49e-5). More control points in all can be
  the price: a symmetric search stops where the symmetric step misses the
  tolerance. A tied group is inserted or removed in one round, so a round
  can add or remove more than one knot. The search is as symmetric as its
  fits and no more: where rounding turns a fit of a symmetric outline to
  one side (G1 to G3 junctions at the search's weak smoothing, spec 8.11),
  the search goes on from it (NACA 0012, two sections, G3, uniform knots,
  2e-6: 9 and 7 control points, the 9 on the surface listed first, as the
  warm-started fit at 9 and 9 is 1.22e-6 off one surface and 6.79e-7 the
  other).
- Tolerance fits use the sidebar's Smoothing weight (Python used a fixed
  1e-7 and greyed the field out), and it can be swept in tolerance mode.
  Tolerance runs of project files before format 1.1 are loaded with the
  1e-7 they were fitted with.
- A tolerance search is a series of fixed-count fits, each exactly the fit
  a single run of that count makes (fresh, from the same start, the same
  count in every section, with free knots too): from the start count one
  more at a time until a fit meets the tolerance, or, when the start count
  meets it, one fewer at a time while they still do. Double-clicking one of
  its runs sets the sidebar to that fixed-count run, which fits the same
  curve again. Python started each refit from the one before and added
  control points where the fit was worst (one per knot span beyond the
  tolerance, so the count nearly doubled each round: 6, 7, 9, 13, 21, ...),
  and no single run could repeat its fits. Measured on one section from 6
  with uniform knots and smoothing 0.001, the fresh fits end within 4
  control points of a warm-started search and as fast (HM51 at 1e-4: 28
  control points in 0.9 s; Darkstar root at 1e-5: 67, against 65). With
  smoothing 1e-7 fresh fits can need more (HM51 at 1e-5: 48, where warm
  starts reached 30).
- A tolerance search is a folder in the run table, "Search 1", "Search
  2", ...: its row shows the search's settings and the fit it ended on
  (Control points and Max deviation of that fit; Iterations counts its fits,
  Converged says whether it met the tolerance). The chevron, or Right and
  Left, opens and closes it; inside are its runs, plain fixed-count runs.
  Double-clicking the search's row sets the sidebar back to the tolerance
  search; Delete on it deletes it with its runs. A new search of the same
  settings replaces it. In the project file a search holds its runs.
- A project holds several airfoils, where Python's held one. Opening,
  pasting or creating an airfoil adds it to the open project and shows it
  (one the project holds already is shown again, with its latest fit)
  instead of asking about unsaved runs and starting a new project; File >
  New project starts an empty one, and Edit > Remove airfoil from project
  removes the one on screen with its runs (Restore deleted runs brings them
  back). Every run and search is of one airfoil: the run table has an
  Airfoil column, and selecting a run shows its airfoil (the Airfoil block
  names the airfoil on screen; there is no list of them beside the
  table). Opening a project selects the first row of the table that
  shows a run (an airfoil's folder stands for its best run), so the
  table, the plots and the report are of one run, with the sidebar set
  to the last run's settings. A fit replaces the run of the
  same settings of its own airfoil only, and a sweep compares the runs of
  the airfoil on screen. The runs plot shows the runs of every airfoil;
  the Airfoil column's filter narrows them to one. In the run table
  (the Rows and the Columns views) an airfoil is a folder, always, as a
  tolerance search is, since the project nests airfoil > runs and
  searches (always, no setting turns it off; there is no other container):
  a row each (its run count, its best run's Max deviation and Control
  points), opening to its runs and searches (in the Columns view a
  column, its chevron in the head, Down and Up). An airfoil not fitted
  is a row of its own, "not fitted", and selecting it shows its points.
  It is filtered by its name alone (the words of the filter text and the
  Airfoil column's filter, whose list holds it): a filter on a column it
  has no value in leaves it shown. Delete on airfoil rows asks "Remove
  naca0012 and its 2 runs, and 3 other runs, from the project?" (runs of
  other airfoils selected counted apart), with "Remove airfoil" over one
  and "Remove 2 airfoils" on the button for several. In the Chart, which
  shows runs, an airfoil's row in the selection becomes its best run's.
  A project opened from a file starts with its folders closed but for
  those that hold the run it shows; an airfoil opened, pasted or created
  in the session opens, and a fit opens its airfoil, so each new run
  shows in the table. The airfoils and searches open are of the project:
  another project, or a new one, starts with them closed, and they are
  not kept between sessions. A project file holds
  one outline an airfoil, so the Airfoil block offers no choice of
  outlines.
- An airfoil is called by its file, not by the first line of the file: a
  file is named after its airfoil, while the first line says anything
  about it (`as5045.dat` begins "AS5045 (15%) | Ref: http://..."). The file
  name stands in the Airfoil block, the Airfoil column, the statuses and the
  report's title; the first line is shown under the name in the Airfoil
  block (and in its tooltip) and under the report's title, and stays the
  first line of the files written. An
  airfoil made by New NACA airfoil is `naca2412`; a pasted one, without a
  file, is called by its first line.
- Batch convert is gone (deliberately; Python and earlier Rust versions
  had it): it fitted a folder of `.dat` files into `.spline.dat` files of
  another folder. The airfoils of a folder now join the project (File >
  Open folder of airfoils), and Fit > Fit all {n} airfoils, or Fit the {k}
  selected airfoils (the airfoils the log's selected runs, searches and
  airfoils are of), fits them in one job, in the log's order, each with
  the settings column exactly as Fit spline would fit it on screen (its
  own cut, its own automatic tolerance; with a sweep on, the whole sweep
  each), its runs added as Fit spline adds them, a search with all its
  fits. Fit spline is a split button: its chevron part opens the same two
  items. The plots show the airfoil being fitted, the log follows the
  runs, and the status says `[3/12] Fitting e387...`, then `Fitted 12
  airfoils in 41 s (1 failed)` with the failures in the message log; at
  the end the airfoil that was on screen shows again with its new run.
  Save spline writes the spline file of the fit on screen, and File >
  Save splines of the selected runs writes one of each run the log's
  selected rows show (a search's row the fit it ended on, an airfoil's
  row its best run) into a folder, named as Batch convert named its
  files (spec 16) from the airfoil's file and the run's settings
  (`naca0012.deg5.n30.tol1e-4.spline.dat`; a run normalized and aligned
  to its curve is written so and says `.normalized.aligned`), a name
  taken twice numbered ` (2)`. Where files are there already it asks
  once: Replace, Skip existing (the default) or Cancel. In the browser
  it needs Chrome or Edge, which can write into a folder.
- The window is laid out as the Logbook design has it: the settings
  column at the left, the sheet (the airfoil's title row with the Export
  icon, the profile and the strip of plot toggles) with the report column
  at its right, and the project explorer as a log across the full width
  under them, past a rule that can be dragged. In windows too narrow for
  the report column (below about 1262 wide) its Report and Points are tabs
  of the sheet's title row. The least window is 880 x 420.
- The report column's Points tab has the tables of points:
  Data (the points of the airfoil on screen as it is
  loaded, with the decimals of its file) and Control points (those of
  the fit on screen, a table a section, with the 12 decimals a spline
  file has). The copy glyph in the column's tab row
  (not a button under it) puts the table on the clipboard, tab separated,
  so it pastes into a spreadsheet as cells, and shows a check for a
  moment. A click selects a
  cell of such a table, a Shift-click the block from the first selected
  cell to that one, a click beside the columns the row, Ctrl+A all, and
  Ctrl+C copies what is selected. In the run table Ctrl+C copies the
  selected runs under the heads of their columns. The values elsewhere
  (the report's header and facts with its junctions, the status
  line) are text that is selected with the pointer and copied with
  Ctrl+C; in the window of a file's mistakes Ctrl+C copies the row shown
  in the preview. The tab is kept
  between sessions.
- File > Export runs as Parquet (desktop) writes the run table as a data
  frame, as the project file, a nested document, stays JSON: a row a run,
  every column of the log (hidden ones too) in the log's order and named
  as the log names it, with real types: counts as 64-bit integers, the
  run's number unsigned 32-bit, settings and measures as 64-bit floats bit
  for bit as the run keeps them, texts as UTF-8, yes or no as booleans,
  the date as a UTC timestamp, the control points of each section as a
  list; the worst point is two columns, its x/c and its side. A setting not
  used and a measure not measured are null. zstd-compressed, a row group
  per 65 536 rows. The library's 12 407 runs write in about 0.1 s to
  0.50 MB (the log's text of the same cells is 1.87 MB). The log's columns
  are the core's (`spline_fitter::runs_table`), so the export, the window
  and the Python module's `runs_table` share them.
- A project that takes longer than a second to open or to save does so
  behind a progress bar with Cancel, the window drawn ten times a second
  meanwhile. A cancelled save writes no file and changes none; the file
  is of the project as it was when the saving began.
- Project files are format 3 (spec section 15), written on every
  save. Release 0.2 and the Python version do not open them and say to
  update; files of formats 1 and 2 (Python's, releases 0.1 and 0.2) are
  imported once on opening. What differs from format 2 and release 0.2:
  - The file nests as the project does: an airfoil holds its points (one
    flat list), its runs and its searches, a search its fits. There are no
    ids; run and search numbers are the ids and are never given again,
    also after reopening (the counters `next_run` and `next_search` are in
    the file). One compact record per line: the 96 MB library is 57.8 MB
    with every measure of its reports (50.3 MB as imported, before they
    are measured) and opens in 1.6 s, as format 2 did, and saves in 0.6 s,
    where it took 4.2 s; AG 25 is 36 MB, from 104.
  - Each run stores the settings as set and the cut it was fitted on
    (above); it is drawn, and its report measured, on its own sections,
    not on the airfoil's last split, so runs of different section counts
    live side by side. Direct LSQ runs show the continuity they have (C2
    for a G2 setting, C0 at a corner), where the table showed G2.
  - A refit replaces the run, or search, of the same airfoil, cut and
    settings as far as they change the fit (the continuity compared as
    fitted on the cut; the smallest knot gap only with free knots; Bézier
    and the target only with a tolerance), and keeps its number and its
    place.
  - Deleting the fit a search ended on keeps the search, which then shows
    its last fit, and Restore brings both back; the file no longer points
    at a run that is gone. The fits of a search take its date. The fitting
    library's message of each fit and a search's deviation are kept.
  - A run's report keeps every measure the report shows, taken once
    when the run is fitted: the deviations, where the largest is (as the
    index of that point among the airfoil's points; its x and its side, by
    the leading edge, follow from them), the curvature measures with the
    inflections, at each junction its gap, angle and jumps and the size of
    the curvature and its slope there (what a jump is judged against), and
    the thickness and camber. A shown run's report appears at once from
    them, and the log sorts and filters by them. There is no version: a
    measure a file lacks (one written before it was kept) is measured,
    one it holds is never taken again. Formats 1 and 2 took the curvature
    measures and the shape otherwise (each section's extrema on its own,
    one side's leading-edge radius, the shape from the horizontal through
    the trailing edge), so the import keeps only their deviations. What a project's runs lack is measured in the background once
    it is open, the curvature measures first, then the shapes, on as many
    threads as the processor has cores less one, so that the window keeps
    a core of its own, and without making the project unsaved. In the
    window, on 6 cores (5 threads) beside another busy program, the
    library's curvature measures came at 23 s and the shapes at 86 s; the
    window holds still once, 0.5 to 0.9 s, as the log takes the curvature
    measures and is made again (the core's import test, on all 12
    hardware threads, measures the library in 48 s). A save keeps them:
    the library saved with every measure opens to its first frame in 1.2
    to 1.7 s. Python's projects (format 1) are imported the same way.
    Format 3 has not been released, so what it gains keeps it at 3.
  - The version is a counting integer, written `"format_version":3`, not
    a text of three numbers: what a key adds that a reader ignoring it
    would misread counts it up, nothing else. Files written `"3.0.0"`
    before (by builds of this release) read as format 3 and save as `3`;
    those builds refuse a file written `3`, so none of them reads a run's
    `transform` it would drop.
  - Left out where they are their default: open-uniform knots, the RMS
    error equal to the error, iteration numbers 1, 2, ..., a fit's settings
    equal to its search's, and what a report repeats of the fit (counts,
    degree, tolerance, precision floor, which a Python-era report may get
    back changed in its last digit). Every float reopens bit for bit.
  - Read strictly: a fractional integer, an unknown name, a key given
    twice, a number taken twice, a bad cut, a search without fits or one
    that ended on a fit it does not hold is an error naming its place,
    never a silent default. Older files are still repaired on import, now
    with the repairs in the status line: runs naming a missing search,
    searches without runs, numbers given twice, an unknown continuity, a
    cut the file does not tell.
  - Dates carry their UTC offset and microseconds, and the Date column
    sorts by the instant; imported dates keep their text. `app` and
    `platform` name the last application to save the file. A file without
    a version is format 1.0.0, as the spec says (release 0.2 took 2.0.0).
  - Saving streams the file: on the desktop to a temporary file that
    takes the project's place at the end, in Chrome and Edge to the file's
    writable stream, elsewhere to a download offered when it is whole; the
    whole text is never held, and a cancelled save leaves the file as it
    was. In the browser a project must be UTF-8, as on the desktop.
  - Saving over a file of format 1 or 2 asks once: "<file> was saved by an
    older version. Saving converts it to format 3, which versions before
    0.3 cannot open." Convert, Save as... (the old file stays) or Cancel.
  - Adding an airfoil, and removing one without runs, are changes that New
    project and Open ask to save. Smoothing values of older projects' runs
    are kept as they were written. Smoothing values stored before 0.3
    meant something else (the penalty was rescaled, see the Smoothing
    weight above), so an old run refitted with its stored value gives a
    differently smoothed curve. The view (the airfoil and run on
    screen) and the airfoils' source paths are not saved.
- The run table lays its rows out when the runs, the filters or the sorting
  change instead of on every frame, and writing a project no longer expands
  every number to 800 digits to look for a rounding tie: a project of
  12 000 runs draws in under 10 ms a frame.
- The log's Rows and Columns views lay out only the cells in view along both
  axes. Each run's cells are measured once (a filter typed, a sort, Only
  differences or a hidden column measures nothing again), and the scroll
  bar's ticks are worked out when the rows, the selection or its height
  change, merged where they touch: with 12,407 runs, all of them selected,
  a frame takes about 3 ms in the test build. Each row's cells are written
  and measured once for what the row is made of (the run and its airfoil),
  so a run added writes and measures its own row alone, and the runs
  plot writes its tooltips when hovered: with the library open, a run
  added costs about 50 ms in all where it cost about 0.6 s, a finished fit
  of a sweep or of several airfoils one frame of about 20 to 30 ms where every frame
  took 0.25 to 0.5 s, and a filter typed about 40 to 50 ms (0.15 to 0.25 s).
  `src/perf_tests.rs` measures the window's frame times on the library
  (`SPLINE_FITTER_LIBRARY`, ignored tests). In the Columns view the wheel
  scrolls it sideways where all its rows show (it did nothing there without Shift). A selected run
  is in the selection grey and the run under the pointer in the hover
  grey in both views (as rows the selection was the grey of selected text
  and the hover brighter than it), both scroll bars page on a click
  beside the handle, and Delete deletes the selected runs in the Columns view too.
- The log fills its band under the sheet, in Rows or in Columns. Load settings,
  Delete and Copy are flat icons at the right of its top row, and the
  facts of the selected run (the airfoil's name, what its file says of
  it, then each fact with its label, the optimizer too, which was the run
  details' title) are in the report column's header, where the run
  details were. The empty log's hint stands beside the row names in
  the Columns view, not over them.
- Fit spline is the last control of the settings column and stays there,
  under Live preview (a segmented choice, Minimal | Moderate | Detailed,
  across the control column; Python's was a combo box in the plot's
  toolbar) and a plan line that says what it will do ("Fit 2 ×
  25 control points, degree 5, G3.", "23 fits: control points 8 to 30,
  degree 5, 2 sections, G3." with every setting the sweep's fits use and
  how many the sweep leaves out, "6 tolerance searches: ..." where each
  step is a search, "Tolerance search: the fewest control points, from 6,
  ...") or what the running fit does ("Fitting the 5th of 23: degree 5,
  12 control points. Lowest RMS deviation so far 6.65e-05.");
  Python's button moved up with every fit and said nothing before a sweep.
  While a fit runs, Cancel takes its place with how far it is ("12
  evaluations", "searching, fit 4", "5 of 23", a sweep's share filled in
  ink); Esc cancels too. A single fit stops at once; a sweep, the fits of
  several airfoils or a tolerance search asks first ("Cancel fitting": how
  far it is and that
  what was fitted is kept; Keep fitting is the default and Esc's), and
  goes on while it asks. Python stopped any of them at once.
- The settings column has the sections Goal, Curve and Solver under the
  Airfoil block, each opening and closing (remembered), a closed one
  saying its values; the Advanced section is gone (Per junction is in
  Curve, Smoothing and Optimize positions in Solver), and with it its "N
  changed" badge. Every control fills one control column, so all end on
  one right edge; the trailing slot holds only sweep icons, and a swept
  setting reads "[start] to [end]". A sweep turned off and on again, or
  after a sweep ended, takes the end (and smoothing's step) it had, for
  the session; the spec's sweep starts at twice the value, or ten times
  the start, each time it is turned on. A state line under the column's head
  says how the fields stand to the shown run, or to the tolerance search
  the shown run is a fit of ("Differs from run 9 in degree and
  smoothing", "Same as search 4"; a swept field always differs), and a
  tick marks each such field, saying what the run used on hover.
- Continuity and Type are one matrix, G0 to G3 over C0 to C3: a cell sets
  the order and the kind together (Direct LSQ dims the G row). The Per
  junction text field is a chain of the sections with a chip a junction
  (its continuity, its place under it); a chip sets the junction apart or
  back to Continuity, so the setting always holds one valid entry a
  junction (the wrong count or an unknown entry can no longer be typed).
  An entry that is Continuity's follows Continuity, and a new section
  count keeps the entries of the junctions that stay; a run's settings
  loaded keep the run's entries as they were. A junction that Corners
  joins with G0 shows G0 (in pencil, the tooltip saying why), where
  Python's text field showed only the setting. A per-junction text kept
  from before that the chain cannot show is dropped on start, not left
  to block every fit.
- Auto has a row of its own under the tolerance field, which then shows
  the derived value in pencil (in chords of the airfoil), with a note
  saying where it comes from: one unit of the file's last decimal, the
  noise of the points, or one millionth of the chord.
- The facts of a run say what its curve is, where they said its settings:
  Continuity is the continuity at each junction of the fitted curve, G0
  where a junction sat on a corner (the setting, G3, was shown there,
  beside "Corners G0" whether a corner was found or not), and is left out
  for a curve of one section; G0 at corners says whether corners were
  looked for; Control points reads as in the sidebar ("2 × 7", or each
  section's, "13, 12", where they differ); a
  tolerance has its target beside it; and the solver's RMS error shows
  only for a run without a report, not as a second number beside the RMS
  deviation.
- The run table has one Control points column: per section, of the fit
  (a search: of the fit it ended on); where the sections differ, each
  section's ("13, 12"), sorted by the total of the sections, while a
  condition and the runs plot take the most of any section. Python
  showed the count as set (for a tolerance run, its start count) and the
  fitted count of the whole curve in a second column, Fitted control
  points, which is gone.
- A tolerance can limit the largest deviation (as in Python) or the RMS
  deviation: Target in the sidebar, under Goal. The field below is named
  for it, and the search, the report ("RMS tolerance"), the plan line over
  Fit spline, the run table's Target column and the runs plot's tolerance
  line follow it. The deviation overlay draws its tolerance line only for
  the largest deviation, a bound for every point. Projects record each
  run's target (`tolerance_metric`), and spline file names an RMS one
  (`.rms`).
- A tolerance search runs until a fit meets the tolerance, up to 200 fits
  (Python: 40 rounds) or as many control points as a section's points
  allow; one that ends without meeting it keeps the closest fit and names
  where that fit is farthest from the data. There is no rule that stops a
  search whose deviation stays level: fresh fits stay level for many counts
  and then drop (Darkstar tip at 1e-5, smoothing 1e-7: about 3e-5 from 19
  to 57 control points, within the tolerance at 64), so such a rule ended
  searches that would have met it. Esc cancels a search that takes too
  long (after asking, Cancel search) and keeps the closest fit so far.
- With sections of different counts (a section at a corner takes of the
  count what its points determine) whatever shows a run's control points
  gives each section's, "13, 12": the report, the info box, the status
  line, the plan line of a running fit, the control points' table, the
  run table, the runs plot's labels and a search's message. Python added
  the sections' counts in the readout, so it read 13 where the status
  said 12; the curve's count, each junction point once, is the report's
  note "24 in the chain".
- The runs plot plots any column against any other (only the result
  columns were offered for y): its axes read as one sentence, "Plot [RMS
  deviation] against [Control points]", each a searchable list grouped as
  Results, Fairness, Junctions, Curve, Method and Identity, and a column
  of text is drawn by its values as labels. Along x there is also Sorted:
  the runs one after the other in the order of their y values, which shows
  how a result is spread over a project's runs.
- The main plot keeps its view when another airfoil takes the place of
  the one on screen, zoomed in or not, so the airfoils of a project show
  one after the other in the same frame; the autoscale button or a
  double-click fits the one on screen. An empty plot fits its airfoil, and
  so does a plot whose new airfoil the view would not show: elsewhere, or
  of another size (neither more than twice the other across, so a drawing
  in millimetres after an airfoil at unit chord is fitted). The left
  gutter widens with the y labels in view ("3000.05").
- A point in the runs plot names its run on hover, and a click selects that
  run, shows its fit and scrolls its row into view (in Python the points
  did nothing): after a tolerance search, click any count to see that fit
  (its search opens to show the run).
- While a tolerance search runs, the runs plot follows it: a point per
  finished fit (control points against max deviation), the latest one
  marked, under the tolerance line. Python showed the search's runs only
  at its end.
- The runs plot draws the tolerance as a dashed line when its y axis is the
  metric the tolerance limits and every plotted run belongs to a search of
  the same tolerance (or is a tolerance run of an older project).
- The run table has no Error column. Python's Error was the solver's error
  for a fixed-count run and the largest deviation for a tolerance run, so
  it compared different things; the runs are compared by Max deviation and
  RMS deviation. The runs plot plots the RMS deviation by default, a number
  in the filter (">1e-5") compares it, and the solver's error is called
  RMS error wherever it shows (status bar, convergence plot, run details).
- A Curvature points toggle beside Curvature comb marks on the curve the
  curvature extrema the fit report counts, each a dot in its section's
  comb colour (where the curvature is level at an extremum, at the middle
  of the level, so either direction of travel finds it), and the
  inflections (where the curvature changes sign, as on a reflexed or
  concave surface; on a straight stretch, where rounding flips the sign at
  random or leaves an exact zero, which has no sign, the flip nearest its
  middle, so either direction of travel finds it), each a ring in that
  colour (kept between sessions); Python only gave the number of extrema.
- Curvature extrema are counted along the chain, across every junction
  where the tangent is continuous (G1, C1 and up), and anew after a
  corner (`diagnostics::fairness`, `curvature_extrema`). Python counted
  each section on its own, so a peak on a junction was never counted: the
  NACA 0012 default fit reported 2 extrema for its 3, the leading edge's
  on the junction missing, and the curvature points left out its dot.
  The reference Direct LSQ C2 fit of NACA 2412 reports 9 for Python's 8
  for the same reason. Where the curvature may jump at a knot (every knot
  of a quadratic, a knot of multiplicity degree - 1 or more) both its
  limits are sampled, as at a junction; Python sampled it once, from the
  right, so a quadratic whose curvature rises to a knot, drops there and
  rises again lost those two extrema (a degree-2 G1 fit of NACA 0012 with
  15 control points a section counts 29, 21 sampled once), and an extremum
  at a knot was a sample before it one way and at it the other. A report
  of Python or of format 2 has its curvature measures taken anew (they are
  left out on import and measured), so that its count is that of the
  curvature points.
- The leading edge is looked for along the chain as one curve
  (`airfoil::leading_edge`): a junction belongs to both sections, so a
  leading edge on or beside one is found from both sides of it. On a
  junction whose tangents turn, a sharp nose, the leading-edge radius is 0
  and the report says "sharp" (projects store the number 0); where only the
  tangent goes on (G1, C1) it is the smaller of the two sides' radii, and
  from G2 up the one radius both sides have. A knot inside a curve is read
  the same way, between its two spans, so a leading edge on a vertex of a
  degree-1 curve is sharp (it was infinite, the zero curvature of one
  span). Python took the first-listed
  section's end, so a sharp nose reported a finite radius that depended on
  the direction of the points (a cambered nose of 157.5°: 0.6488 one way,
  1.1005 the other; a symmetric wedge 1050). The leading edge is the zero
  of the distance's derivative, bisected, so the two directions find the
  same point to rounding (2e-9 apart before, Brent's method on the flat
  top of the distance). A top found within rounding of a junction (1e-12
  of its curve's domain) is on the junction: where a smooth top lies
  exactly on a G1 junction, rounding alone decides the side the bisection
  lands on, and the radius was that side's in 45 of 3600 placements of a
  G1 nose. Every top of the distance is refined, and the tops equally far
  to within rounding (1e-12 of the coordinates' size) are all the leading
  edge: Python's first-listed of two mirror-image tops, as on a symmetric
  nose that bulges on both sides of its middle or is flat, tilted the
  chord toward it (NACA 0012, Direct LSQ, G0: camber -0.0258 % one way
  round, +0.0258 % the other; a flat nose ∓4.97 %). The leading edge is
  then where the curve between them crosses the line from the
  trailing-edge midpoint through their middle, on a symmetric outline its
  axis, and the radius the smallest of theirs.
- The outline is cut without breaking a tie by index
  (`geometry::leading_edge`, `corners::farthest_place`; spec 4.1, 4.2).
  Where two points are exactly as far from the trailing-edge midpoint, as
  the two points either side of the axis of a symmetric outline that has
  no point on it, the leading edge is a point inserted between them: the
  farthest point of the smoothest curve through the points (the natural
  cubic spline over their chord lengths, made the same bit for bit listed
  either way and mirrored), on a symmetric outline on its axis. Both
  sections end on it: a fixed junction is pinned there, and a fitted one
  is fitted to it as to a point of the data, which holds it between the
  two points (without it, a fitted junction of a symmetric outline has
  optima either side of the axis and the order of the points picks one:
  G3 with 7, 9 or 10 control points came out 1.8e-1, 5.5e-2 and 3.2e-2
  off the mirror image, a Bezier curve of degree 6 to 15 3.3e-3 to
  1.8e-1; with it 7.5e-6 and 7.1e-7 at most). Like the points a short
  section beside a corner gets, it is none of the airfoil's points, so
  the error, the deviations, the worst point and the Points table leave
  it out (the fit minimises its distance all the same), and every point
  is on a side. Python took the
  first listed, so NACA 0012 of 81 points a side without its nose point
  was cut one point above the axis listed one way and one point below it
  the other, and the fit was lopsided: its control points 2.3e-2 from the
  mirror image of the fit of the mirrored outline. They are now 2.3e-13
  from it (8.9e-13 with free junctions), and the fit of the points listed
  the other way round is the same curve to as much. (The cut is exact; a
  fit is as symmetric as its solver converges: a Bezier curve of 12
  control points a section only to 2.3e-6 with fixed junctions and 2.4e-7
  with fitted ones.) The inserted point is 8.5e-6 behind the true nose,
  which the pinned junction costs in accuracy: at the default settings an
  RMS deviation of 6.05e-7 and a largest of 4.86e-6 (free junctions
  3.78e-7 and 3.02e-6), where the first-listed cut had 6.94e-8 and
  4.60e-7. A junction placed by arc length (an odd count, or each side of
  an even one) whose two nearest points are exactly as near is likewise
  the smoothest curve's point halfway between them; how near is measured
  by lengths summed from the end nearer the place, so that a tie is one
  listed either way (summed from the first point and divided by their sum,
  2707 of 20000 constructed ties were seen one way only). Several tops of that
  curve as far as each other (a notched nose) meet where it crosses the
  ray from the trailing-edge midpoint through their middle; where the
  curve tells no place (tied ends, a ray crossed only behind the trailing
  edge), the place is the middle of the first and the last tied point in
  their order, which no listing order picks. The sides of
  the points, the places of the junctions and the trace's nose follow the
  same rule. A project file keeps such a junction as the point it follows
  and where it is (spec 15.4); runs imported from formats 1 and 2 and cut
  anew keep the first-listed cut they were fitted on, and the report
  describes their places beside that cut's nose (its junction "at the
  nose", as before).
- Thickness and camber are measured along the chord line, as XFOIL
  measures them (`airfoil::thickness_and_camber`): the leading edge is the
  point farthest from the trailing-edge midpoint, the airfoil is moved,
  turned and scaled so the chord from there to that midpoint runs from
  (0, 0) to (1, 0), and the surfaces are split at that leading edge and
  compared at equal x, each surface as seen from the trailing edge (a
  stretch across the chord, as a flat nose, or back toward the leading
  edge is hidden behind the rest; sorted by x it was mixed in by its
  rounding). Python moved and scaled it but did not turn it,
  and took the smallest x as the leading edge, so the measures changed
  with the airfoil's angle: a NACA 2412 fit turned by 1° had a camber of
  -1.563 % at the leading edge, by -3° +5.694 % at 18.7 %. They are now
  the same at any angle, position and scale and in either direction of
  the points (within 2e-13). A camber within rounding of zero (1e-12 of
  the chord), as of a symmetric airfoil, is 0 at 50 % of the chord, the
  middle of a level that is the whole chord: its sign and place were
  those of the largest rounding noise, and moved when the airfoil was
  turned. On a cambered nose the point farthest from
  the trailing edge is a little above the mean line's start (0.0016 on
  NACA 2412), so the chord is turned by a little (0.09°) against the x
  axis, and NACA 2412 reads 1.907 % camber at 41.7 % where Python read
  2.000 % at 40.65 %. The report of a saved fit takes its shape again when
  it is shown, as it does its curvature measures.
- The arc-length table that resampling (`airfoil::resample`, the
  resampled export) and the thickness and camber measures place points by
  has every knot among its samples, and each trapezoid step takes the
  speeds of the span it lies in. Python's steps across a knot where the
  speed jumps (a vertex of a degree-1 curve) averaged two spans' speeds,
  up to 3.8e-4 off on a five-leg polyline, and differently on the two
  sides of a mirror-symmetric one.
- The dκ/ds and d³κ/ds³ combs stay on their side when the points are
  listed the other way, as the κ and d²κ/ds² combs always did: their
  teeth are drawn along the right-hand normal times the orientation of
  the chain (+1 counterclockwise, by its signed area). Listed clockwise,
  the right-hand normal turns round while those two quantities keep their
  sign, so Python drew them on the other side. Counterclockwise (Selig)
  points show them as before. A curve that encloses no area to within
  rounding (a straight line, or an S whose two lobes cancel) has no
  turning sense, and rounding gave its area a sign that was often the same
  both ways round; it counts as counterclockwise when it runs from left to
  right (bottom to top when it runs straight up or down).
- Every curvature shown is signed by the outline's orientation, so every
  curvature value shown, and the comb, are the same whichever end the
  points are listed from: κ is positive where the outline is convex (κ as
  computed, positive turning counterclockwise, times the orientation),
  and its derivatives are taken along the arc run counterclockwise, so
  dκ/ds and d³κ/ds³ are as computed and κ and d²κ/ds² times the
  orientation (`overlays::shown_sign`). The comb draws its teeth along the
  outward normal by these values (the same teeth as above), and the
  trace's curvature channel, its readout, the curvature points' values and
  the data's own curvature show them; before, a clockwise file showed κ
  and d²κ/ds² negative where it was convex, and the data's own curvature
  too. Counterclockwise (Selig) points show what they did. The report's
  curvature figures (largest |κ|, |dκ/ds|, the jumps at the junctions,
  the counts) are sizes and counts, the same either way round.
- The sides are named by the outline's orientation as well: of points
  listed clockwise (from the trailing edge along the lower side) those
  before the nose are on the lower side, so the report's "at x 0.384,
  lower side", the log's Worst point, the trace's side names and zoom
  presets, its readout and the Sections setting's junction places name
  the same side whichever end the points are listed from
  (`geometry::side_of`). Before, every side was named as of Selig order,
  and a clockwise file's lower side was called its upper. Two things
  still follow the order the points are listed in: the sections' colours
  (the first section sky, so a clockwise file's lower side is sky) and the
  trace's direction (it runs from the first point listed: for a clockwise
  file from the lower trailing edge, so there the κ line falls where the
  dκ/ds shown is positive).
- Every plot autoscales as pyqtgraph's do: it follows its data until you
  zoom or pan; then a button in its lower left corner (the corners of a
  frame, where pyqtgraph shows "A") or a double-click shows all the data
  again and follows it. Before, a double-click only set the airfoil and
  runs plots to follow without fitting them, so only the convergence and
  shape plots rescaled.
- The report's convergence and shape charts are as tall as their y title
  and three major ticks need (the spec has the shape plot at least 200
  px; here it is 183, its title's length); the shape chart's key
  stands above its plot area, where the spec puts it inside at (-12, 12)
  over the thickness curve. A log axis writes every label as a power of
  ten where any needs one ("10⁻⁴" beside "10⁻⁵", not "0.0001"), and a
  tick label that would overlap another is left out.
- Ctrl+Enter fits (also from a field you are typing in: the typed value
  counts), Esc cancels a running fit; Python had no keys for either.
- A drop-down's chevron (a combo box, Fit spline's chevron part, the
  legend strip's arrows, the curvature channel's title) points by where
  its menu stands: closed, the way the menu opens (down below the
  control, up above it); open, back toward the control. Python's combo
  boxes always showed `chevron_down`.
- The sidebar hides to a rail (the chevron in its head, View > Sidebar or
  Ctrl+B), the explorer's log to the status line (the chevron at the right
  end of its top row, or Ctrl+Shift+E); the
  sidebar's width, the log's height, the report column's width and what is
  shown are kept between sessions.
- The log shows its runs as Rows, Columns or Chart (the runs plot), chosen
  in its top row (or R and C, and P to pivot the table between Rows and
  Columns) and kept between sessions. Python's Pivot is named Columns, a
  column per run (a choice kept under the old name is still read); the
  menu that shows and hides the table's columns is Shown columns.
- The log is laid out as the Logbook design's section 7.4 has it:
  - Its columns stand results first (Run, Airfoil, Max deviation, RMS
    deviation, Tolerance, Control points, ..., Date) where no order was
    saved; Run, Airfoil and a gutter stay in view while it scrolls
    sideways. A head's menu hides columns, shows them again and puts them
    back in the first order; hidden columns are kept.
  - The report's measures are columns of their own (new), from what the
    runs store: Worst point (its x/c along the chord and side, "0.570,
    upper"); the fairness, Curvature extrema, Inflections, Max curvature
    and Roughness; and of the junctions the largest Junction gap, Junction
    angle, Junction Δκ and Junction Δ dκ/ds, and Junction caution (yes
    where a jump goes against the continuity fitted, as the report's
    junction block cautions it). They sort, filter and plot as any column;
    a measure not measured yet (an older project's, while it is measured)
    is blank, one the run has none of (a single section has no junction)
    an en dash.
  - Each run's airfoil is drawn small beside its name, each as large as its
    box holds, so none is cut (Preferences > Runs > Profiles turns them
    off), and a broken file shows at a glance.
  - A lamp in the gutter marks a run that missed its tolerance, did not
    converge, failed or was cancelled, and the vertical scroll bar marks
    where they, the selected runs and the shown run are among all the
    rows; the count says how many missed, and a click on that clause goes
    to the next one. A closed row (a search's, or an airfoil's in Group
    by airfoil) is marked there once for the rows inside it that need
    attention, where F8 stops.
  - Filters show as tokens before the field: Not, each column filter, and
    a bare comparison ("RMS deviation > 1e-05", the rule it always
    followed, now said). Ctrl+F or / reach the field, Enter returns to the
    runs, Backspace at its start takes the last token back, and a token
    with the keys goes with Backspace or Delete. A column filter set by a
    condition is that condition, for every run, those added later too
    (it was the values it ruled out when it was set).
  - Enter loads the shown run's settings (as a double-click does), Esc
    gives the keys back to the log from a field, Ctrl+A selects every row,
    F8 and Shift+F8 (new) go to the next or previous run that needs
    attention (into closed searches too, opening them),
    and a Copy icon copies the selected runs with the column names (Ctrl+C
    did that alone before). A column head takes the keys too: Enter sorts,
    Alt+Down opens its filter.
  - While a sweep or Fit all adds runs, the log follows them (new): each
    new run's row comes into view as it is added, wherever the sort puts
    it (in the Columns view its column, sideways; in the chart the range
    takes in its point). Scrolled away, the view stays where the user put
    it and a round button with an arrow at the middle of the rows' foot
    (at the right edge in the Columns view) brings the newest run back and
    follows again, as does a scroll back to it. Runs appended below the
    rows in view and not followed bring up the same button, its tooltip
    counting them ("248 new runs below. Ctrl+End shows them", or "12 new
    runs below, in 3 airfoils" where they are inside closed rows), and a
    click shows them; outside such a job the view keeps its place, as it did.
  - The Columns view greys the settings every run shares and can hide them (Only
    differences).
  - Along a setting, the chart joins only the runs of one sweep series
    (the same settings but the one along x) or of one search, where one
    line joined every point; Sorted keeps its one line through the
    distribution. The runs that need attention are drawn in alert, the
    shown run ringed in ink, the selected ones in pencil, and the one
    under the pointer in ink. Shift-drag (new) selects the runs inside a
    box, Ctrl+Shift adding them to the selection; an empty box leaves the
    selection as it was.
  - A right-click on a row (new) opens its menu: Load settings, Compare
    with this run, Copy and Delete..., leaving the selection as it is.
  - The chart follows a sweep from the moment it is switched on, not only
    while it runs, and draws its plan before Fit (new): a ring at each
    value along x it fits, a cross where it only leaves combinations out,
    the rings filling as the fits are made (failed ones too) and the best
    so far ringed in ink as "lowest RMS deviation". The chart's choices
    wait while it follows the sweep; a sweep stopped early keeps its chart
    until a setting changes.
  - A column's filter lists how many runs hold each value, and its
    condition shows its syntax under it.
  - While a fit runs, picking a run says "Cancel the fit (Esc) to show
    another run" instead of showing it ("... another airfoil" on an
    airfoil's row).
- Unsaved changes (runs, and airfoils added or removed), replacing a
  project file and deleting runs ask in a dialog of the app, in its theme,
  instead of the system's message box; the question about unsaved changes
  is titled `Unsaved changes` and says `Changes that are not saved are
  lost.` Its buttons name the action and its object (`Save
  library.asfproj`, `Don't save`, `Delete 3 runs`, `Remove e387 and its 4
  runs`, `Replace library.asfproj`) where Python's said Yes, No, Save or
  Delete, and the ones that lose something are drawn in the alert red.
- The dialogs follow the Logbook design's section 7.7: a sentence, a form
  with its labels in one column, the buttons at the right with the default
  first. New NACA airfoil says what the digits make as they are typed and
  draws the airfoil, and Create waits for four digits; Export CAD chooses
  the format and units as segmented choices and says what its scale, the
  exported chord, multiplies the coordinates by; the load window (Open airfoil, Paste
  airfoil) says what was read, previews it where it will load and places
  it with Normalize and Align, and the mistakes in an airfoil file are
  loaded corrected or as read; several files wait in one load window that
  lists them (Open airfoils).
  Preferences (new) holds the theme, the scrolling and zooming and the
  profiles in the log, applied as they change, and leaves the window
  live; View > Theme... and Scrolling and zooming... open it at their
  section. Help > About is a window with the version, the licence, the
  source and the fonts' licence (Python's About was a message box, its
  Licences... a window of its own), and Help > Keyboard shortcuts (F1,
  new) lists every key by where it works; Preferences and Keyboard
  shortcuts take Enter, Esc and F1 only while they have the keys. The update window keeps a
  failed download inside it with Try again and Open the release page, and
  says "This is 0.2.1." where the design says "You have 0.2.1.".
- The fit report is not a window: the report column shows the report of
  the shown run, the selected search or the fit running, in groups
  (Deviation, Fairness, Junctions, Curve, Shape with the thickness and
  camber chart, Solver with the convergence chart first); Deviation and
  Solver start open and each group's state is kept between sessions. View
  > Fit report or Ctrl+R shows it, also without a fit (the report then
  says how to make one, where the spec has the status `No fitted
  spline.`). The copy glyph in its tab row puts the
  report on the clipboard as tab separated text, which pastes into a
  spreadsheet as cells.
- The empty window says how to start: in place of the profile, "Start
  with an airfoil" over buttons for the three ways (Open, Paste, New NACA,
  each with its key), the drop line and up to five recent files with their
  folders, which the keys 1 to 5 open; the empty run table says what it
  will hold.
- Files dragged over the window get an inset frame and a line saying what
  a drop does ("Drop to open e387.dat", "Drop to open 12 airfoils", "Drop
  to open the airfoils in uiuc", "Drop to open 3 files: the project,
  library.asfproj, opens alone"); while a fit runs the frame is pencil and the line
  says "Cancel the fit (Esc) to open files". A drop is never ignored
  silently: one while fitting, or of no file the app opens, says why on
  the status line (Qt ignored both).
- A fit that missed its tolerance says so in the report's verdict, after
  a lamp, and its Tolerance row reads "not met" in the warning colour; in
  a narrow window the short verdict stands in the sheet's title row.
- Curve and Control polygon toggles show and hide the fitted curve and its
  control polygon (Python always drew both), so the data, the comb or the
  deviation can be looked at alone. The Curve toggle's settings set how
  many points each section is drawn through (1000 unless set), for a
  smooth curve when zoomed in far. The toggles are the profile's legend,
  one row under it, each with a swatch of what it draws; where their names
  do not all fit, every one shows its swatch alone (its name in its
  tooltip).
- The profile (the main plot) is drawn as the Logbook design has it: no
  box, the axis titles x/c and y/c level in the left gutter (x and y unless
  the airfoil lies at unit chord and level), one level of ticks pointing
  out, a chain line along the chord, and a tick and a chip
  ("G3", "G0, corner") at every junction, its measured jumps in its
  tooltip; a chip's border is alert where a jump contradicts the
  continuity fitted (κ at G2 or C2 and up, dκ/ds at G3 or C3) by more than
  the solver settles, measured against the size of κ or dκ/ds there on a
  unit chord, and 1 where that is smaller. The comb is compressed (`r asinh(v / r)`, as the trace is)
  and at an automatic scale by default, its median tooth 8 points at any
  zoom; Linear and Fixed (0.05 chord for each unit of the quantity) give
  Python's comb, and Fixed with the compressed law fixes its reference at
  1, so one value draws one tooth in every run. The deviation is at an
  automatic scale by default (the tolerance, else the largest deviation,
  is 14 points at any zoom, and the tolerance line stands that far out);
  Fixed is Python's ×100. Once a fit is shown, the deviation, the
  tolerance line, the key and the worst point all judge it against its own
  tolerance, not the one typed for the next fit; the sidebar's tolerance
  draws the line only before the first fit and while fitting (Python's
  line always followed the sidebar). A key in a
  corner of the plot says which scales are in use. The worst point has a
  target; a missed tolerance shows it with its callout ("Max deviation
  1.69e-05, 17 times the tolerance") whatever else is on. The pointer
  reads out the data point under it, with its deviation, and a click
  selects it in the Points tab; rows selected there are ringed on the
  profile. A cancelled run's curve is long-dashed, as a running fit's is.
  F6 or a click gives the profile the keys: arrows pan, + and - zoom, 0
  autoscales; the window's keys (Delete, undo, paste) keep working. Z
  (new), or a click on the worst point's target, zooms the profile and
  the trace to the worst point (Z again goes back), and a zoomed profile
  says how far ("Zoomed 20 times"). The
  plot's toggles are disabled while there is no curve to draw on; their
  arrows still open the settings, which open upward over the profile, as
  the toggles stand in the legend strip under it (Python's opened down
  from the plot's toolbar); an arrow points up, and down where the
  window leaves its settings no room above and they open downward.
- Under the profile, the trace (Python had none): the outline unrolled
  from the upper trailing edge round the nose to the lower one, spaced as
  the comb's teeth are (half arc length, half turning, so the nose has
  room), in two channels. The deviation channel draws each data point's
  signed distance from the curve as a stem inside the corridor of the
  run's tolerance, over the data's rounding, alert beyond it, with the
  worst one's tag; the curvature channel the comb's quantity on the
  comb's compressed law, in the sections' colours, with the junctions,
  the curvature points and, before a fit or on request, each data
  point's own curvature. Its curvature values are the comb's teeth,
  sign included. The side names under it zoom to the upper side,
  the nose or the lower side; they stand at x/c 0.5 of each side and at
  the leading edge, fixed while zoomed (as near as the view holds them)
  and while a fit runs; the pointer reads out the point under it.
  The probe (new) is one place shared by the profile, the trace and the
  Points table: the pointer on the profile's curve or on a Points row
  moves the trace's hairline as the trace moves the profile's ring and
  the row's fill, a click pins it until the next click or Esc, and a pin
  stays at its station from run to run. While a fit runs it shows each step (in
  pencil: alert marks a miss only once the run has ended). The
  curvature channel's title chooses the quantity, the comb's. View
  > Trace turns its channels on and off; where the window has no room it
  is a tab of the sheet's title row. The rule above it sets its
  channels' height, and a chevron at the legend strip's right end folds
  it, giving its room to the profile; both are remembered.
- Comparing runs (Python had none): the other selected runs of the shown
  run's airfoil, at most the three nearest in the log, are drawn beside it
  as thin phantom curves on the profile and lines in the trace, named in
  the sheet's title row; with several rows selected the report column
  keeps the shown run's report under a line that names the selection
  and the runs compared with it ("3 runs selected; the plots compare
  run 4 with run 7 and run 9"). On the profile the nearest mark
  under the pointer wins, and where a compared run lies on the shown one
  the shown run's marks come first. Stop comparing (Esc) selects the
  shown run alone.
- A fit that fails clears the curve from the profile and says "Failed"
  in the verdict, with the error, until another run is shown or a fit
  starts, so the profile and the report never show an older run as the
  result of the failed fit; meanwhile no run is shown, so Export and
  Save act on none (Python redrew the previous fit). The status line
  says "The fit failed: ..." (Python: "Fitting error: ...").
- The plot toggles (Curve, Control polygon, Knots, Curvature comb,
  Curvature points, Deviation, with their settings: the comb's law and
  scale and the deviation's scale too), the trace's channels and its
  data curvature option,
  Live preview, the convergence axes and the runs plot's columns are kept
  between sessions, and so are the sidebar's fit settings (sweeps start
  off).
- The status line is one line that never wraps (the Logbook design's
  section 7.5): an ordinary message in pencil, a problem (a tolerance
  missed, a solver that did not converge) after its lamp, an error (a
  file not found, a fit that failed, a save that failed) after the alert
  cross, as the error chime plays. It no longer shows a job's progress,
  which is the Fit area's, but announces a job and says how it ended:
  "Fitted e387: 2 × 11 control points, max deviation 8.24e-06, missed
  2e-06, in 6 ms" (Python: "Completed (VarPro LM): 32 evaluations in ... |
  RMS error ... | ..."). The message log (the icon at its right) keeps the
  session's last 200 messages with their times; the failures of a sweep or
  of Fit all land there one line each instead of flashing by, and so do
  the changes the import of an older project made (Python joined them to
  the status with " | "). Nothing is said at the start (Python: "Ready").
  Results name the action and its object without a colon: "Created
  naca2412: 161 points in 2 sections of 81" (Python: "Created: NACA 2412
  (161 points, 2 sections: [81, 81])"), "Opened library.asfproj with 3
  airfoils and 120 runs" (Python: "Loaded project with ..."), "Saved
  ..." and "Exported ..." (Python: "Saved: ...").
- The menus are File, Edit, Fit, Runs, View and Help (the Logbook
  design's section 7.6; Python had File, Edit, View and Help). Undo and
  Redo name the step they take ("Undo control points 25 to 30"), Restore
  deleted runs says what it brings back ("Restore 3 deleted runs"), the
  Fit menu holds Fit spline, Fit all {n} airfoils, Fit the {k} selected
  airfoils, Cancel, Load settings, Restore default settings (new: every
  fit setting back to its start value, one undo step; also an icon left
  of Load settings in the settings head) and Live preview, the
  Runs menu the log's filter, views and columns. An item that is not
  available says why in its tooltip; the shortcuts stand at one right
  edge in a column of their own. Save project as has Ctrl+Shift+S. View >
  Scrolling and zooming... has the access key Z (Python gave it S, which
  View's Sidebar has too).
- A run that needs the user says so in the report under its verdict,
  with what to do next as buttons (the Logbook design's section 7.3): a
  missed tolerance offers [Show the point] and [Use 1e-05 as the
  tolerance], a tolerance below the data's rounding [Use Auto
  tolerance], a cancelled fit [Fit again]. With the report column folded
  the notice floats over the profile, whose automatic range keeps the
  airfoil below it.
- After a fit (and for every run shown) of points at unit chord (within
  5e-3, as the load window's Normalize and Align leave them), the report
  offers Normalize and align to curve for that run alone where its fitted
  curve's chord does not run from (0, 0) to (1, 0) by more than the
  data's rounding (half a unit of the points' last decimal): "On the
  fitted curve, the nose is 0.00432 from (0, 0), the chord is 0.246
  degrees off level and 1.00047 long. This moves this run only." Points
  in their own units (millimetres, percent, turned) get no notice: there
  the numbers would only say the outline is not normalized. The curve's
  nose is its point farthest from the midpoint of its two ends, found on
  the curve to rounding (`Chord::of_curves`), not a data point. Each fit
  may find another nose, so the transform is the run's own: the run
  keeps the chord of its curve (`Run::transform`, an optional
  `transform` of a run in the project file), and everything shown,
  measured, exported or copied of it goes through the one map, a turn
  about that nose, a move and a scale by one over the chord: its curve
  (control points mapped, knots kept, as a B-spline maps with its
  control points) and its points (the decimals scaled as Normalize
  scales them), so its curve runs from (0, 0) to (1, 0) to 1e-12 and
  every measure in chords holds. The airfoil's stored points, the curve
  as stored and the other runs never change; compared runs are drawn on
  the points on screen, in the shown run's frame; a fit made while a
  transformed run is shown is of the stored points. The report then says
  "Normalized and aligned to its fitted curve. The airfoil's points are
  unchanged; this run shows them moved with it." with [Revert], which
  shows the run as fitted again, exactly. Python had no such step. Undo,
  which takes back settings, does not take either back. (A first design
  of this release placed the airfoil and every run of it on one run's
  chord, which other fits' noses do not share.)
- Where the settings' rules change a field beyond your edit, a note under
  that field says so until the next edit ("Raised to 5 for G3"), and the
  status line announces it. The rules themselves are as the spec gives
  them.
- Errors and refusals use the Logbook copy deck: "Not found: ... It may
  have been moved or renamed; open it from its new place (Ctrl+O).",
  "Cannot open .x files. Open an airfoil (.dat) or a project
  (.asfproj).", "No coordinates in e912.dat: the file needs x y pairs,
  one point per line.", "Cannot open library.asfproj: ...", "Could not
  save library.asfproj: .... The file on disk is unchanged.", "Cancel the
  fit first (Esc) to open a file", "Could not copy the fit report: ..."
  (Python: "Copy failed: ..."). A setting the library refuses is said as
  the settings column says it: "G3 needs degree 3 or more. Raise the
  degree, or choose G2 or lower." (Python: "G3 continuity requires degree
  >= 3, got 2").
- The explorer keeps the column order you drag its headers into between
  sessions (Python started from the default order every time).
- Each run of a tolerance search keeps the loss history and the time of
  its own fit, as the run would alone; Python kept the history from the
  search's start in each, which made a project several megabytes per
  search.
- The runs plot ticks only whole numbers when every run's x value is one
  (control points, sections, degree); pyqtgraph also ticked 25.2, 25.4, ...
- A search that misses its tolerance says so ("missed 1e-09", after the
  missed lamp) and its report says what stopped it; Python put "Solver
  did not converge:" before it, though every fit of the search converged.
- A tolerance fit of a section with too few points names the section and
  the counts ("Section 1 has 4 points, too few for its end conditions: they
  need 6 control points, so at least 7 points.").
- A library tolerance search (`fit_to_tolerance`, also in the Python
  module) that the limit of control points stops says so, with the
  sections it holds back ("Tolerance not reached: the next refinement
  takes more control points than the limit allows (section 1: 8 of at most
  7)."); Python said no knot span could be refined further. With free
  knots a section's tied knots are inserted together or not at all, so the
  limit can stop a search with room for one control point left.
- Enter in a dialog presses its default button (or the button that has the
  focus). In the Python window the segmented choices were push buttons
  that took the default: Enter chose "Closed" in New NACA airfoil and "mm"
  in Export CAD, and reset Scrolling and zooming.
- Library features nothing used (tangent end conditions, averaged knots, knot
  insertion, the second airfoil reader, all-finite-difference Jacobians) and the
  retired settings (`smoothing_factor`, `early_stop_patience`,
  `relative_tolerance`, `custom_parameters`) are gone; projects that hold
  them still open.

The GUI follows the **Logbook** design language,
[docs/design-language.md](docs/design-language.md).

## License

GPL-3.0-or-later
