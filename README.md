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
- **Whole-chain fitting**: the sections are fitted to all points at once. The
  split only sets where the junctions start; points move between sections as
  the curve fits them, and with Optimize positions the junctions move too.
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
  and pivots the runs and applies a run's settings. A project holds any
  number of airfoils: each one opened joins it, and the runs of all of them
  compare in one table.
- **Sweeps** of degree, control points, sections and smoothing, and **batch
  conversion** of a folder of airfoils, whose fits are kept in the project.
- Reads Selig and Lednicer files in many number formats (decimal commas,
  Fortran exponents, fixed-width columns, 0-100 scaling), keeping the file's
  chord line, and drops common file mistakes that make a fit loop: a point
  written twice, the outline written twice, stray points after the closing
  trailing edge, and a single mistyped point sticking out of the outline.
  Opening or pasting such a file lists each mistake with its line and a
  check box (all checked), with a preview of the points the checked
  corrections remove; batch conversion makes every correction and counts
  the files.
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
  after every step.
- The mouse wheel is read as on the desktop: a browser reports a notch as
  100 pixels (Chrome, Edge, Safari) or 3 lines (Firefox), and the page
  counts either as one notch, so a notch zooms a plot, steps a number and
  scrolls a list as far as in the desktop app.
- In Chrome and Edge, files are opened and saved through the File System
  Access API: Save writes over the opened project, recent files reopen, and
  batch conversion works on folders. Other browsers open with the file picker
  or by dropping a file on the page and save as downloads.
- The page asks before it is closed with unsaved runs, works offline after
  one visit, and can be installed as an app. It carries Selawik (Microsoft's
  open stand-in for Segoe UI) and Cascadia Mono, both under the SIL Open Font
  License, so it looks as on Windows.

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
report = fit.measure(points)     # deviation, curvature, junctions, LE radius,
                                 # max thickness and camber
