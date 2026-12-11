<img alt="SplineAirfoilDesigner icon" width="128" height="128" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/crates/spline-airfoil-designer-gui/assets/app_icon.png">

# SplineAirfoilDesigner

Turn airfoil coordinates into smooth B-spline curves with the fewest control
points that meet your tolerance, and export them exactly to STEP, IGES and DXF.

**[Open in the browser](https://marc-frank.github.io/SplineAirfoilDesigner/)** ·
**[Download](https://github.com/marc-frank/SplineAirfoilDesigner/releases/latest)** ·
**[Python module](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/crates/bspline-varpro-py/README.md)** ·
**[Documentation](#documentation)**

<!--
  VIDEO: the fit video (docs/media/fit.mp4, not committed) goes here once the
  owner has uploaded it through GitHub's README editor. Put the URL GitHub
  gives (https://github.com/user-attachments/assets/...) on its own line in
  place of this comment, and move the <picture> below to the top of
  "Screenshots".
-->
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/fit-dark.png">
  <img alt="NACA 2412 after a tolerance search: the data points, the fitted curve with its curvature comb, the deviation trace under it and the report with its verdict" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/fit-light.png">
</picture>

*NACA 2412, 81 points a side, after a tolerance search of 1e-5 chords: the
curve with its curvature comb, the deviation trace and the verdict.*

## What it does

- Reads Selig and Lednicer files, messy ones included, and shows what it
  corrects (repeated points, a repeated outline, stray or mistyped points)
  before it loads them.
- Fits to a tolerance with the fewest control points it finds, by variable
  projection with Levenberg-Marquardt, or with a count you set.
- Joins the sections with G0 to G3 continuity, and with G0 at a sharp
  corner such as a cut-off nose.
- Shows the fairness: a curvature comb, curvature extrema and inflections,
  and every point's deviation along the outline in the trace.
- Keeps every fit as a run in a project of many airfoils; sweeps and Fit
  all compare settings across them in a table or a chart.
- Exports curves, not polylines: STEP AP214, IGES 5.3 and DXF R2000, per
  section or merged into one curve.
- Runs on Windows, macOS and Linux, and in the browser.
- Comes as a Python module, `bspline_varpro`, for scripts and notebooks.

## Screenshots

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/leading-edge-dark.png">
  <img alt="The same fit zoomed to the leading edge: the curvature comb round the nose and the junction's continuity in the report" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/leading-edge-light.png">
</picture>

*The leading edge up close: the curvature comb round the nose and, in the
report, how the two sections meet there.*

<img alt="A project of three NACA airfoils, each fitted over a sweep of control points, the runs in the log's Chart view, in the dark theme" src="https://raw.githubusercontent.com/marc-frank/SplineAirfoilDesigner/main/docs/media/compare-dark.png">

*Comparing runs, in the dark theme: three airfoils, each fitted over a sweep
of control points, in the log's Chart view.*

## Get it

Download the app for Windows (`.msi` installer or a standalone `.exe`; x64,
x86, arm64), macOS (universal `.dmg`) or Linux (AppImage or `.deb`; x86_64,
aarch64) from [Releases](https://github.com/marc-frank/SplineAirfoilDesigner/releases/latest),
or [open it in the browser](https://marc-frank.github.io/SplineAirfoilDesigner/)
(Chrome or Edge do the most there).

Up to 0.2.1 the app was called Airfoil Spline Fitter. The new version
starts with its settings, and the `.msi` and the `.deb` replace the old
installed one; an old `.exe`, AppImage or macOS app can simply be deleted.
Projects are now saved as `.splineairfoil`; the `.asfproj` files of the
old app open as they are.

The downloads are not signed. On Windows, SmartScreen may warn: choose
More info > Run anyway. On macOS, open the app the first time with
right-click > Open.

## Python

The fitting library is also a Python module. From a clone of this
repository, with a Rust toolchain installed:

```bash
pip install ./crates/bspline-varpro-py
```

```python
import bspline_varpro as bv

points = bv.naca4("2412")                 # or, from a file:
# name, points, decimals = bv.read_airfoil("naca2412.dat")
fit = bv.fit_airfoil(points)              # the app's tolerance search
print(fit)                                # control points, RMS error, max deviation
fit.export("naca2412.step", scale=100.0, units="mm", merge=True)
```

Every function and its arguments: [the module's README](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/crates/bspline-varpro-py/README.md).

## Build from source

```bash
cargo run --release -p spline-airfoil-designer-gui
cargo test --workspace
```

The toolchain, the ignored tests, the packages and the browser build are in
[docs/building.md](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/building.md).

## Documentation

- [Guide](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/guide.md): what the app does, feature by feature
- [Building](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/building.md): toolchain, tests, packages and releases
- [Browser](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/browser.md): what the browser version can and cannot do
- [File formats](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/file-formats.md): `.spline.dat` and `.splineairfoil` (`.asfproj`)
- [Python API](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/crates/bspline-varpro-py/README.md): the `bspline_varpro` module
- [Specification](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/spec.md): every rule, constant and message
- [Design language](https://github.com/marc-frank/SplineAirfoilDesigner/blob/main/docs/design-language.md): the Logbook look of the window

## License

[GPL-3.0-or-later](LICENSE). Use the app for any work, commercial work
included: the airfoils you design and the files you export with it are yours.
Whoever passes the app on, changed or not, passes it on under the same
license and with its source.
