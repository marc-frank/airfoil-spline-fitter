# The browser version

The same app runs in the browser, built to WebAssembly and published on
GitHub Pages with every release:
<https://marc-frank.github.io/SplineAirfoilDesigner/>. Chrome and Edge
give it the most (opening and saving files in place, folders); other
browsers open files with the picker or by dropping them and save as
downloads. How it is built: [building.md](building.md#the-browser-version).

In the browser:

- Fits run in a web worker ([`crates/spline-airfoil-designer-worker`](../crates/spline-airfoil-designer-worker)),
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