fit.export("naca2412.step", scale=100.0, units="mm", merge=True)
```

| Function | Does |
|---|---|
| `read_airfoil(path)` | `(name, points, decimals)` of a Selig or Lednicer file |
| `naca4(code, n_per_side=81)` | Points of a NACA 4-digit section |
| `split_sections(points, count=2)` | Sections sharing their junction points, as the app cuts an airfoil |
| `corners(points)` | `(index, turn, clear)` of every corner of any ordered points |
| `split_at_corners(points)` | Any ordered points cut at their clear corners, for a `"G0"` fit |
| `smoothest_through(points, count)` | `count` points on the smoothest curve through a few |
| `default_tolerance(points, decimals=None)` | The tolerance the data support |
| `fit_airfoil(points, tolerance=None, ...)` | The app's tolerance search with its defaults (`corners=True`: G0 at a junction on a corner of the data; `bezier=True`: one Bézier curve a section, the search from `degree` to the lowest degree within the tolerance) |
| `fit(sections, control_points, ...)` | A fit with fixed control-point counts |
| `fit_to_tolerance(sections, tolerance, ...)` | The library's free-knot tolerance search |

A `Fit` holds `control_points`, `knots`, `degree`, `rms_error`,
`max_deviation`, `success` and `message`, and has `evaluate(u)`,
`resample(n)`, `deviations(points)`, `measure(points)` and
`export(path, ...)`. Points come back as NumPy arrays; `continuity` is one
spec for all junctions (`"G2"`) or one per junction (`["G2", "C1"]` or
`"G2, C1"`). Tests: `pytest crates/bspline-varpro-py/tests` after
`maturin develop`.

## Workspace

| Crate | Purpose |
|---|---|
| [`bspline-varpro`](crates/bspline-varpro) | The fitting library: knots and basis, variable projection, Levenberg-Marquardt, tolerance search, free knots, diagnostics, airfoil helpers, STEP/IGES/DXF export. No GUI. |
| [`spline-fitter`](crates/spline-fitter) | The application core: airfoil and spline files, section splitting, fit settings, the VarPro and Direct LSQ adapters, the fit report, project files, batch naming, optimizer logs. |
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
  version was 2.0.0); project files record it as `app_version`.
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
  - A run saves the continuity it was fitted with
    (`SplineConfig::as_fitted`), not the one set: G0 for two sections at a
    sharp nose, per junction with more (`G3, G0, G3` for four), beside
    `split_at_corners`, which says that corners were looked for. So the
    table's Continuity column says and filters what a curve is, and the
    sidebar keeps what was set for the next airfoil; loading such a run's
    settings (also by opening a project, whose last run's settings show)
    sets the sidebar to what the run saved. Runs of projects written
    before saved their settings: they are brought to this when read, from
    the cut their airfoil is kept with.
  - A section that ends at a corner takes of the control-point count what
    its points determine: one fewer than it has, and at least what its
    ends need. With fewer points than that needs, it is fitted to its
    points and more on the smoothest curve through them
    (`corners::smoothest_through`). A tolerance search raises the count as
    far as the other sections' points allow.
  - Spline files name every junction as it is joined (`G0`), and batch
    file names say `no-corners` when corners are left alone.
  - Project files and settings written without `split_at_corners` are
    read as they were made, without it; an airfoil with corners looked
    for also stores which junctions are corners (`corner_junctions`) and
    which junction of the section count each is (`layout_junctions`,
    `layout_sections`). Earlier versions of this application cut the
    outline at every corner themselves, one section more for each beside
    the count's junctions (`section_points` then held the points a section
    beside a corner had to have): an airfoil of such a project keeps its
    cut and shows its runs as they were fitted, until it is fitted again.
- A geometric junction is written so that neither section is the
  reference (`constraints.rs`): both are reparameterized towards each
  other by the same amounts. They are the same junctions, but listing the
  points from the other end now only changes signs of the junction's
  parameters, so a fit does not depend on the direction of its points and
  a symmetric outline gets a symmetric curve without a rule for it (NACA
  0010, G3, smoothing 1e-3: control points mirror within 1.5e-12, 1e-7
  before). The reference fit takes 31 evaluations for Python's 33. With a
  smoothing below about 1e-6 a G3 fit of a symmetric outline can still
  come out lopsided: there the points no longer decide the curve (fits
  that differ by 0.05 in their control points differ by 1 % in an RMS
  error below the rounding of the points), and the solver, on its way
  through thousands of steps, turns to one side.
- The airfoil reader drops repeated points, a repeated outline, stray points
  after the closing trailing edge and lone mistyped points
  (`io::clean_outline`); Python kept them, and the fit had to loop or stop
  and turn back to pass them (half of a 12,400-file library repeats its
  leading-edge point).

- Progress goes through typed observers, not process-global counters and
  callback signature inspection; a stopped fit is a flag, not a message
  comparison.
- Direct LSQ builds its junction constraints with the library's chain
  constraints instead of a second hand-written copy.
- Changes the window makes as one action (applying a run, the best values
  of a sweep) are one undo step because the settings settle once per frame,
  not through an explicit history group.
- The fit report is a native table, not HTML.
- The deviation overlay draws every whisker outward, its length the size of
  the deviation, in sky blue for a point inside the curve and rose for one
  outside; Python drew signed whiskers on both sides in the section colors.
  The tolerance is one dashed line outside the data points, not one on each
  side, shown from the sidebar's tolerance as soon as the goal is one.
  Python's Height (a share of the chord the tolerance was stretched to) is
  a Scale: whiskers and the tolerance line are that many times the real
  distance, 100 by default, so the line shows how far the tolerance really is.
- The live deviation searches the foot points on each step's curve instead
  of refining the previous step's: the solver's steps move a point's
  parameter anywhere on the curve, and the refined feet then joined points to
  the wrong part of it (whiskers across the airfoil).
- Tolerance fits use the sidebar's Smoothing weight (Python used a fixed
  1e-7 and greyed the field out), and it can be swept in tolerance mode.
  Project files are format 1.1.0; tolerance runs of older files are loaded
  with the 1e-7 they were fitted with.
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
  settings replaces it. Project files are format 1.2.0: searches are under
  `tolerance_searches`, each run names its search (`search`); readers of
  format 1.0 see the runs as plain fixed-count runs.
- A project holds several airfoils, where Python's held one. Opening,
  pasting or creating an airfoil adds it to the open project and shows it
  (one the project holds already is shown again, with its latest fit)
  instead of asking about unsaved runs and starting a new project; File >
  New project starts an empty one, and Edit > Remove airfoil from project
  removes the one on screen with its runs (Restore deleted runs brings them
  back). Every run and search names its airfoil: the run table has an
  Airfoil column, and selecting a run shows its airfoil (the Data section
  names the airfoil on screen; there is no list of them beside the
  table). Opening a project selects the first run of the table, so the
  table, the plots and the info box are of one run, with the sidebar set
  to the last run's settings. A fit replaces the run of the
  same settings of its own airfoil only, and a sweep compares the runs of
  the airfoil on screen. The table and the runs plot show the runs of every
  airfoil; the Airfoil column's filter narrows them to one.
- An airfoil is called by its file, not by the first line of the file: a
  file is named after its airfoil, while the first line says anything
  about it (`as5045.dat` begins "AS5045 (15%) | Ref: http://..."). The file
  name stands in the Data section, the Airfoil column, the statuses and the
  report's title; the first line is in the Data section's tooltip and in
  the explorer's info box, and stays the first line of the files written. An
  airfoil made by New NACA airfoil is `naca2412`; a pasted one, without a
  file, is called by its first line.
- Batch conversion keeps every finished fit in the project, on its
  airfoil, beside the file it writes (a fit that missed its tolerance writes
  no file and is kept too), so a batch can be sorted, filtered and looked
  through in the explorer and saved as a project. Of a tolerance search a
  batch keeps one fit, the one it ended on (within the tolerance, or else
  the closest), in a folder that says how many fits the search took, so
  the project does not grow by every fit of every file. A search run from
  the sidebar or in a sweep keeps all its fits.
- The explorer has three tables behind tabs under the project's line:
  Runs, Coordinates (the points of the airfoil on screen as it is
  loaded, with the decimals of its file) and Control points (those of
  the fit on screen, a table a section, with the 12 decimals a spline
  file has). The copy glyph at the right end of the line over a table
  (not a button under it) puts the table on the clipboard, tab separated,
  so it pastes into a spreadsheet as cells, and shows a check for a
  moment. A click selects a
  cell of such a table, a Shift-click the block from the first selected
  cell to that one, a click beside the columns the row, Ctrl+A all, and
  Ctrl+C copies what is selected. In the run table Ctrl+C copies the
  selected runs under the heads of their columns. The values elsewhere
  (the info box, the result, the report with its junctions, the status
  line) are text that is selected with the pointer and copied with
  Ctrl+C; in the window of a file's mistakes Ctrl+C copies the row shown
  in the preview. The tab is kept
  between sessions.
- A project that takes longer than a second to open or to save does so
  behind a progress bar with Cancel, the window drawn ten times a second
  meanwhile. A cancelled save writes no file and changes none; the file
  is of the project as it was when the saving began.
- Project files are format 2.0.0, written on every save: `airfoils` (each
  with an `airfoil_id`), every run and search with its `airfoil`. The copies
  format 1 carried are gone (the airfoil's `sections` and `num_sections`,
  the result's `degree`, the metadata's `format_version`), a list of numbers
  is written on one line and the loss history as three lists, which makes a
  file less than half as large (a project of 1171 runs: 44 MB, from 104).
  Projects of format 1, Python's too, are read; release 0.1.0 and the
  Python version do not open format 2 and say to update.
- The run table lays its rows out when the runs, the filters or the sorting
  change instead of on every frame, and writing a project no longer expands
  every number to 800 digits to look for a rounding tie: a project of
  12 000 runs draws in under 10 ms a frame and saves in about 9 s.
- The run table is one grid for both views, rows and pivoted, that lays
  out only the cells in view along both axes: with a project of 12,407
  runs either view adds 0.3 ms to a frame, where the rows added 4.5 ms and
  the pivoted table 240 ms. Pivoted, the wheel scrolls it sideways where
  all its rows show (it did nothing there without Shift). A selected run
  is in the selection grey and the run under the pointer in the hover
  grey in both views (as rows the selection was the grey of selected text
  and the hover brighter than it), both scroll bars page on a click
  beside the handle, and Delete deletes the selected runs pivoted too.
- The run table's box is as tall as its pivoted view needs (a row per
  column), pivoted or not, instead of filling the panel and standing half
  empty when pivoted. The buttons stay at the panel's end, and one info
  box between the table and them takes the place of the run details: the
  airfoil's name as its title, what the airfoil's file says of it, then
  the facts of the selected run, each with its label (the optimizer too,
  which was the details' title). The empty table's hint stands beside the
  row names when pivoted, not over them.
- The Fit spline button is at the end of the run bar and stays there: the
  result of a fit (its readouts and the three export buttons) shows above
  it, where Python showed it below and the button moved up with every fit.
- The facts of a run say what its curve is, where they said its settings:
  Continuity is the continuity at each junction of the fitted curve, G0
  where a junction sat on a corner (the setting, G3, was shown there,
  beside "Corners G0" whether a corner was found or not), and is left out
  for a curve of one section; G0 at corners says whether corners were
  looked for; Control points reads as in the sidebar ("2 × 7"); a
  tolerance has its target beside it; and the solver's RMS error shows
  only for a run without a report, not as a second number beside the RMS
  deviation.
- The run table has one Control points column: per section, of the fit
  (a search: of the fit it ended on). Python showed the count as set (for
  a tolerance run, its start count) and the fitted count of the whole
  curve in a second column, Fitted control points, which is gone.
- A tolerance can limit the largest deviation (as in Python) or the RMS
  deviation: Target in the sidebar, under Goal. The field below is named
  for it, and the search, the report ("RMS tolerance"), the readout under
  Fit spline, the run table's Target column and the runs plot's tolerance
  line follow it. The deviation overlay draws its tolerance line only for
  the largest deviation, a bound for every point. Projects and batch file
  names record an RMS target (`tolerance_metric`, `.rms`); others keep the
  layout of format 1.0.
- A tolerance search runs until a fit meets the tolerance, up to 200 fits
  (Python: 40 rounds) or as many control points as a section's points
  allow; one that ends without meeting it keeps the closest fit and names
  where that fit is farthest from the data. There is no rule that stops a
  search whose deviation stays level: fresh fits stay level for many counts
  and then drop (Darkstar tip at 1e-5, smoothing 1e-7: about 3e-5 from 19
  to 57 control points, within the tolerance at 64), so such a rule ended
  searches that would have met it. Esc cancels a search that takes too
  long and keeps the closest fit so far.
- With sections of different counts the control-point readout gives the
  curve's count, each junction point once, as the status text and the runs
  plot do; Python added the sections' counts, so it read 13 where the status
  said 12.
- The runs plot plots any column against any other (only the result
  columns were offered for y): its Y axis choice stands first and lists
  every column, and a column of text is drawn by its values as labels. Along x
  there is also Sorted: the runs one after the other in the order of their
  y values, which shows how a result is spread over a project's runs.
- The main plot keeps its view when another airfoil takes the place of
  the one on screen, zoomed in or not, so the airfoils of a project show
  one after the other in the same frame; the autoscale button or a
  double-click fits the one on screen. An empty plot fits its airfoil.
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
  curvature extrema the fit report counts, each a dot in its section's comb
  colour, and the inflections (where the curvature changes sign, as on a
  reflexed or concave surface), each a ring in that colour (kept between
  sessions); Python only gave the number of extrema.
- Every plot autoscales as pyqtgraph's do: it follows its data until you
  zoom or pan; then a button in its lower left corner (the corners of a
  frame, where pyqtgraph shows "A") or a double-click shows all the data
  again and follows it. Before, a double-click only set the airfoil and
  runs plots to follow without fitting them, so only the convergence and
  shape plots rescaled.
- Ctrl+Enter fits (also from a field you are typing in: the typed value
  counts), Esc cancels a running fit; Python had no keys for either.
- The sidebar hides to a rail as the explorer does (the chevron on its Data
  caption, View > Sidebar or Ctrl+B), and both panels keep their width and
  whether they are shown between sessions.
- Pivot is a small icon toggle beside Invert and stays on or off between
  sessions.
- Unsaved runs, replacing a project file and deleting runs ask in a dialog
  of the app, in its theme, instead of the system's message box.
- The fit report is not a window: the bottom-left block has tabs for the
  convergence plot, the report and the thickness and camber chart of the
  shown fit (View > Fit report or Ctrl+R picks Report), and the chosen tab
  is kept between sessions. The copy glyph at the right of the tabs puts
  the report on the clipboard as tab separated text, which pastes into a
  spreadsheet as cells.
- The empty window says how to start: the main plot names the ways to load
  an airfoil (with their keys), the empty run table what it will hold.
- A fit that missed its tolerance shows its Max deviation readout in the
  warning colour, with the tolerance in the tooltip.
- Curve and Control polygon toggles show and hide the fitted curve and its
  control polygon (Python always drew both), so the data, the comb or the
  deviation can be looked at alone. The Curve toggle's settings set how
  many points each section is drawn through (1000 unless set), for a
  smooth curve when zoomed in far. The toggles take a second row where
  the plot is too narrow for one.
- The plot toggles (Curve, Control polygon, Knots, Curvature comb,
  Curvature points, Deviation, with their settings),
  Live preview, the convergence axes and the runs plot's columns are kept
  between sessions, and so are the sidebar's fit settings (sweeps start
  off).
- Failures (a file not found, a fit that failed, a save that failed) show
  in the status bar in the error colour, as the error chime plays.
- The explorer keeps the column order you drag its headers into between
  sessions (Python started from the default order every time).
- Each run of a tolerance search keeps the loss history and the time of
  its own fit, as the run would alone; Python kept the history from the
  search's start in each, which made a project several megabytes per
  search.
- The runs plot ticks only whole numbers when every run's x value is one
  (control points, sections, degree); pyqtgraph also ticked 25.2, 25.4, ...
- A search that misses its tolerance ends its status with its own message
  ("Tolerance not reached: ..."); Python put "Solver did not converge:"
  before it, though every fit of the search converged.
- A tolerance fit of a section with too few points names the section and
  the counts ("Section 1 has 4 points, too few for its end conditions: they
  need 6 control points, so at least 7 points.").
- Enter in a dialog presses its accept button (or the push button that has
  the focus). In the Python window the segmented choices were push buttons
  that took the default: Enter chose "Closed" in New NACA airfoil and "mm"
  in Export CAD, and reset Scrolling and zooming.
- Library features nothing used (tangent end conditions, averaged knots, knot
  insertion, the second airfoil reader, all-finite-difference Jacobians) and the
  retired settings (`smoothing_factor`, `early_stop_patience`,
  `relative_tolerance`, `custom_parameters`) are gone; projects that hold
  them still open.

The GUI follows the **Loft** design language,
[docs/design-language.md](docs/design-language.md).

## License

MIT License
