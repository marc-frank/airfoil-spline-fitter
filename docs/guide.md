# Guide

What SplineAirfoilDesigner does, feature by feature. The
[README](../README.md) gives the short tour; the
[specification](spec.md) states every rule exactly.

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
  point magnified along the normal, live while a fit runs. Deviation also
  shows the dashed tolerance line. Auto and Fixed use the same scale for
  misses as for every other point. Other plots show convergence and compare
  the project's runs along any column.
- **Zoom and pan** the profile and trace with the mouse. Turn the main
  wheel to zoom about the pointer. Use the thumb wheel to pan sideways
  or scroll across the Project Explorer. On Windows, if a compatible
  Logitech mouse on a Bolt receiver moves in large steps, try
  **Preferences > Motion > Logitech wheel > Use high-resolution input**.
- **Inspect a point** by clicking or tapping it in the profile, the trace
  or the Points table. All three mark it. Ctrl+C copies the selected values.
  Click blank space or press Esc to clear the selection.
- **Projects**: every fit is kept as a run in a `.splineairfoil` file
  (standard JSON; the `.asfproj` files of Airfoil Spline Fitter open too), each refit of a tolerance search too; the explorer filters, sorts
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
