# File formats

The files the app writes besides the CAD formats (STEP AP214, IGES 5.3,
DXF R2000; [spec section 14](spec.md#14-output-formats)).

## Spline files (`.spline.dat`)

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

The full rules: [spec section 14.2](spec.md#142-spline-splinedat-ioexport_spline_data).

## Project files (`.splineairfoil`)

A project file holds the airfoils of a project and the runs and tolerance
searches made on them: strict UTF-8 JSON, nested as the project is (an
airfoil holds its points, its runs and its searches, a search its fits),
one compact record per line. The app writes format 3
(`"format_version":3`, the first member) and imports files of formats 1
and 2 (the Python version's and releases 0.1 and 0.2) once on opening.
Every float reopens bit for bit; a reader of format 3 ignores keys it does
not know, and anything an older reader would misread needs format 4.

Projects are saved as `.splineairfoil`. Up to 0.2.1, when the app was
called Airfoil Spline Fitter, they were saved as `.asfproj`: the content is
the same, and those files open as they are. Save writes a project back to
the file it was opened from, `.asfproj` included; Save as proposes the same
name with `.splineairfoil`. The Windows and Linux installers register both
extensions for the app, so a project opens from the file manager. The
macOS app declares the file type but does not yet open a project from
Finder: open it from the app (File > Open project) or drop it on the
window.

Release 0.2 and the Python version do not open format 3 files and say to
update. Saving over a file of format 1 or 2 asks first: Convert, Save as...
(the old file stays) or Cancel. An imported run keeps the cut it was fitted
on and its deviations; its curvature measures and shape, which formats 1 and
2 took otherwise, are measured again once the project is open, and a save
keeps them.

The full rules: [spec section 15](spec.md#15-project-file-format-3-splineairfoil),
the import of formats 1 and 2 in
[section 15.9](spec.md#159-formats-1-and-2-the-import).
