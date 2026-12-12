# SplineAirfoilDesigner: Reimplementation Specification

> **Note.** This specification was written for the Python version (PyQt6,
> NumPy, SciPy) that the Rust workspace in `crates/` replaces. Algorithms,
> constants, file formats and texts hold, including the design changes
> `[D1]` to `[D24]` of revision 3, which the Rust version implements; names
> of Python modules, Qt widgets and the verification scripts refer to the
> Python version. Where the Rust version deliberately differs, the text says
> so in place, marked `[Rust]`. The Python version was named Airfoil
> Spline Fitter; the Rust version is named SplineAirfoilDesigner, and where
> this file quotes the Python version's name in a title, message or
> setting, the Rust version writes its own.

Product: `spline-fitter` 2.0.0 (Python package `spline_fitter`, window title "Airfoil Spline Fitter"), with its fitting library `bspline-varpro` 3.0.0 (`packages/bspline-varpro`).
Baseline: source tree at commit `6db8ad3` on `main` (commit `2febd13` plus the exit fix in `src/spline_fitter/__main__.py`, section 1.1 step 5, and a test-fixture fix that changes no behaviour).
The specification is this file plus Appendix B, `spec-appendix-icons.md` (the two icon files, base64).
Revision: 3 (2026-11-10). **From this revision on the specification leads the code.** Revisions 1 and 2 described the source as it was. Revision 3 also corrects the design where the described behaviour was wrong, wasteful or inconsistent with itself: 24 design changes, `[D1]` to `[D24]`. A rule tagged `[Dk]` in the text states the behaviour the system is to have; the source at `6db8ad3` does not behave so yet. Section 24 lists every design change with its reason, the old behaviour and the code it touches, and is the work list for bringing the code up to this document. Untagged rules still describe the source at `6db8ad3`. The verification record `spec-verification.md` was run against revision 1 and does not cover the tagged rules (23.5).

This document lets an engineer who has never seen the source build the system: the algorithms, constants, defaults, file formats, message texts and user-visible rules are stated as numbers, formulas, ordered procedures or literal strings. Where the code contradicts its own comments or README, section 22 states which behaviour this spec requires.

Contents:

| Sections | Subject |
|---|---|
| 0-1 | Scope, conformance, platform, startup, architecture |
| 2 | B-spline mathematics |
| 3-4 | Reading airfoil files; airfoil data and the section split |
| 5-6 | Configuration and result models; the application curve class |
| 7-9 | Library: junction constraints, the VarPro core, free knots, growth, tolerance search |
| 10-11 | Direct LSQ; optimizer dispatch and adapters |
| 12-13 | Measuring a fit; airfoil geometry of a fit |
| 14-17 | File formats: `.dat`, `.spline.dat`, STEP, IGES, DXF, `.asfproj` [Rust: `.splineairfoil`], spline file names, CSV logs |
| 18 | Display formatting |
| 19 | Graphical user interface (19.1-19.23) |
| 20 | Error handling summary |
| 21 | Acceptance examples |
| 22 | Known inconsistencies and their resolution |
| 23 | Review and verification record (informative) |
| 24 | Design changes of revision 3: the work list for the code |
| Appendix A, B | Application stylesheet; icon files (`spec-appendix-icons.md`) |

Normative and informative parts: sections 0 to 20, section 22 and the appendices are requirements. Section 21 is the conformance test (0.3 says which of its items are exact). Section 23 is informative: it records how this document was reviewed and checked and requires nothing. Section 24 adds no rule of its own: it indexes the `[Dk]` rules of the other sections. The "reference implementation" and "reference build" of sections 0.3 and 21 mean the source at `6db8ad3` with every change of section 24 applied; until then, the values of section 21 marked "to be re-measured" are predictions.

Conventions:

- `p` degree, `n` control points of one section, `S` number of sections, `N` number of data points, `dim` coordinate dimension (2 in the application).
- A few letters are reused locally, always with a definition beside them, and the local meaning holds only in that section: `S` and `S_b` are also bending-energy matrices (2.3, 8.4); `N(u)` is also the basis matrix of 8.4 and 10; `T` is the total control-point count (7.4, 8.4), the theme temperature (19.19) and a count of files or fits in status texts (19.13, 19.18); in 13.1 `m`, `p`, `t` are the NACA camber, camber position and thickness; `u` is a curve or chain parameter and `t` a knot vector, except in 8.1 where `t` also names local data parameters.
- Points are `(x, y)` pairs of IEEE double (`float64`). Arrays are row-major; "point-major flattening" of an `(m, dim)` array means `[r0x, r0y, r1x, r1y, ...]`.
- "Selig order": points run from the upper trailing edge (TE), over the leading edge (LE), to the lower trailing edge (counterclockwise for a normal airfoil).
- "Chain": the sections joined end to end. "Junction": where section `j` ends and section `j+1` starts (`S - 1` junctions).
- Literal strings (messages, labels, file text) are given in `"double quotes"` or code font and must be reproduced character for character, including Unicode characters (`κ`, `µ`, `×`, `→`, `∫`, `²`, `³`, `Δ`, `°`).
- `{name}` inside a literal is a substitution; `{v:.3e}` means Python format-spec semantics (`format(v, ".3e")`). `number(v, spec)` (section 18) is that format with the display decimal point.
- Python semantics are normative where a rule says "as Python's ...": `round` is round-half-to-even, `repr(float)` is the shortest round-trip text, `str.split()` splits on runs of whitespace, `casefold()` is Unicode case folding.
- References such as `io.py:_normalize` name the original code for traceability only; nothing in this document requires reading it.

---

## 0. Scope

### 0.1 In scope

1. Parsing airfoil coordinate text and files (`.dat`, Selig and Lednicer, many number formats) into normalized Selig-order coordinates. [Rust: into Selig-order coordinates where the file has them, in its units; normalized to a unit chord, or aligned with the x axis, only when asked (3.7).]
2. Splitting an airfoil into `S` sections.
3. Fitting a chain of clamped B-spline sections by two methods:
   - **VarPro LM**: Levenberg-Marquardt variable projection with free data parameters, optional free knots, knot growth, a tolerance-driven search and geometric G1-G3 or parametric C0-C3 junction continuity (library `bspline-varpro`);
   - **Direct LSQ**: one constrained linear least-squares solve on data parameters taken from the point spacing.
4. Measuring a fit: orthogonal deviation, curvature fairness, junction continuity, leading-edge radius, thickness and camber.
5. Writing `.spline.dat`, resampled `.dat`, STEP AP214, IGES 5.3, DXF R2000 and CSV optimizer logs.
6. Project files (`.asfproj`) [Rust: `.splineairfoil`, and `.asfproj` of the versions up to 0.2.1].
7. Batch conversion of a folder. [Rust: not in the Rust version; Fit all airfoils fits every airfoil of the project instead (19.18).]
8. A PyQt6 desktop GUI with live preview, parameter sweeps, undo/redo of settings, a project explorer, a fit report and a themable appearance.

### 0.2 Out of scope

- `scripts/`, `packages/bspline-varpro/benchmarks/` (developer tools) and the test suites (their role is in section 21).
- Publishing and distribution (building and uploading releases, installers). The package layout, dependencies and entry points that the behaviour depends on are in scope (section 1).
- Platform-native rendering details that Qt's "Fusion" style decides (anti-aliasing, exact text metrics). Everything the application itself sets (colours, sizes, stylesheet) is specified (section 19.19 and Appendix A).

### 0.3 Conformance

An implementation conforms when:

1. every rule of the normative sections (0 to 20, 22, the appendices) holds;
2. the acceptance examples of section 21 give the stated outputs: exactly for the items without a fit (1 to 10, 13 to 16, 18), and for the items that run a fit (11, 12, 17) as the next paragraph says;
3. files it writes can be read by this application and vice versa, and every writer of sections 14 to 17 produces the same bytes as the reference writer when given the same values. The values that differ from run to run or from machine to machine are excluded: timestamps, elapsed times, `run_id` and the `platform` field [Rust: project files are of format 3 (15), which the Python application does not read; the Rust application reads the Python application's files (15.9)];
4. the GUI exposes every control, label, default, message and interaction listed in section 19.

A reimplementation in another language must reproduce the numerics of the named SciPy/NumPy routines (B-spline evaluation by de Boor, LU with partial pivoting, Cholesky, SVD, pseudo-inverse, Gauss-Legendre nodes, bounded Brent minimization). Bitwise identity of iterates is not required, so two levels apply to anything computed by an iterative fit:

- **Reference build** (the versions named in section 21): every number, count and status text of items 11, 12 and 17 is reproduced as written.
- **Any other build or language**: errors and deviations of item 11 agree within the stated relative tolerance of 1e-3; the control-point counts of the fixed-count fits (`[25, 25]`) and everything in items 12 and 17 that does not come out of an iteration are exact. The evaluation and refit counts (`nit = 33`, 9 refits), the counts found by the tolerance search (`[11, 11]`) and the digits of fit results inside status texts (item 17) may differ, because rounding in the last bits can move a stopping test by one step; an implementation whose tolerance search meets the tolerance with at most one control point more per section than the reference conforms.

---

## 1. Platform, packaging and entry points

| Item | Requirement |
|---|---|
| Language | Python >= 3.10 (library: >= 3.9). |
| Dependencies | `numpy>=1.20`, `scipy>=1.8`, `bspline-varpro>=3.0`, `PyQt6>=6.2`, `pyqtgraph>=0.13`, `chime>=0.7`. The library needs only NumPy (>= 1.22) and SciPy. |
| SciPy routines used | `interpolate.BSpline` (evaluation, `.derivative`, `.design_matrix`), `linalg.lu_factor/lu_solve`, `linalg.cho_factor/cho_solve`, `linalg.solve`, `linalg.block_diag`, `optimize.minimize_scalar(method="bounded")`. NumPy: `linalg.cholesky/eigh/svd/lstsq/pinv/solve`, `polynomial.legendre.leggauss`, `trapezoid` (NumPy 2; `trapz` in NumPy 1, same rule). |
| Build | Hatchling. Wheel contains `src/spline_fitter`. The library is a separate distribution. |
| Console script | `spline-fitter` -> `spline_fitter.__main__:cli_entry` `[D4]`. |
| GUI script | `spline-fitter-gui` -> `spline_fitter.__main__:cli_entry` `[D4]`. |
| Module run | `python -m spline_fitter`; from a checkout `python -m src.spline_fitter`. |
| Library path | On import, `spline_fitter/__init__.py` computes `<checkout> = parents[2]` of its own file. Only when `bspline_varpro` cannot be found as an installed module (`importlib.util.find_spec("bspline_varpro") is None`) and `<checkout>/packages/bspline-varpro/src` is a directory, that directory is appended to `sys.path` `[D4]`. An installed library is never shadowed. |
| Lazy GUI | The attribute `spline_fitter.SplineFitterWindow` imports the GUI on first access (module `__getattr__`), so all non-GUI APIs work without Qt. Any other unknown attribute raises `AttributeError("module 'spline_fitter' has no attribute '<name>'")`. |
| Versions | `spline_fitter.__version__ = "2.0.0"`, `__author__ = "Airfoil Library Project"`; `bspline_varpro.__version__ = "3.0.0"`. [Rust: the application is 0.3.1 and the library and its Python module 5.0.0: fits do not grow (`[D7]`), so `FitOptions.grow`, `grow_to_counts` and the `grow` argument of `fit` are gone.] |
| Text files | Every writer writes `\n` line ends on every platform `[D1]`: the application's (`.dat` 14.1, `.spline.dat` 14.2, `.asfproj` [Rust: `.splineairfoil`] 15.1, CSV logs 17; UTF-8) and the library's (CAD files 14.3 to 14.6, `write_dat` 13.6; ASCII). The glyph SVG files (19.21 item 12) contain no line break. All readers accept `\n`, `\r\n` and `\r`, so files written by earlier versions on Windows (`\r\n`) keep loading. |

### 1.1 Startup

`cli_entry()` (used by `python -m`): parse arguments with argparse (`prog="spline_fitter"`, description `"Interactive B-spline fitting tool for airfoil coordinates."`, epilog listing `python -m spline_fitter`). There are no options: `--help` prints help and exits 0; any argument exits 2 with a usage error. Then `sys.exit(main())`.

The installed scripts call `cli_entry()` too `[D4]`, so `spline-fitter --help` prints help under every way of starting the program. (Qt still receives `sys.argv` in step 2; because any argument is a usage error, no Qt option such as `-platform` can be passed on the command line, and the platform is chosen through `QT_QPA_PLATFORM`.)

`main()`:

1. On `sys.platform == "win32"`, call `SetCurrentProcessExplicitAppUserModelID("AirfoilSplineFitter")` (shell32); ignore any failure.
2. Create `QApplication(sys.argv)`.
3. Create `SplineFitterWindow()` (section 19), call `showMaximized()`.
4. Run the event loop; let `code` be its exit code (0 after the window closes normally, or the value passed to `QApplication.exit`).
5. Shut down without returning: destroy the window while the application still exists (`deleteLater()`, deliver pending deferred deletions, drop the reference, run a garbage collection), which also writes its pending QSettings values; call `logging.shutdown()`; flush stdout and stderr; end the process with `os._exit(code)`. Exit handlers (`atexit`) and interpreter finalization are skipped on purpose: tearing down Qt objects there crashed the process after a clean exit (segmentation fault, exit status 139, in most runs). Neither the application nor the library registers exit handlers or finalizers. `main()` therefore never returns (`NoReturn`); `cli_entry` and the console scripts end with the same exit code.

[Rust, desktop: every argument is the path of a file to open (relative ones from the folder the program was started in; `-psn_...`, the process number older macOS passes, is none). Once the window is made they open as files dropped together do (19.11.1): a project among them alone, else the airfoils. This is how a file manager opens a project of the extensions the installers register (15), and `SplineAirfoilDesigner wing.splineairfoil` does the same. macOS hands a file opened in Finder over as an Apple Event, which the program does not take yet, so the macOS app does not claim the type as its documents (15).]

### 1.2 Environment

| Variable | Effect |
|---|---|
| `SPLINE_FITTER_LOG_DIR` [Rust: `SPLINE_AIRFOIL_DESIGNER_LOG_DIR`, else `SPLINE_FITTER_LOG_DIR`, the variable of the versions up to 0.2.1] | Directory for optimizer CSV logs (section 17); read when each logger is created. Unset or empty: no log files are written `[D11]`. |

### 1.3 Architecture

| Module | Responsibility |
|---|---|
| `bspline_varpro.basis` | Knot vectors, basis matrices, bending energy, centripetal parameters, knot insertion. |
| `bspline_varpro.reparam` | Softplus reparameterization of data parameters. |
| `bspline_varpro.chain` | Chain data, chain parameters, projection onto a chain. |
| `bspline_varpro.constraints` | Junction and end constraints `C(θ) P = d(θ)`. |
| `bspline_varpro.problem` | Variable-projection residual and exact Jacobian; KKT solver. |
| `bspline_varpro.fitting` | `fit()`, Levenberg-Marquardt, `FitResult`. |
| `bspline_varpro.tolerance` | `fit_to_tolerance()`, knot growth, free knots (`solve_free_knots`). |
| `bspline_varpro.diagnostics` | Orthogonal projection, curvature, fairness, junction measures. |
| `bspline_varpro.airfoil` | NACA 4-digit generator, default tolerance, leading edge, thickness/camber, resampling, TE segment. |
| `bspline_varpro.export` | STEP, IGES, DXF writers, merge, sampling, arc length. |
| `spline_fitter.io` | Airfoil and spline `.dat` files. |
| `spline_fitter.geometry` | Leading edge, section split, parameterizations, bounding box. |
| `spline_fitter.optimization.*` | Models, Direct LSQ, VarPro adapter, dispatch, evaluation counters, CSV logs. |
| `spline_fitter.analysis` | Fit report, foot points, default tolerance wrapper, report HTML. |
| `spline_fitter.project_io` | `.asfproj` encode/decode. |
| `spline_fitter.formatting` | Display formatting. |
| `spline_fitter.spline` | `BSplineCurve2D`, curvature helpers, fairness metrics. |
| `spline_fitter.gui.*` | Window, layout, widgets, theme, motion, plots, live preview, background worker, fitting, sweeps, project manager, explorer, file actions, batch, settings history. |

Threading: fits run on one worker thread (section 19.12). The worker never touches widgets. Module-level state (evaluation counters, theme tokens) is process-global.

---

## 2. B-spline mathematics

### 2.1 Knot vectors

A knot vector for `n` control points of degree `p` has `n + p + 1` entries. All knot vectors in the system are clamped on `[0, 1]`: `p + 1` zeros, interior knots, `p + 1` ones.

**`open_uniform_knots(p, n)`** (library `basis.open_uniform_knots`). It is the only implementation `[D8]`: the application calls it and has no `create_open_uniform_knots` of its own.

1. If `p < 1` raise `ValueError("Degree must be at least 1, got {p}.")`. If `n <= p` raise `ValueError("Number of control points ({n}) must be greater than degree ({p}).")`.
2. `k = n - p - 1` interior knots `i / (n - p)` for `i = 1..k` (computed as `i * (1.0 / (n - p))`). [Rust: mirror-exact: with `m = n - p`, a knot with `2i >= m` is `i / m` correctly rounded and one with `2i < m` is `1 - (m - i) / m`, so each pair sums to 1 exactly and `1 - t` of the vector read backwards is the vector bit for bit; `i * (1 / m)` was off its mirror image by an ulp for 191 of the counts `m` from 1 to 199.]
3. Result: `[0]*(p+1) + interior + [1]*(p+1)`.

Example: `open_uniform_knots(3, 5) = [0, 0, 0, 0, 0.5, 1, 1, 1, 1]`.

**`clamped_knots(p, interior=())`**: sort the interior values ascending and wrap them in `p + 1` zeros and ones.

**`interior_knots(t, p) = t[p+1 : len(t)-p-1]`**.

**`validate_knots(t, p)`** (library; required for every knot vector given to the VarPro problem). Raise `ValueError` with the quoted message when:

| Condition | Message |
|---|---|
| not 1-D, fewer than `2(p+1)` values, or any non-finite | `"Knot vector needs at least {2(p+1)} finite values."` |
| any `t[i+1] < t[i]` | `"Knot vector must be nondecreasing."` |
| `t[:p+1]` not all exactly `0.0` or `t[-p-1:]` not all exactly `1.0` | `"Knot vector must be clamped on [0, 1] (degree + 1 zeros and ones)."` |
| interior knots exist and first `<= 0` or last `>= 1` | `"Interior knots must lie strictly inside (0, 1)."` |
| an interior value repeated more than `p` times | `"Interior knot multiplicity must not exceed the degree."` |

There is one knot check `[D8]`: `BSplineCurve2D` (6.1) uses `validate_knots` too, plus the length test `len(t) == n + p + 1`. The application has no separate, weaker `validate_knot_vector`.

**`averaged_knots(t, n, p)`** (exported, not used by the application): `m = len(t)`; if `n <= p` raise `ValueError("Control-point count must exceed the degree.")`; with `k = n - p - 1`, if `k == 0` return `clamped_knots(p)`. `ratio = m / (n - p)`; for `j = 1..k`: `i = floor(j·ratio)`, `α = j·ratio - i`, `i = clip(i, 1, m-1)`, value `(1-α) t[i-1] + α t[i]`. Clip values to `[1e-9, 1 - 1e-9]`, apply running maximum, then `_limit_multiplicity`: for every distinct value occurring more than `p` times (with sorted distinct values `v` and the run at index `r`), `low = (v[r-1]+v[r])/2` (or 0 for the first), `high = (v[r]+v[r+1])/2` (or 1 for the last), and the run's `c` entries become `low + (high-low)·i/(c+1)` for `i = 1..c`.

**`insert_knot(t, P, p, u)`** (Boehm, exported): require `t[p] < u < t[-p-1]` else `ValueError("Knot {u} must lie strictly inside ({t[p]}, {t[-p-1]}).")`; require the count of `t == u` below `p` else `ValueError("Knot {u} already has multiplicity {p}.")`. `k = searchsorted(t, u, "right") - 1`, clamped to `[p, len(P)-1]`. New points: `Q[0 .. k-p] = P[0 .. k-p]`; `Q[k+1 ..] = P[k ..]`; for `i = k-p+1 .. k`: `a = (u - t[i]) / (t[i+p] - t[i])`, `Q[i] = (1-a) P[i-1] + a P[i]`. New knots: `u` inserted at position `k + 1`.

### 2.2 Evaluation

- A curve is `C(u) = Σ_j B_{j,p}(u) P_j` with B-spline basis functions of the knot vector (Cox-de Boor). Domain `[t[p], t[-p-1]] = [0, 1]`; `C(0) = P_0`, `C(1) = P_{n-1}`; the basis sums to 1.
- On a knot interior to the domain, evaluation uses the span to the right (SciPy convention); at `u = 1` the last span.
- **Basis matrix** `basis_matrix(u, t, p)`: `N[i, j] = B_j(clip(u_i, 0, 1))`, dense.
- **Derivative basis** `basis_derivative_matrix(u, t, p, r=1)`: `r`-th derivatives of each basis function at `clip(u, 0, 1)`; all zeros when `r > p`. Evaluated with `extrapolate=False`.
- Library curve objects are SciPy-style `BSpline(t, c, k)` with `t` knots, `c` coefficients `(n, dim)`, `k` degree; evaluation `curve(u, nu=r)` gives the `r`-th derivative.

### 2.3 Bending energy

`bending_energy_matrix(t, p, quad_order=8)` returns `n × n` `S` with `S_ij = ∫_0^1 B_i''(u) B_j''(u) du`:

1. If `p < 2`, return zeros.
2. For each pair of consecutive values `[a, b]` of the sorted distinct values of the whole knot vector, with `b - a >= 1e-14`: 8-point Gauss-Legendre nodes `ξ`, weights `w`; points `u = (a+b)/2 + (b-a)/2·ξ`; add `Bᵀ diag(w (b-a)/2) B` where `B` holds the second derivatives of all basis functions at `u`.
3. If `trace(S) > 1e-15`, scale `S` by `n / trace(S)`.

Results may be cached by `(t, p, order)`.

[Rust: there is no step 3. `S` is the curve's parametric bending: `PᵀSP = ∫|C''|² du`, the same for the same curve written on any knots. The trace grows like `Σ 1/h³` as a knot span `h` shrinks, so the scaled penalty of a curve was divided by a number the knots set: one curve written on three knot vectors had 5.39e-4 (uniform), 1.60e-4 (spans alternating 0.05 and 0.15) and 9.10e-4 (one span of 0.05), and free knots lowered the objective by packing onto the gap floor without changing the curve (NACA 0012, two sections of 12, G2: both sections' first knots at 0.05, 0.10, 0.15, at a worse RMS than uniform knots). On uniform knots the trace is about `c·n·(n-p)³`, so the weight also acted per knot span, about `λ (L_s/(n-p))³ ∫κ² ds` for a section of length `L_s`: per unit weight 8.3e-4 at 8 control points, 8.3e-6 at 25 and 8.8e-7 at 60 (NACA 2412). The chain weighs each section by its share of the data's parameter instead, 8.4. Smoothing values quoted from measurements before this change are of the scaled weight, against the sum of the squared distances: on 161 points at 25 control points its 1e-3 is about 6.5e-12 of the present one, its 1e-7 about 6.5e-16.]

### 2.4 Curvature

For a planar curve with derivatives `(x', y')`, `(x'', y'')`, `(x''', y''')` with respect to its parameter, `v² = x'² + y'²`, `a = x'y'' - y'x''`, `b = x'y''' - y'x'''`, `c = x'x'' + y'y''`:

- signed curvature `κ = a / v³` (positive = counterclockwise turning);
- `dκ/ds = (b v² - 3 a c) / v⁶`.

Guards differ per caller and are part of the behaviour:

| Function | Guard |
|---|---|
| `spline.compute_signed_curvature(dx,dy,d2x,d2y)` | `0` where `v³ <= 1e-12` |
| `spline.compute_curvature_derivative(...)` | `0` where `v⁶ <= 1e-24` |
| `diagnostics.curvature`, `curvature_slope` | no guard (division by zero gives inf/nan); raise `ValueError("Curvature measures require planar (2D) curves.")` unless coefficients are `(n, 2)`. Third derivative taken as zero when `p < 3`. |
| GUI comb `_curvature_and_slope` | `0` where `v² <= 0` |

### 2.5 Gauss-Legendre quadrature

Nodes and weights of `numpy.polynomial.legendre.leggauss(order)` on `[-1, 1]`, mapped to `[a, b]` by `u = (a+b)/2 + (b-a)/2·ξ`, weight `(b-a)/2·w`. Orders: 8 (bending energy, roughness), 16 (export arc length).

### 2.6 Parameterizations of a polyline

- **Centripetal** (library `centripetal_parameters(P, α=0.5)`): fewer than 2 points -> zeros of the same length. `t_0 = 0`, `t_i = Σ_{k<=i} |P_k - P_{k-1}|^α`; if `t_last <= 0` return `linspace(0, 1, N)`, else `t / t_last`. `α = 1` is chord length, `α = 0` uniform.
- The application uses the library function `[D8]`; it has no `centripetal_parametrize` of its own.
- **Arc length** `geometry.compute_arc_length_parameters(points)`: empty -> `[]`; one point -> `[0.0]`; cumulative Euclidean segment lengths divided by the total; if the total is `<= 0`, `[i/(N-1)]`.

---

## 3. Reading airfoil files (`spline_fitter.io`)

Entry points: `parse_airfoil_data(path)` reads the file (3.1) and calls `parse_airfoil_text(text, filename_name)` with `filename_name = splitext(basename(path))[0]`. `parse_airfoil_text(text, filename_name=None)` returns `(filename_name, content_name, coords, precision)` or `(None, None, None, 0)` when nothing is found. `coords` is a list of `(float, float)`.

### 3.1 Decoding (`read_text`)

1. Read all bytes.
2. Starts with `FF FE` or `FE FF`: decode as UTF-16 (BOM-detected endianness), `errors="replace"`.
3. Else if a zero byte occurs in the first 200 bytes (`head`): big-endian if `head[0::2].count(0) > head[1::2].count(0)`, else little-endian; decode UTF-16-BE/LE with `errors="replace"`.
4. Else decode UTF-8 accepting a leading BOM (`utf-8-sig`); on a decoding error decode Windows-1252 with `errors="replace"`.

### 3.2 Lines

1. Remove leading `U+FEFF` characters from the start of the whole text (not per line). Split into lines (Python `splitlines`).
2. For each line: `content = line.split("#", 1)[0].strip()`; keep the line when `content` is non-empty, as the pair `(content, line.strip())`.
3. No kept line: return `(None, None, None, 0)`.
4. `content_name = filename_name`; `name_line` = the full stripped text of the first kept line.

### 3.3 Number fields (`_number_fields(content)`)

1. Replace every `;` by a space.
2. Insert a space at every position preceded by a digit or `.` and followed by `+` or `-` that is followed by a digit or `.` (regex lookaround `(?<=[0-9.])(?=[+-][0-9.])`). `0.95000-0.01200` becomes `0.95000 -0.01200`. An exponent sign follows `e`/`d`, a letter, and is not split.
3. If the text contains `,`: when it has at least two whitespace-separated fields and no `.`, replace every `,` by `.` (decimal comma, `0,5 0,01`); otherwise replace every `,` by a space.
4. Split on whitespace. From each field strip leading/trailing `(`, `)`, `"`, `'` (a field that becomes empty is kept as an empty string, so `() 1` gives `["", "1"]`, which is not a row). Replace a `d` or `D` that is preceded by a digit or `.` and followed by an optional sign and a digit by `e` (Fortran exponent).

### 3.4 Rows

For each kept line `i` (0-based), `parts = _number_fields(content)`. If `parts` has at least two entries, both `float(parts[0])` and `float(parts[1])` succeed (Python `float` syntax) and both values are finite `[D3]`, the line is a **row** `(x, y, x_text, y_text)` (`inf`, `nan` and overflowing texts such as `1e400` parse as floats but are not coordinates, so such a line is not a row); if `i == 0`, set `first_is_row = True`. Otherwise, if `i == 0`, `content_name = _name_of_line(name_line)`; other non-rows are skipped.

### 3.5 Lednicer and numeric names

Definitions on the list `rows`:

- `is_point_counts(x, y)`: `x >= 2` and `y >= 2` and both are whole numbers (`x == floor(x)`, `y == floor(y)`). Rows are finite (3.4), so no case raises `[D3]`.
- `is_lednicer(rows)`: `len(rows) > 4`, `is_point_counts` of `rows[0]`, `|rows[0].x + rows[0].y - (len(rows)-1)| <= max(2, (len(rows)-1) // 10)`, and with `xs` = x of `rows[1:]`: `xs[0] - min(xs) < max(xs) - xs[0]`.
- `is_stray_first_row(rows)`: `len(rows) > 4` and `rows[0]` lies outside the box `[min-m, max+m]` in x or y of `rows[1:]`, where `m = 0.5·max(x range, y range)` of `rows[1:]` (bounds inclusive: inside means `min-m <= v <= max+m` in both axes).

Procedure:

1. If `first_is_row` and not `is_lednicer(rows)` and (`is_lednicer(rows[1:])` or `is_stray_first_row(rows)`): `content_name = name_line` (unescaped full line) and drop `rows[0]`.
2. If `is_lednicer(rows)`: `n_upper, n_lower = int(rows[0].x), int(rows[0].y)`; drop `rows[0]`; `coords = lednicer_to_selig(points of rows, n_upper, n_lower)`:
   1. if `n_upper + n_lower != len(coords)`: `steps[i] = coords[i+1].x - coords[i].x`; `n_upper = (index of the first minimum of steps) + 1`;
   2. `upper = coords[:n_upper]`, `lower = coords[n_upper:]`;
   3. if `lower` is non-empty and `lower[0] == upper[0]` exactly, drop `lower[0]`;
   4. result `reversed(upper) + lower`.
3. Otherwise `coords` = the points of all rows.
4. If `coords` is empty, return `(None, None, None, 0)`.

### 3.6 Precision

`get_precision(s)`: lower-case, replace `d` by `e`, split at the first `e` into mantissa and exponent; `decimals` = number of characters after `.` in the mantissa (0 if no `.`); result `decimals - int(exponent)` (exponent `""` counts as 0; a non-integer exponent returns `decimals`). Examples: `"0.0123"` -> 4, `"1.2346e-03"` -> 7, `"1.23e+01"` -> 1, `"5"` -> 0.

`file_precision(texts)` (a text counts as e-notation when its lower-cased form with `d` replaced by `e` contains `e`) over the `x_text` and `y_text` of the rows that remain after 3.5 (header and name rows excluded): `plain` = precisions of texts without `e`/`d` [Rust: result `max(0, min(used, min(scientific)))` with `used` the most decimals any number uses, `get_precision` less its trailing zeros (`"0.99956000"` -> 5, `"1.0000"` -> 0, `"1.2300e-01"` -> 3), so the file has the most decimals any value fills: a zero at a place another value fills is a digit, one at a place no value fills is the writer's padding; numbers in e-notation, written to significant digits, cap it at the fewest decimals any of them writes; an integer fills no place and does not lower it. Only the rows the corrections keep count (a removed mistyped point sets no decimals)]; `scientific` = of those with; `candidates = [max(plain)] (if any) + [min(scientific)] (if any)`; result `max(0, min(candidates))`, or 0 without candidates.

### 3.7 Outliers and normalization

1. **Outliers** `filter_coordinate_outliers(coords, threshold_factor=5.0)`: fewer than 4 points -> unchanged. Sort the points lexicographically (by x then y); `median_point` = element `len // 2`. `d_i` = Euclidean distance of each point to it. With `sd = sorted(d)`: `q1 = sd[len//4]`, `q3 = sd[3·len//4]`, threshold `q3 + 5·(q3 - q1)`. Keep points (in original order) with `d_i <= threshold`. If fewer than `0.8·len` remain, return the original list.
2. **Normalize** (`_normalize`, returns coords and a length factor `scale`):
   1. fewer than 3 points: unchanged, `scale = 1`;
   2. if more than half the points have `|x| > 2` or `|y| > 2`: divide all coordinates by 100, `scale = 0.01`;
   3. `te = ((x_first + x_last)/2, (y_first + y_last)/2)`, `le_x = min x`, `chord = te_x - le_x`;
   4. `chord < 1e-6`: return as is (with the current `scale`);
   5. `|le_x| <= 5e-3` and `|te_x - 1| <= 5e-3` and `|te_y| <= 5e-3`: return as is (already unit chord, values kept exactly);
   6. else each point becomes `((x - le_x)/chord, (y - te_y)/chord)` and `scale = scale / chord`.

   The data are never rotated.

   [Rust, differs on purpose: step 1 runs on every read, but step 2 and a step Python does not have, **Align**, run only when asked (`io::LoadFrame { normalize, align }`, both false by default): by the load window's two boxes (19.11.1) and `read_airfoil(path, normalize=False, align=False)` of the Python module. Without them the coordinates are where the file has them, in its units, and the decimals are the file's (3.6; 0 means whole numbers, as of a drawing in millimetres). Both steps take the leading edge `le` to be the place farthest from the trailing-edge midpoint `te` (the midpoint of the first and the last point kept), as 4.1 and every measure of the application do (`Chord`, `farthest_place` of 4.5), not the smallest x, and the chord `c = |te - le|`. The map (`io::Placement`), the same for every point:
   1. With Normalize (never for Align alone): the 0-100 rule of step 2.2 above, `scale = 0.01`.
   2. `le` and `te` of those points. Where there is no chord, the points stay where they are (after the division): fewer than 3 points, a leading edge that is no finite point, or no point farther from `te` than the ends are (by more than `1e-12` of their distance: an arc, an S, whose ends are its farthest points).
   3. Align: every point turned about `le` by `-atan2(te_y - le_y, te_x - le_x)`, so `te` is level with `le` and to its right. The units and the decimals stay.
   4. Normalize: each point `p` becomes `(p - le)/c` and `scale = scale / c`. Normalize alone keeps the tilt: the chord is 1 long from (0, 0), turned as the file has it. With Align as well the chord runs from (0, 0) to (1, 0).

   A checked box is applied exactly, always: `le` lands on (0, 0) and `te` on (1, 0) to the rounding of f64 (1e-12 in the tests), whatever the outline. There is no "already at unit chord" shortcut (step 2.5) and no exception for an outline in its designer's frame (smallest x at 0, `te` on the x axis): a cambered NACA section's farthest point lies up to 0.014 chords above its designer's (0, 0) (4424), and both boxes move it there and turn its farthest-point chord level (0.8 degree on a 4424). Unchecked boxes keep the file exactly as written.

   The map is computed from the points kept (after the corrections of the file's mistakes the user accepted, `io::clean_outline`, and step 1) and maps every point read, the removed ones too, so the load window's preview shows each where it would go; it is computed again whenever a correction or a box changes. Python normalized every file by its smallest x, measured the chord along x and moved y by `te_y`, so its leading edge stayed off (0, 0) where it was not level with the trailing edge, a tilted outline normalized got a chord of `1/cos θ`, and a file listed from the nose round to the nose got as its chord the small x distance from its ends to its nose (7e-4 in one, which was scaled up 1400 times); files whose smallest-x point is the farthest point and level with the trailing edge, and which Python did not keep as written (step 2.5), get Python's values (`tests/python_parity.rs`: of 599 fuzzed files 81 are placed otherwise, each one Python's points moved and scaled by the farthest-point rule, and one, whose ends are its farthest points, has no chord and stays as read).]
3. **Precision after scaling** `scaled_precision(d, scale)`: if `scale` is not finite or `<= 0`, return `d`; `v = d - log10(scale)`; `r = round(v)`; result `max(0, int(r if |v - r| < 0.05 else floor(v)))`.
4. Return `(filename_name, content_name, coords, scaled_precision(file_precision, scale))`. [Rust: `ParsedAirfoil::with_corrections(accept, frame)` returns the points and decimals in `frame`, the scale 1 without Normalize; `parse_airfoil_text` fills `coords` and `precision` with every correction, in the file's frame.]

### 3.8 Name lines

- `_name_line(name)` (writing): `name = str(name).strip()`; if it matches `^\\*#` (zero or more backslashes then `#`), prepend one backslash.
- `_name_of_line(line)` (reading): if it matches `^\\+#`, remove the first character.

### 3.9 Library reader

`bspline_varpro.airfoil.read_dat(path)` is a simpler reader the application never calls (section 22 item 5). It returns `(name, points)` with `points` an `(m, 2)` array; it does not strip comments, filter outliers or normalize.

1. Decode the file as UTF-8 with `errors="replace"`; split into lines (Python `splitlines`). `name` = the file name without its last suffix.
2. For each line `i` (0-based, counting every line, empty ones too): `parts = line.replace(",", " ").split()`; if `float(parts[0])` and `float(parts[1])` both succeed, it is a row (and if `i == 0`, `first_is_row = True`); otherwise, if `i == 0`, `name = line.strip()`.
3. No rows: `ValueError("No coordinates found in {path}.")`.
4. `(n_upper, n_lower)` = row 0; `integer_first` = both equal their rounded value; with `x` = the x of rows `1..`, `starts_at_le` = `x` is non-empty and `x[0] - min(x) < max(x) - x[0]`.
5. Lednicer, when there are more than 4 rows, `min(n_upper, n_lower) >= 2`, `integer_first` and `starts_at_le`: drop row 0; if `n_upper + n_lower` differs from the number of rows left, `n_upper = (index of the first minimum of diff(x)) + 1`; `upper` = the first `int(n_upper)` rows, `lower` = the rest; if `lower[0]` is close to `upper[0]` (NumPy `allclose` defaults, rtol 1e-5, atol 1e-8; the application's reader in 3.5 compares exactly), drop `lower[0]`; result `reversed(upper) + lower`.
6. Otherwise, when `first_is_row`, `integer_first` and there are more than 4 rows: with `lo`, `hi` the per-axis minimum and maximum of rows `1..` and `margin` = the larger of the two ranges `hi - lo`, if row 0 is below `lo - margin` or above `hi + margin` in either axis, `name` = line 0 stripped and row 0 is dropped (a numeric title).

---

## 4. Airfoil data and section split (`spline_fitter.geometry`)

### 4.1 Leading edge

`find_leading_edge_index(points)`: empty input raises `ValueError("Cannot find leading edge in empty coordinate list")`. `te` = midpoint of first and last points. Return the index of the largest squared distance to `te`; the first index wins ties (strict `>`; initial best `-1`).

[Rust, differs on purpose: a tie is never broken by index. `geometry::leading_edge(points)` returns a place (`corners::Place`): `Point(i)`, or `Inserted(after, point)`, a point between `points[after]` and `points[after + 1]` that is none of the points. Its order along the points is `2i` for `Point(i)` and `2·after + 1` for `Inserted`. The place is `corners::farthest_place(points, te)` (4.5): one point farther from `te` than every other is the leading edge, as in Python. Points exactly as far (equal `f64` distances; the two points either side of the axis of a symmetric outline without a point on it) are a tie: where they are all one point, the first of them (the same point); else the leading edge is on the smoothest curve through the points (4.5) between the first and the last tied point, at its point farthest from `te`, inserted (or that point, where the curve's top is one of the points). Where the curve has several tops as far as each other between them, it is where the curve crosses the ray from `te` through the middle of the first and the last top (the farthest such crossing); where there is none (the two ends tied, or a ray crossed only behind `te`), the middle of the first and the last tied point in their order (4.5). On a symmetric outline the inserted point is on the axis, the same bit for bit listed either way and mirrored. Python's first-listed point cut NACA 0012 (81 points a side) without its nose point one point above the axis listed one way and one below it the other: the fit was not symmetric (control points 2.3e-2 from the mirror image of the mirrored outline's fit; now 2.3e-13, and the points listed the other way round give the same curve to as much). The cut is symmetric exactly; a fit is as symmetric as its solver converges, which for these B-splines is to rounding but for a Bezier curve only to the solver's tolerance: with 12 control points a section, 2.3e-6 off the mirror image in the control points with fixed junctions and 2.4e-7 with fitted ones (through a nose point, 1.1e-8 and 2.2e-7). The inserted point is 8.5e-6 behind the true nose, and the junction pinned there costs accuracy: RMS 6.05e-7 and largest deviation 4.86e-6 at the default settings with 25 control points a section, where the first-listed cut had 6.94e-8 and 4.60e-7. Projects imported from formats 1 and 2 keep the first-listed cut their runs were fitted on (15.9).]

`side_of(points, i)` `[Rust]` (`geometry::side_of`): the side point `i` is on, by the rule that cuts the outline into its sides (4.2, `S = 2`): with `nose = find_leading_edge_index`, clamped to `[1, n-2]` when `n >= 3` as that cut clamps it, `Upper` before `nose`, `Nose` at it, `Lower` after it. [Rust: `nose` is `geometry::leading_edge` (a point clamped as before) and the comparison is of orders (`side_of_place` for any place): before an inserted leading edge the upper side, after it the lower; no point is the nose, the inserted point is. A shown run is described on the cut it was fitted on (`AirfoilData::side_of`): the nose is that cut's junction at the leading edge (of an even layout, the junction `S/2 - 1` of the layout), else `leading_edge` as now; so a run imported from formats 1 and 2 on an outline whose nose points tie, cut at the first listed of them (15.9), has its junction and that point "at the nose" in the report, as before; the log's Worst point names the side beside the same nose, of the run's stored cut (`side_on_cut`). Upper and lower follow the outline's orientation (`geometry::orientation`, the sign of its enclosed area): of points listed counterclockwise (Selig order) the points before the nose are on the upper side, of points listed clockwise (from the trailing edge along the lower side) on the lower, so every place is named the same whichever end the points are listed from; the source named them as of Selig order, and called a clockwise file's lower side its upper.]

Library `leading_edge_index(points)` uses `argmax` of the distance (same tie rule). Library `split_at_leading_edge(points)` raises `ValueError("Leading edge found at an end; expected Selig order (TE -> LE -> TE).")` when the index is 0 or last, else returns `(points[:i+1], points[i:])`.

### 4.2 `split_into_sections(coords, S)`

Returns `(sections, junction_indices)` (tuples of point tuples; indices into `coords`).

1. `S < 1`: `ValueError("num_sections must be >= 1, got {S}")`. `len(coords) < S + 1`: `ValueError("Need at least {S+1} points for {S} sections, got {len}")`.
2. `S = 1`: `((all,), ())`.
3. `S = 2`: `le = min(max(find_leading_edge_index(coords), 1), len - 2)`; sections `coords[:le+1]`, `coords[le:]`; junctions `(le,)`.
4. `S` odd `>= 3`: `u = compute_arc_length_parameters(coords)`; `J = junctions(u, S)`; sections are `coords[J_{k-1} : J_k + 1]` with `J_0 = 0` and the last section `coords[J_last:]`; junction indices `J`.
5. `S` even `>= 4`: `le = find_leading_edge_index(coords)` (no clamp); `upper = coords[:le+1]`, `lower = coords[le:]`, `h = S/2`. If `len(upper) < h+1` or `len(lower) < h+1`: `ValueError("Need at least {h+1} points on each side of the leading edge for {S} sections, got {len(upper)} and {len(lower)}")`. Upper sections: `junctions(arc params of upper, h)` splits `upper` as in 4 (indices are into `coords`); then the junction `le`; lower sections likewise, their junction indices offset by `le`.

`junctions(u, S)`:
1. For `i = 1..S-1`: the index whose `u` is nearest to `i/S` (first on ties).
2. Forward, for the junction list `J_1 .. J_{S-1}` from step 1 (this list's own numbering, unrelated to the `J_0 = 0` start index used in step 4 of `split_into_sections`): `J_1 = max(J_1, 1)`, then `J_k = max(J_k, J_{k-1} + 1)` for `k = 2..S-1`.
3. Backward: `J_{S-1} = min(J_{S-1}, len(u) - 2)`, then `J_k = min(J_k, J_{k+1} - 1)` for `k = S-2 .. 1`.

`split_at_leading_edge(coords)` (application) = `split_into_sections(coords, 2)` returned as `(upper, lower, le_index)`.

[Rust: the junctions are places (4.1), and no tie is broken by index. With `S = 2` the junction is `leading_edge(coords)` (a point clamped to `[1, n-2]`). With `S` even the sides end on the leading edge, an inserted one too: `upper` is `coords[:after+1]` and the inserted point, `lower` the inserted point and `coords[after+1:]`, and a junction of either side's own may not be the inserted point's neighbour gap (step 2 starts the lower side at order 2, step 3 ends the upper at order `2·after`); the lower side's places are offset by `after`. In `junctions(u, S)` step 1 the offsets from `i/S` are measured so that the points listed the other way round have them bit for bit, negated (`geometry::length_offsets`): with the step lengths `|ΔD|` (all 1 where they sum to no positive length), the whole length `L` is the sum of the first `⌊G/2⌋` steps summed from the first point and the last `⌊G/2⌋` summed from the last point, plus the middle step of an odd count `G` of steps; the offset of point `k` is `F_k - (i/S)·L` for `2i < S`, `((S-i)/S)·L - B_k` for `2i > S` and `(F_k - B_k)/2` for `2i = S`, with `F_k` the length summed from the first point to it and `B_k` from the last point back to it; the nearest is the first of the smallest `|offset|` (the parameters `u` of chord length, summed from the first point and divided by their sum, were not exact under reversal: two points exactly as near `i/S` could be a tie listed one way and not the other). Two indices exactly as near, one before it (a negative offset) and one after it (neighbours, at different points), are a tie: the place is `Inserted(b, smoothest_between(coords, b))`, the point of the smoothest curve through the points (4.5) halfway in parameter between `coords[b]` and `coords[b+1]`. Steps 2 and 3 compare orders: a place below the order `low` becomes `Point(ceil(low/2))`, one above `high` becomes `Point(floor(high/2))`, with `low` 1 (2 on the lower side of an inserted leading edge) or one more than the order before, and `high` `2·len - 3` (one less on the upper side of an inserted leading edge) or one less than the order after. `split_at(coords, places)` cuts the sections: at `Point(j)` one section ends on `coords[j]` and the next starts on it; at `Inserted(after, _)` one ends on `coords[after]` and the next starts on `coords[after+1]`, so they share no point. A fit joins them at the inserted point as at a shared one (`AirfoilData::joined_sections`, `geometry::joined`): it ends the one and starts the next, so with fixed junctions it is pinned there; like the points a short section gets (4.5, 11.2) it is not the airfoil's, so a fit's error and its report leave it out (11.2, 12), though a fit with fitted junctions minimises its distance as a point's (11.2).]

[Rust: `cut_into_sections(coords, split)`, `split = Split(sections, corners, least)`, returns `(sections, junctions, seams)`. Its sections and junctions are those of `split_into_sections(coords, split.sections)`: the section count alone places the junctions. Each junction `k` (from 0) has a `Seam(corner, layout = k)`: with `split.corners`, `corner` is whether the junction is on a point that is a clear corner of the data (an inserted junction never is) (4.5: in `corners(coords)` and not `sparse`), else false. A junction that sits on a corner is joined with G0 (5.4, 11.2): for two sections, a sharp nose. A corner without a junction on it (a ridge, a flap's hinge, a point beside the nose point, a sharp nose under one section or an odd count) changes nothing and is fitted like the rest of its side; the library finds and cuts at the corners of any curve, the application only joins its own junctions by them. `split.least` is 0 and not used. Earlier versions cut the outline at every clear corner themselves: a layout junction gave way to a corner within two points or with fewer than `least` points between them, and a corner beside the layout's junctions was one section more, a seam with `layout` none. A run keeps the cut it was fitted on (15.4), so a run imported from such a project can have those (a cut with a `layout`).]

### 4.3 `AirfoilData`

Immutable record: `coordinates` (tuple of points), `sections` (tuple of tuples), `junction_indices`, `num_sections`, `filename = ""`, `name = ""`, `precision = 6`. `num_points = len(coordinates)`. `create_airfoil_data(coords, num_sections=2, filename="", name="", precision=6)` splits by 4.2.

[Rust: `junctions` (places, 4.2) in place of `junction_indices`; `junction_point(k)` is the point junction `k` is on. Also `seams` (one per junction, 4.2) and `split`, how it was cut. It is built from a `Split` (a section count alone is `Split(count, false, 0)`); `num_sections` is the number of sections made, `split.sections` the count asked for. `at_corner()` says of every section whether a junction at one of its ends is a corner.]

### 4.4 Other geometry helpers

- `compute_bounding_box(points)`: empty raises `ValueError("Cannot compute bounding box of empty point set")`; else `BoundingBox(min x, max x, min y, max y)`.
- `BoundingBox`: `center`, `width = x_max - x_min`, `height`, `diagonal = hypot(width, height)`, `scaled(f)` (half sizes times `f` about the centre), `x_bounds()`, `y_bounds()`.
- `interpolate_along_polyline(points, t_params, query_t)`: empty points -> `(0.0, 0.0)` per query; one point -> that point per query; else per query: `<= t[0]` -> first point; `>= t[-1]` -> last point; else `idx = searchsorted(t, q) - 1` clamped to `[0, N-2]`, linear interpolation with weight `(q - t0)/(t1 - t0)` (0 if `t1 <= t0`).

### 4.5 Corners `[Rust]`

No Python counterpart; library module `bspline_varpro.corners`, for any ordered points.

`corners(points, decimals=None)` returns `Corner(index, turn, sparse)` for every point `i` in `2 .. n-3` (none for `n < 7`) that passes the turn test. `turn(i)` is the angle in degrees between `points[i] - points[i-1]` and `points[i+1] - points[i]`. `doubt(i)` is what rounding alone can make of it: with `floor = precision_floor(points, decimals)` (12.6; 0 for unrounded data; `decimals` are those the coordinates were rounded to, which points turned or scaled after they were rounded no longer show: the application passes the airfoil's, 3.6 and 3.7, and without them they are read from the points), `atan2(2·floor, |segment|)` in degrees for each of the two segments at `i`, added. The test: `at = turn(i) - doubt(i)`, `beside = max(turn(i-1) + doubt(i-1), turn(i+1) + doubt(i+1))`, and `at >= 20` and `at >= 6·beside`. `sparse`: `spacing = max` of the two segment lengths at `i`; `sparse = spacing > 0.01·extent and not sharp`, `extent` the size of the points (`outline_size`): the length of their chord (from the place farthest from the midpoint of the first and last point to that midpoint, 3.7, which does not change when the points are turned), or, for points without a chord (an arc, an S, whose ends are their farthest points), the larger of their x range and y range, `sharp` when the line through `points[i-2], points[i-1]` and the line through `points[i+1], points[i+2]` meet within `0.5·spacing` of `points[i]` (parallel lines never do). `clear_corners(points, decimals)` = the indices of the corners that are not sparse; `split_at_corners(points, decimals)` = the points cut at them into sections sharing the corner points.

`smoothest_through(points, count)`: `points` as they are when `len(points) < 2` or `count <= len(points)`; else at least `count` points, the given ones among them in order, the others on the natural cubic spline through them over their chord lengths (second derivative zero at both ends; a straight line through two points, and piecewise straight when two consecutive points coincide). Points are added in rounds until there are `count` or more: each round adds one to every gap whose current spacing (its length over one more than the points already added to it) equals the largest, and the points of a gap are spaced evenly in its parameter. A tie is a tie: gaps of the same spacing get a point each, so the result can exceed `count`, and points listed the other way round get the same points (given to the first gap on ties, five evenly spaced points brought to seven got `[1, 1, 0, 0]` added points forward and `[0, 0, 1, 1]` reversed). The added points are not the airfoil's, so a fit's errors leave them out (11.2), however many they are.

`Place` (4.1): `Point(i)` or `Inserted(after, point)`, with `order()` (`2i`, `2·after + 1`), `point(points)` and `reversed(n)` (the place of the points listed the other way round: `Point(n-1-i)`, `Inserted(n-2-after, point)`).

The smoothest curve through ordered points, for a place between them: the natural cubic spline of `smoothest_through` over the chord lengths `h_g`, its second derivatives `M` the mean of those solved from the first point on and of those solved from the last point on (the system solved either way rounds differently), so that the curve is the same bit for bit whichever end the points are listed from and the mirror image of itself for mirrored points. A gap `g` at parameter `b` (0 at `points[g]`, 1 at `points[g+1]`), with `a = 1 - b`: `(P_g·a + P_{g+1}·b) + (M_g·(a³ - a) + M_{g+1}·(b³ - b))·h_g²/6`, taken only at binary fractions `b = k/2^m` (`m <= 52`), for which `1 - b` is exact.

`farthest_place(points, from)`: `None` without points. With `d_i = |points[i] - from|²`, the tied points are those whose `d_i` equals the largest bit for bit (none is a number: `Point(0)`). One, or several that are one point: `Point` of the first. Else, between the first tied point `f` and the last `l`, the smoothest curve is sampled at `k/32` of every gap (a point two gaps share once); every sample at least as far from `from` as its neighbours is refined toward the neighbour the distance grows to (the slope `(C - from)·C'`, at a point between two gaps with the mean of their tangents), bisecting the slope's sign to a zero or to a width of `2^-52`, the farther of the last two parameters (as far: their mean point). Of the refined tops, those whose distance is the largest bit for bit, without repeats: one is the place (`Point(g)` or `Point(g+1)` where it is that point, else `Inserted(g, point)`); several meet where the curve between the first and the last of them crosses the ray from `from` through their middle point (sampled as before, the side of the ray bisected to a zero or `2^-52`, the nearer to the ray of the last two, as near: their mean), the farthest crossing in front of `from`, unless several are as far at different points. Where that leaves no place (no refined top, no ray because the middle is `from` as of an outline whose two ends are its farthest points, no crossing in front of `from`, crossings as far at different points), the place is the middle of `f` and `l` in their order (`middle_place`): `Point((f+l)/2)` for `f + l` even, else `Inserted(g, C(g, 1/2))` with `g = (f+l-1)/2`, the smoothest curve's point halfway along that gap (`Point(g)` where `points[g] == points[g+1]`), which the points listed the other way round give as well. The place is the same, with the same point bit for bit, whichever end the points are listed from, and is mirrored with them: NACA 0012 of 81 points a side without its nose point gives `Inserted(79, (8.48373915311848e-6, 0))` both ways.

`smoothest_between(points, after)`: the smoothest curve's point at `b = 1/2` of gap `after`, for a junction placed by arc length whose two nearest points are as near (4.2).

---

## 5. Configuration and result models (`spline_fitter.optimization.models`)

### 5.1 `ContinuityMode`

Members `G0, G1, G2, G3` (Python `Enum` with `auto()` values 1..4; persisted by name). `order` = the digit. `minimum_degree`: G0 -> 1, G1 -> 1, G2 -> 2, G3 -> 3.

### 5.2 Minimum control points

`minimum_control_points(orders, p) = max(p + 1, max over consecutive pairs (a, b) of [0, *orders, 0] of (a + b + 2))`. With one section (`orders` empty) this is `max(p+1, 2)`.

Library version per section: `ends = [start, *junction orders, end]` where a junction's order is `max(order, 1 if it has a tangent else 0)` and an end counts 1 if it has a tangent else 0; section `s` needs `max(p + 1, ends[s] + ends[s+1] + 2)`. The application sets no tangents, so both agree.

### 5.3 `OptimizerType`

| Member | Value | `display_name` |
|---|---|---|
| `DIRECT_LSQ` | `"direct-lsq"` | `Direct LSQ` |
| `GN_VARPRO` | `"gn-varpro"` | `VarPro LM` |

The members have no `is_algebraic` or `is_iterative_algebraic` property `[D6]` (nothing read them).

Tooltips (shown on the optimizer segments, lines separated by `\n`):

- Direct LSQ `[D10]`: `Direct LSQ: a single solve, no iteration.` / `One constrained least-squares solve on uniform knots, with the` / `data parameters taken from the point spacing (Parameterization).` / `Parametric continuity; junctions fixed or free (Advanced).` / `Fastest, but less accurate than VarPro LM.`
- VarPro LM: `Levenberg-Marquardt Variable Projection (bspline-varpro).` / `Tolerance mode: fewest control points within a maximum` / `orthogonal deviation, non-uniform knots.` / `Geometric (G) or parametric (C) continuity per junction.` / `Recommended for CAD-quality results.`

### 5.4 `SplineConfig` (immutable)

| Field | Default |
|---|---|
| `degree` | 5 |
| `num_control_points` | 25 [Rust: 10] |
| `num_sections` | 2 |
| `continuity` | `G3` `[D7]` |
| `geometric_continuity` | `True` `[D7]` |
| `junction_continuity` | `()` |

The model defaults, the window's start values (19.4) and the batch reference settings (16) are one set of values `[D7]`, and the models are where it is written down: the window reads its start values from a default-constructed `SplineConfig()` and `OptimizationConfig()` (19.4) and the batch module uses the same two objects (16). Neither repeats a value, so changing a model default changes all three.

Construction (in this order):

1. `num_sections < 1`: `ValueError("num_sections must be >= 1, got {S}")`.
2. `junction_continuity` becomes a tuple of `s.strip().upper()`.
3. If `S > 1`, `junction_continuity` empty and `degree < continuity.minimum_degree`: `ValueError("{continuity name} continuity requires degree >= {continuity.minimum_degree}, got {degree}")` (for example `G2 continuity requires degree >= 2, got 1`).
4. If `junction_continuity` non-empty: length must be `S - 1`, else `ValueError("{S} sections have {S-1} junction(s), but {k} continuity entries were given")`; each entry must be 2 characters, first in `CG`, second in `0123`, else `ValueError("Invalid junction continuity {spec!r}; use e.g. G2 or C1")`; `int(spec[1]) > degree`: `ValueError("{spec} continuity requires degree >= {digit}")`.

`junction_specs()`: the entries if given; else `[("G" if geometric_continuity else "C") + str(order)] * (S - 1)`.
`minimum_control_points` property: 5.2 over the digits of `junction_specs()`.

[Rust: a field `bezier`, default `False`: every section is one Bezier curve, a single span whose control points are one more than its degree. Validation with it: `num_control_points != degree + 1` -> `ValueError("A Bezier curve of degree {degree} has {degree + 1} control points, got {num_control_points}")`. A fixed-count fit with it is the fit of that degree and count; a tolerance search with it is the Bezier search of 11.3.]

[Rust: one more field, `split_at_corners`, default `True`: a junction that sits on a corner of the data is joined with G0, whatever is set for it (4.2, 11.2). `split()` = `Split(num_sections, split_at_corners, 0)`. `junction_specs()` and `minimum_control_points` describe the junctions as set, as above. `seam_specs(seams)` gives one spec per junction of a cut outline: `G0` (`C0` when `geometric_continuity` is false) for a corner, else `junction_specs()[seam.layout]`.

`as_fitted(seams)` gives the settings with the continuity a curve fitted on an outline cut for them has (a run stores its settings as set, 15.4; `as_fitted` serves to compare fits, 19.16.4, and the sweep comparison, 19.13). Without a corner among the seams: the settings. Else with `specs = seam_specs(seams)`: when all specs are equal, `continuity` is their order, `geometric_continuity` whether they are `G`, and `junction_continuity` is empty (two sections at a sharp nose: `G0`; one section cut there too). Otherwise `junction_continuity` is `junction_specs()` with, for every seam that has a `layout` index, the seam's spec at that index (four sections at a sharp nose: `G3, G0, G3`), and `continuity` stays; when that list is `junction_specs()` (only a corner beside the layout's junctions, in an airfoil of a project of an earlier version, 4.2), the settings as they are. `as_fitted` of the result with the same seams is the result, and its `seam_specs` are those of the settings.]

### 5.5 `OptimizationConfig` (immutable)

| Field | Default | Meaning |
|---|---|---|
| `optimizer` | `GN_VARPRO` | method |
| `optimize_le_position` | `False` | junction positions free (all junctions) |
| `smoothing_weight` | `1e-3` [Rust: `5e-12`] | bending-energy weight, VarPro fixed-count fits [Rust: the weight of the curve's bending against the mean squared distance of the points, 8.4, VarPro fits] |
| `custom_parameters` | `None` | fixed data parameters (Direct LSQ) / initial parameters (VarPro); never set by the GUI |
| `parameterization` | `"centripetal"` | Direct LSQ data parameters: `"centripetal"` or `"arc_length"` |
| `tolerance` | `None` | maximum deviation; `None` = fixed count |
| `knot_placement` | `"uniform"` `[D7]` | `"uniform"` or `"free"` |
| `grow_control_points` | `False` `[D7]` | start from the fewest control points [Rust: no such field. Fits do not grow: a fixed-count fit is the fit of its count, and a tolerance search starts at `num_control_points` (11.3). The window's `Grow points` box, the table's column, the batch name's part and the project's key went with it (15.9 for older projects).] |
| `min_knot_gap` | `0.05` `[D22]` | smallest spacing of free knots, as a fraction of a section's parameter range; must satisfy `0 <= min_knot_gap <= 0.5`, else `ValueError` naming `min_knot_gap` |

The retired fields `smoothing_factor`, `early_stop_patience` and `relative_tolerance` do not exist `[D6]`: no optimizer read them, yet they changed batch file names (16). Passing one raises `TypeError` like any unknown argument.

Validation: tolerance not `None` and not `> 0`: `ValueError("tolerance must be positive, got {t}")`; bad placement: `ValueError("knot_placement must be 'uniform' or 'free', got {v!r}")`; bad parameterization: `ValueError("parameterization must be 'centripetal' or 'arc_length', got {v!r}")`.

### 5.6 `FitResult` (application)

Fields: `section_control_points` (list of lists of `(x, y)`; tuples converted to lists), `degree`, `final_error`, `num_iterations`, `num_evaluations`, `elapsed_seconds`, `converged = True`, `early_stopped = False`, `cancelled = False`, `section_knots = None` (stored as lists of floats), `report = None`, `rms_error = None`.

- `knots(i)`: `section_knots[i]` as array, else `open_uniform_knots(degree, len(section i))`.
- `curves()`: `BSplineCurve2D(degree, ctrl_i, knots(i))` per section.
- `comparison_error`: `report["rms_deviation"]` if the report exists and has a non-`None` value; else `rms_error` if not `None`; else `final_error`.
- `num_control_points = Σ len(section) - (S - 1)`.

### 5.7 Other records

- `IterationRecord(iteration_number, error_value, elapsed_seconds=0.0)` (no `EvaluationRecord` alias `[D6]`).
- `ProjectMetadata(format_version="1.0.0", created="", modified="", app_version="", platform="")`.
- `OptimizationRun(run_id, timestamp, spline_config, optimization_config, result, loss_history, section_control_points, number=0)`.
- `ProjectFile(metadata, airfoil, optimization_runs=[])`.

[Rust: the project's records are those of format 3 (15): `ProjectFile` (`created`, `saved`, `app`, `platform`, the version it was read from, `next_run`, `next_search`, and flat lists of airfoils, runs and searches, the runs and searches by number), `ProjectAirfoil` (a session key and its `Outline`), `Run` (number, airfoil, search, date, the settings as set, the cut, the `FitResult`, the loss history) and `Search` (number, airfoil, date, settings, cut, its outcome and the fit it ended on). There are no `ProjectMetadata`, `run_id` or uuids. The application's `FitResult` always has its knots (`open_uniform_knots` where the fit gave none), an `rms_error` that is a number, and the fitting library's `message`.]

---

## 6. Application curve class and fairness metrics (`spline_fitter.spline`)

### 6.1 `BSplineCurve2D(degree, control_points, knot_vector=None)`

- Control points stored as float tuples. Without knots: `open_uniform_knots(p, n)`. With knots `[D8]`: `len(t) == n + p + 1`, else `ValueError("Knot vector length must be control points + degree + 1.")` (the text 14.2 uses); then `validate_knots(t, p)` (2.1), whose `ValueError` passes through.
- `parameter_range = (t[p], t[-p-1])`.
- `evaluate(u)` -> `(x, y)`; `evaluate_array(u)` -> `(xs, ys)`; evaluation does not extrapolate (outside the domain gives NaN).
- `sample(m=100)`: `evaluate_array(linspace(0, 1, m))`.
- `derivative(r=1)`: `r < 1`: `ValueError("Derivative order must be >= 1")`; `r > p`: `ValueError("Cannot compute order-{r} derivative of degree-{p} spline")`; else a curve of degree `p - r` from the derivative splines.
- `evaluate_derivatives(u, max_order=2, min_order=0)`: dict with keys `x,y` (order 0), `dx,dy`, `d2x,d2y`, `d3x,d3y` for orders `min_order..min(max_order, 3)`; orders above `p` are zero arrays.
- `compute_arc_length(curve, m=1000)`: trapezoid rule on `|C'(u)|` at `linspace(0, 1, m)` with step `1/(m-1)`.

### 6.2 Removed: `compute_polygon_metrics`

Removed in revision 3 `[D6]`. The four control-polygon metrics were computed by nothing and shown nowhere.

### 6.3 Removed: `compute_curve_energy`

Removed in revision 3 `[D6]`, for the same reason. The fairness measures the application shows are those of 12.2.

---

## 7. Junction and end constraints (`bspline_varpro.constraints`)

### 7.1 End derivative coefficients

For a clamped curve, `C^(r)(1)` depends only on `P[-r-1:]` and `C^(r)(0)` only on `P[:r+1]`. `end_derivative_coefficients(t, p, r)` returns `(coef_end, coef_start)`, each of length `r+1`, such that `C^(r)(1) = coef_end · P[-r-1:]` and `C^(r)(0) = coef_start · P[:r+1]`. `r = 0` returns `([1], [1])`; `r > p` raises `ValueError` (the derivative order exceeds the spline order). Otherwise evaluate the `r`-th derivative of the spline whose coefficients are the identity matrix at `t[-1]` (take the last `r+1` entries) and at `t[0]` (first `r+1`).

### 7.2 Junction specs

`Junction(order=1, geometric=True, fixed=True, tangent=None)`; `label = ("G" if geometric else "C") + str(order)`. `End(fixed=True, tangent=None)`.

`parse_junction(spec, fixed=True)`: a `Junction` passes through; an integer (not bool) `k` -> `Junction(k, geometric=False, fixed)`; a 2-character string with first letter in `CGcg` and a digit -> geometric iff the letter is `G`/`g`; anything else: `ValueError("Invalid continuity {spec!r}; use e.g. 'G2', 'C1', 2 or a Junction.")`. Order outside `0..3`: `ValueError("Continuity order must be between 0 and 3.")`.

`parse_junctions(continuity, J, fixed)`: a list or tuple must have `J` entries (`ValueError("Expected {J} continuity entries, got {k}.")`); a single spec is repeated `J` times.

### 7.3 Shape parameters (geometric junctions)

A geometric junction of order `k >= 1` links the derivatives of ending section `a` at `u = 1` and starting section `b` at `u = 0` through a reparameterization with `φ' = α > 0`, `φ'' = β`, `φ''' = γ`:

- G1: `C_a' = α C_b'`
- G2: `C_a'' = α² C_b'' + β C_b'`
- G3: `C_a''' = α³ C_b''' + 3αβ C_b'' + γ C_b'`

[Rust: the same junctions, written so that neither section is the reference. `θ` holds `(a, b, c)` in place of `(a, β, γ)`, and with `p = α^-½`, `q = α^½` the rows are G1 `p C_a' - q C_b' = 0`, G2 `p² C_a'' - q² C_b'' - (b/2)(C_a' + C_b') = 0`, G3 `p³ C_a''' - q³ C_b''' - (3b/2)(p C_a'' + q C_b'') - (c/2)(C_a' + C_b') = 0`: both sections reparameterized towards each other by the same amounts. This is the junction above with `β = b α(1+α)/2` and `γ = 3bαβ/2 + c(1+α)α^(3/2)/2`; `b = c = 0` at the start. Listing the points from the other end swaps the sections and maps `(ln α, b, c)` to `(-ln α, b, -c)`, a change of signs, where `(α, β, γ)` map to `(1/α, β/α³, ...)`. A step of the solver therefore commutes with reversing the points (with the per-section parameters of 8.2, which take nothing at a junction from one section's side), so the fit of a symmetric outline is symmetric (`α = 1`, `c = 0`) to rounding without any rule asking for it: NACA 0010, G3, 25 control points, the default smoothing: control points mirror within 3.4e-12 (1e-7 with one section the reference, at the smoothing of that time). Below a smoothing of about 1e-15, where the RMS error (1.6e-7 to 2.2e-7) is below the rounding of the points to 1e-6 and the points no longer decide the curve, rounding turns the fit to one side over hundreds of steps (5.4e-7 at 1e-15, 2.2e-2 at 1e-16, 2.9e-2 without smoothing; 8e-10 at 1e-14). Where the symmetric fit is unstable, rounding also turns it to one side: a symmetric wedge in four sections of 12 control points, G1, ends 7.7e-8 off its mirror image (5.3e-7 with fitted junctions; G2 and G3 within 1e-8), its lopsidedness growing from about 1e-12 after ten evaluations about twofold each evaluation. The fits are the same curves (21 item 11 within its tolerance), not in fewer evaluations: the reference fit took 39 to Python's 33 (31 with this junction while the junction point's parameter was an unknown, before the per-section parameters of 8.2), and takes 32 with the penalty of 8.4.]

`ratio_j = L_a / L_b`, where `L_s` is the polyline length of the data of section `s` (or 1 if zero) [Rust: `ratio_j = T_a / T_b` with `T_s = Σ |ΔD|^e` the interval of section `s`'s points in their parameterization (`e` 0.5, centripetal, for VarPro; Direct LSQ's own exponent, 0.5 or 1), `ChainConstraints::measures`: the speed ratio the points imply at the junction. A section whose points all coincide is an error (`Section {s} has no length: its points all coincide.`): it takes no interval, and the 1 it was given here is in the data's unit, so a fit of it changed with the scale (NACA 2412 with a section of its nose point twice between the sides, 15, 6 and 15 control points, fitted at scale 1 and 1000: control points 1.6e-2 apart at G2, as in the source, 7.2e-3 at C2 once the interval also weighed the bending and the parametric junction). A length ratio asks a centripetally parameterized join for another one: Direct LSQ of NACA 2412 cut at points 70 and 80 (15, 8 and 15 control points), centripetal, RMS 6.42e-5, 2.17e-4, 3.35e-4 at C1, C2, C3 with the length ratio, 4.90e-5, 5.43e-5, 7.70e-5 with the centripetal one; with arc-length parameters the length ratio is the better (C2 1.93e-4 against 4.44e-4)]. `ALPHA_RANGE = 10`.

- `alpha_range(ratio)`: `low = min(ln ratio, 0) - ln 10`, `high = max(ln ratio, 0) + ln 10`; centre `c = (low+high)/2`, half width `h = (high-low)/2`.
- `alpha(a) = exp(c + h tanh(a/h))`; `dα/da = α (1 - tanh²(a/h))`.
- Inverse `alpha_parameter(α) = h · atanh(clip((ln α - c)/h, -0.999, 0.999))`.
- `β`, `γ` are raw unbounded parameters. Tangent magnitudes (unused by the application) are `τ = softplus(raw)`, `dτ = sigmoid(raw)`.

Parameter vector `θ` layout, in order: for each junction `j` in order that is geometric with order `>= 1`: `α`-parameter, then `β` if order `>= 2`, then `γ` if order 3; then one raw magnitude per tangent condition (start tangent: node 0 side "start"; each junction with a tangent: node `j+1` side "start", plus node `j` side "end" when the junction order is 0; end tangent: last node side "end").

- `initial_params()`: each `α`-parameter = `alpha_parameter(ratio_j)` (alpha starts at the length ratio); `β = γ = 0`; tangent raw = `inverse_softplus(L_node)`, where a tangent condition's "node" is the index of the section it acts on and `L_node` is that section's polyline length as defined above (1 if zero).
- `shape_values(θ)`: `(α, β, γ)` per junction; `(1, 0, 0)` for parametric or order-0 junctions [Rust: `(ρ, 0, 0)` for parametric junctions of order `>= 1`, `ρ` their `ratio_j`, 7.4].
- `alpha_deviations(θ)`: per `α` slot, `ln(α/ratio)` and its row derivative `dα/da / α` in the slot's column.

### 7.4 Constraint matrix `ChainConstraints.build(θ)`

Columns: all control points of all sections stacked (section offsets `o_s = Σ_{r<s} n_r`, total `T`). Each row has a coefficient vector of length `T` and a value of length `dim`. Rows, in this order:

1. if `start.fixed`: `P_{o_0} = first data point of section 0`;
2. if `end.fixed`: `P_{T-1} = last data point of the last section`;
3. for each junction `j` (`a = j`, `b = j+1`):
   1. `P_end(a) - P_start(b) = 0`;
   2. if `fixed`: `P_end(a) = last data point of section a`; [Rust: only where the sections share that point (8.1). Sections that share no point have no data point on the junction, and pinning it to the last point of `a` made `a` the reference (listed the other way round, the first point of `b` was used: NACA 2412 cut as points `[..80]` and `[80..]`, G2, pinned at (4.1e-5, 3.49e-3) one way and (0, 0) the other, control points 1.0e-2 apart). Such a junction is fitted, whatever `fixed` says; an error instead would make the default `fix_junctions=True` fail for every such chain.]
   3. if order `>= 1`, with `s_r` = the row placing `coef_start` of order `r` on section `b` and `e_r` = the row placing `coef_end` of order `r` on section `a` (for parametric junctions `α = 1, β = γ = 0`) [Rust: for parametric junctions `α = ρ = T_a / T_b` (the intervals of 7.3's `ratio_j`), fixed, and `b = c = 0`, in the rows of 7.3's note: `ρ^-r/2 e_r - ρ^r/2 s_r = 0`, that is `C_a^(r)(1) / T_a^r = C_b^(r)(0) / T_b^r`. This is the parametric continuity of one curve over the points' parameter, cut where the sections meet (each section runs over `[0, 1]`); `α = 1` equated the derivatives per unit of `u`, asking the section of the shorter interval to cross the junction as fast as the other, so where the cut fell shaped the curve. Reversing the points turns `ρ` into `1/ρ` and the rows into themselves (to 1e-10), and sections of equal intervals keep `α = 1`. Measured on NACA 2412 (81 points a side rounded to six decimals) cut at points 70 and 80 into sections of 15, 8 and 15 control points (lengths 18.6 and 0.052 times the next), VarPro at the default smoothing: RMS 7.48e-6, 8.08e-6, 6.63e-6 for C1, C2, C3 with `α = 1`, 4.85e-6, 5.26e-6, 5.70e-6 with the length ratio, 3.39e-6, 3.48e-6, 3.64e-6 with the centripetal one, the speed ratio at each junction equal to `ρ`; Direct LSQ, which uses the same rows, item 21.11]:
      - order 1 row: `e_1 - α s_1 = 0`;
      - order 2 row (if order `>= 2`): `e_2 - α² s_2 - β s_1 = 0`;
      - order 3 row (if order 3): `e_3 - α³ s_3 - 3αβ s_2 - γ s_1 = 0`;
4. for each tangent condition: the order-1 coefficients at that node and side `= τ · unit direction`.

Derivatives with respect to `θ` (`dC_i`, `dd_i`; zero elsewhere): G1 row: `∂/∂a = -α' s_1`; G2 row: `∂/∂a = -2αα' s_2`, `∂/∂β = -s_1`; G3 row: `∂/∂a = -(3α² s_3 + 3β s_2) α'`, `∂/∂β = -3α s_2`, `∂/∂γ = -s_1`; tangent value: `∂/∂raw = sigmoid(raw) · unit`. (`α' = dα/da`.)

Construction checks: `len(junctions) == S - 1` (`ValueError("Need one junction per pair of consecutive sections.")`); junction order `> p`: `ValueError("Junction {j}: continuity order exceeds the degree.")`; section `s` with fewer control points than 5.2 (library rule): `ValueError("Section {s} needs at least {need} control points for its end conditions.")`; tangent directions must be nonzero finite vectors of length `dim` (`ValueError("Tangent direction must be a nonzero vector of length {dim}.")`).

`build_constraints(sections, knots, p, continuity="G1", fix_junctions=True)` builds `(C, d)` with `initial_params()`; a single knot vector is shared by all sections.

### 7.5 Direct LSQ coefficients

Direct LSQ (section 10) calls `end_derivative_coefficients` (7.1) `[D8]`. The hand-derived closed forms for orders 1-3 that the application carried (`compute_derivative_constraint_coeffs`) gave the same numbers for every `(p, n, r)` with `r <= p` (verified for `p = 1..8`, `n = p+1..p+11`) and are removed.

---

## 8. VarPro core (`bspline_varpro`: `reparam`, `chain`, `problem`, `fitting`)

### 8.1 Chain data and chain parameters

Sections are arrays `(n_s, dim)`.

- `shared_junctions(sections)`: for each `s >= 1`, true when `max|last point of s-1 - first point of s| <= 1e-12 · max(E, 1e-300)`, where `E` is the largest per-axis range (ptp) of all section points stacked.
- `chain_data(sections)`: section 0, then each later section without its first point when shared. Result `D` with `N` rows.
- A chain parameter `u` lies in `[0, S]`. `locate(u, S)`: clip `u` to `[0, S]`; `section = min(floor(u), S-1)`; local parameter `u - section`. A point at an integer `u = s < S` is on section `s` at local 0; `u = S` is on section `S-1` at local 1.
- `groups(u, S)`: per section, the row indices and local parameters of the points located on it. [Rust: a point at an integer `0 < s < S` is also on section `s - 1` at local 1: a shared junction point is a point of both sections (the knot gap floors of 8.11 and the knot insertions and removals of the tolerance search, 9, use it in both).]
- `chain_parameters(t_sections, sections)`: for each section `s` with local parameters `t` (0..1): if it shares its first point with the previous section, drop `t[0]`; else if `s > 0` and `len(t) > 1`, set `t[0] = t[1]/2`; add `s`; concatenate. [Rust: where sections do not share their junction point, both end points start half a step off the junction, each on its own section: also `t[-1] = (t[-2] + 1)/2` for the ending section, both computed from the given `t` (a two-point section moved at both ends gets `[1/4, 3/4]`). The source left the ending section's last point at the integer, where `locate` evaluated it on the next section, and listed the other way round the other section's point was the one there.]
- `initial_chain_parameters(None, sections) = chain_parameters([centripetal_parameters(sec) for each sec], sections)`; with a value, `validate_chain_parameters`.
- `validate_chain_parameters(params, sections, data=None)` (`data` is `chain_data(sections)`, computed when not passed; passing it changes nothing but the work): if `params` is non-empty and `params[0]` is a scalar, `params` must be 1-D, of length `N`, finite, nondecreasing, with `isclose(u[0], 0)` and `isclose(u[-1], S)` (NumPy `isclose` defaults), else `ValueError("Chain parameters need one value per point, increasing from 0 to the section count.")`. [Rust: also every point of section `s` between `s` and `s + 1` and a shared junction point `isclose` to its integer, else `"Chain parameters need one value per point, increasing from 0 to the section count, the points of the k-th section from k - 1 to k."`; both forms are returned as the fit holds them (8.2): end and junction points exactly on their integers, gaps no narrower than the floor of `t_to_eta`.] Otherwise it is one array per section (`S` of them), each 1-D, of the section's length, finite, nondecreasing, `isclose` to 0 and 1 at its ends, else `ValueError("Parameters must match each section and increase from 0 to 1.")`; converted with `chain_parameters`.
- `evaluate_chain(curves, u, nu=0)`: each point evaluated (or its `nu`-th derivative) on its located section.
- `chain_deviations(D, curves, samples_per_span=32) = distance_to_curves` (section 12.1).

### 8.2 Softplus reparameterization

- `softplus(x) = x` where `x > 20`, else `log1p(exp(clip(x, -700, 20)))`.
- `sigmoid(x) = 1/(1+e^{-|x|})` for `x >= 0`, `e^{-|x|}/(1+e^{-|x|})` otherwise.
- `inverse_softplus(y)`: `y' = max(y, 1e-15)`; result `y'` where `y' > 20`, else `log(expm1(clip(y', 1e-15, 20)))`.
- `t_to_eta(u)`: gaps `g = diff(u)`; `floor = max(1e-3 · mean(g), 1e-15)` (or `1e-15` with no gaps); `η = inverse_softplus(max(g, floor))`, length `N - 1`.
- `eta_to_t(η, S)`: replace NaN by 0, clip to `[-700, 700]`; `c = cumsum(softplus(η))`; `u_0 = 0`, `u_k = (S · c_{k-1}) / c_last` for `k = 1..N-1`, evaluated in that order (multiply first, then divide; with `S` an integer this still ends exactly at `S`). The ends are exactly 0 and `S` and `u` is strictly increasing.
- `eta_jacobian(η, u, S)`: `(N, N-1)` matrix `∂u_k/∂η_j = slope_j · ([j < k] - u_k/S)` with `slope_j = S·sigmoid(η_j)/Σ softplus(η)` where `|η_j| <= 700` (after NaN -> 0, clipped values in the sums), else 0.
- [Rust: the unknowns are per section (`reparam::Blocks`). The anchors, the chain's two ends and every shared junction point, are no unknowns: their parameters are `0`, `S` and their integers. Each section's other points take `t_to_eta`/`eta_to_t` with span 1 over the section's points from its first to its last (anchors included, or the section's own end points where it shares none), shifted by `s`; a section without inner points has no unknowns. So `η` has `Σ_s (inner_s + 1)` entries (one per gap of each section that has inner points), and `∂u/∂η` is block-diagonal with zero rows at the anchors. In the source one normalization over all `N - 1` gaps spread the parameters over the whole chain: the junction point's parameter was an unknown, points crossed into the neighbouring section, and its column (8.4) was the derivative of the section starting there, so the fit depended on the direction of the points (NACA 2412, two sections of 25, G1 to G3, pinned or fitted: control points 5.6e-9 to 1.9e-6 apart when listed from the other end; now 1e-12 to 3e-11, rounding, and after 2, 5 or 10 evaluations within 3.2e-9).]

### 8.3 KKT solver

`KKTSolver(A, C, reg)`: `K = [[A + reg·I, Cᵀ], [C, 0]]`, LU-factored with partial pivoting. Let `piv = |diag(U)|`. If any pivot is non-finite or `min(piv) <= size · eps · max(piv)` (`size` = order of `K`, `eps` = double machine epsilon; `min` and `max` of an empty set are 1), every later solve uses `pinv(K, rcond=1e-12)` instead (minimum-norm solution). `solve_full(rhs, d=None)` solves `K [x; μ] = [rhs; d]` (`d = None` means zeros) for any number of right-hand-side columns and returns `(x, μ)`; `solve` returns `x`. [Rust: every row of `C` is divided by its norm first (a zero row by 1), and its row of `d` with it, before the test, the LU and the fallback; `x` is unchanged and the multipliers of the scaled rows are divided by the norms before they are returned. An order-`r` row has entries of the order of `(n - p)^r`, the rest of `K` of order 1, so the unscaled matrix's condition number grew with the rows and not with the problem (NACA 2412, two sections, G3: `5.5e7` at 25 control points a section and `3.0e9` at 60, `1.3e2` and `1.8e2` with the rows scaled). The fallback solves on the null space of the scaled `C`: `x = C⁺d + Z y`, `Z` an orthonormal basis of the null space and `C⁺` the pseudo-inverse (singular values at or below `1e-12 · σ_max` are zero), with `y = M⁺ · Zᵀ(rhs - (A + reg·I)C⁺d)`, `M = Zᵀ(A + reg·I)Z`, and `μ = (C⁺)ᵀ(rhs - (A + reg·I)x)`: of all solutions the `x` of the smallest norm. Where the constraints are consistent `pinv(K)` gives the same `x` (with `A + reg·I` positive semidefinite the null space of `K` is that of `A + reg·I` and `C` together for `x` times that of `Cᵀ` for `μ`, so the norm of `μ` does not pull on `x`); it differs where they conflict, trading their residual against the data's. Its cutoff, like the regularity test, was relative to the unscaled rows. `C⁺`, `Z` and `M⁺` come from complete orthogonal decompositions (Householder QR with column pivoting, pivots at or below `1e-12` of the first are zero, then a QR of the remaining rows' transpose), and `M⁺` is applied through the factors: an SVD (nalgebra's) returned a wrong factorization without an error on these matrices, which have many exactly zero singular values (NACA 2412, degree 1, 21 points a side, two sections of 30 control points: `|USVᵀ - M| = 1.7e-2`, a projected gradient of `8e-4`, control points `1.6e-3` apart when the points were moved or reversed; now `3e-16`, `1e-10` and `2e-15`).]

### 8.4 `VarProProblem`

Signature: `VarProProblem(sections, knots, p, continuity="G1", fix_junctions=True, smoothing=1e-3, regularization=1e-12, start=End(), end=End())`.

Setup:

1. `D = chain_data(sections)`. Knots: one vector shared by all sections, or one per section (count mismatch: `ValueError("Need one knot vector per section.")`); each passes `validate_knots`.
2. `n_s = len(t_s) - p - 1`, offsets `o_s`, total `T`.
3. Penalty `Q = reg·I_T`; if `smoothing > 0`: `S_b = block_diag(bending_energy_matrix(t_s, p) for each s)` [Rust: `S_b = block_diag((T/T_s)³ · bending_energy_matrix(t_s, p))` with `T_s` the interval of section `s`'s points in the centripetal parameterization (7.3's `ratio_j`) and `T` their sum. `PᵀS_bP = ∫₀¹ |C''(τ)|² dτ` is the bending of the chain as one curve over a parameter `τ` that gives each section the share `T_s / T`: the same at any knots and control-point count, scaled with the data like the squared distances it is weighed against, so `smoothing` has no unit, and the same for the same curve cut at a point whose parameter is its share of the measure, as every point's is at the start of a fit. The intervals are the data's, so `S_b` does not change during a fit, free knots included. The penalty is parametric: it measures how the curve is run as well as its shape, and is `L³ ∫κ² ds` only at a steady speed. The fit moves the points' parameters, and the speed with them, so it can lower the penalty by running the curve more evenly: NACA 2412, two sections of 25, G2, the default smoothing lowers it 45 times from the fit without smoothing (RMS 1.64e-7 to 8.79e-7) while `L³ ∫κ² ds` stays the same to five digits; the default G3 fit read as three sections, cut also at point 70 (fitted at `u = 0.836`, where the measure puts 0.918), has 2.3 times its penalty (7.3 times with the sections weighed by their lengths). In the source the weight acted per knot span and per section length cubed (2.3): a cut at points 60, 80 and 90 of an airfoil weighed its sections up to 6300 times apart], `Q += smoothing·S_b` [Rust: `Q += m·smoothing·S_b` with `m` the number of rows of `D`. The data term is a sum over the points and the penalty one term, so the source's weight fell as points were added; times `m`, `smoothing` weighs the bending against the mean squared distance, and more points of the same outline leave the fit as it was: NACA 2412 (exact), two sections of 15 control points, G3, 81 and 161 points a side (the midpoints of the parameter interleaved): curves 2.6e-6 apart with the source's weight, 4.1e-8 now. The reported errors stay per point (RMS and maximum of the distances), with nothing of the penalty in them]. `R = matrix_root(Q)`: the transposed lower Cholesky factor (so `RᵀR = Q`); if Cholesky fails, `R = diag(sqrt(max(λ, 0))) Vᵀ` from the symmetric eigen-decomposition `Q = V diag(λ) Vᵀ`. [Rust: `R` is the energy's own quadrature, and `Q` is built from it. For every section `s`, every span `[a, b]` of 2.3 step 2 in order and every node `u_q = (a+b)/2 + (b-a)/2·ξ_q` (weight `w_q (b-a)/2`) a row `sqrt(m·smoothing·(T/T_s)³·w_q (b-a)/2) · B''(u_q)` (the second derivatives of section `s`'s basis functions at its control points, zero elsewhere); then, if `reg > 0`, the rows `sqrt(reg)·I_T`. `Q = RᵀR`, and the KKT matrix's `m·smoothing·S_b` is the Gram matrix of the same bending rows. The objective of a fit on fixed knots depends on `RᵀR` only, so only the rounding changes there; but with free knots (8.11) the knot columns hold `(∂R/∂t)(P - 1cᵀ)`, which depends on the root. The Cholesky factor is triangular in the order of the control points, so the factor of the reversed problem is not the reversed factor and the two listings ran different models (8.11 gives the numbers). The rows have no preferred end, the rows of the reversed problem being the rows reversed to rounding, and they are smooth in the knots, where an eigen-root's derivative is singular wherever `Q` is.]
4. Centroid `c = mean of the rows of D`.
5. Junctions from `parse_junctions(continuity, S-1, fix_junctions)`; `ChainConstraints(...)`; `θ0 = initial_params()`.
6. `spread = mean_i |D_i - c|²`. `alpha_pull = sqrt(smoothing · 3e-5 · spread)` [Rust: `sqrt(m · smoothing · ALPHA_PULL · spread)`, weighed by the point count like the penalty (step 3), with `ALPHA_PULL = 30`: at the default 0.8 times the source's pull on 161 points] if `smoothing > 0` else 0. Number of pull rows = number of `α` slots when `alpha_pull > 0`, else 0.
7. Speed rows: `chord_i = |D_{i+1} - D_i|` (`i = 0..N-2`); `moving_i = chord_i > 1e-12 · max(max chord, 1e-300)`. Reference parameters `r = initial_chain_parameters(None, sections)`. Gap section `sec_i = min(floor((r_i + r_{i+1})/2), S-1)`. Speed pairs: indices `i` (`0 <= i <= N-3`) with `moving_i`, `moving_{i+1}` and `sec_i == sec_{i+1}`. [Rust: a gap belongs to the section that holds both its points, `sec_i = s = min(floor(r_i), S-1)` when `r_{i+1} <= s + 1`, and to none otherwise (the step between sections that share no point); pairs need both gaps in one section.] `log_chord_i = ln chord_i` where moving, else 0. For parameters `u`: `g = max(diff(u), 1e-300)`, `ls = ln g - log_chord`, `change_i = ls_{i+1} - ls_i` for each pair. `reference = change(r)`. `speed_pull = 1e-3 · sqrt(spread)`; number of speed rows = number of pairs when `speed_pull > 0`, else 0.

`solve(u, θ)` (cached for the most recent `(u, θ)` by exact value):

1. `N(u)`: `(N, T)`; the rows of points on section `s` hold `basis_matrix(local, t_s, p)` in columns `o_s .. o_{s+1}-1`, other entries 0.
2. `A = NᵀN + smoothing·S_b` [Rust: `m·smoothing·S_b`, setup step 3] (the KKT solver adds `reg·I`).
3. `(C, d) = build(θ)`.
4. Solve `KKT [O; μ] = [Nᵀ(D - 1cᵀ) ; d - C·1cᵀ]` where `1cᵀ` is the `T × dim` matrix whose rows are all `c`; `P = O + 1cᵀ`. (Since each basis row sums to 1, this is the minimizer of `|NP - D|² + (P - 1cᵀ)ᵀQ(P - 1cᵀ)` subject to `CP = d`, and the minimum-norm fallback does not depend on where the data lie.)

`residual(u, θ)`, concatenated in this order:

1. `N P - D`, point-major (`N · dim` values);
2. `R (P - 1cᵀ)`, point-major (`T · dim`) [Rust: one row of `R` per quadrature node of every span, then `T` ridge rows, step 3];
3. pull rows `alpha_pull · ln(α_k / ratio_k)` (one per `α` slot);
4. speed rows: `excess = change(u) - reference`; row `= speed_pull · (excess - sign(excess)·1.0)` where `|excess| > 1.0`, else 0.

It also stores `last_control_points = P` and `last_rms_error = sqrt(Σ (NP - D)² / N)` (data residual only).

`jacobian(u, θ)` (exact, `len(residual) × N`):

1. `dN` like `N` with first-derivative basis functions; tangents `Tg = dN P`; misfit `M = D - N P`.
2. For each coordinate `k`: `dP_k = kkt.solve(B_k)` where column `j` of `B_k` is `dN_jᵀ M_{j,k} - N_jᵀ Tg_{j,k}` (`N_j`, `dN_j` row `j` as columns), with zero constraint values.
3. Data rows (row `i·dim + k`): `N dP_k`; penalty rows (row `N·dim + m·dim + k`): `R dP_k`; pull and speed rows zero. Then add `Tg_{i,k}` to column `i` of data row `i·dim + k`.
4. Speed rows of active pairs `i` (row index = first speed row + position of `i` among the pairs): column `i` `+= speed_pull/g_i`; column `i+1` `-= speed_pull/g_i + speed_pull/g_{i+1}`; column `i+2` `+= speed_pull/g_{i+1}`.

A point at an integer chain parameter takes the derivative of the section starting there (one-sided at a geometric junction). [Rust: unused: a point at an integer is an anchor (8.2), its parameter no unknown, and the products with `∂u/∂η` never read its column. Its data row stays: a fitted junction (`fixed` false) is pulled towards it like any point.]

`parameter_jacobian(u, θ)` (`len(residual) × len(θ)`; an empty-column matrix when `θ` is empty): with `μ` from the last solve, for each coordinate `k`, solve `KKT [dP; ·] = [-dC_iᵀ μ_k ; dd_{i,k} - dC_i P_k]` with one column per `θ_i`; data and penalty rows as above; pull rows = `alpha_pull ·` the `alpha_deviations` Jacobian; speed rows 0.

`split_control_points(P)`: per-section slices of the stacked rows.

### 8.5 Levenberg-Marquardt

`_lm_run(residual, jacobian, x0, max_nfev, tol, verbose)`:

1. `r = residual(x0)`, `nfev = 1`, `cost = ½ rᵀr`. `jacobian` is a function or `"2-point"` (forward differences: column `j` with step `h = sqrt(eps)·max(1, |x_j|)`, `len(x)` extra evaluations each time). `affordable(e) = (max_nfev is None) or (nfev + e <= max_nfev)`.
2. Finite differences and not `affordable(len(x))`: return status 0.
3. Linearize: `J`, `A = JᵀJ`, `g = Jᵀr`; `scale = max(diag A, 1e-300)`; `μ = 1e-3`, `ν = 2`; status 0.
4. While `affordable(1)`:
   1. `cost`, `A` or `g` not all finite: status -1, stop.
   2. `cos_j = |g_j| / (sqrt(max(A_jj, 0)) · sqrt(2·cost))` (0 where the column norm is 0). If `sqrt(2·cost) == 0` or `max cos <= tol` (the maximum of no values is 0): status 1, stop.
   3. Solve `(A + μ·diag(scale)) δ = -g` by Cholesky, as `δ = -cho_solve(cho_factor(A + μ·diag(scale)), g)` (upper factor). On failure or non-finite `δ`: `μ ← μν`, `ν ← 2ν`; if `μ > 1e20`, status 3, stop; else repeat step 4.
   4. If `‖sqrt(scale)⊙δ‖ <= tol·(tol + ‖sqrt(scale)⊙x‖)`: status 3, stop.
   5. `x' = x + δ`, `r' = residual(x')`, `nfev += 1`, `cost' = ½ r'ᵀr'`; `pred = -(g·δ + 0.5·(δ·(A δ)))`, evaluated in that order (the matrix-vector product `A δ` first); `ρ = (cost - cost')/pred` if `pred > 0`, else -1. With `verbose > 1` print `LM nfev={nfev} cost={cost':.6e} mu={μ:.2e} rho={ρ:.3f}`.
   6. If `ρ > 0` and `cost'` finite: `actual = (cost - cost')/cost` (0 if `cost <= 0`); accept (`x, r, cost ← x', r', cost'`); if `actual <= tol` and `pred / max(cost', 1e-300) <= tol`: status 2, stop. If finite differences and not `affordable(len(x))`: stop with status 0. Relinearize; `scale = max(scale, diag A)`; `μ ← μ·max(1/3, 1 - (2ρ - 1)³)`; `ν = 2`.
   7. Else: `μ ← μν`, `ν ← 2ν`; if `μ > 1e20`: status 3, stop.
5. Leaving the loop by budget keeps status 0.

Result: `x`, `cost`, `fun = r`, `nfev`, `status`, `success = status > 0`, message: -1 `"The residual or Jacobian is not finite."`, 0 `"The maximum number of function evaluations is exceeded."`, 1 ``"`gtol` termination condition is satisfied."``, 2 ``"`ftol` termination condition is satisfied."``, 3 ``"`xtol` termination condition is satisfied."`` (the backticks are part of the text).

`levenberg_marquardt(residual, jacobian, x0, *, max_nfev=None, tolerance=1e-8, verbose=0, max_restarts=8)`: `max_nfev < 1` -> `ValueError("max_nfev must be at least 1 or None.")`; `not tolerance > 0` -> `ValueError("tolerance must be positive.")`. Up to `1 + max_restarts` runs; each starts from the previous run's `x` with the remaining budget (`max_nfev - used`). After each run: `used += nfev`; `improved = run.cost < 0.99 · best` (`best` starts at +∞); `best = min(best, run.cost)`; continue only if the run ended with status 3, improved, and (`max_nfev` is `None` or `used < max_nfev`). Return the last run's result with `nfev = used`.

### 8.6 `solve_problem`

Signature: `solve_problem(problem, u0, θ0, *, max_nfev=None, tolerance=1e-8, exact_jacobian=True, verbose=0, callback=None)`.

1. Unknowns `x = [η, θ]`, `η = t_to_eta(u0)` (`N - 1` entries); `unpack(x) = (eta_to_t(x[:N-1], S), x[N-1:])`. [Rust: `η` per section (8.2).]
2. Residual function: `r = problem.residual(unpack(x))`, `nfev += 1`; keep `best_x` = the `x` with the smallest `rᵀr` so far; then `report(callback, split_control_points(last_control_points), last_rms_error, problem.knots)` (8.8); true -> stop.
3. Jacobian: `reduced_jacobian(problem, η, θ) = [J_t · eta_jacobian(η, u, S) | parameter_jacobian(u, θ)]` when `exact_jacobian`, else `"2-point"`.
4. `levenberg_marquardt(residual, jacobian, x0, max_nfev, tolerance, verbose)`. On a stop: `x = best_x`, `success = False`, message `STOPPED = "Stopped by callback."`. A `ValueError` or `LinAlgError` raised inside becomes `ValueError("VarPro fit failed: {message}")`.
5. Return `result_from_problem(problem, u, θ, nfev, success, message)`.

`result_from_problem(problem, u, θ, nfev, success, message)`: set `problem.theta = θ`; evaluate `residual(u, θ)`; return a library `FitResult` (8.7) with per-section copies of `P`, `parameters = u`, knot copies, `degree`, `rms_error = last_rms_error`, `max_residual = max_i |N_i P - D_i|`, `nfev`, `success`, `message`, `continuity` (junction labels), `shape_parameters = shape_values(θ)`, `theta = θ`.

### 8.7 Library `FitResult` and `ChainOptions`

`FitResult` fields: `control_points` (list of `(n_s, dim)` arrays), `parameters`, `knots` (list), `degree`, `rms_error`, `max_residual`, `nfev`, `success`, `message`, `continuity = []`, `shape_parameters = []`, `theta = []`, `max_deviation = None`, `history = []`, `options = None`. `num_control_points` = list of counts; `curves()` = one SciPy-style `BSpline(t_s, c_s, p)` per section; `deviations(sections) = chain_deviations(chain_data(sections), curves())`.

`ChainOptions(continuity="G1", fix_junctions=True, fix_ends=True, start_tangent=None, end_tangent=None, smoothing=1e-3, regularization=1e-12)` [Rust: `smoothing` 5e-12, the weight of the curve's bending against the mean squared distance, 8.4] (immutable); `problem(sections, knots, p)` builds a `VarProProblem` (a tuple continuity is passed as a list; `start = End(fix_ends, start_tangent)`, `end = End(fix_ends, end_tangent)`).

### 8.8 Progress callbacks

`report(callback, control_points, rms, knots)`: `None` -> false. If the callback's signature has a parameter named `knots` or a `**kwargs` parameter, call `callback(control_points, rms, knots=knots)`, else `callback(control_points, rms)`; a callable whose signature cannot be inspected counts as not taking `knots`. Returns the truth value of the result; true requests a stop. [Rust: an `Observer`'s `step` gets a `Progress`: the control points, `rms`, the knots and `parameters`, the chain parameter of every data point (as a result's), so that a caller can measure the curve against points of its own choosing.]

### 8.9 Geometric junctions in the loop `[D19]`

A fit with geometric junctions is one optimization, like any other: `solve_problem(problem, u0, θ0)` (8.6) with `θ0 = problem.theta`, the `initial_params()` of 7.3 (each `α` at the ratio of the section lengths, `β = γ = 0`), unless the caller gives `initial_theta`. Every point the optimizer visits satisfies the junctions exactly, because the control points come from the constrained inner solve (8.2); the shape values `θ` are ordinary unknowns and need no stage of their own.

The source ran `solve_with_continuation` here: the same chain with every junction made parametric, solved to convergence, then the geometric problem started from that result with `α = 1`, both under one evaluation budget. There is no such function `[D19]`.

Measured on the reference build (degree 5, uniform knots, two sections, NACA 2412, 0012, 4415, 6409, 0006 and 9520 at 10 to 40 control points, each with G1, G2 and G3; 60 fits, one run against the source's two): with smoothing 1e-3 all 30 fits ended at the same RMS deviation to four digits, 29 of them in fewer evaluations (the reference fit of section 21 in 34, was 40). With smoothing 0 all 30 converged; 18 ended at the same RMS deviation, 8 lower and 4 higher (by 3 to 27 percent, at 1e-7 and below, the rounding of the data), and the largest fits took a sixth of the evaluations (3525, was 22752).

### 8.10 `fit`

Signature: `fit(points, num_control_points=None, degree=3, *, knots=None, continuity="G1", fix_junctions=True, fix_ends=True, start_tangent=None, end_tangent=None, smoothing=1e-3, regularization=1e-12, initial_parameters=None, initial_theta=None, max_nfev=None, tolerance=1e-8, exact_jacobian=True, verbose=0, callback=None, knot_placement="uniform", grow=False)` [Rust: `smoothing` 5e-12, 8.4].

1. `sections = as_sections(points)`: a 2-D array is one section; a sequence whose first item is 1-D is one section; otherwise each item is a section. Each must be 2-D with `>= 2` rows, all finite, else `ValueError("Each section needs at least two finite points shaped (n, dim).")`; all of one `dim`, else `ValueError("All sections must have the same dimension.")`.
2. Knots. `knots is None`: `num_control_points` required (`ValueError("Give num_control_points or knots.")`); scalar -> that count for every section; sequence -> one per section (`ValueError("Need one control-point count per section.")`); any count `< p + 1` -> `ValueError("Control-point count must be at least degree + 1.")`; knots `open_uniform_knots(p, n_s)`. Otherwise `knots` is one shared 1-D vector or one per section.
3. Validation (`ValueError`): smoothing finite and `>= 0` (`"Smoothing weight must be finite and nonnegative."`); regularization finite and `>= 0` (`"Regularization must be finite and nonnegative."`); `max_nfev` `None` or `>= 1` (`"max_nfev must be at least 1 or None."`); tolerance finite and `> 0` (`"tolerance must be finite and positive."`); placement (`"knot_placement must be 'uniform' or 'free'."`); `grow` with explicit knots (`"Growing the control-point count needs num_control_points, not knots."`).
4. `u0 = initial_chain_parameters(initial_parameters, sections)`; `options = ChainOptions(continuity, fix_junctions, fix_ends, start_tangent, end_tangent, smoothing, regularization)`.
5. Dispatch: `grow` -> `grow_to_counts(sections, counts, p, options, u0, initial_theta, max_nfev, callback, knot_placement)` (9.4); else one loop `[D18]`, with `θ0 = initial_theta` if given (it must have `num_params` entries, else `ValueError("initial_theta must have {k} entries.")`) and the problem's `theta` otherwise: [Rust: `fit` has no `grow`; it is always the one loop.]
   - `knot_placement == "free"`: `solve_free_knots(sections, knots, p, options, u0, θ0, max_nfev=, tolerance=, exact_jacobian=, verbose=, callback=)` (8.11). The interior knots are unknowns of this one optimization from its first step. Geometric junctions are solved in the same run (8.9);
   - `"uniform"`: `solve_problem(problem, u0, θ0, ...)` with the same keyword arguments (8.6, 8.9) `[D19]`.
6. `result.options = options`.
7. Return the result. There is no stage after the loop `[D18]`: the source ran `polish_knots` here (a second optimization of at most 60 evaluations, started from the finished uniform-knot fit, and kept only when its error was not larger). There is no `max_points_per_section` argument and no subsampling `[D21]`: every fit uses every point.

---

### 8.11 Free knots in the loop (`tolerance.solve_free_knots`) `[D18]`

Signature: `solve_free_knots(sections, knots, degree, options, params, theta0, *, max_nfev=None, tolerance=1e-8, exact_jacobian=True, verbose=0, callback=None, min_knot_gap=0.05)`, exported from the package. It is `solve_problem` (8.6) with the interior knot positions added to the unknowns: the knot setting decides only whether they are in the vector `x`, nothing else about the loop.

1. Gap parameters from the starting `knots` and `params`:
   - per section, `r_s` = number of interior knots if they are strictly increasing, else 0 (that section keeps its knots, so a repeated knot stays repeated);
   - floor of each section with `r_s > 0`: `ts = unique([0, local parameters of the points `params` locates on it, 1])`; `floor_s = elementwise min(max(min(diff(ts)), min_knot_gap), 0.999 · diff([0, interior, 1]))` (`r_s + 1` values); then `floor_s *= min(1, 0.5 / Σ floor_s)`;
   - `ξ_s = inverse_softplus(max(diff([0, interior, 1]) - floor_s, 1e-12))`. Knots of `ξ`: `free = softplus(ξ_s)`, gaps `floor_s + (1 - Σ floor_s) · free / Σ free`, interior knots `cumsum(gaps)[:-1]`, `clamped_knots`. Only the room above the floors is shared out, so every gap is at least its floor. (The source normalized `softplus(ξ_s) + floor_s` by its sum, which let one growing gap shrink the others below their floors without limit, and a fit could creep along that direction for hours; the 60-evaluation cut-off of `polish_knots` hid it.)

   `Σ r_s == 0` (no movable knot): return `solve_problem(options.problem(sections, knots, degree), params, theta0, ...)` with the same keyword arguments.
2. Unknowns `x = [η, θ, ξ]`, start `[t_to_eta(params), theta0, ξ of the starting knots]`.
3. Residual: the problem for the current `ξ` (cache of one entry); `r = problem.residual(eta_to_t(η, S), θ)`; `nfev += 1`; remember the `x` of lowest `rᵀr`; `report(callback, control points, rms, problem.knots)` (8.8), true -> stop.
4. Jacobian: `base` = the residual at `x` (computed without counting or reporting); columns of `[η, θ]` from `reduced_jacobian`; each knot column `(residual of a freshly built problem with ξ_i + h, same u and θ, − base) / h`, `h = 1e-7·(1 + |ξ_i|)`. With `exact_jacobian` false the whole Jacobian is `"2-point"`. [Rust: the knot columns are exact, like the others (`VarProProblem::knot_jacobian`), and there is no `exact_jacobian`. A knot `t_k` moves the basis rows of the points near it (`dN`), the penalty rows of the spans near it (`dR`, through the basis, the nodes and the weights of 8.4 step 3) and, among a section's first and last three interior knots, the end-derivative coefficients of the junction and end rows (`dC`; `C` is linear in them, so `dC` is `C(θ)` assembled from their derivatives; `d` does not depend on the knots). All are differentiated exactly, by numbers carrying a derivative through the basis recursion. With `X = P - 1cᵀ`, misfit `M = D - N P` and `μ` of the last solve, `KKT [dP; ·] = [dNᵀM - Nᵀ dN P - dRᵀ R X - Rᵀ dR X - dCᵀμ ; -dC P]` (one column per knot, per coordinate), the KKT sensitivity of the `u` and `θ` columns; the data rows are `dN P + N dP`, the penalty rows `dR X + R dP`, the pull and speed rows 0. The knots depend on `ξ` through the gaps of step 1: with `s_j = softplus(ξ_j)`, `S = Σ s`, `F = Σ floor`, `∂t_i/∂ξ_l = (1 - F)·σ(ξ_l)·([l ≤ i]/S - Σ_{j≤i} s_j/S²)`. The forward differences took a step in the direction the points run, and their rounding (each a fresh solve; at `h = 1e-7` about 4e-6 of a column) was not the same for mirror-image knots: with them and the Cholesky root of 8.4 step 3 the free-knot fit of a symmetric outline was lopsided by rounding and a reversed outline gave another fit, and their noise ended fits early (NACA 0012, 81 points a side, 25 control points, G2, G3 and C2: after 63 to 80 evaluations, at a worse RMS than uniform knots).]
5. `levenberg_marquardt(residual, jacobian, x0, max_nfev=, tolerance=, verbose=)` (8.5). Stop -> the remembered best `x`, `success = False`, message `STOPPED`. `ValueError` or `LinAlgError` -> `ValueError("VarPro fit failed: {message}")`.
6. `result_from_problem` on the problem of the final knots, with `nfev` (step 3's count), `success`, `message`.

Measured on the reference build (degree 5, smoothing 1e-3, two sections, 18 fits: NACA 2412, 0012, 4415, 6409 at 8 to 25 control points, each with C2, G2 and G3): every fit ended on the optimizer's own test after 70 to 696 evaluations (1.5 to 22 s; the uniform fits took 13 to 62 evaluations and under half a second), with an RMS deviation between 2 and 50 times smaller than with uniform knots. A symmetric airfoil does not get mirror-symmetric knots or control points. [Rust: it does, to rounding, in most fits; where one stays lopsided, see below.]

[Rust: part of that gain was the smoothing turned down. The penalty of 2.3's step 3 fell as knots packed, so the free fits ended with 0.016 to 0.094 of the weight set and their first knots on the gap floor, and on uniform knots the weight at 8 control points was 100 times that at 25. Measured again with the penalty of the curve's bending against the mean squared distance (8.4) at the default 5e-12 (NACA 2412, 0012, 4415 and 6409, 81 points a side rounded to six decimals, at 8, 15 and 25 control points, each with C2, G2 and G3; 36 fits): every fit converged, in 48 to 879 evaluations (0.3 to 12 s; the uniform fits 15 to 129 evaluations, 0.1 s), with an RMS deviation 0.69 to 5.6 times smaller than that of uniform knots: 2.5 to 5.6 times on the cambered sections at 15 and 25 control points; at 8, 0.69 to 3.9 (most between 1.2 and 1.6); on NACA 0012 1.0 to 2.0 at 15 and a little larger at 25 (0.90 to 0.97: a worse local minimum, where the uniform fit is already within the rounding of the points). The same 36 fits with the penalty of 2.3's step 3 at 1e-3 gave 0.76 to 15.4.]

[Rust: with the penalty's rows its quadrature (8.4 step 3) and exact knot columns (step 4), the same 36 fits all converge, in 56 to 2566 evaluations (0.2 to 41 s; with the Cholesky root and forward differences 49 to 948), with an RMS deviation 0.70 to 6.46 times smaller than that of uniform knots (0.70 to 6.38 before; NACA 0012 at 25 control points, G2, 0.94: a worse local minimum). The fits follow the flat valleys of the knots to the optimizer's own test where the noise of the forward differences stopped them, so they take more evaluations, each a third to a fourth of the time. NACA 0012, 81 points a side, 10 and 14 control points a side, the largest distance of a control point from the mirror image of its partner, before and after: G3 4.3e-3 and 1.6e-2, now 4.6e-5 and 3.5e-4; G2 1.4e-1 and 2.2e-2, now 5.6e-10 and 1.2e-8; C2 1.1e-1 and 2.2e-1, now 9.3e-7 and 9.0e-9 (595 to 2146 evaluations, were 168 to 704). For mirror-exact data like these, the points listed the other way are the mirror image of the points, and their fit is the mirror image of the first, bitwise and in as many evaluations, lopsided or not; that held before as well (with the Cholesky root and forward differences: 0 apart, 248, 207 and 472 evaluations each way at G3 10, G2 14 and C2 10), so these asymmetries equal the forward/reversed gap by construction and say nothing about a preferred end. Only asymmetric data show that, NACA 2412 at the end of this paragraph. Where a fit stays lopsided, the optimizer's path and its stopping test decide it, not the problem, except at C2 below. At G3 here the fits stop on `ftol` in a flat valley above the symmetric fit (cost `|r|²` on the final knots, measured when rounding had these fits end 9.7e-5 and 4.9e-4 off): at 10 control points 4.1167112e-8, its mirror-symmetrized state (parameters, knots, `ln α = c = 0`) already 2e-17 lower, and a fit from that state ends symmetric (1e-10) at 4.1165751e-8 in 16 evaluations, where a restart from the lopsided fit reaches the same cost still 6.5e-5 lopsided; at 14, 4.1166131e-8, from the symmetrized state 4.1164319e-8 and symmetric (5e-8). At smoothing 5e-16, G3 at 10 (1.3e-1 lopsided, `c = 218`) is a worse local minimum, reached after rounding broke the symmetry along the path: 2.283e-11, where the fit from its symmetrized state stays symmetric at 1.943e-11. Only C2 at 5e-16, at 10 and 14 (5.8e-3 and 5.3e-2 lopsided), was measured with the lopsided fits below the symmetric ones, 1.84419e-11 against 1.84439e-11 and 1.82400e-11 against 1.83153e-11: there the outline has a mirror-image pair of better fits, and rounding picks one. There is no search from two starts. The model has no preferred end: NACA 2412, forward against reversed: G3 1.7e-10 and 3.8e-5, G2 6.6e-12 and 7.0e-5, C2 9.0e-12 and 2.7e-7 (the 14s in a flat valley, in different numbers of evaluations), were 5.8e-6 and 4.1e-3, 2.9e-7 and 8.4e-2, 3.5e-7 and 8.3e-2. At 7 and 8 control points (21 and 31 points a side, G1, G2, G3, C2) NACA 0012 is mirror-symmetric to 1e-12 to 3e-10 (was 2.3e-6 to 0.29), and NACA 2412 gives the same fit from either end to 3e-12 to 7.9e-9 in 15 of these 16 cases (G3, 7 control points, 31 points a side: 3.9e-5, in a flat valley). These are fits with the junction pinned to the nose point. With it fitted, 21 points a side, NACA 0012 is mirror-symmetric to 4e-12 to 4e-11 and NACA 2412 the same from either end to 1e-11 to 8e-11 at G1, G2 and C2, but G3 at 7 control points ends 1.2e-5 apart (400 and 416 evaluations; pinned 2.2e-11 after 121): a flat valley, along which the optimizer crawls (RMS 4.065e-5 after 50 evaluations, 4.031e-5 after 100, 4.005e-5 after 400) while rounding grows about 1.2-fold an evaluation (1.6e-11 apart after 20, 9.7e-9 after 50, 8.6e-6 after 100). The direction does not cause it: the same points moved by a quarter or scaled by 3 end 5.8e-6 and 1.4e-5 from the first fit. One section holding both surfaces of NACA 2412 (41 points, 14 control points) does the same, 2.1e-6 apart from either end after 1723 and 1673 evaluations, 9.3e-6 moved by a quarter, 1.4e-11 after three evaluations.]


## 9. VarPro procedures (`bspline_varpro.tolerance`)

### 9.1 Refit helper

`_refit(sections, knots, p, options, u, θ, max_nfev, callback=None, free=False, min_knot_gap=0.05)` is the one fit every procedure of this section repeats `[D20]`: build the problem; if `θ is None` or `len(θ) != num_params`: `θ = problem.theta` `[D19]`; then, with `free`, `solve_free_knots(sections, knots, p, options, u, θ, max_nfev=max_nfev, callback=callback, min_knot_gap=min_knot_gap)` (8.11: `knots` are where the knots start, and they are unknowns of the fit), else `solve_problem(problem, u, θ, max_nfev=max_nfev, callback=callback)` (8.6).

A procedure that refits with `free` continues from `result.knots`, where the fit left the knots, not from the knots it passed in.

### 9.2 Removed: subsampling `[D21]`

There is no `fit_subsampled`, `subsample_indices`, `project_between`, `project_to_chain` or `section_ranges`, and no `max_points_per_section` argument anywhere. The source fitted an evenly spaced subsample of each long section, projected the other points onto that curve and then ran a joint refinement on all points (9.7); the Knots setting was ignored on that path. Every fit now uses every point, in one optimization.

### 9.3 Knot insertion and removal helpers

`spans(t, u)`: `breaks = unique(t)`; span index of each `u` = `clip(searchsorted(breaks, u, "right") - 1, 0, len(breaks) - 2)`. [Rust: a span holds the points with `breaks_i <= u <= breaks_{i+1}`, so a point on a knot is in both spans it bounds; the source put it in the right-hand one only, which on a symmetric outline in one section gave its middle point to one half.]

`new_knots(t, u, dev, tol, min_span)` (points of one section, local parameters `u`): for each span `i` with `[a, b] = [breaks_i, breaks_{i+1}]`: skip unless some point in it has `dev > tol`; skip if it holds fewer than 2 points or `b - a < 2·min_span`; `v = clip(u of its point with the largest dev, a + (b-a)/4, b - (b-a)/4)`; if not (some point `< v` and some point `> v`), `v = median(u of the span)`; keep `(max dev, v)` when `v - a >= min_span` and `b - v >= min_span`. Return the `v`s ordered by `(max dev, v)` descending. [Rust: `new_knots(t, u, dev, tol, min_span, tie)` returns the knots of the spans tied for the worst `max dev` (within `tie`, below), in order, and nothing else: a tie is a tie. Within a span the points tied with its `max dev` form peaks, a run of neighbouring tied points being one peak at the mean of their `u` (tied points with a lower one between them are apart, and their mean would be at neither, the two ends of a symmetric outline in one section); each peak's `v` is clipped and checked against the median as above, `v`s closer than `min_span` are one at their mean, and those within `min_span` of `a` or `b` are dropped. The source took the largest `(max dev, v)`, so of two mirror-image spans the one of larger parameter, and the first of tied points (the index order of the points).]

`removal_order(t, p, u, dev, tol)`: for each distinct interior knot `k` (ascending): `i = searchsorted(breaks, k)` (left); score = (the largest `dev` of the points in spans `i-1` and `i`, or 0 when they hold no points) / `tol`. Return the knots ordered by `(score, k)` ascending. [Rust: `removal_groups(t, p, u, dev, tie)`: the same order by the largest `dev`, the knots in groups: a knot whose score is within `tie` of its group's first joins it, and a group is removed as one; the source ordered ties by `k`, the smaller first.]

[Rust: `tie = sqrt(ftol) = 1e-4` (8.5's tolerance, 1e-8) as a share of the larger: deviations `a >= b` are tied when `a - b <= tie·a`. A fit stops when a step would lower its cost by less than `ftol` of it, so its residuals, and its deviations, are settled to about `sqrt(ftol)` of their size, and deviations closer than that are equal as far as the fits can tell. Mirror-image fits of a symmetric outline, which rounding sets on paths that stop at slightly different places, differed by up to 2.4e-5 of their largest deviations (NACA 0012, 61 points a side rounded to 1e-6, cut at points 40 and 80, G3, uniform knots, 1.5e-6: 1.391780e-6 against 1.391813e-6); trials of different sections or places by 3.4e-4 and more. The tie was `1e-9 · largest per-axis range`, which at a tight tolerance is a large share of the deviations: NACA 2412, free knots, 1e-8, two spans 5% apart and four peaks 8% apart were tied and got knots in one round, and trials 7.2e-10 apart at 2.1e-6 (NACA 2412, three sections, G2, 3e-6) were taken together.]

### 9.4 Growing to counts (`grow_to_counts`) [Rust: removed]

Signature: `grow_to_counts(sections, counts, p, options, u, θ, max_nfev, callback=None, knot_placement="free", min_knot_gap=0.05)`. `min_span = 1e-4` with uniform placement; with free placement `max(1e-4, min(min_knot_gap, 0.5 / max(max(counts) - p, 1)))` `[D22]`: free knots are not inserted closer than they may move, unless the counts asked for need it (then half the uniform spacing of the largest count is the limit). Every `_refit` of the procedure gets `min_knot_gap`.

1. `need` per section (library rule of 5.2 with the options' junctions and ends). Start knots `open_uniform_knots(p, min(need_s, count_s))`.
2. Loop:
   1. `result = _refit(sections, knots, p, options, u, θ, max_nfev, callback, free = placement is free)`; stopped -> return it; `u, θ, knots ← result.parameters, result.theta, result.knots` `[D20]`.
   2. `missing_s = count_s - current count_s`; all `<= 0` -> leave the loop.
   3. `dev = chain_deviations(D, result.curves())`. For each section with `room = missing_s > 0`, over the points located on it: `new = new_knots(t_s, local, dev_s, 0.5·max(dev_s, initial 0), min_span)[:room]`; if empty, `new = new_knots(t_s, local, dev_s, -1.0, 1e-4)[:room]`. Uniform placement: `t_s = open_uniform_knots(p, current + max(len(new), 1))` (counts as inserted). Free placement: if `new` is non-empty, `t_s = clamped_knots(p, interior(t_s) ∪ new)` (inserted).
   4. Nothing inserted: leave the loop.
3. Return the result. Nothing follows the loop `[D20]`: with free placement the knots were unknowns of every refit, the last one included, so the returned fit is already converged in them.

### 9.5 Removed: knot polishing `[D20]`

There is no `polish_knots`. The source ran it after a fit: a second optimization over `[η, θ, ξ]` started from the finished fit, cut off after 60 residual evaluations, whose result the callers kept only when it was not worse, and which returned the unpolished fit silently when its solve failed. Free knots are unknowns of the fit itself (8.11); its gap parameterization is the one polishing used.

### 9.6 Tolerance search (`fit_to_tolerance`)

Signature: `fit_to_tolerance(points, tolerance, degree=5, *, continuity="G2", fix_junctions=True, fix_ends=True, start_tangent=None, end_tangent=None, smoothing=1e-7 [Rust: 5e-16, 8.4], regularization=1e-12, initial_knots=None, initial_control_points=None, initial_parameters=None, max_control_points=None, remove_knots=True, max_nfev=None, max_iterations=40 [Rust: 200], callback=None, knot_placement="free", should_stop=None, step_callback=None)`.

Validation (`ValueError`): tolerance finite and `> 0` (`"Tolerance must be positive."`); placement (`"knot_placement must be 'free' or 'uniform'."`); `max_iterations >= 1` (`"max_iterations must be at least 1."`); sections as in 8.10.

1. `need_s` (library rule). Start knots: `initial_knots` if given; else, from `initial_control_points` (scalar or one per section; count mismatch `ValueError("Need one initial control-point count per section.")`), `open_uniform_knots(p, max(n_s, need_s))`; else `open_uniform_knots(p, need_s)`.
2. `limit_s = min(len(section_s) - 1, max_control_points or len(section_s))`; any `need_s > limit_s`: `ValueError("Sections have too few points for the requested end conditions.")`. [Rust: the message names the first such section `s` (1-based) and the counts: `"Section {s} has {len} points, too few for its end conditions: they need {need_s} control points, so at least {need_s + 1} points."` when the limit is the point count, else `"Section {s} needs {need_s} control points for its end conditions, more than the limit of {limit_s}."`]
3. `u = initial_chain_parameters(initial_parameters, sections)`, `θ = None`, `history = []`.
4. `step` (defined only when `should_stop` or `step_callback` is given): called on every residual evaluation of every refit; returns true when `should_stop()` is true or `report(step_callback, control_points, rms, knots)` is true.
5. `record(stage, result, dev)`: append `{"stage", "control_points": result.num_control_points, "max_deviation": dev, "rms_error": result.rms_error}`; return the truth of `callback(result, dev)` (false without callback).
6. `finish(result, dev, success, message)`: set `max_deviation = dev`, `history`, `options`, `success`, `message`; return it.
7. Insertion, at most `max_iterations` rounds:
   1. `result = _refit(sections, knots, p, options, u, θ, max_nfev, step, free = placement is free)`; `u, θ, knots ← result's` `[D20]`; `devs = chain_deviations(D, result.curves())`; `dev = max(devs)`.
   2. Stopped, or `record("insert", result, dev)` true: `finish(result, dev, False, STOPPED)`.
   3. `dev <= tolerance`: leave the loop. [Rust: there is no stall rule: a search whose largest deviation stays level runs on (it often drops again many control points later); when the rounds run out it ends on `closest`, the round of lowest `dev`, with `Tolerance not reached within max_iterations.` With uniform placement, when a round's `dev` is not below the lowest so far, the round is refitted from the start parameters (θ = None) as well and the closer fit kept; the next round starts from the parameters of `closest`.]
   4. For each section whose located points have `max dev > tolerance`: `count` = its control points, `room = limit_s - count`; `new = new_knots(t_s, local, devs_s, tolerance, min_span)[:max(room, 0)]` [Rust: free placement inserts all of `new_knots(t_s, local, devs_s, tolerance, min_span, tie)` when they fit in `room` and none otherwise, as taking some would pick them by their place; uniform `count + 1`. One control point a round (free: a knot at each tied peak of the worst span or the spans tied for it, 9.3, so a round can add more than one), so the fits do not depend on the tolerance and a looser one never ends with more control points] with `min_span = 1e-4` for uniform placement and `max(1e-4, min_knot_gap)` for free placement `[D22]`; uniform with `room > 0`: `t_s = open_uniform_knots(p, count + max(len(new), 1))` (inserted); free with `new` non-empty: insert them.
   5. Nothing inserted: `finish(result, dev, False, "Tolerance not reached: no knot span can be refined further.")`. [Rust: with free placement, when `min_knot_gap > 1e-4` and a section with room had a span holding a point beyond the tolerance that is narrower than `2·min_span`, the message is `"Tolerance not reached: the worst knot spans are as narrow as the knot spacing {min_knot_gap:g} allows."`, naming the setting that stopped the search. Before that: when some section beyond the tolerance was held back by its limit (uniform: `room < 1`; free: more knots in `new` than `room`), the message is `"Tolerance not reached: the next refinement takes more control points than the limit allows (section {s}: {count + step} of at most {limit_s}; ...)."`, every such section listed (`s` from 1), as the limit is the setting that stopped the search; the source's message said no span could be refined, which was not so.]

   All rounds used without meeting the tolerance: `finish(result, dev, False, "Tolerance not reached within max_iterations.")`.
8. Uniform placement: for each section `s`, while its count `> need_s`: trial knots with `t_s = open_uniform_knots(p, count - 1)` [Rust: in rounds from one common fit, so no section goes first: every section `s` whose count is above `low_s` (starting at `need_s`) tries `count - step_s` (at least `low_s`), `step_s` doubling after each of its trials that is kept (1, 2, 4, ...); after its first trial beyond the tolerance, `low_s = that count + 1` and its later trials are `(low_s + count) // 2`, a failure raising `low_s` the same way. Of the round's trials within the tolerance the one of least deviation is kept, and those within `tie` of it (9.3) are taken together in one refit of all their counts; if that refit is beyond the tolerance the search ends there, as keeping one of them would favour a section by its index. The source lowered section 0 as far as the tolerance allowed before it tried section 1, so section 0 spent the shared margin: NACA 0012, 61 points a side, G3, 1e-5 ended at 6 and 8 control points, the 6 on whichever surface was listed first; now 8 and 8. The search breaks no tie by place, but it is only as symmetric as the fits it compares: where rounding turns a fit of a symmetric outline to one side (8.11; G1 to G3 junctions at the search's smoothing 5e-16 do, a fresh G3 fit of that outline at 8 and 8 control points ends 0.16 off its mirror image), the search goes on from it. At 2e-6 the warm-started fit at 9 and 9 is 1.2223e-6 off the points of the first-listed surface and 6.7947e-7 of the other (a fresh one is symmetric at 2.0181e-6), section 1's step to 8 is the one within the tolerance, and the search ends at 9 and 7, the 9 on whichever surface was listed first. There is no refit from a mirror-symmetrized start: the search does not know the outline is symmetric, and a rule for symmetric outlines alone would be one for one kind of example. From a start count of 60 on Darkstar root at 1e-5 the steps end at 31 control points in 6.6 s where one at a time ended at 41 in 11.9 s; after a growth one at a time they take the same two or three trials]; `trial = _refit(..., result.parameters, result.theta, ...)`; stopped -> `finish(result, dev, False, STOPPED)`; trial max deviation `> tolerance` -> stop for this section; else `result, dev = trial, its deviation` and `record("remove")` (true -> stopped finish). Then `finish(result, dev, True, "Within tolerance {tolerance:g}.")`.
9. Free placement `[D20]`:
   1. If `remove_knots`: for each section `s`, repeat while the last pass removed a knot and the count `> need_s`: compute deviations of the current result; for each `k` in `removal_order(t_s, p, local, devs_s, tolerance)`: trial knots = interior of `t_s` without the entry nearest `k` (one entry); `trial = _refit(..., trial knots, result.parameters, result.theta, max_nfev, step, free = True)` (stopped -> stopped finish); if its max deviation `<= tolerance`: accept, `record("remove")` (true -> stopped finish), and restart the scan for this section. [Rust: in rounds from one common fit, as in 8: every section offers the groups of `removal_groups` (9.3) that leave it at least `need_s`, rank by rank: each section's first group is tried (a group's knots removed in one trial); if none is within the tolerance, each section's second, and so on; the round ends when some trials of a rank are within it, or no section has a group of that rank, which ends the removals. Of the trials within the tolerance the one of least deviation is kept, those within `tie` of it are taken together in one refit, and if that is beyond the tolerance the removals end. The source removed section 0's knots before it tried section 1's: NACA 0012, 61 points a side, G3, 1e-5 ended at 6 and 7 control points, section 1's knot at 0.0551 (0.9449 listed the other way); now 7 and 7, the knots at 0.9272 and 0.0728, mirror images. The reference search (21, item 11) ends at the same 9 and 10, after 10 and 10 where it went through 9 and 11.]
   2. `finish(result, dev, True, "Within tolerance {tolerance:g}.")`.

   The history holds the stages `insert` and `remove` only. The source had a third, `polish`: it ran `polish_knots` (9.5) once the tolerance was met, again on every removal trial that missed the tolerance, and once more at the end, each capped at 60 evaluations. There is no `optimize_knots` argument: free placement means the knots are unknowns of every refit.

`{tolerance:g}` is Python's general format with 6 significant digits (`1e-05`, `0.0001`).

### 9.7 Removed: joint refinement `[D21]`

There is no `refinement` or `joint` module: no `refine`, `JointProblem`, `solve_joint` or PAV projection. Their one use was the second stage of a subsampled fit (9.2); before `[D10]` Direct LSQ used them too.

### 9.8 Library constants

| Name | Value |
|---|---|
| `ALPHA_RANGE` | 10 |
| `ALPHA_PULL` | 3e-5 [Rust: 30, 8.4] |
| `SPEED_PULL` | 1e-3 |
| `SPEED_SLACK` | 1.0 |
| `ETA_LIMIT` | 700 |
| `MIN_RELATIVE_GAP` | 1e-3 |
| `STOPPED` | `"Stopped by callback."` |
| LM damping start, limit | 1e-3, 1e20 |
| LM restarts | 8 |
| free-knot finite-difference step | `1e-7·(1 + |ξ|)` [Rust: none, the knot columns are exact, 8.11] |
| free-knot minimum gap (`min_knot_gap`, `fitting.MIN_KNOT_GAP`), the default of the setting `[D22]` | 0.05 |
| minimum knot span of an insertion (uniform knots; free knots use `min_knot_gap` if larger, 9.4 and 9.6) | 1e-4 |
| tolerance-search rounds | 40 |

---

## 10. Direct LSQ (`optimization/optimizers/constrained_lsq.py`, `ConstrainedLSQOptimizer`, name `"Direct LSQ"`)

Always parametric continuity; reads `config.degree`, `config.num_control_points`, `config.continuity` (its order only), the airfoil sections, and `opt_config.custom_parameters`, `parameterization`, `optimize_le_position`. `geometric_continuity`, `junction_continuity`, `smoothing_weight`, `tolerance`, `knot_placement` and `grow_control_points` are ignored.

Direct LSQ is a single linear solve `[D10]`: the data parameters are taken from the point spacing (or given) and stay as they are, and the control points are the constrained least-squares solution for them. Nothing iterates, so there is no iteration budget, no convergence test, no stop message and nothing to cancel. The source followed the solve with up to 100 joint refinement steps per stage, which made the method a second, truncated implementation of the problem VarPro LM solves: with smoothing 0 both reach the same minimum (measured on `6db8ad3`, NACA 2412 at 25 control points: RMS `1.58e-7` for VarPro and for 10000 refinement steps, `2.94e-7` after the 100 the source ran). The single solve is less accurate (RMS `1.90e-5` on that fit) and that is its place: the fast, predictable method next to VarPro LM.

`fit(config, opt_config, airfoil, callback=None, should_stop=None)`:

1. `sections` = the airfoil sections; `p`, `n = num_control_points`; `S` = number of sections; shared knots `t = open_uniform_knots(p, n)`; `D = chain_data(sections)`.
2. Parameters `u`:
   - `custom_parameters` given: `validate_chain_parameters(custom_parameters, sections, D)`;
   - else `"centripetal"`: `chain_parameters([centripetal_parameters(sec, 0.5)], sections)` (the library function, 2.6);
   - else (`"arc_length"`): `chain_parameters([compute_arc_length_parameters(sec)], sections)`.
3. `free = optimize_le_position and S > 1`. `(C, d) = constraints(free)` (10.1).
4. Basis `N(u)`: `(N, S·n)`, block of section `s` in columns `s·n .. (s+1)·n - 1` filled with the design matrix of the local parameters of the points located on `s`.
5. `solve(N, D, C, d)`: `K = [[NᵀN + 1e-10·I, Cᵀ], [C, 0]]`, right-hand side `[NᵀD ; d]`, solved as a symmetric indefinite system (`scipy.linalg.solve`, LAPACK `dsysv`, see 23.3); `P` = first `S·n` rows. [Rust: `K = [[NᵀN + m·1e-15·S_b, Cᵀ], [C, 0]]` with `S_b` the chain's bending as VarPro weighs it (8.4 setup step 3, the intervals those of the Direct LSQ parameterization) and `m` the rows of `D`, solved by the KKT solver of 8.3 with `reg = 0` for the offsets from the centroid `c` of `D`: right-hand side `[Nᵀ(D - 1cᵀ) ; d - C·1cᵀ]`, `P = O + 1cᵀ`, as in 8.4's step 4. The ridge `1e-10·I` acted on the control points as they lie, so it pulled them towards the coordinate origin: NACA 2412 moved by `1e5` gave control points `1.05e-5` apart (25 control points); with 30 control points to the 21 points of a side, which the points do not determine, a shift of 1 moved the curve by 0.10. The fairing term instead takes, of the curves that fit the points equally well, the one that bends least, which does not change when the points are moved, turned or listed the other way round; it vanishes only on straight sections, which their points determine, so the system is regular at any count. A chain of degree 1 does not bend, and takes its stretching instead, `S_b` the chain's `∫|C'(τ)|² dτ` (section `s`'s rows `√w_q B'(u_q)` times `(T/T_s)^{1/2}`) at `m·1e-11`: a control point the points leave open lies on the line between its neighbours (NACA 2412, 30 control points to 21 points a side: `1.46e-3` from the airfoil, the straight lines between its points; the smallest offsets left it by `2e-2`, and at `1e-15` the fit moved by `5e-6` with the points' position and direction, at `1e-11` by `4.6e-10`); a fit the points determine changes by less than `2e-12` of its RMS. Its weight changes a fit the points determine by less than `1e-6` of its RMS (NACA 2412, 81 points a side: `4e-10` at 25 control points, `1.1e-6` at 60), and the item-11 values stay as they are; where the points barely reach a span it decides the curve between them (75 control points: `1.8e-5` from the airfoil between the points, against `8.7e-3` without it). Moved by `1e5`, the fit is the fit moved to `3.1e-11`; a fit the points leave open, whose solve they leave ill-conditioned, is the same moved by `1e5` or reversed to `4e-8` (NACA 0012 and 2412, 6 to 21 points a side, degrees 3 to 5, 25 to 80 control points: `3.6e-8` at worst).]
6. `P = solve(N(u), D, C, d)`; one evaluation counted (`increment_evaluation`, 11.4). With free junctions the junction control point is simply not tied to a data point; the parameters still place the junction at the split of the sections.
7. There is no refinement `[D10]`: `u` is returned as step 2 made it, and no joint refinement exists any more (9.7). `should_stop` is accepted so that both optimizers are called alike (11.2) and is never read.
8. `section_control_points[s]` = rows `s·n .. (s+1)·n - 1` of `P` as float tuples.
9. `final_error = sqrt(mean_i |evaluate_chain(curves, u)_i - D_i|²)` with `curves` = `BSpline(t, ctrl_s, p)`.
10. `x` = all control points flattened section by section, `[x0, y0, x1, y1, ...]`.
11. If a callback is given: `callback(x, final_error, preview=([arrays of ctrl_s], [t]*S, p), step=False)` (the one callback form of 11.3 `[D9]`). The return value is ignored.
12. Return `RawOptimResult(x, fun=final_error, nit=1, section_control_points, parameters=u, success=True, message="")` with `section_knots = None` and `rms_error = final_error` `[D10]`. A singular system raises from step 5 (23.3); there is no unsuccessful result. [Rust: the system is regular at any degree and count (step 5).]

### 10.1 Constraint rows (`constraints(free)`)

Columns: `S·n` stacked control points; values `(x, y)` per row. In order:

1. `P_0 = first point of section 0`;
2. `P_{S·n - 1} = last point of the last section`;
3. for each junction `j = 0..S-2` (`e = j·n + n - 1`, `b = (j+1)·n`):
   1. `P_e - P_b = 0`;
   2. if not `free`: `P_e = last point of section j`;
   3. if continuity order `>= 1`: `[ce_1 on P_{e-1}, P_e] - [cs_1 on P_b, P_{b+1}] = 0`;
   4. if order `>= 2` and `n >= 3`: the same with order-2 coefficients on `P_{e-2..e}` and `P_{b..b+2}`;
   5. if order 3 and `n >= 4`: order-3 coefficients on `P_{e-3..e}` and `P_{b..b+3}`;

where `(ce_r, cs_r) = end_derivative_coefficients(t, p, r)` (7.1/7.5). Orders are cumulative: continuity level 2 (stored as `ContinuityMode.G2`, shown as `C2` for this optimizer, section 22 item 7) adds the rows of orders 1 and 2. The `n >= 3` and `n >= 4` guards of rows 4 and 5 never take effect: `SplineConfig` requires `degree >=` the order (5.4) and the knots require `n >= p + 1` (2.1).

---

## 11. Optimizer dispatch and adapters

### 11.1 `RawOptimResult`

`x` (flat control points), `fun` (error), `nit`, `section_control_points = None`, `parameters = None`, `success = True`, `message = ""`, `section_knots = None`, `rms_error` (defaults to `fun` when not given), `evaluations = None`, `seconds = None`, `fits = []` (the last three: tolerance mode, see there `[D23]`). [Rust: also `degree`, the degree of its curves: the configuration's, or, of a fit of a Bezier search (11.3), one less than its control points. The `FitResult` of 19.12 takes its `degree` from it.]

### 11.2 `run_optimization(config, opt_config, airfoil, callback=None, should_stop=None)`

`get_optimizer(type)` returns a new `ConstrainedLSQOptimizer` or `GNVarProOptimizer` (unknown: `ValueError("Unknown optimizer type: {type}")`). Both are called the same way: `fit(config, opt_config, airfoil, callback=callback, should_stop=should_stop)` `[D10]`. Nothing is copied onto the optimizer first `[D6]`: the VarPro adapter reads `opt_config.smoothing_weight` itself.

[Rust: both optimizers fit a chain made from the airfoil's seams (4.2), whatever `split_at_corners` says (it only cuts the airfoil). Junctions: VarPro `seam_specs(airfoil.seams)` (5.4), after `ValueError("Expected {airfoil.split.sections - 1} continuity entries, got {len(junction_specs())}.")` when those differ; Direct LSQ order 0 at a corner, else the order of `continuity`, parametric. `need_s` = 5.2 for the orders at the ends of section `s`. Control points for a count `n`: a section with a corner at an end gets `min(max(n, need_s), max(need_s, len_s - 1))`, the others `n` (so sections can differ; Direct LSQ then has one knot vector and one block of columns per section). A section with a corner at an end and `len_s < need_s + 1` points is fitted to `smoothest_through(points_s, need_s + 1)` (4.5) in place of its points; `fun` and `rms_error` are then of the airfoil's own points only, and the search's deviations too. At a junction inserted between two points (4.2) both sections are fitted to end on the inserted point (`AirfoilData::joined_sections`), as on a shared one: pinned there with fixed junctions, and with fitted junctions a point of the data like the others, which holds the junction between the two points it is inserted between (left out, the fitted junction of a symmetric outline has optima either side of its axis and the order of the points picks one: NACA 0012 of 81 points a side without its nose point, at G3 with 7, 9 or 10 control points 1.8e-1, 5.5e-2 and 3.2e-2 off its mirror image in the control points, with the point 7.9e-12, 7.5e-6 and 7.2e-10; a Bezier curve of degree 6 to 15, 3.3e-3 to 1.8e-1 off, with the point 7.1e-7 at most). It is not the airfoil's either, so `fun`, `rms_error` and the search's deviations leave it out alike; the fit minimises its distance with the others'. The error of every live update (11.3, the `error` of the callback) is of the airfoil's own points as well, so the convergence chart ends on the run's RMS: the library's progress (8.8) gives each data point's chain parameter, and where the chain has points that are not the airfoil's the RMS is taken of the others (it reported the library's RMS over all of the chain's points, and with a fitted inserted junction its last value was not the run's). The search of 11.3 runs the count from `max_s need_s` to the smallest `len_s - 1` among the sections without a corner (when all have one: the largest `max(need_s, len_s - 1)`), and raises its too-few-points error only for a section without a corner. A fit of the search is the single run of the largest control-point count of its sections.]

### 11.3 `GNVarProOptimizer` (name `"VarPro LM"`)

Constants `[D6]`: `REGULARIZATION = 1e-12`, `LM_TOLERANCE = 1e-8` `[D24]`, `TOLERANCE_SMOOTHING = 1e-7`. There is no `GNVarProConfig` object: its other fields either repeated `OptimizationConfig.smoothing_weight` or were never changed (`use_exact_jacobian = True`, `verbose = 0`). [Rust: tolerance fits use the sidebar's smoothing weight like fixed-count fits; there is no `TOLERANCE_SMOOTHING`.]

Callback form `[D9]`: an application callback is always called as `callback(x, error, preview=(control points per section, knots per section or None, degree), step=<bool>)` and returns true to stop. Both optimizers use this one form; neither inspects the callback's signature. (The library's own `report`, 8.8, still inspects signatures, because its callbacks are a public interface with two historical forms.)

`continuity_arg(config)`: `specs = junction_specs()`; `len(specs) > 1` -> the list; one spec -> that string; none (one section) -> `"G1"`.

`fit(...)`: sections as float arrays; tolerance given -> tolerance mode, else fixed mode.

**Fixed mode**: callback `on_evaluation(control_points, rms, knots=None)`: `evaluations += 1`; `increment_evaluation()`; no app callback -> false; else `callback(flat(control_points), rms, preview=(control_points, knots, p), step=False)`; returns its truth value. Call `bspline_varpro.fit(sections, num_control_points=n, degree=p, continuity=continuity_arg, fix_junctions=not optimize_le_position, smoothing=opt_config.smoothing_weight, regularization=1e-12, initial_parameters=custom_parameters, knot_placement, grow=grow_control_points, tolerance=1e-10, exact_jacobian=True, verbose=0, callback=on_evaluation)`. Result: `fun = rms_error`, `nit = max(evaluations, result.nfev)`.

**Tolerance mode** `[D9]`: `on_step(control_points, rms, knots)`: `increment_evaluation()`; no callback -> false; else return `callback(flat, rms, preview=(control_points, knots, p), step=True)`. `on_refit(result, deviation)`: `refits += 1`; append `(result, deviation, get_evaluation_count(), seconds since the call began)` to the list of fits `[D23]`; no callback -> false; else `callback(flat, deviation, preview=(result.control_points, result.knots, result.degree), step=False)`. Evaluations are counted in `on_step` only, with or without a callback. Call `fit_to_tolerance(sections, tolerance, p, continuity=continuity_arg, fix_junctions=not optimize_le_position, smoothing=1e-7, regularization=1e-12, initial_parameters=custom_parameters, knot_placement, initial_control_points=None if grow_control_points else n, callback=on_refit, should_stop=should_stop (only when given), step_callback=on_step, min_knot_gap=min_knot_gap)`. Result: `fun = max_deviation`, `nit = max(refits, 1)`. `fits` `[D23]`: for every recorded fit, in order and numbered from 1, that is not the returned result object: a result like the main one with `fun` = its deviation, `nit` = its number, `success = deviation <= tolerance`, `evaluations` and `seconds` as recorded. The fixed mode passes `min_knot_gap=min_knot_gap` to `fit` and leaves `fits` empty. [Rust: `smoothing=opt_config.smoothing_weight`.] [Rust: `fit_to_tolerance` is not used. The search is a series of fixed-count fits, each exactly the fixed mode's fit of its count (the same count in every section, `grow` false, fresh from the start parameters, with the run's knot placement): start at `n` (with `grow_control_points`: the fewest the end conditions allow), clamped to the fewest and to the smallest section's point count minus 1; if that fit meets the tolerance, fit one fewer at a time down to the fewest while each meets it and end on the last that did; otherwise one more at a time until one meets it, without a stall rule (fresh fits stay level for many counts and then drop), at most 200 fits (`Tolerance not reached in 200 fits; {near}.`) and up to the point limit (`Tolerance not reached: {limit} control points are as many as the points of a section allow; {near}.`), where `{near}` is `the closest fit, {count} control points, is farthest near ({x:.4}, {y:.4})` [Rust: `... is farthest near x {x/c:.3}`, the place of its worst point along the chord (12.3 [Rust])]; both end on the closest fit. Each fit's result is a fixed-count result (`fun` = its RMS error, `nit` = max(its evaluations, nfev), its own evaluations, `seconds` at its end); `on_refit` reports each with its largest deviation. The result is the fit it ended on, plus the search's outcome: its count per section, largest deviation, met, message, number of fits, all evaluations and seconds. A stopped fit is dropped unless it is the only one.] [Rust: `OptimizationConfig.tolerance_metric` (`max_deviation`, the default, or `rms_deviation`) says what the tolerance limits; a fit meets it when that metric of its orthogonal deviations (the largest, or their root mean square) is at most the tolerance, and `on_refit` reports that metric.] [Rust: without `grow_control_points`, the search always starts at `n`, clamped to the counts the points allow.]

Both modes return `RawOptimResult(x = flat control points, fun, nit, section_control_points as float tuples, parameters, success, message, section_knots as lists, rms_error)`.

Tolerance mode never reads `smoothing_weight` (fixed 1e-7) and passes `fit_to_tolerance` defaults for `max_iterations` (40) [Rust: 200], `remove_knots`, `max_control_points`, `max_nfev`.

[Rust: **Bezier search** (`config.bezier`, VarPro, tolerance given; `run_optimization` dispatches to it before it makes a chain). The search is the tolerance search over the control-point count `n`, each fit with the degree `n - 1`: a count is one it can try when the configuration of degree `n - 1` and count `n` is valid, its chain (11.2) has no section too short for its end conditions, `fewest <= n <= most` of that chain, and every section takes exactly `n` (a section at a corner whose points determine fewer does not). `low` = the first such count from 2, `limit` = the last of the counts that follow it without a gap; none: `ValueError("The sections have too few points for Bezier curves that meet their end conditions.")`. From `clamp(num_control_points, low, limit)` the search goes one count up at a time until a fit meets the tolerance, or one down while they do, as the plain search does, so it ends on the lowest degree within the tolerance; every fit in `fits` has its own `degree`, and its knots are those of a single span. A tolerance that is not finite and positive: `ValueError("Tolerance must be positive.")`.]

### 11.4 Counters (`optimization/tracking.py`)

Two process-global integers. `reset_iteration_tracking()` sets both to 0 (no `reset_evaluation_tracking` alias `[D6]`). `increment_evaluation()` and `increment_iteration()` add 1 and return the new value; `get_evaluation_count()` reads the evaluation count. Evaluations are counted by the adapters (11.3, 10), iterations by the live preview (19.12).

---

## 12. Measuring a fit

### 12.1 Orthogonal projection (`diagnostics.project(points, curve, samples_per_span=32, candidates=3, chunk=4096)`)

1. Grid: `breaks = unique(t[p : len(t) - p])`; for each span `[a, b]`, `linspace(a, b, 33)` without its last value; then the final break.
2. For each point (in chunks of 4096): squared distances `d²` to all samples; a sample is a local minimum when `d²_j <= d²_{j-1}` and `d²_j <= d²_{j+1}` (missing neighbours count as +∞). Rank samples by `d²` with non-minima set to +∞ (stable argsort) and take the first 3; a taken sample that is not a local minimum is invalid.
3. For each valid candidate: bracket `lo = grid[j-1]`, `hi = grid[j+1]` (clamped indices), `u = grid[j]`; up to 40 iterations while active: `g = (C(u) - q)·C'(u)`, `h = |C'|² + (C - q)·C''`; `hi = u` where `g > 0`, `lo = u` where `g < 0`; Newton `u - g/h` is taken when `h > 0` and strictly inside `(lo, hi)`, else the bisection `(lo + hi)/2`; a candidate stops when `|u_new - u| <= 1e-15 (1 + |u|)`. Clip `u` to the domain.
4. Candidates also include both domain ends. The foot is the candidate of least distance (first on ties, in the order: refined candidates, start, end). Returns `(u, distance)`.

`distance_to_curves(points, curves) = elementwise min over curves of project(points, curve)[1]`. `section_deviations(sections, curves)` = that per section. `max_deviation(sections, curves)` = the max. `point_on_curves(point, curves)` = `(section, u, distance)` of the nearest curve (first on ties).

### 12.2 Fairness and junction measures

- `fairness(curves, samples_per_span=64, min_amplitude=1e-5)`: per curve the span grid of 12.1 with 64 samples per span; `κ` on it; `max_curvature = max|κ|` over all curves; `noise = 1000 · eps / size` where `size` = largest per-axis range of all control points (or 1 if 0); `curvature_extrema = Σ count_turns(κ of curve, max(1e-5 · max_curvature, noise))` [Rust: a junction belongs to both curves: `count_turns` runs on one sequence of `κ` along the chain, curve after curve (each curve's samples to its end, so a junction is two samples at one point), across every junction whose tangents meet within `sqrt(eps)` radians (G1/C1 and up, fitted to rounding), and a junction whose tangents turn more (a G0/C0 corner) starts a new sequence; `curvature_extrema(curves)` returns the positions the same way. Counted per curve, a peak on a junction was never counted: the NACA 0012 default fit (81 points a side, 2 sections, G3) reported 2 extrema where its curve has 3, the leading edge's sitting on the junction, and at 1 to 4 sections 3, 2, 7, 10 where one curve of the same geometry has 3, 3, 7, 11; now 3, 3, 7, 11. NACA 2412 (5, 5, 10, 28) is unchanged.] [Rust: the grid also samples every interior breakpoint where the curvature may jump (a knot of multiplicity `degree - 1` or more, as every knot of a quadratic: the curve is C2 across a knot of multiplicity m only when m <= degree - 2) twice, its left limit and then its right limit, and `κ` and `dκ/ds` of each sample are of its side, so a jump is seen from both sides as at a junction. Sampled once, from the right, an extremum at such a knot was at the knot going one way and a sample before it going the other (up to 1.9e-3 apart on a degree-2 G1 fit of NACA 0012 with 15 control points a section), and a curvature rising to a knot, dropping there and rising again was no reversal: that fit counts 29 extrema, 21 sampled once.]; `roughness = Σ_curves Σ_spans Σ_nodes w (dκ/ds)² |C'|` (8-point Gauss per span between the unique knots of the domain); `max_curvature_slope = max |dκ/ds|` over the grids. Returns the four keys.
- `count_turns(values, threshold)`: `turns = 0`, `direction = 0`, `lo = hi = values[0]`; for each later `v`: if `direction == 0`: `v - lo > threshold` -> `direction = 1, hi = v`; elif `hi - v > threshold` -> `direction = -1, lo = v`; else `lo = min(lo, v)`, `hi = max(hi, v)`. If `direction == 1`: `v > hi` -> `hi = v`; elif `hi - v > threshold` -> `turns += 1`, `direction = -1`, `lo = v`. If `direction == -1`: `v < lo` -> `lo = v`; elif `v - lo > threshold` -> `turns += 1`, `direction = 1`, `hi = v`.
- `junctions(curves)`: per consecutive pair `(a, b)` at `ua = a.t[-1]`, `ub = b.t[0]`: unit tangents `ta`, `tb`; `gap = |a(ua) - b(ub)|`; `tangent_angle = 2·atan2(|ta - tb|, |ta + tb|)` (radians); `curvature_jump = |κ_a(ua) - κ_b(ub)|`; `curvature_slope_jump = |dκ/ds_a - dκ/ds_b|`.

### 12.3 Report (`analysis.fit_report(sections, result, precision=None, tolerance=None)`)

`curves = scipy_curves(result)`: `BSpline(result.knots(i), ctrl_i, p)` per section. `D = chain_data(sections)`. `dist[s, i] = project(D, curve_s)[1]`; `nearest_i = argmin_s` (first on ties); `dev_i = dist[nearest_i, i]`.

| Key | Value |
|---|---|
| `max_deviation` | `max dev` [Rust: a point no curve comes near, every `dist` of it no number (a diverged fit), is infinitely far here, in `rms_deviation` and in `section_max_deviation` (in every section's where the sections are not the curve's), as `chain_deviations` (`distance_to_curves`, 12.1) measures it for the tolerance search: the fit misses every tolerance] |
| `worst_point` `[Rust]` | the first `i` of the largest `dev_i` that is a number (`max_deviation` when all are), as the index of that point in the outline the sections were cut from (4.2), so that its x and its side (`side_of`, 4.1) follow: an index into `D`, counting a junction point `D` has twice (one that is no number is not found shared) as the one point it is, and after a junction inserted between two points (which `D`, of the airfoil's points alone, does not hold) going on at the point after it; `None` when no `dev` is a number |
| `rms_deviation` | `sqrt(mean dev²)` |
| `section_max_deviation` | per `s`: max `dev` over points with `nearest == s` (0 if none) [Rust: `dev_i` is the distance to the nearest section; a section's maximum is over its own points, a shared junction point in both. By `nearest` the junction point counted in whichever section's end rounding put nearer, the first on a tie: listed from the other end, the other.] |
| `control_points` | `result.num_control_points` |
| `section_control_points` | counts per section |
| `section_interior_knots` | per section, number of distinct values in `knots(i)[p+1 : -p-1]` |
| `degree` | `p` |
| `tolerance` | argument |
| `precision_floor` | `0.5·sqrt(2)·10^-precision`, or `None` without precision |
| `curvature_extrema`, `roughness`, `max_curvature_slope`, `max_curvature` | 12.2, only when `p >= 2` |
| `inflections` `[Rust]` | when `p >= 2`: the number of places along the chain where the signed curvature changes sign (`diagnostics::curvature_inflections`, the inflections the Curvature points toggle marks, 19.14.1; a curvature that is no number has no sign, so a diverged curve has none) |
| `junctions` | when `p >= 2`: list of `{gap, tangent_angle_deg (degrees), curvature_jump, curvature_slope_jump}` [Rust: and `size`, `{curvature, curvature_slope}`: the larger of the two sides' absolute curvature and slope of the curvature at the junction (`analysis::junction_sizes`), what the caution judges a jump against (19.15.4); taken with the rest, so a stored report has it and the caution, in the report and in the log (19.17.1), needs no curve] |
| `leading_edge_radius` | when `p >= 2`: 13.2, or `None` on any exception |
| `max_thickness`, `max_thickness_x`, `max_camber`, `max_camber_x` | 13.3 as floats, or all `None` when it raises |

[Rust, differs on purpose: the fit runs in the units of the points, and every length the application takes or gives is in chords of the airfoil (`geometry::ChordFrame`), so a tolerance of 1e-5 means the same on a file in millimetres, in percent or at unit chord. The chord is the true chord, the one Normalize scales by (3.7): from the leading edge, the place farthest from the trailing-edge midpoint, to that midpoint, wherever the outline lies, at unit chord too, so the leading edge is at x/c 0 and the trailing edge at 1 everywhere; points with no chord (3.7) are measured as they are, with x as their place. On a cambered section at unit chord whose farthest point lies off (0, 0) the values differ from those of x by up to about 0.15 % (a NACA 4424's chord is 1.0012 long); runs stored before keep the values they stored. Divided by the chord: the tolerance (as set and as derived, 12.6), the deviations (`max_deviation`, `rms_deviation`, `section_max_deviation`, the solve's RMS error and its history), `precision_floor`, `leading_edge_radius` and the junctions' `gap`; multiplied by it: `max_curvature`, `curvature_jump` and the size `curvature`; by its square: `max_curvature_slope`, `curvature_slope_jump` and the size `curvature_slope`; by its cube: `roughness`. Angles, counts and the shape (13.3, already in fractions of its chord) stay. A place is given as x/c, along the chord from the leading edge (`ChordFrame::along`: the projection on the chord over its length, 0 at the leading edge, 1 at the trailing edge), wherever the outline lies: the report's and the run table's worst point, the search's message (11.3), the Corners row (19.4), the trace. Runs store these values as given (15.4). Python measured in the units of the points.]

`summary_line(report)`: `"max deviation {number(max,'.2e')}, RMS {number(rms,'.2e')}, {control_points} control points"` plus `" (tolerance {number(tol,'.2e')})"` when the report's tolerance is truthy.

### 12.4 Report HTML (`format_report_html(report, title="Fit report")`)

`<html><body><h3>{escaped title}</h3>{body}</body></html>`. The body is `<table>` of rows `<tr><td>{escaped label}</td><td class='num'>{value}</td></tr>`:

1. `Max orthogonal deviation`: `number(max, '.3e')`
2. `RMS orthogonal deviation`: `number(rms, '.3e')`
3. `Max deviation per section`: `number(d, '.2e')` joined by `", "`
4. if tolerance truthy: `Tolerance`: `"{number(tol,'.3e')} ({verdict})"`, verdict `<span class='ok'>met</span>` when `max <= tol·(1 + 1e-9)`, else `<b class='warn'>not met</b>`
5. if `precision_floor` truthy: `Rounding error of the data`: `number(floor,'.2e')`, plus ` <b class='warn'>(tolerance is below the data rounding)</b>` when a tolerance is set and below the floor
6. `Degree`, `Control points (chain)`, `Control points per section` (`", "`-joined), `Interior knots per section`
7. if `max_curvature` present: `Max curvature` (`.4g`), `Curvature extrema (wiggles)`, `Roughness ∫(dκ/ds)² ds` (`.4g`); and `Leading-edge radius` (`.6g`) when it is truthy (so not `None`, 0 or missing; infinity is shown as `inf`) [Rust: also when it is 0, shown as `sharp`: 13.2 gives 0 for a sharp leading edge, and no earlier report holds a 0]
8. if `max_thickness` is not `None`: `Max thickness` and `Max camber` as `"{number(100v,'.3f')}% at {number(100x,'.1f')}% chord"`.

Then `</table>`. If `junctions` is a non-empty list: `<h4>Junctions</h4><table>` with header `<tr><th align='left'>Junction</th><th align='left'>Gap</th><th align='left'>Tangent angle</th><th align='left'>Δκ</th><th align='left'>Δ dκ/ds</th></tr>` and one row per junction (1-based index; gap `.1e`; angle `.2e` followed by `°`; jumps `.2e`), all cells `class='num'`, then `</table>`.

### 12.5 Signed deviations and foot points (`analysis.foot_points(points, result, start=None)`)

Returns `(signed distance (n,), foot (n,2), unit normal (n,2), u (n,S), section (n,))`:

1. `curves = scipy_curves(result)`. If `start` has shape `(n, S)`: `u = refine(start)`: for each section, clip to the domain, then `REFINE_STEPS = 3` Newton steps `u ← clip(u - g/h if h > 0 else u, domain)` with `g`, `h` as 12.1. Else `u[:, s] = project(points, curve_s)[0]`. [Rust: no `start`; every call searches the whole curves, because a solver step can move a point's parameter anywhere on the curve and the refinement then lands on the wrong part of it.]
2. For each section in order: `at = curve(u_s)`, `d = |points - at|`; where `d < best`, take this section's foot and tangent. [Rust: the foot is taken after step 5's section of the point. Of the sections within `tie` of the least distance, it is on the first one at or after the running section (the one the chain has reached), else on the first with the least distance; its distance, curve and parameter are that section's. So where two sections are as near, as the first and the last at a closed trailing edge, the first point stands on the first section and the last on the last, where the source put both on the first. Besides the distance, foot, normal and section, `FootPoints` returns that curve (`curve`) and its parameter (`parameter`) for every point, in place of `u`.]
3. Normal = `(t_y, -t_x)` normalized (denominator floored at 1e-300): right of the direction of travel (outside for Selig data).
4. Signed distance = `copysign(best, (point - foot)·normal)`. [Rust: the side is that of the sum of the right normals of every section whose foot is this foot (distance and position within `tie` of step 5), and the normal returned is the unit direction from the foot to the point, turned to that side, so `foot + distance·normal` is the point; where the normals cancel (a cusp), that of the foot's curve (step 2). Inside a curve this is the curve's normal. A point whose foot is a junction is as near both sections there: the source took the first-listed section's normal, so at a corner its whisker pointed along that section's normal, a different direction when the points were listed the other way, and reached the point in neither (curves (1, 0) to (0, 0) to (0, 1), point (-0.1, -0.1): whisker tip (0, -0.1414), listed the other way (-0.1414, 0)). Beyond an open end of the chain the whisker likewise ran along the normal rather than to the point.]
5. Section: `tie = 1e-9 · max(largest per-axis range of the points, 1e-300)`; first section with `distance <= best + tie`; then running maximum along the points.

`signed_deviations(points, result)` = the first item.

### 12.6 Default tolerance

`analysis.default_tolerance(coords, precision)` = library `default_tolerance(points, decimals=precision if precision else None)` (precision 0 counts as unknown):

1. `chord = max(ptp x, ptp y)`; `tol = 1e-6 · chord`.
2. `σ = noise_level(points)`:
   1. fewer than 9 points -> 0;
   2. windows of 9 consecutive points; for each, centre = point 4, `e` = unit vector from window point 0 to point 8 (windows with zero length dropped), `n = (-e_y, e_x)`; `x_k = ((w_k - centre)·e) / length`, `y_k = (w_k - centre)·n`;
   3. keep windows whose `x` is strictly increasing; none -> 0;
   4. Vandermonde `V` with columns `x^0..x^6`; hat `H = V pinv(V)`; `r = (y_4 - H_4·y) / sqrt(max(1 - H_44, 1e-12))`;
   5. `σ = 1.4826 · median |r|`.
3. `d = decimals`, or `decimal_places(points)`: the smallest `d` in `0..10` with `|v - np.round(v, d)| <= 1e-12·max(1, max|v|)` for every coordinate (NumPy rounding: halves to even at the binary value), else `None`.
4. If `d` is known: `tol = max(tol, 10^-d)`; if `σ <= 3·10^-d/sqrt(12)`, return `tol`.
5. Return `max(tol, (sqrt(2 ln max(N, 2)) + 0.5)·σ)`.

`precision_floor(points) = 0.5·sqrt(2)·10^-d` for detected `d`, else 0.

[Rust: `analysis.default_tolerance(coords, precision)` always passes the precision (0 means whole numbers, which a raw drawing in millimetres has; Python took 0 for unknown, which a normalized file never had), as points turned or scaled after they were rounded show no decimals of their own. Step 1's `chord` is the length of the chord (`outline_size`, 3.7, 4.5), not the larger axis range, so the size rule does not change when the outline is turned; on a level unit-chord airfoil it is the same value. Points without a chord (an arc, an S) keep the larger axis range. `precision_floor(points, decimals)` takes the decimals the same way. The application gives the result in chords of the airfoil (12.3 [Rust]): divided by the chord.]

---

## 13. Airfoil geometry of a fit (`bspline_varpro.airfoil`)

Curve inputs (`as_curves`): an object with a callable `curves()` (a library `FitResult`) -> its curves; one B-spline -> `[it]`; a sequence -> list. Curve start = `curve(t[p])`, end = `curve(t[-p-1])`.

### 13.1 NACA 4-digit (`NACA4(code="0012", closed_te=True)`)

`code` must be 4 characters, all digits, else `ValueError("NACA 4-digit code must have four digits.")`. `m = d1/100`, `p = d2/10`, `t = int(d3d4)/100`, `a4 = -0.1036` (closed) or `-0.1015` (open).

- Thickness at `σ = sqrt(x)`: `y_t = 5t(0.2969σ - 0.1260x - 0.3516x² + 0.2843x³ + a4·x⁴)`.
- Camber: if `m == 0` or `p == 0`: 0 and slope 0. Else `x < p`: `y_c = m/p²·(2px - x²)`, slope `2m/p²·(p - x)`; `x >= p`: `y_c = m/(1-p)²·((1-2p) + 2px - x²)`, slope `2m/(1-p)²·(p - x)`.
- `surface(σ, upper)`: `θ = atan(slope)`; `x_s = x - (±y_t) sin θ`, `y_s = y_c + (±y_t) cos θ` (`+` upper, `-` lower).
- `points(n_per_side=81, spacing="cosine")`: cosine `σ = sin(linspace(0, π, n)/2)`; `"uniform"` `σ = sqrt(linspace(0, 1, n))`; other: `ValueError("spacing must be 'cosine' or 'uniform'.")`. Result: upper surface at `σ` reversed, then lower at `σ[1:]` (`2n - 1` points, TE upper first).
- `leading_edge_curvature(upper=True)`: with `h = 1e-4`, points at `σ = -h, 0, h`; `d1 = (P₂ - P₀)/2h`, `d2 = (P₂ - 2P₁ + P₀)/h²`; `|d1 × d2| / |d1|³`.

### 13.2 Leading edge and radius

`leading_edge(curves)`: `te` = midpoint of the chain start and end. For each curve, 2001 samples `linspace(t[p], t[-p-1], 2001)`, distances to `te`; keep the curve and sample `j` of the overall largest distance (first curve on ties). Refine with bounded Brent minimization of `-|C(v) - te|` on `[u_{j-1}, u_{j+1}]` (clamped), `xatol = 1e-14`; use the minimizer if its distance `>=` that of `u_j`, else `u_j`. Return `(section, v, C(v))`.

`leading_edge_radius(curves)`: at that point `κ = |d1 × d2| / |d1|³`; `1/κ` if `κ > 0`, else `inf`.

[Rust: the chain is one curve, and a junction belongs to both of its curves; first curve on ties chose the side of a leading edge on a junction by the order the curves were listed in (a cambered sharp nose, G0: radius 0.6488 one way, 1.1005 the other; a symmetric wedge: 1050). `leading_edge(curves)` returns `LeadingEdge { section, parameter, point, junction }`. The samples are the same; every sample at least as far as its neighbours along the chain (a junction's two samples are one, the larger of their distances), not only the farthest, is refined to the zero of the distance's derivative `g(u) = (C(u) - te)·C'(u)`, bisected to adjacent floating-point numbers between the sample and the neighbour toward which `g` points (the flat top of the distance placed it only to about `sqrt(eps)`, 2e-9 apart between the two listing orders of a NACA 2412 fit). When such a sample is the end of a curve that another continues (a junction `k`, between curve `k` and `k + 1`): if `g >= 0` at the end of curve `k` and `g <= 0` at the start of curve `k + 1`, the junction is a top: `section = k`, `parameter` its end, `point` the middle of the two curves' ends, `junction = k`; and the zero is bisected on each side where the distance grows away from the junction, between the junction and that side's next sample, each a top. A top within `1e-12` of its curve's domain of a junction is on the junction: where a smooth top lies exactly on it, `g` is zero there, its sign is rounding, and the bisection lands an ulp or two to one side (a G1 nose turned in steps of 0.1°: that side's radius in 45 of 3600 placements one way round, 109 the other). The tops whose distance is within `1e-12·size` of the largest (`size` the largest `|P|` of the control points and `te`) tie, and are kept in chain order; a tie is never broken by the order the curves are listed in, where first curve on ties took the first-listed of two mirror-image tops (a symmetric nose that bulges on both sides of its middle, or a flat one), and the chord leaned toward it: NACA 0012, Direct LSQ, G0: camber -0.0258 % listed one way, +0.0258 % the other; a flat nose between corners at `(0, ±0.05)`: ∓4.97 %. If the first and last tied tops are within `1e-12·size` of each other, the leading edge is that point (the junction if one of them is); else it is where the chain between them crosses the line from `te` through their middle (the sign of `(m - te) × (C - te)`, `m` the middle, bisected between samples; a junction whose two sides are on either side of the line is a crossing; the farthest crossing from `te`), on a symmetric outline its axis. `leading_edge_radius`: on a junction whose tangents meet at more than `sqrt(eps)` radians (12.2's corner) the radius is 0, a sharp leading edge; else `1/max(κ_k, κ_{k+1})` of the two sides' curvatures, which differ at G1 and C1 and agree from G2 and C2 up. A knot inside a curve is treated the same way, between the span that ends there (`left_derivatives`) and the one that starts there, and a top within `1e-12` of the curve's domain of such a knot is on it: a vertex of a degree-1 curve, or a corner at a knot of full multiplicity, is sharp (it gave `inf`, the zero curvature of one span). With several tied tops the radius is the smallest of theirs, each read as above: a flat nose between two corners is sharp.]

[Rust: the chord of curves, `Chord::of_curves(curves)`: from `leading_edge(curves).point` to `te`, the midpoint of the chain's start and end; none without curves or where `|te - le|` is not larger than `|start - te|·(1 + 1e-12)` (as the chord of points, `Chord::of`, 3.7). `Chord::place(p) = ((p - le)·e, e × (p - le)) / |te - le|`, `e = (te - le)/|te - le|`: the similarity that puts `le` on (0, 0) and `te` on (1, 0), as 13.3 step 4 places the resampled points. A B-spline placed by placing its control points (knots kept) is the curve placed, so its own chord runs from (0, 0) to (1, 0) to rounding (1e-12). Python had none. The application normalizes and aligns one run on its curve's chord with it (19.16, Normalize and align to curve; the run keeps the chord as its `transform`, 15.4); the Python module's `Fit.chord` and `Fit.normalized_and_aligned(points=None)` give it.]

### 13.3 Thickness and camber (`thickness_and_camber(curves, stations=201, samples=4000)`)

1. `(s, u_le, le) = leading_edge(curves)`; if (`s == 0` and `u_le <= start`) or (`s == last` and `u_le >= end`): `ValueError("Leading edge found at an end; expected an airfoil (TE -> LE -> TE).")`.
2. `te` = midpoint of chain start and end; `pts = resample(curves, samples)` (13.4, `2·samples - 1` points).
3. `front = argmin pts.x` (first); `chord = te_x - pts[front].x`; `chord <= 0`: `ValueError("Trailing edge not behind the leading edge along x.")`.
4. `local = (pts - (pts[front].x, te_y)) / chord`.
5. `upper = local[:front+1]`, `lower = local[front:]`; if `Σ (x_i y_{i+1} - y_i x_{i+1})` (cyclic) `< 0`, swap them.
6. `surface(side, x)`: sort the side by `x` (stable) and linearly interpolate `y` (NumPy `interp`: constant beyond the ends).
7. `distributions(x)`: `thickness = y_u - y_l`, `camber = (y_u + y_l)/2`.
8. `fine = 0.5(1 - cos(linspace(0, π, 4·samples)))`; peaks `peak(fine, values)`: `j = argmax|y|`; if `0 < j < last`: fit a degree-2 polynomial through `(x_{j-1..j+1}, y_{j-1..j+1})`; if the leading coefficient is not 0 and its vertex `xv` satisfies `x_{j-1} <= xv <= x_{j+1}`, return `(xv, poly(xv))`; else `(x_j, y_j)`.
9. Stations `x = 0.5(1 - cos(linspace(0, π, stations)))`.

Returns `x`, `thickness`, `camber` (at the stations), `chord`, `max_thickness`, `max_thickness_x`, `max_camber` (signed), `max_camber_x` (fractions of the chord).

[Rust: along the chord line, as XFOIL measures: steps 3 and 4 moved and scaled the airfoil but did not turn it, and took the smallest x for the leading edge where step 1 takes the point farthest from the trailing-edge midpoint, so the measures changed when the airfoil was turned (a NACA 2412 fit turned by +1°: camber -1.563 % at 0 % for 2.000 % at 40.65 %; by -3°: +5.694 % at 18.7 %). Step 3 is: `le` = the point of `leading_edge(curves)` (13.2), `chord = |te - le|` (when not `> 0`: `ValueError("The leading edge is at the trailing edge; expected an airfoil (TE -> LE -> TE).")`), `e = (te - le)/chord`; `front = samples - 1`, the resampled leading edge (13.4 step 6). Step 4: `local = ((p - le)·e, e × (p - le)) / chord`: the chord runs from (0, 0) to (1, 0) and y is a quarter turn counterclockwise from it. The measures are then those of the shape, the same to rounding however the airfoil is moved, turned or scaled and whichever end its points are listed from. The point farthest from the trailing edge sits on the nose circle, not at the mean line's start: on NACA 2412 it is 0.0016 above it, which turns the chord by 0.09°, and the maximum camber measured from that chord is 1.907 % at 41.67 %. Step 6: each side runs from the leading edge to the trailing edge, and a point is kept only if every later point of the side has a larger `x` by more than `16·eps·size/chord` (`size` as in 13.2): the side as seen from the trailing edge. Sorting by `x` mixed a stretch that runs across the chord (a flat nose: `x = 0` but for rounding) or back toward the leading edge (a nose that bulges on both sides of a leading edge between two tied tops, 13.2) with the rest in the order of its rounding. Step 8: the samples next to `j` whose `|y|` is within `1e-12` of `|y_j|` are as much the peak; where there are several, the peak is at the middle of their `x` range, and a peak within `1e-12` of zero is `0` (no sign), its level the whole chord, so at `0.5` (the camber of a symmetric airfoil is rounding noise, and `argmax` placed it, with its sign, where the noise was largest: a NACA 0012 fit read 1.8e-15 at 4.4e-8 and, turned by 10°, -1.8e-15 at 0.0135). Step 8's parabola is written from its middle point, `y_j + B t + A t²` with `t = x - x_j`; in the coefficients of `x` its top was a difference of terms 1e7 times larger, which left rounding of 1e-10 in the maxima.]

`analysis.airfoil_shape(result)` = this on `scipy_curves(result)`, or `None` on any exception.

### 13.4 Resampling (`resample(curves, n_per_side=100, spacing="cosine")`)

1. `n_per_side < 2`: `ValueError("Need at least two points per side.")`; spacing other than `cosine`/`arc`: `ValueError("spacing must be 'cosine' or 'arc'.")`.
2. Chain arc table: per curve `arc_table(curve, 4096)`: `u = linspace(t[p], t[-p-1], 4096)`, cumulative trapezoid of `|C'(u)|`; concatenated with section ids and arc lengths offset by the previous totals (a section boundary appears twice). [Rust: the interior knots are added to `u`, and a step ending on a knot takes the speed there from the left (`left_derivatives`), so every step's speeds are those of the span it lies in. A step across a knot where the speed jumps (a vertex of a degree-1 curve) averaged two spans' speeds, off by up to 3.8e-4 of arc length on a five-leg polyline, and differently on the two sides of a mirror-symmetric one where rounding put a sample just before one knot and just after its mirror image.]
3. `(i, u_le, p_le) = leading_edge(curves)`; `s_le = interp(u_le, table u of section i, table s of section i)`.
4. `f` = `0.5(1 - cos(linspace(0, π, n)))` (cosine) or `linspace(0, 1, n)` (arc); arc positions `[f·s_le, s_le + f[1:]·(s_total - s_le)]`.
5. Evaluate each position: `idx = clip(searchsorted(s, value, "right") - 1, 0, len - 2)`; `frac = clip((value - s_idx)/(s_{idx+1} - s_idx), 0, 1)` (0 where the step is 0); parameter `u_idx + frac(u_{idx+1} - u_idx)` on the section of `idx`.
6. Overwrite: index `n - 1` with `p_le`, the first with the chain start, the last with the chain end. Result `2n - 1` points, Selig order.

### 13.5 Trailing-edge segment (`trailing_edge_segment(curves)`)

`start` = chain end (lower TE), `end` = chain start (upper TE). If `|end - start| <= 1e-12·max(1, max|start|)`: `None`. Else a B-spline of the first curve's degree `k` with knots `[0]*(k+1) + [1]*(k+1)` and control points `start + (i/k)(end - start)`, `i = 0..k` (a straight line).

`trailing_edge_gap(points_or_curves)`: for an array, `|first - last|`; for curves, `|chain start - chain end|`.

### 13.6 `fit_airfoil` (library convenience, unused by the application)

Signature: `fit_airfoil(points, tolerance=None, degree=5, *, le_continuity="G2", fix_leading_edge=True, sections=None, **kw)`.

`tolerance` defaults to `default_tolerance(points)`; if `tolerance < precision_floor(points)`, issue a warning `"Tolerance {tol:g} is below the rounding error of the data ({floor:g})."`; sections default to `split_at_leading_edge`; returns `fit_to_tolerance(sections, tolerance, degree, continuity=le_continuity, fix_junctions=fix_leading_edge, **kw)`.

`write_dat(path, points, name="airfoil", decimals=6)`: `"{name}\n"` then lines `f"{x: .{d}f} {y: .{d}f}"` joined by `\n`, final `\n`, ASCII.

---

## 14. Output formats

### 14.1 Airfoil `.dat` (`io.export_airfoil_data(path, coords, name=None, precision=None)`)

Empty `coords`: `ValueError("No coordinates to export.")`. `precision` defaults to 8, then `max(0, min(int(precision), 16))`. Create missing parent directories. UTF-8. If `name` is truthy, first line `_name_line(name)`. Then one line per point `f"{x:.{d}f} {y:.{d}f}"`. Every line, the last included, ends with `\n` `[D1]`.

### 14.2 Spline `.spline.dat` (`io.export_spline_data`)

Signature: `io.export_spline_data(path, degree, section_control_points, name=None, precision=None, section_knots=None, continuity=None)`.

1. Empty list or all sections empty: `ValueError("No control points to export.")`. Precision as 14.1.
2. `section_knots` default: open uniform per section. Count mismatch: `ValueError("Need one knot vector per section.")`. Any `len(knots) != len(ctrl) + degree + 1`: `ValueError("Knot vector length must be control points + degree + 1.")`.
3. Create parent directories; write UTF-8:

```
<_name_line(name)>                         (only if name is truthy)
# spline-fitter B-spline v2
# degree <int(degree)>
# sections <S>
# continuity <label> <label> ...           (only if continuity is non-empty)
# section 1 control_points <n_1>
# knots 1 <repr(float(k)) ...>             (space separated)
# section 2 control_points <n_2>
# knots 2 ...
<x y>                                      (section 1: all points)
<x y>                                      (each later section: all but its first point)
```

In this block, `<...>` is a value to fill in and the parenthesized text at the right of a line is a note, not file content; nothing follows the last value on a line. The lines of one section (`# section i ...`, then `# knots i ...`) are written for every section in order. Points use `f"{x:.{d}f} {y:.{d}f}"`. Every line, the last included, ends with `\n` `[D1]`.

**Reading** (`parse_spline_data(path)`, text via 3.1):

1. For each line, `text = line.strip()`; skip empty lines; the first non-empty line is `first_line`.
2. Lines starting with `#`: `words = text[1:].split()`; `degree <d>` (>= 2 words) sets the degree; `section <i> control_points <n>` (>= 4 words, word 2 `control_points`) records count `n` for section `i`; `knots <i> <v...>` (>= 3 words) records floats; `continuity <labels...>` (>= 2 words) records the list. Other comments are ignored.
3. Other lines: `parts = text.split()`; if `float(parts[0])`, `float(parts[1])` parse, it is a point; else if it is the first non-empty line, `name = _name_of_line(text)`.
4. Degree missing: from the file's basename by regex `\.deg(\d+)\.`; else `None`.
5. No counts: return `{name, degree, section_control_points: [all points], section_knots: None, continuity}`.
6. `expected = Σ counts - (#counts - 1)`. If `name` is empty, `len(points) == expected + 1` and `first_line` does not start with `#`: `name = first_line`, drop the first point.
7. Sections in ascending section number: the first takes `n` points; each later starts with the previous section's last point and takes `n - 1` more.
8. Points left over or missing: `ValueError("{path}: expected {consumed} control points, found {len(points)}.")`.
9. `section_knots` = the knot lists in section order when every counted section has one, else `None`.

### 14.3 CAD common rules (`bspline_varpro.export`)

- `curve_data(curve, scale)`: knots `t` as is; `n = len(t) - p - 1`; control points `c[:n]·scale` padded to 3 coordinates with zeros (1-D coefficients become one column); more than 3 dims: `ValueError("Only curves in 1 to 3 dimensions can be exported.")`.
- `closed(ctrl)`: `|ctrl_last - ctrl_first| <= 1e-12·max(1, max|ctrl|)`.
- Any non-finite value written: `ValueError("Cannot export non-finite coordinates or knots.")`.
- Units: `"mm"`, `"m"`, `"inch"`; else `ValueError("units must be 'mm', 'm', or 'inch'.")`.
- `write(path, curves, **kw)`: suffix (lower case) `.step`/`.stp` -> STEP with `name = kw.pop("name", path stem)`; `.iges`/`.igs` -> IGES likewise; `.dxf` -> DXF (a `name` keyword is discarded); else `ValueError("Unsupported export format {suffix!r}; use .step, .iges, or .dxf.")`. Written ASCII with `\n`; returns the path.

### 14.4 STEP AP214 (`to_step(curves, name="curves", scale=1.0, units="mm")`)

`real(v)`: `s = repr(float(v)).upper()`; if `s` has `E`: split into mantissa and exponent, add `.` to the mantissa if missing, result `mantissa + "E" + str(int(exponent))` (`1e-07` -> `1.E-7`, `2.5e+16` -> `2.5E16`, `1e+16` -> `1.E16`; Python's `repr` switches to exponent form below `1e-4` and from `1e16`); else append `.` if `s` has none (never the case for a float's `repr`, so `3.0`, `0.5`, `123.25` are written as is).

`string(text)`: `'` -> `''`, `\` -> `\\`, printable ASCII (32..126) kept, other characters up to U+FFFF -> `\X2\hhhh\X0\` (4 upper-case hex digits), above -> `\X4\hhhhhhhh\X0\`; wrapped in `'...'`. Each such character gets its own escape (`éé` -> `'\X2\00E9\X0\\X2\00E9\X0\'`).

Entities, numbered from `#1` in this order:

1. `APPLICATION_CONTEXT('core data for automotive mechanical design processes')`
2. `APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#1)`
3. `PRODUCT_CONTEXT('',#1,'mechanical')`
4. `PRODUCT({name},{name},'',(#3))`
5. `PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#4))`
6. `PRODUCT_DEFINITION_FORMATION('','',#4)`
7. `PRODUCT_DEFINITION_CONTEXT('part definition',#1,'design')`
8. `PRODUCT_DEFINITION('design','',#6,#7)`
9. `PRODUCT_DEFINITION_SHAPE('','',#8)`
10. length unit: `mm`: `(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))`; `m`: `(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.))`; `inch`: four entities `(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))`, `LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#mm)`, `DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)`, `(CONVERSION_BASED_UNIT('INCH',#factor)LENGTH_UNIT()NAMED_UNIT(#dims))` (the last is the length unit);
11. `(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))`
12. `(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())`
13. `UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#length,'distance_accuracy_value','confusion accuracy')`
14. `(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#unc))GLOBAL_UNIT_ASSIGNED_CONTEXT((#length,#angle,#solid))REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY'))`
15. `CARTESIAN_POINT('',(0.,0.,0.))`, `DIRECTION('',(0.,0.,1.))`, `DIRECTION('',(1.,0.,0.))`, `AXIS2_PLACEMENT_3D('',#origin,#z,#x)`
16. per curve `i` (1-based): one `CARTESIAN_POINT('',(x,y,z))` per control point (`real` values joined by `,`), then `B_SPLINE_CURVE_WITH_KNOTS({string(name + " " + i)},{p},(#pts...),.UNSPECIFIED.,{.T. if closed else .F.},.F.,({multiplicities}),({distinct knots as real}),.UNSPECIFIED.)` (run-length grouping of the knot vector by exact equality);
17. `GEOMETRIC_CURVE_SET('curves',(#curves...))`
18. `GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION({name},(#set,#placement),#context)`
19. `SHAPE_DEFINITION_REPRESENTATION(#9,#representation)`

(`{name}` is `string(name)`.) File lines: `ISO-10303-21;`, `HEADER;`, `FILE_DESCRIPTION(('B-spline curves'),'2;1');`, `FILE_NAME({string(name)},'{local time YYYY-MM-DDTHH:MM:SS}',(''),(''),'bspline-varpro','bspline-varpro','');`, `FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));`, `ENDSEC;`, `DATA;`, then `#k=<entity>;` for every entity, `ENDSEC;`, `END-ISO-10303-21;`, joined with `\n` and ending with `\n`.

### 14.5 IGES 5.3 (`to_iges(curves, name="curves", scale=1.0, units="mm")`)

- Unit flag and name: `mm` `(2, "MM")`, `m` `(6, "M")`, `inch` `(1, "IN")`.
- `ascii(text)`: NFKD-normalize, drop combining marks, replace characters outside 32..126 by `?`. `hollerith(text)`: `ascii(text)[:60]`; empty -> empty field, else `f"{len}H{text}"`. `real(v) = f"{v:.16E}"`.
- `extent = max over curves of max|ctrl|` (or 1.0 if 0). `stamp` = local time `%Y%m%d.%H%M%S`.
- **S section**: one record: `"B-spline curves written by bspline-varpro"` left-justified to 72 columns, `S`, sequence `1` right-justified in 7.
- **G section** fields, in order: `1H,`, `1H;`, `hollerith(name)`, `hollerith(name + ".igs")`, `hollerith("bspline-varpro")`, `hollerith("bspline-varpro")`, `32`, `38`, `6`, `308`, `15`, `hollerith(name)`, `1.0`, flag, `hollerith(unit name)`, `1`, `1.0`, `hollerith(stamp)`, `1.0E-07`, `real(extent)`, `` (empty), `` (empty), `11`, `0`, `hollerith(stamp)`. Every field but the last gets `,` appended; the last gets `;`.
- **Packing** (`lines(fields, letter, start, pointer="")`): limit 64 columns for `P`, 72 otherwise; append fields to the current text; when the current text is non-empty and adding the next field would exceed the limit, start a new record (fields are never split). `G` and `S` records: text left-justified to 72, letter, 7-digit sequence. `P` records: text left-justified to 64, the pointer right-justified in 8, `P`, 7-digit sequence.
- **Per curve `i`** (0-based): directory sequence `de = 2i + 1`; `planar = allclose(z, z_0)`; parameter fields `126`, `K = n - 1`, `p`, `planar (1/0)`, `closed (1/0)`, `1`, `0`, then each knot `real`, then `1.0` per control point, then each control point's `x, y, z` as `real`, then `real(t[p])`, `real(t[-p-1])`, then `0.0, 0.0, 1.0` if planar else `0.0, 0.0, 0.0`; commas and final `;` as for G. `P` sequence numbers continue across curves (first record of a curve: `p_start = (records so far) + 1`), pointer `str(de)`.
- **D records** per curve: `f"{126:>8}{p_start:>8}{0:>8}{0:>8}{0:>8}{0:>8}{0:>8}{0:>8}{'00000000':>8}D{de:7d}"` and `f"{126:>8}{0:>8}{0:>8}{#P records:>8}{0:>8}{'':>8}{'':>8}{('SPL' + str(i+1))[:8]:>8}{0:>8}D{de+1:7d}"`.
- **T record**: `f"S{1:7d}G{#G:7d}D{#D:7d}P{#P:7d}{'':<40}T{1:7d}"`.
- File: S, G, D, P records then T, joined by `\n`, final `\n`. Every record is exactly 80 characters.

### 14.6 DXF R2000 (`to_dxf(curves, scale=1.0, layer="0", units="mm")`)

- `$INSUNITS`: mm 4, m 6, inch 1.
- Layer name: forbidden characters are the 12 characters `<`, `>`, `/`, `\`, `"`, `:`, `;`, `?`, `*`, `|`, `=` and the backtick (U+0060). An empty name, a name with a forbidden character, or one with a code point below 32 raises `ValueError` with the text `Invalid DXF layer name {text!r}: it must not be empty or contain control characters or any of ` followed by those 12 characters in that order separated by single spaces, followed by `.`. Characters 127..U+FFFF become `\U+XXXX` (at least 4 upper-case hex digits); above U+FFFF `_`.
- A group is two lines: the code right-justified in 3 characters, then the value (`str`). Handles are upper-case hexadecimal from 1, in creation order.
- Body, in order:
  1. `0 SECTION`, `2 CLASSES`, `0 ENDSEC`.
  2. `0 SECTION`, `2 TABLES`, then tables. A table: `0 TABLE`, `2 <name>`, `5 <handle>`, `330 0`, `100 AcDbSymbolTable`, `70 <record count>`, (DIMSTYLE only: `100 AcDbDimStyleTable`, `71 0`), records, `0 ENDTAB`. A record: `0 <kind>`, `<handle code> <handle>` (5, or 105 for DIMSTYLE), `330 <table handle>`, `100 AcDbSymbolTableRecord`, `100 <subclass>`, `2 <name>`, `70 0`, extra groups. Tables in order: `VPORT` (none); `LTYPE` (`ByBlock`, `ByLayer` with `3 ""`, `Continuous` with `3 Solid line`; each `72 65`, `73 0`, `40 0.0`; subclass `AcDbLinetypeTableRecord`); `LAYER` (`0` and the layer if different; `62 7`, `6 Continuous`, `370 -3`; `AcDbLayerTableRecord`); `STYLE` (`Standard`: `40 0.0`, `41 1.0`, `50 0.0`, `71 0`, `42 2.5`, `3 txt`, `4 ""`; `AcDbTextStyleTableRecord`); `VIEW` (none); `UCS` (none); `APPID` (`ACAD`; `AcDbRegAppTableRecord`); `DIMSTYLE` (`Standard`; `AcDbDimStyleTableRecord`); `BLOCK_RECORD` (`*Model_Space`, `*Paper_Space`; `AcDbBlockTableRecord`). `0 ENDSEC`.
  3. `0 SECTION`, `2 BLOCKS`; for model space then paper space: `0 BLOCK`, `5 <h>`, `330 <record>`, `100 AcDbEntity`, (paper: `67 1`), `8 0`, `100 AcDbBlockBegin`, `2 <name>`, `70 0`, `10 0.0`, `20 0.0`, `30 0.0`, `3 <name>`, `1 ""`, `0 ENDBLK`, `5 <h>`, `330 <record>`, `100 AcDbEntity`, (paper: `67 1`), `8 0`, `100 AcDbBlockEnd`. `0 ENDSEC`.
  4. `0 SECTION`, `2 ENTITIES`; per curve: `0 SPLINE`, `5 <h>`, `330 <model space record>`, `100 AcDbEntity`, `8 <layer>`, `100 AcDbSpline`, if planar (`allclose(z, z_0)`) `210 0.0`, `220 0.0`, `230 1.0`; `70 <8 if planar else 0>`, `71 <p>`, `72 <#knots>`, `73 <#control points>`, `74 0`, `42 1e-10`, `43 1e-10`, `40 <repr(knot)>` per knot, then per control point `10`, `20`, `30` with `repr`. `0 ENDSEC`.
  5. `0 SECTION`, `2 OBJECTS`, `0 DICTIONARY`, `5 <root>`, `330 0`, `100 AcDbDictionary`, `281 1`, `3 ACAD_GROUP`, `350 <group>`, `0 DICTIONARY`, `5 <group>`, `330 <root>`, `100 AcDbDictionary`, `281 1`, `0 ENDSEC`, `0 EOF`.
- Header, written before the body: `0 SECTION`, `2 HEADER`, `9 $ACADVER`, `1 AC1015`, `9 $HANDSEED`, `5 <next unused handle>`, `9 $INSUNITS`, `70 <units>`, `0 ENDSEC`. The file is header + body lines joined with `\n`, final `\n`.

### 14.7 Merging, arc length and sampling

`arc_length(curve, a=None, b=None, quad_order=16)`: breaks = `unique([a, b] ∪ knots strictly inside)`; 16-point Gauss per break interval on `|C'|`.

`merge_curves(curves)`: one B-spline on `[0, 1]` reproducing a position-continuous chain.

1. All degrees equal, else `ValueError("All sections must have the same degree to be merged.")`.
2. `lengths_0 = arc_length(curve_0)`. For each junction `(a, b)`: `da = a'(end)·(a.t[-p-1] - a.t[p])`, `db = b'(start)·(b.t[-p-1] - b.t[p])`; `smooth = |da| > 0 and |db| > 0 and |da/|da| - db/|db|| < 1e-7`; `length_{s+1} = length_s · (|db|/|da| if smooth else arc(b)/arc(a))`. `bounds = [0, cumsum(lengths)/Σ lengths]`.
3. Per section: knots mapped affinely from `[t[p], t[-p-1]]` to `[bounds_s, bounds_{s+1}]`, first `p+1` set to `bounds_s`, last `p+1` to `bounds_{s+1}`; keep from index `0` (first section) or `p + 1` (others) up to the end (last section) or one before it (others); control points `c[:n]`; for `s > 0`, the previous section's last control point becomes the average of it and this section's first, and this section's first is dropped.
4. Concatenate; set the first `p+1` knots to 0 and last `p+1` to 1.
5. For each interior bound `u`, up to `p - 1` times: `remove_knot(merged, u)`; stop for this bound when it returns the curve unchanged.

`remove_knot(curve, u, rtol=1e-10)`: delete the first occurrence of `u`; sample `x` = unique union over the new spans of `a + (b-a)·0.5(1 - cos(linspace(0, π, 2p+3)))`; least-squares control points fitting `curve(x)` with the new knots; check at `linspace(t_new[0], t_new[-1], 20·len(t_new))`: if `max|candidate - curve| > 1e-10·max(1, max|curve(x)|)`, return the original; else set the candidate's first control point to the original first and its last to the original's control point at index `len(t) - p - 2`, and return it.

`sample(curve, n, spacing="cosine")`: `n < 2`: `ValueError("Need at least two samples.")`. `"parameter"`: `curve(linspace(lo, hi, n))`. Else fractions `cosine = 0.5(1 - cos(linspace(0, π, n)))`, `arc = linspace(0, 1, n)`, `half-cosine-start = 1 - cos(linspace(0, π/2, n))` (other: `ValueError("spacing must be 'cosine', 'arc', 'half-cosine-start', or 'parameter'.")`); parameters by interpolating the arc table (4096 samples) at `fraction·total`; first and last set to `lo`, `hi`.

---

## 15. Project file format 3 (`.splineairfoil`)

A project file holds the airfoils of a project and the runs and tolerance searches made on them. The application writes format 3 (`spline_airfoil_designer::project::v3`); it reads every format 3 file, and files of formats 1 and 2 (the Python application's 1.0.0 and the 1.x and 2.0.0 of releases 0.1 and 0.2), which it imports once into the model of format 3 (15.9). It writes no older format.

**The extension.** Projects are saved as `.splineairfoil` (`project::EXTENSION`). The Python application and the versions up to 0.2.1, named Airfoil Spline Fitter, saved them as `.asfproj` (`project::OLD_EXTENSION`); their content is the same, of whichever format, and they open as they are. Where the app tells a project from an airfoil by the file's name (files dropped, pasted, opened together, recent files, the command line, the browser's files) a project is a file of either extension in any case (`project::is_project_file`); a file chosen in File > Open project opens as a project whatever its name, by its content. The installers register both extensions as one file type for the app (`application/x-splineairfoil`; on Windows `SplineAirfoilDesigner.Project`). The macOS app declares the type `<bundle id>.project` but does not list it among its documents (`CFBundleDocumentTypes`) until it takes the Apple Event Finder opens a file with (1.1): it would start without the project, or say it cannot open the format. Save writes a project to the file it was opened from, an `.asfproj` file included: it makes no file of the new name in a place the user did not choose. Save project as proposes the new extension (19.16.3).

### 15.1 The file

- **Text.** UTF-8 and strict JSON (RFC 8259): one object, no comments, no trailing commas, no bare `NaN` or `Infinity`, nothing after it but whitespace. The writer writes no byte order mark, `\n` line ends and one `\n` at the end. A reader skips a leading byte order mark; bytes that are not UTF-8 are refused (`The file is not a project file: invalid utf-8 sequence of 1 bytes from index 40.`), on the desktop and in the browser alike.
- **Version and dispatch.** `"format_version": 3` is the first member: the version is a counting integer, written as a JSON integer. Files written before it was one have the text `"3.<minor>.<patch>"` (`"3.0.0"`), which is read as format 3 as well and kept as `read_version`; saving writes `3`. A file whose first member is a `format_version` of major 3 (the integer 3 or such a text) is read as format 3; another number there (`3.0`) is refused (`Head format_version: invalid type: floating point `3.0`, expected the integer 3 or a version text.`). Any other file (major 1 or 2, a first member that is something else, no version at all) goes to the reader of formats 1 and 2 (15.9), which takes members in any order and a file without a version as one of 1.0.0. That reader refuses a major 3 it finds elsewhere: `A project of format 3 must begin with its format_version.` A major above 3: `Project file version {v} is not supported. Please update the application.` (`4`, `4.0.0`); a version whose major is no number: `Project file version '{v}' is not valid.` Release 0.2 and the Python application read `3` (and `3.0.0`) as an unknown major and give their own `Project file version 3 is not supported. Please update the application.`
- **What changes the version.** A reader of format 3 reads every format 3 file and ignores keys it does not know. A key may be added to format 3 only where it is optional, its absence keeps the meaning it had, and a reader that ignores it misreads nothing it shows; what such a reader would misread needs version 4. A run's `transform` (15.4) is such a key: a reader that ignores it shows the run as fitted, its points and its curve together. Builds that wrote `"3.0.0"` read only a text there and refuse a file written `3` (`Head format_version: invalid type: integer `3`, expected a string.`), so none of them reads a transform it would drop. Unknown keys are not kept: saving drops them.
- **Shape.** The file nests the way the project is: an airfoil holds its outline, its runs and its searches, and a search holds its fits. There are no ids and no references between records but one, a search's `ended_on`, which names one of its own fits. In memory the project is flat (lists of airfoils, runs and searches, the runs and searches ordered by number); the reader flattens, the writer nests.
- **Layout, as written** (readers do not depend on it): line 1 is `{"format_version":3,`; each further member of the head on its own line; `"airfoils":[` on its own line; each airfoil's head (`name`, `file`, `decimals`, `points`) on one line ending with `"runs":[`; each run on its own line; `],"searches":[`, each search on its own line ending with `"fits":[`, each fit on its own line, then `]}`; the airfoil ends with `]}`, the list and the file with `]}`. Empty lists stay on their line (`[]`). Separators are compact, without spaces. The fixture `crates/spline-airfoil-designer/tests/fixtures/format3.asfproj` is a complete example, written byte for byte by the writer.

```json
{"format_version":3,
"created":"2026-12-07T10:12:40.118734+01:00",
"saved":"2026-12-07T11:02:13.903215+01:00",
"app":"0.3.0",
"platform":"Windows",
"next_run":6,
"next_search":2,
"airfoils":[
{"name":"NACA 0012","file":"naca0012","decimals":5,"points":[1.0,0.00126,...,1.0,-0.00126],"runs":[
{"number":1,"date":"...","settings":{...},"cut":{"junctions":[4],"corners":[]},"curve":{...},"outcome":{...},"history":{...},"report":{...}}
],"searches":[]},
{"name":"Wedge 10%","file":"wedge10","decimals":4,"points":[...],"runs":[
...
],"searches":[
{"number":1,"date":"...","settings":{...,"tolerance":0.0005,...},"cut":{...},"outcome":{...},"ended_on":5,"fits":[
{"number":4,"curve":{...},"outcome":{...},"history":{...},"report":{...}},
{"number":5,"curve":{...},"outcome":{...},"history":{...},"report":{...}}
]}
]}
]}
```

### 15.2 Head

Required, after `format_version` in any order (the writer's order is the example's):

| Key | Value |
|---|---|
| `created` | date (15.6) the project was made |
| `saved` | date of the last save, stamped by every save |
| `app` | version of the application that last saved it (`0.3.0`) |
| `platform` | where it last saved it: `Windows`, `Darwin`, `Linux` or `Web` (another system: its name); any string is read |
| `next_run` | integer >= 1: the number the next run takes |
| `next_search` | integer >= 1: the number the next search takes |
| `airfoils` | list of airfoils (15.3), may be empty |

### 15.3 Airfoils

| Key | Value |
|---|---|
| `name` | string: the first line of the `.dat` file, may be `""` |
| `file` | string: the file's stem, `""` for a pasted outline |
| `decimals` | integer in the `i32` range, no further limit (files of the library hold 15 and 18): the precision of the coordinates (3.6) [Rust: of `points` as they were loaded: the file's decimals, scaled with the points where Normalize scaled them (3.7)] |
| `points` | one flat list `x0, y0, x1, y1, ...` in Selig order: an even count, two points at least [Rust: as they were loaded (3.7): where the file has them, in its units, unless Normalize or Align placed them; any units and place are legal] |
| `runs` | list of runs (15.4), may be `[]` |
| `searches` | list of searches (15.5), may be `[]` |

`name`, `file`, `decimals` and `points` come before `runs` and `searches`, so that a run can be checked against its outline as it is read: `Airfoil 1: 'points' must come before 'runs'.` An airfoil has no id and no cut of its own; two airfoils of equal content are allowed (the window adds an airfoil it holds already only once, 19.16). [Rust: the same points and names, 19.16. A file loaded with other Normalize or Align choices has other points and is another airfoil; so is a file opened now in its own frame that a project written by the Python version or an earlier build, which normalized every file, holds normalized (every such file not already at unit chord, as one in percent, one of another chord or one whose leading edge was off (0, 0)): the project gets a second airfoil of that name, beside the first with its runs. The format does not record the choice and stays 3.] In memory each airfoil gets a key for the session (1, 2, ... in file order), which runs and searches name.

### 15.4 Runs

A run of an airfoil's `runs` is a fit of its own. Keys, in any order:

| Key | Required | Value |
|---|---|---|
| `number` | yes | integer >= 1 (15.6) |
| `date` | yes | date of the fit |
| `settings` | yes | the settings as they were set (below) |
| `cut` | no | where the outline was cut for the fit; absent: not known (only the import makes such a run) |
| `curve` | yes | the fitted curve |
| `transform` | no | Normalize and align to curve of this run (19.16): `{"nose": [x, y], "trailing_edge": [x, y]}`, the chord of its curve, in the units of the airfoil's points, on which it is shown: the similarity that puts `nose` on (0, 0) and `trailing_edge` on (1, 0) (`Chord::place`, 13.2) maps its curve and its points wherever they are shown, measured or exported. Two finite points that are not one (`... run 2 transform: its nose and trailing edge are one point.`, `... must be finite points.`). The curve, the cut and the report stay as fitted, in the airfoil's frame. Absent: shown as fitted |
| `outcome` | yes | how the solve ended |
| `history` | no | the loss history; absent: none |
| `report` | no | the measurements of the curve; absent: not measured |

**Settings**: one flat object, the values set in the side bar, never rewritten as fitted. Keys: `optimizer` (`"gn-varpro"` or `"direct-lsq"`); `degree`, `control_points` (per section) and `sections` (integers >= 1); `continuity` (a string `G0`..`G3` or `C0`..`C3`: geometric or parametric, then the order); `per_junction` (optional: exactly `sections - 1` such strings, which take the place of `continuity`; absent: none); `corners` (bool, `split_at_corners`, 5.4); `bezier` (bool); `smoothing` (number, the weight of the curve's bending, 8.4; stored as it was set, never rescaled: a value stored before 0.3, in a file of format 1 or 2, meant something else, the scaled weight of that time, so a run refitted with its stored value gets a differently smoothed curve); `optimize_junctions` (bool, `optimize_le_position`); `parameterization` (`"centripetal"` or `"arc_length"`); `tolerance` (optional, a number > 0; absent: a fixed count) [Rust: in chords of the airfoil, 12.3 [Rust]]; `tolerance_metric` (`"max_deviation"` or `"rms_deviation"`, always written, since a report's tolerance echoes it); `knots` (`"uniform"` or `"free"`); `min_knot_gap` (number). The settings must pass the validation of 5.4 and 5.5. Any other value is an error at its place, never a silent default. A run with a tolerance is legal: it is a tolerance fit of a project before searches (1.0, 1.1), which the application no longer makes.

**Cut**: `{"junctions": [...], "corners": [...]}`, and `"layout": [...]` only for cuts imported from projects of builds that cut the outline at its corners themselves (4.2). `junctions` are the junctions' places (4.1, 4.2) in order along the points: a junction on a point is its index, in `1 ..= N - 2` for `N` points; a junction inserted between two points (where two tie for it) is `{"after": i, "point": [x, y]}`, between `points[i]` and `points[i + 1]` (`i` in `0 ..= N - 2`), two points that are not one (as a fit finds a shared junction point, equal to `1e-12` of the outline's extent, 4.2: the sections would share it, and the fit, the report's indices and the RMS would count it so), at the point `(x, y)`, two finite numbers (not NaN or infinite). Their orders (`2·j` for index `j`, `2·i + 1` for an inserted one) are strictly increasing. Section `k` runs from where junction `k - 1` is to where junction `k` is (from point 0, to point `N - 1`): neighbours share a point junction, and at an inserted junction one ends on `points[i]` and the next starts on `points[i + 1]`, both fitted to end on the inserted point, which is none of the airfoil's points (4.2). The cut of NACA 0012 of 81 points a side without its nose point into two sections is `{"junctions":[{"after":79,"point":[8.48373915311848e-6,0.0]}],"corners":[]}`. Wrong entries are refused at their place (`Airfoil 1 (naca0012), run 1 cut: junction 1 is inserted after point 8, not inside an outline of 9 points.`, `... cut: junction 1 is inserted at a point that is not finite.` (`NaN`, `Infinity` and `-Infinity` alike), `... cut: junction 1 is inserted between points 3 and 4, which are one point.`, `... cut.junctions.point: invalid length 1, expected two coordinates.`, `... cut.junctions: invalid type: string "4", expected a point index or an inserted junction.`). `corners` are those junctions that sit on a corner of the data, by index: a strictly increasing subset of the point junctions (an inserted junction is never a corner), `[]` when `settings.corners` is false. `layout` is as long as `junctions`, each entry an integer or `null`: the integers strictly increasing and below the layout's junction count, `null` only on a corner. Absent, it is `0, 1, ...`, so `len(junctions) = settings.sections - 1`. The cut gives the run's seams (4.2): corner = listed in `corners`, layout = the entry. The stored indices are the record: they are never cut again on reading and never compared with a new cut.

**Fitted continuity** (derived, never stored): `fitted_junctions(settings, seams)` (`optimize::fitted_junctions`), the function the fit itself sets its junctions up with (11.2), so a label and the fit cannot disagree. For VarPro it is `seam_specs(seams)` (5.4): `G0` (`C0`) on a corner, else the continuity of the junction's layout index. For Direct LSQ it is `C0` on a corner, else `C{order}` of the continuity: Direct LSQ joins with parametric continuity (10). Without a cut it is `junction_specs()` of the settings. The run table's Per junction column, the info box and the continuity line of a spline file show it (19.16.6, 19.17.1, 14.2), where it has one label per junction of the curve.

**Curve**: `{"degree": d, "points": [[x0, y0, x1, y1, ...], ...], "knots": [[...], ...]}`, one flat list of control points per section, each section more than `d` points. `knots` is optional: absent, every section has `open_uniform_knots(d, n)` (2.1), bit for bit; present, one vector per section of length `n + d + 1`, which the curve must accept (8.1). The writer leaves `knots` out exactly when every section's vector is open uniform bit for bit, and otherwise writes all of them. A run's `curve.degree` equals `settings.degree`. With a cut the curve has `len(junctions) + 1` sections; without one it has as many as it has (an imported curve keeps them whatever its settings cut now).

**Outcome**: `error` (the final RMS error of the solve), `iterations`, `evaluations`, `seconds` (its own time), `converged` and `cancelled` are required; `rms_error` is written only when it is not bitwise `error` (only Python-era runs differ); `message`, the fitting library's message, only when not empty.

**History**: `{"error": [...], "seconds": [...], "iteration": [...]}`, lists of equal length; `iteration` is written only when the numbers are not `1, 2, ..., n` (AG 25's runs count from 0).

**Report**: every measurement of the curve on its own cut, as the fit made them (12.3), so the run table sorts and filters by them and a run's report shows at once on opening (measuring them takes minutes of work for a library). A measure is taken once: one the file holds is shown and kept as it is, never taken again; one it lacks (a file written before the measure was kept, or an import, 15.9) is measured, in the background once the project is open and, for a run shown before that, when it is shown (`Report::complete`). There is no version number for this: what is absent is not measured. `max_deviation`, `rms_deviation` and `section_max_deviation` (one per section) are required; `worst_point` is optional (absent: not measured, as in a report written before it was, or no deviation is a number), an integer: the index of the point of `max_deviation` among the airfoil's `points` (12.3), below their count (`Airfoil 1 (naca0012), run 1 report: 'worst_point' is point 9, not one of an outline of 9 points.`); its x and its side are not stored, as they follow from the points (`side_of`, 4.1); `fairness` is optional (absent: not measured, a curve of degree < 2) and is `{curvature_extrema, inflections, roughness, max_curvature_slope, max_curvature, leading_edge_radius, junctions: {gap, tangent_angle_deg, curvature_jump, curvature_slope_jump, curvature, curvature_slope}}`, `inflections` optional (an integer; absent: not counted), the junction lists column-wise with `sections - 1` numbers each; `curvature` and `curvature_slope` (the junctions' sizes, 12.3) are optional together (absent: not measured; written when every junction has its size, so never for one section; one without the other is refused, `Airfoil 1 (naca0012), run 1 report: 'fairness.junctions.curvature' comes without 'curvature_slope'.`); `shape` is `{max_thickness, max_thickness_x, max_camber, max_camber_x}`, `null` when the curve was measured and is not an airfoil, absent when it was never measured. A file of format 3 written before 0.3's last measures (the inflections, the junctions' sizes, the worst point) were kept holds its other measures as they were taken then, and they stay. [Rust: every length of `report` and `outcome` (`error`, `rms_error`, the `history` errors) is in chords of the airfoil, the curvature measures scaled with it (12.3 [Rust]); of an airfoil at unit chord, as the airfoils of every project of the Python version were, they are the values as measured, so such projects read as before.] What the report echoes of the fit is not stored but filled in on reading as the fit fills it: the control point counts, the interior knots, the degree, the tolerance and its metric (of the run's settings; of a fit, its search's), and the precision floor of the airfoil's decimals (12.3) [Rust: in chords of the airfoil].

### 15.5 Searches and fits

A search of an airfoil's `searches` is a tolerance search (11.3) with the fits it kept. Keys, in any order: `number`, `date`, `settings` (as set, the start count and degree, with a `tolerance`: `Airfoil 2 (wedge10), search 1 settings: it has no tolerance.`), `cut` (optional, as a run's; its fits' cut), `outcome`, `ended_on` (optional) and `fits` (a non-empty list: `... search 1: it has no fits.`).

- `outcome`, as the search measured it: `met`, `cancelled` (bools), `control_points` (the count per section it ended on), `max_deviation`, `fits` (how many fits it ran: as many as are stored or more, since the batch conversion of earlier versions kept one), `evaluations`, `seconds`; optional `deviation` (the tolerance metric's value on the fit it ended on; absent in imported searches) and `message` (its own message, absent when empty).
- `ended_on`: the number of one of its own fits, the one it ended on (`... search 1: it did not end on one of its fits.`). Absent: that fit was deleted (19.16.6); the search's row then shows its last fit.

A fit has `number`, `curve` and `outcome` (required) and `settings`, `transform`, `history` and `report` (optional), as a run's. Its airfoil, date and cut are its search's. Absent `settings` are those the search gave it: the search's settings with `control_points` the largest section count of its curve, `degree` the curve's degree and no `tolerance`. The writer leaves them out exactly when they are those, field for field (floats bit for bit); only imported fits differ. A fit's own settings are held to its search's cut as a run's settings are to the run's cut (4.2, 15.4): a corner only where they look for corners, and, where the search writes the cut without `layout`, `sections` one more than the cut's junctions (`Airfoil 2 (wedge10), search 1, fit 4 cut: it has 0 junction(s) and no layout, but 3 sections have 2.`); the fit's `curve.degree` equals their `degree`. A fit's curve has the sections of its search's cut, and fits are written in ascending number.

### 15.6 Keys, numbers and dates

- **Optional keys and nulls.** One rule for the whole format: an optional key is left out when it has its stated default (open-uniform knots, iterations `1..n`, `rms_error` equal to `error`, a fit's settings equal to those its search gives it), or no value where no default is stated (no cut known, no transform, no history, no report, no worst point or inflection count measured, no message). `null` is written in exactly two keys, where it means "measured, and there is no value": `fairness.leading_edge_radius` and `shape`; besides, an entry of an imported cut's `layout` is `null` for a corner beside the layout's junctions. A reader refuses `null` in every other key that format 3 defines; the value of a key it does not know (15.1, what changes the version) may be any JSON value, `null` included, and is only checked to be well formed. A key named twice in an object of the format (the head, an airfoil, a run, a search, a fit and every object within their keys) is an error (`... run 1 settings: duplicate field `bezier`.`), also a key the reader does not know (`... run 2: duplicate field `x`.`); inside the value of a key it does not know, a key named twice is not looked for.
- **Numbers as ids.** A run number (runs of their own and fits together) is unique in the project and below `next_run`; a search number unique among the searches and below `next_search`. A new run or search takes the counter's number and the counter goes up, so a number of a deleted item is never given again, also after reopening. At the counter's end (`u32::MAX`) no number is given and the action fails with a message. The order of runs and searches in the file has no meaning; the model orders them by number.
- **Integers** are JSON integers, without a fraction or an exponent: `6.0` is refused where an integer is required.
- **Floats** are any JSON number, or exactly one of the strings `"NaN"`, `"Infinity"`, `"-Infinity"` `[D2]` (the sign and payload of a NaN are not kept). No float is held to a finiteness rule stricter than the older formats, so a diverged fit still saves. The writer writes finite floats in their shortest round-trip form (`1e-7`, `0.001`, `1.0`, `-0.0`) and non-finite ones as those strings, never as `null`; the reader parses every float to the same bits, so every run reopens bit for bit.
- **Strings** use the minimal JSON escapes; other characters, also outside ASCII, are written as they are.
- **Dates** made now are local time with the UTC offset and six fraction digits: `2026-12-07T10:13:02.114502+01:00`. Dates imported from formats 1 and 2 keep their text, which has no offset, and are taken as local time. The run table's Date column sorts by the instant a date names (19.17.1).

### 15.7 Reading

The reader (`v3::ProjectReader`) reads in steps, one unit a step: a member of the head, a member of an airfoil's head, a run, or a search with its fits. A unit is found by a scan that looks only at brackets and strings, so where the lines break does not matter, and is decoded once from its own slice into typed records. The progress is the share of the bytes read. The reader checks each unit as it comes, against its airfoil's points where it is a run or search, and stops at the first error in the order of the file; nothing is opened then. Within a unit, a value of the wrong type is found first wherever it is, then the checks of its number, settings, cut, curve, history and report, in that order. At the end the numbers are held to `next_run` and `next_search` (the head may give them after the runs). A format-3 file is never repaired, renumbered or shortened on reading.

It checks: JSON well formed; types, names and strict integers; duplicate keys; required keys; the settings validated; the cut against the outline's point count and the settings; the section counts; every section a curve of its knots (`section {k} is no curve of degree {d} (...)`); the lengths of the history's and the report's lists, then the report's `worst_point` among the airfoil's points; a search's tolerance; non-empty fits; `ended_on` among the search's own fits; unique numbers; numbers below the counters.

Errors name their place, following the nesting:

| Place | Example |
|---|---|
| `Head` | `Head: missing field `airfoils`.`; `Head next_run: invalid type: floating point `6.0`, expected a whole number.` |
| `Airfoil {i}`, then `Airfoil {i} ({name})` once its head is read (`{name}` as the run table names it, 4.3) | `Airfoil 2 points: invalid length 17, expected an even number of coordinates.` |
| `Airfoil {i} ({name}), run {n}` and a part: `settings`, `cut`, `curve`, `outcome`, `history`, `report`, with the keys down to the value | `Airfoil 1 (naca0012), run 2 settings.degree: invalid type: floating point `3.0`, expected a whole number.`; `Airfoil 1 (naca0012), run 1: another run has number 1.`; `...: number 7 is not below next_run.` |
| `Airfoil {i} ({name}), search {n}` | `Airfoil 2 (wedge10), search 1: it did not end on one of its fits.` |
| `Airfoil {i} ({name}), search {n}, fit {m}` | `Airfoil 2 (wedge10), search 1, fit 4 cut: it has 0 junction(s) and no layout, but 3 sections have 2.` |

A run, search or fit whose number cannot be read is named by its place in its list (`Airfoil 1 (naca0012), 2nd run number: ...`). A text that is not JSON gives serde's words with the line and column in the whole file: `The file is not a project file: EOF while parsing a list at line 20 column 2.`; a text without an object, `The file is not a project file: it holds no project.` The window puts `Failed to load project: ` before every error (19.16.2).

### 15.8 Saving

The writer (`v3::ProjectWriter`) saves in steps, a unit a step (the head, an airfoil's head, a run, a search with its fits), from a copy of the project's lists taken when the saving begins: the lists hold their records behind shared pointers, so the copy is cheap, and what happens to the project meanwhile (a fit that ends) is not in the file. Saving first stamps `saved`, `app` and `platform`. Each unit is checked with the reader's own checks before it is written; one that fails stops the save with `Save failed: {place}: {problem}.` (also `... fit 2: its date is not its search's.` and `... its cut is not its search's.`), and nothing is written, so the application never writes a file it would refuse. The progress is the share of the project's weight written (a unit weighs the floats it holds, and 8). The bytes go to a sink in chunks of about 1 MB; the whole text is never held.

- **Desktop** (`project::FileSink`): a read-only target is refused before anything is written (`Save failed: {path} is read-only.`). The chunks go to a temporary file `.{name}.XXXXXX.tmp` beside the target (of a long name, its first 64 bytes); at the end it is synced to disk, given the target's permissions and renamed over the target in one step. A cancelled or failed save removes the temporary file and leaves the target as it was, or absent.
- **Browser, Chrome and Edge** (File System Access API, `web/fs.js` `beginSave`, `writeChunk`, `endSave`, `abortSave`): the chunks go to the file's writable stream, which takes the file's place only when it is closed at the end; Cancel aborts it, and a file saved over stays as it was. Save as asks for the place before anything is written, while the click still allows the picker. Chrome and Edge empty a file chosen in the picker when it is chosen, so a Save as cancelled after that leaves it empty, and the status line says so. At most two chunks wait in the page's memory for the file.
- **Other browsers**: the chunks are gathered as the parts of a download, offered only when the bytes are complete.

### 15.9 Formats 1 and 2: the import

Files of formats 1 and 2 are read by the reader of release 0.2, unchanged but for two points: a file without `format_version` is of format 1.0.0, as the Python application's reader took it (release 0.2 took it for 2.0.0), and the settings are left as they were stored (release 0.2 rewrote them as fitted, 5.4). The import (`project::import`) then builds the project of format 3 from what was read, an airfoil with its runs and searches a step; the progress is 0.85 of the share of the file read, then 0.15 of the share of airfoils converted, and Cancel gives either up. The import says what it changed in warnings, which the window adds to the status line (and prints).

**The older files.** Format 1 (Python, and the Rust 1.1 and 1.2) has one `airfoil` (`coordinates` as point pairs, `junction_indices`, the copies `sections` and `num_sections`, `filename`, `name`, `precision`) and `optimization_runs`, each with a `run_id`, `number`, `timestamp`, `spline_config` (`num_control_points`, `num_sections`, `continuity`, `geometric_continuity`, `junction_continuity`), `optimization_config` (`smoothing_weight`, `optimize_le_position`, `knot_placement`, ...), `result` (`final_error`, `num_iterations`, `num_evaluations`, `elapsed_seconds`, `section_knots`, `report`, `rms_error`), `loss_history` (records `iter`, `error`, `time`) and `section_control_points`; 1.2 adds `tolerance_searches` (`search_id`, `number`, the search's settings and outcome, `result_run`, the run it ended on) and a run's `search`. Format 2.0.0 (releases 0.1 and 0.2) has `airfoils`, each with an `airfoil_id` and its `junction_indices` (and, cut with corners looked for, `split_at_corners`, `corner_junctions`, `layout_junctions`, `layout_sections`, `section_points`), a run's and a search's `airfoil`, and the loss history as three lists. The reader keeps its rules for them:

| Field | Rule |
|---|---|
| control points | `[[x, y] ...]` per section; shared by the run and its result |
| `degree`, `num_control_points`, `continuity` | required |
| `continuity` | `G0..G3` case-insensitive; anything else is `G1`, with the warning `Run {n}: continuity '{c}' is unknown; it is now G1.` (`Search {n}: ...`) |
| `geometric_continuity` | if absent: `str(continuity_type).upper() == "GEOMETRIC"` (absent: false) |
| `num_sections` | default 2 |
| `junction_continuity` | default `()` (then validated by `SplineConfig`) |
| `split_at_corners` | default false |
| `bezier` | default false |
| `optimizer` | required; matches a value (lower-cased); retired names: `hierarchical-lsq` -> VarPro, `constrained-lsq` -> Direct LSQ, `orthogonal-lsq`, `param-opt`, `bfgs`, `slsqp`, `l-bfgs-b`, `cg`, `tnc`, `powell`, `nelder-mead`, `cobyla`, `de`, `da`, `bh` -> VarPro, warning `Optimizer '{name}' was retired; showing the run as {display name}.`; unknown -> VarPro, warning `Optimizer '{name}' is unknown; showing the run as {display name}.` |
| `smoothing_weight` | default `1e-3`; a tolerance run of a file before 1.1 was fitted with `1e-7`, which it gets. Kept as stored, not rescaled: it is of the scaled weight of that time (8.4), so a run refitted with it gets a differently smoothed curve |
| `optimize_le_position` | default false |
| `parameterization` | default `"centripetal"` |
| `tolerance` | default `null` |
| `tolerance_metric` | default `max_deviation` |
| `max_points_per_section` (`[D21]`), `custom_parameters`, `fairing`, `metric`, `seed`, `smoothing_factor`, `early_stop_patience`, `relative_tolerance`, `max_iterations`, `early_stopped`, `continuity_type`, `eval` and other unknown keys | ignored |
| `knot_placement` | default `"uniform"` when the run has no tolerance, else `"free"` |
| `grow_control_points` | not kept: a tolerance run or search that grew, or one of format 1 that does not say (Python's default with a tolerance), started from the fewest control points, and its `num_control_points` becomes `minimum_control_points()` of its settings (`[D7]`) |
| `min_knot_gap` | default `0.001`, the value fits used before the setting existed `[D22]` |
| result `final_error`, `num_iterations`, `num_evaluations`, `elapsed_seconds` | required |
| result `converged` / `cancelled` | default true / false |
| result `section_knots`, `report`, `rms_error` | default `null` |
| loss record | `iter`, `error` required; `time` default 0.0 |
| `run_id`, `timestamp` | required |
| `number` | default 0; a run or search without a number gets the next after the largest |
| airfoil `coordinates`, `junction_indices` | required; `filename`, `name` default `""`, `precision` default 6; two points at least, else `'coordinates' holds fewer than two points`; the junctions must split the coordinates (strictly increasing, `1 <= J <= N - 2`), else `the junction indices do not split the coordinates`; the stored `sections`, `num_sections` and `result.degree` are not read `[D17]`. The place of an airfoil's error is `Airfoil` in format 1, which has one (`Airfoil: the junction indices do not split the coordinates.`), and `Airfoil {i}` in format 2 |
| airfoil `split_at_corners` (format 2) | default false: every junction is one of the layout, in order, and the airfoil was cut into `len(junction_indices) + 1` sections without corners. When true: `corner_junctions` (a bool per junction, else `'corner_junctions' holds something other than true or false`), `layout_junctions` (an index or `null` per junction) and `layout_sections` are required and give the seams (4.2) and a cut of `layout_sections` sections with corners looked for; `section_points` default 0. Lists of another length than `junction_indices`, a junction that is neither a corner nor of the layout, or layout indices not increasing or not below `layout_sections - 1`: `the corner and layout junctions do not describe the junction indices` |
| non-finite numbers | the strings `"NaN"`, `"Infinity"`, `"-Infinity"` and, in older files, the bare tokens |

Its errors name `Run {i}`, `Search {i}`, `Airfoil {i}` and `Metadata` as before (`Run 1 spline settings: the 'degree' field is missing.`); a run naming an airfoil the file does not hold, and two airfoils of one id, are errors.

The import has two refusals of its own, named at the places of format 3 (15.7). A run or fit whose curve is not a curve of its knots, which format 3 refuses (15.7), fails the import, as it failed the opening in release 0.2 (`Run {i}: ...`), now named as format 3 names it: `Airfoil {i} ({name}), run {n} curve: ...` and `Airfoil {i} ({name}), search {s}, fit {n} curve: ...` (`Airfoil 1 (naca0012), run 1 curve: section 2 is no curve of degree 3 (...).`). A run or search that has to be numbered anew when the largest number of a project (`u32::MAX - 1`) is given already fails with `Run {n}: the project has no number left to give it.` (`Search {n}: ...`), `{n}` its number in the file.

**The conversion.**

- Airfoils become outlines in file order, `precision` their `decimals`. Airfoils of equal content stay apart.
- Each run gets the cut it was fitted on, by the rule format 2 itself used, applied once and never guessed: (a) the cut its airfoil kept, when that was cut for the run's section count and corners into as many junctions as the curve has (a corner cut of a build that cut at corners itself keeps its seams, written as `layout`); else (b) the cut its settings make today by format 2's rule, which of points that tie for a junction takes the first listed (4.1, 4.2; `geometry::cut_into_sections_by` with `Ties::First`), when that has as many junctions as the curve; else (c) none, with the warning `Run {n}: the file does not tell how its airfoil was cut for it; it is drawn on the cut of its settings.` A search gets the cut of the fit it ended on, else of its first fit.
- Settings are taken as stored (after the migrations above); runs of 2.0 files written since they saved the continuity as fitted keep that as their set value. Smoothing values are kept as written.
- Numbers are kept. One that appeared before is given anew after the largest: `Run 12 appeared twice; the later one is now run 1180.` (`Search ...`); one too large for a project likewise (`... has a number too large for a project; it is now run {m}.`).
- `final_error` becomes `error`; a `null` `rms_error` becomes `error`. Missing knots become open uniform. The loss history keeps its numbers where they are not `1..n`. A report keeps its deviations; its curvature measures and its shape are left out (absent: not measured), as formats 1 and 2 took them otherwise than format 3's are taken (each section's extrema on its own, 12.2; one side's leading-edge radius, 13.2; the shape from the horizontal through the trailing edge, 13.3): of the library's 12,407 runs 3,675 counted other extrema, 11,396 had another leading-edge radius and 10,044 another camber. Formats 1 and 2 store neither the worst point nor the inflections. Everything left out is measured once the project is open (15.4), and a save keeps it. Its echoes are filled in again (a Python-era precision floor can change in its last digit). Dates keep their text.
- A tolerance run of formats 1.0 and 1.1 stays a run with a tolerance; no search is made up for it.
- The runs naming a search become its fits, by number, on the search's airfoil (that of its first run). Repairs, each with a warning: `Run {n} names a search the file does not hold; it is now a run of its own.`; `Search {n} has no fits; it is left out.`; `Run {n} was a fit of search {s} on another airfoil; it is now a run of its own, without its search's tolerance.` (`... on another cut; ...`); `Search {n} ended on a fit it does not hold; it shows its last fit.` (its `ended_on` is then absent). Fits keep their stored settings, written only where they differ from those the search gives them; they take the search's date. A search's outcome is taken as stored, without `deviation`.
- `created` is kept and `saved` is the file's `modified`; `app` and `platform` are filled in by the next save. `next_run` and `next_search` are one more than the largest number.
- The version read is kept for the session: saving over a file of format 1 or 2 asks first (19.16.3).

The user's files take the rules above without a warning: the 96 MB airfoil library (12,407 airfoils and runs) and its 137 MB tolerance companion take (a) for every run, AG 25 (1,171 runs) (a) for 976 runs and (b) for its 195 one-section runs, with only the notices of its retired optimizers; each cut equals the cut its settings make by format 2's rule. In format 3 the library imports to 50.3 MB (its reports' curvature measures and shapes left out, as above) and saves to 57.8 MB once measured, its reports whole (the junctions' sizes and the worst points added); it was 56.6 MB when the import kept them. The tolerance file (81.4 MB) and AG 25 (35.9 MB, from 104 MB) were measured with that earlier import. Measuring the library takes 48 s in the core's import test, on 12 threads (540 s of work, most of it the shapes); in the window, on the cores less one, see 19.17.1.

There is no `get_run_summary` `[D6]`: nothing called it, and the explorer's run details (19.16.6) show the same facts.

---

## 16. Batch output naming (`gui/batch.py`)

[Rust: `spline_airfoil_designer::naming`. Both File > `Save spline (.spline.dat)...` (19.15.2) and File > `Save splines of the selected runs...` (19.15.6) name files with `output_name(stem, run's spline settings, run's optimization settings, false, frame)`, `stem` = `file_stem(the airfoil's file name or name, "airfoil")`, the tolerance written as its number, and `frame` Normalize and Align both for a run transformed by Normalize and align to curve (its file is written on its unit chord), else neither. Every active setting is written uniformly regardless of whether it equals a default (`deg`, `n`, `s`, junction continuity when `s > 1`, `bezier` for tolerance Bezier searches, `corners`/`no-corners`, `varpro` or `lsq` with parameterization, `tol` + `max`/`rms` when in tolerance mode, `knots-uniform` or `knots-free` + `gap`, `smooth` for VarPro, `free-le` when junctions are free, and `normalized`/`aligned`). Names taken twice among files saved together are numbered (`naming::numbered`): the second `{stem} (2).spline.dat`, the third ` (3)`, skipping any name already taken, case-insensitively.]

Reference settings `[D7]`: the model defaults, `SplineConfig()` (degree 5, 25 control points [Rust: 10], 2 sections, G3 geometric) and `OptimizationConfig()` (VarPro, uniform knots, no growth, centripetal, smoothing 1e-3 [Rust: 5e-12], no tolerance, junctions pinned). A setting appears in a name exactly when it differs from its default; the rules below spell that out.

`num(v)`: if `v != 0` and `|v| < 1e-2`: `mantissa, exponent = f"{v:.2e}".split("e")`; result `mantissa.rstrip("0").rstrip(".") + "e" + str(int(exponent))`; else `f"{v:.3g}"`. Examples: `1e-4`, `2.5e-5`, `1e-3`, `3.33e-7`, `0.0123`, `0.5`.

`output_name(stem, config, opt, auto_tolerance=False)`: parts, joined by `.`, then `.spline.dat`:

1. `stem`, `deg{p}`.
2. `n{n}` when (`opt.tolerance is None` or not `opt.grow_control_points`) and `n != 25`. [Rust: when `n != 10`, the default count (5.4).]
3. `s{S}` when `S != 2`.
4. `specs = junction_specs()`; when non-empty and not all equal to `"G3"`: `"-".join(specs)` if they are not all equal, else the single spec. [Rust: then `bezier` when `bezier` is set and `opt.tolerance` is not `None` (a fixed-count Bezier fit is the fit its `deg` and `n` name), then `no-corners` when `split_at_corners` is false (`corners` if it were true against a false default).]
5. When the optimizer differs from VarPro: `lsq` for Direct LSQ (else the value); then, still only in that case, the parameterization with `_` -> `-` when it is not `centripetal`.
6. When `tolerance` is not `None`: `tol-auto` if `auto_tolerance` else `tol{num(tolerance)}`. [Rust: the tolerance in chords of the airfoil (12.3 [Rust]).]
7. `knots-{placement}` when not `uniform`; then `gap{num(min_knot_gap)}` when the placement is `free` and `min_knot_gap != 0.05` `[D22]`.
8. `grow` when `grow_control_points` is true. [Rust: no such part.]
9. `smooth{num(w)}` when `w != 1e-3`.
10. `free-le` when junctions are free. (No parts for the retired fields `[D6]`, and no `sub{m}` part `[D21]`.)
11. [Rust: `normalized` when the file is read with Normalize, then `aligned` with Align (3.7; `output_name`'s `frame`), so the name of a file read where it has the airfoil, the default, is as it was, and other choices give other names (`naca0012.deg5.normalized.aligned.spline.dat`).]

Examples: section 21 item 8.

---

## 17. Optimizer logs (`optimization/run_log.py`)

Log files are opt-in `[D11]`. The loss history of every run is already kept in the project (15.4) and shown in the loss plot; the source also wrote a CSV file for every fit into the checkout or the home directory, with no limit and no way to turn it off.

`OptimizerErrorLogger(run_name="unnamed", log_dir=None)`: `start_time = now`; `log_dir = log_dir or default_log_dir()` (may be `None`). `log(iteration, evaluation, error, elapsed=0.0)` appends to four lists; the lists feed the loss plot and the run's loss history whether or not a file is written.

`default_log_dir()`: `SPLINE_FITTER_LOG_DIR` [Rust: `SPLINE_AIRFOIL_DESIGNER_LOG_DIR`; when that is unset or empty, `SPLINE_FITTER_LOG_DIR`, so a folder set for the versions up to 0.2.1 still gets the logs] if set and non-empty, else `None`. There is no fallback directory and no `DEFAULT_LOG_DIR` class attribute.

`save(optimizer_key="unknown", extra_info="")`:

1. No records, or `log_dir` is `None`: return `None`.
2. Create the directory (`exist_ok`); an `OSError` prints `Failed to save optimizer log: {e}` and returns `None`.
3. Stem `"{start:%Y%m%d_%H%M%S}_{sanitize_filename(run_name)}_{optimizer_key}"`; path `<stem>.csv`, else `<stem>_2.csv`, `_3`, ... (first not existing); open with exclusive creation, UTF-8.
4. Content, each line ending with `\n` `[D1]`: `# Optimizer Error Log`, `# Run: {run_name}`, `# Optimizer: {key}`, `# Start Time: {start ISO}`, `# Info: {extra}` (only if non-empty), `# Total Iterations: {count}`, `# Total Evaluations: {last evaluation}`, `# Final Error: {last:.12e}`, `# Min Error: {min:.12e}`, `# Total Time: {last elapsed:.3f}s`, `#`, `iteration,evaluation,error,elapsed_s`, then rows `{it},{ev},{err:.12e},{t:.3f}`.
5. Any exception: print `Failed to save optimizer log: {e}`, return `None`. Success returns the path (also `file_path`).

### 17.1 The runs table as Parquet [Rust]

The project file is a nested document and stays JSON (15); its runs table is a data frame, written as a Parquet file for pandas, polars and the like (`spline_airfoil_designer::runs_parquet`, beside the optimizer log; desktop and the Python module, not the browser build). The columns are those of the run table (19.17.1, `spline_airfoil_designer::runs_table`, the one list the log, the export and the Python module take), named as the log names them (`Max deviation`, `Junction Δκ`), each once, in the order given: the window's log order (19.15.5), else the log's first order (results first, the `DEFAULT_ORDER` of 19.17.1). One row a run, by number (a fit of a search is a run). Types, the cell of the log without its text:

| Kind | Columns | Parquet type |
|---|---|---|
| run number | `Run` | INT32, UINT_32 (unsigned 32-bit), required |
| count | `Degree`, `Sections`, `Iterations`, `Evaluations`, `Curvature extrema`, `Inflections` | INT64, signed 64-bit |
| real | `Tolerance`, `Knot spacing`, `Smoothing`, `Max deviation`, `RMS deviation`, `Time` (seconds), `Max curvature`, `Roughness`, `Junction gap`, `Junction angle` (degrees), `Junction Δκ`, `Junction Δ dκ/ds` | DOUBLE, the value the run keeps bit for bit (lengths per chord as in the table, 12.3) |
| text | `Airfoil`, `Optimizer`, `Goal`, `Target`, `Knots`, `Parameterization`, `Continuity`, `Type`, `Per junction` | BYTE_ARRAY, UTF8 (String) |
| yes or no | `G0 at corners`, `Optimize junctions`, `Converged`, `Junction caution` | BOOLEAN |
| control points | `Control points` | LIST of INT64: each section's count from the start of the outline on |
| date | `Date` | INT64, TIMESTAMP(MICROS, adjusted to UTC): the instant of the run's date (15.4; a date without an offset, of an older file, as local time) |
| place | `Worst point` | two columns: `Worst point` (DOUBLE, its x/c along the chord) and `Worst point side` (UTF8: `upper`, `lower` or `nose`) |

Every column but `Run` is optional: a setting the run did not use (the log's en dash) and a measure not measured (the log's blank) are null. A row group holds up to 65 536 rows; the pages are compressed with zstd (its default level); the file's `created_by` is `SplineAirfoilDesigner {version}`. An order that does not name every column once is refused. The 12 407 runs of the library (as imported from format 2, its curvature and worst-point measures not yet measured, so null) take about 0.10 s to write and 0.50 MB, where the log's text of the same cells (tab separated, as Copy writes it) is 1.87 MB.

---

## 18. Display formatting (`formatting.py`)

- A process-global display decimal point, default `.`; `set_decimal_point(c)` sets it (`c or "."`); `decimal_point()` reads it. The GUI sets it from the system locale at startup (19.19). Files never use it.
- `number(v, spec="g") = format(v, spec).replace(".", decimal_point())`.
- `format_error(v)`: not convertible to float -> `str(v)`; non-finite -> `str(float)` (`inf`, `nan`); `0 < |v| < 1e-3` or `|v| >= 1e4` -> `number(v, ".3e")`; else `number(v, ".6f")`.
- `format_duration(s)`: `s < 1e-3` -> `f"{s·1e6:.0f} µs"`; `< 1` -> `f"{s·1e3:.0f} ms"`; `< 60` -> `number(s, ".2f") + " s"`; else `m, sec = divmod(s, 60)`: `m < 60` -> `f"{int(m)}m {int(sec)}s"`; else `h, m = divmod(int(m), 60)` -> `f"{h}h {m}m {int(sec)}s"`. The µs and ms forms do not localize.
- `format_count(v, singular, plural=None)`: plural defaults to `singular + "s"`; noun singular iff `v == 1`; `f"{v:,} {noun}"` with `,` replaced by `.` when the decimal point is `,`.
- `format_percentage(v, precision=1) = number(100·v, f".{precision}f") + "%"`.
- `sanitize_filename(s)`: every character not in `A-Z a-z 0-9 - _ .` becomes `_`.
- `file_stem(s, default="airfoil")`: characters `< > : " / \ | ? *` and code points below 32 become `_`; then `strip()`, then strip trailing `.` and spaces; empty -> `default`.

---

## 19. Graphical user interface (`spline_fitter.gui`)

PyQt6 widgets and pyqtgraph plots. All colours, fonts and sizes come from the theme (19.19). `UNLIMITED = 2³¹ - 1` is the maximum of integer fields without a limit; floating fields without a limit use +∞.

### 19.1 Window construction (`SplineFitterWindow`)

In this order:

1. `apply_theme()` (19.19) and `install_smooth_scrolling()` (19.20), then the `QMainWindow` is created; title `Airfoil Spline Fitter` [Rust: `SplineAirfoilDesigner`].
2. State: `airfoil = None`, `fit_result = None`, `is_fitting = False`, `cancel_requested = False`; `QSettings("MSFra", "AirfoilSplineFitter")`; empty sweep group.
3. Build the menu bar (19.3) and the layout (19.2); status bar text `Ready`. [Rust: a status set by a failure (the ones that play the error chime) is drawn in the `error` colour until the next status; others in `TEXT_2`.]
4. Create the plot manager (19.14), the project manager (19.16), the fitting controller (19.12) and the batch controller (19.18) [Rust: no batch controller]; connect signals; take the Advanced baseline (19.9).
5. Create the settings history (19.8) over these widgets, in this order: optimizer, goal, Auto tolerance, tolerance, knot placement, parameterization, grow points, sections, degree, continuity level, continuity type, control points, per-junction text, smoothing weight, optimize junctions, then the sweep widgets in creation order (degree, control points, sections, smoothing). Undo/Redo actions follow its `changed` signal.
6. Accept drops (19.11).

On the first show, `size_sidebar()` runs (19.2). On every resize, while no splitter handle has been dragged, the sidebar and explorer are reset to their default widths. On close: if the project manager's `confirm_discard()` (19.16) is false the close is ignored; if a fit runs, the cancel flag is set; then the window closes.

### 19.2 Layout

Central widget, left to right: a horizontal splitter `[sidebar | centre | explorer]` (stretch factors 0, 1, 0), then the explorer rail.

- **Splitter**: initial sizes 330, 440, 570 px; sidebar minimum 300, explorer minimum 180; no pane collapsible; a handle is 1 px. Double-clicking handle 1 sets the sidebar to its default width, handle 2 the explorer to 570; the difference is taken from or given to the centre. Dragging a handle sets `panels_dragged` (resizes no longer reset widths).
- **Sidebar default width** (`size_sidebar`, on first show): expand Advanced; `w` = the sections' minimum width; for each sweep widget that is enabled and not sweeping, turn its sweep on, measure, turn it off and restore its state (inside the history's quiet scope, so no step results); restore Advanced; default width = `max(330, ceil((w + vertical scrollbar width)/10)·10)`; reset both panel widths.
- **Sidebar**: a vertical scroll area (no frame, horizontal bar never shown) holding, top to bottom: Data card, Method section, Curve section, Advanced section (collapsible, collapsed), stretch; below it the fixed run bar (19.5). Every combo box in the sidebar sizes to a minimum of 6 characters; every combo box and spin box expands horizontally with a minimum width of 70 px.
- **Sidebar forms**: label column 92 px (labels have object name `FormLabel`), horizontal spacing 8, vertical 6, fields expand; labels left/vertically centred.
- **Centre**: margins 8, spacing 6: the plot toolbar (19.14.1), the main plot (stretch 3), and a reflowing row (19.21, spacing 8) of the loss plot block and the comparison plot block (stretch 2). Each block is a toolbar above its plot (spacing 6).
- **Explorer panel** (`Explorer`): margins 12, 10, 12, 12, spacing 8: a header (caption `PROJECT`, stretch, an icon button with `chevron_right` and tooltip `Hide the project explorer (Ctrl+Shift+E)`), the project label (`Muted`, word wrap, initially `No project`), the run table (19.17, stretch 1), the run details (`ReadoutList`, initial message `Select a run to view details`), and a button row `Load settings` (disabled; tooltip `Set the sidebar to the selected run's settings (or double-click the run)`) and `Delete` (disabled; tooltip `Delete the selected runs from the project (Delete key).` / `Edit > Restore deleted runs brings them back.`), then stretch.
- [Rust: with no airfoil the main plot shows, centred in the caption grey, `Open an airfoil file (Ctrl+O) or drop one here, paste coordinates (Ctrl+V) or create a NACA airfoil (Ctrl+N)`; with no runs the run table shows `Every fit is kept here as a run, to compare, reload and save as a project`.]
- **Explorer rail** (`ExplorerRail`): hidden at start; margins 4, 10, 4, 12; one icon button with `chevron_left`, tooltip `Show the project explorer (Ctrl+Shift+E)`, then stretch.
- Hiding the explorer (button, menu or shortcut) hides the panel and shows the rail; showing does the reverse. The hide button unchecks View > Project explorer; the rail button checks it.
- [Rust: the sidebar hides the same way: an icon button with `chevron_left` on the `DATA` caption line at the right (tooltip `Hide the sidebar (Ctrl+B)`), a rail at the left with `chevron_right` (`Show the sidebar (Ctrl+B)`), View > Sidebar (checkable, Ctrl+B). Whether the sidebar and the explorer are shown is kept between sessions (settings keys `panels/sidebar`, `panels/explorer`), and so are their widths once the mouse lets go of an edge (`panels/sidebar_width`, `panels/explorer_width`); double-clicking an edge still puts the default back. The plot display choices are kept too, written when one changes: Knots, Curvature comb (and its quantity, height and density), Deviation (and its scale), Live preview, the convergence X axis and Log scale, the runs plot's X and Y columns (by name); keys `display/*`. The sidebar's fit settings are kept as well (key `sidebar`).]

### 19.3 Menus

| Menu | Item text | Shortcut | Initial state | Action |
|---|---|---|---|---|
| `&File` | `&New NACA airfoil...` | Ctrl+N | enabled | 19.11.5 |
| | `&Open airfoil...` | Ctrl+O | enabled | 19.11.1 |
| | `Open &folder of airfoils...` [Rust; the browser: Chrome and Edge, else disabled with `Needs Chrome or Edge, which can open folders and files directly`] | | enabled | 19.11.1 |
| | `Open &recent` (submenu, tooltips shown) | | enabled | 19.11.3 |
| | separator | | | |
| | `Save fitted airfoil (.dat)...` | | disabled | 19.15.1 |
| | `Save spline (.spline.dat)...` | | disabled | 19.15.2 |
| | `Save splines of the selected runs...` [Rust; disabled with nothing selected (`Select runs in the log first`); the browser: Chrome and Edge, else disabled with `Needs Chrome or Edge, which can open folders and files directly`] | | disabled | 19.15.6 |
| | `Export CAD (STEP, IGES, DXF)...` | Ctrl+E | disabled | 19.15.3 |
| | separator | | | |
| | `Open &project...` | Ctrl+Shift+O | enabled | 19.16.2 |
| | `&Save project` | Ctrl+S | disabled | 19.16.3 |
| | `Save project &as...` | | disabled | 19.16.3 |
| | `Export runs as Parquet...` [Rust, desktop: the browser version leaves it out] | | disabled | 19.15.5 |
| | separator | | | |
| | `&Batch convert...` [Rust: not in the Rust version, nor the separator after it] | | enabled | 19.18 |
| | separator | | | |
| | `E&xit` | Alt+F4 | enabled | close the window |
| `&Edit` | `&Undo` | platform Undo keys (Ctrl+Z on Windows) | disabled | 19.8 |
| | `&Redo` | platform Redo keys (Ctrl+Y, Ctrl+Shift+Z on Windows) | disabled | 19.8 |
| | `Restore &deleted runs` | | disabled | 19.16.6 |
| | separator | | | |
| | `&Paste airfoil` | platform Paste keys (Ctrl+V) | enabled | 19.11.4 |
| `&View` | `&Fit report...` | Ctrl+R | disabled | 19.15.4 |
| | separator | | | |
| | `Project &explorer` (checkable, checked) | Ctrl+Shift+E | enabled | show/hide explorer |
| | separator | | | |
| | `&Theme...` | | enabled | 19.19.4 |
| | `&Scrolling and zooming...` | | enabled | 19.20.3 |
| `&Help` | `&About` | | enabled | status bar `Airfoil Spline Fitter {__version__}` `[D5]`, that is `Airfoil Spline Fitter 2.0.0` (no dialog) |
| | `Check for &updates` [Rust, desktop] | | enabled | 19.24 |
| | `Check when the app &starts` [Rust, desktop] | | checkable, checked | 19.24 |

[Rust: a `&Fit` menu after Edit holds `&Fit spline` (Ctrl+Enter), `Fit &all {n} airfoils`, `Fit the {k} &selected airfoils` (19.18), a separator, `&Cancel` (Esc), `&Load settings` (Enter), `&Restore default settings` (19.4; disabled with `These fields hold the default settings` where the fields hold them, and while a fit runs), a separator and the `Live &preview` submenu. An item that cannot be chosen says why in its tooltip.]

The paste shortcut reaches the action only when the focused widget does not consume it (a focused text field pastes text instead).

### 19.4 Sidebar controls

**Data** (section caption `DATA`): a bold file name label (`FileName`, initially `No airfoil loaded`), below it a muted label (initially `Open a .dat file or a project`), and at the right a button `Open...` (tooltip `Open an airfoil coordinate file (Ctrl+O)`) that does File > Open airfoil. [Rust: the button opens any file the app opens, as the label beside it says: its picker (title `Open`, starting in the home folder) offers `Airfoils and projects` (`*.dat`, `*.splineairfoil`, `*.asfproj`), then `Airfoil data` (`*.dat`) and `Spline project` (`*.splineairfoil`, `*.asfproj`), and the file picked opens as a dropped or a recent file does, a project by its extension (15) and anything else as an airfoil. Its tooltip is `Open an airfoil coordinate file or a project`. Ctrl+O, which the label beside it names, and the empty window's `Open an airfoil or a project` (Ctrl+O) open the same picker. File > Open airfoil and File > Open project (Ctrl+Shift+O) each ask for their kind as before; the menu entry still shows Ctrl+O, whose picker offers airfoils too. The kinds are one list (`actions::OPENABLE`), which dropped files are held against too.] After loading, the name label shows `name or filename or "Airfoil"`, the muted label `"{N} points, {precision} decimals"`, and both have the file path as tooltip (empty for pasted or generated airfoils). [Rust: an airfoil is called by its file, `filename or name or "Airfoil"`: a file is named after its airfoil, and its first line (the `name`) says anything about it, often a description with a source. So it is called in the Data section, the list of airfoils, the Airfoil column, the statuses of 19.11 and 19.16, the fit report's title and the optimizer log; an airfoil made by New NACA airfoil is `naca{code}`, a pasted one its first line or `Pasted airfoil`. The first line, where the airfoil has a file name and it differs, is the first line of the tooltip, above the path. The `name` is kept as read, in the project and as the first line of the files written (19.15, 19.18).]

**Method** (caption `METHOD`), rows in order:

| Label | Widget | Items / range | Default | Tooltips |
|---|---|---|---|---|
| `Optimizer` | segmented | `VarPro LM` (data VarPro), `Direct LSQ` (data Direct LSQ) | VarPro LM | per item, 5.3 |
| `Goal` | segmented | `Fixed count` (false), `Tolerance` (true) | Fixed count | `Fit the given number of control points per section.`; `Find the fewest control points that keep` / `every data point within the tolerance.` |
| `Max deviation` | scientific spin box + check box `Auto` | spin `1e-9 .. +∞`, step `1e-6` | spin `1e-5`, Auto checked | spin: `Maximum orthogonal distance of any data point to the curve.` [Rust: `Maximum orthogonal distance of any data point to the curve,` / `in chords of the airfoil.`: the value is in chords (12.3 [Rust]), the derived one shown so too, with the note of its source under Auto (`One unit of the file's last decimal`, `Set by the noise of the points`, `One millionth of the chord`)]; Auto: `Derive the tolerance from the decimal precision of the file and` / `the estimated noise of the points.` |
| `Knots` | segmented | `Uniform` (`"uniform"`), `Free` (`"free"`) | Uniform | `Knots stay evenly spaced in the curve parameter.`; `Knots move to where they reduce the error most.` |
| `Knot spacing` `[D22]` | `QDoubleSpinBox`, 3 decimals, range 0 to 0.5, step 0.01 | | 0.05 | `Smallest spacing of free knots, as a fraction of a section.` / `Closer knots follow the data more tightly but can bend the` / `curve sharply between the points, and fits take longer.` |
| `Parameterization` | segmented | `Centripetal` (`"centripetal"`), `Arc length` (`"arc_length"`) | Centripetal | `Space the data parameters by the square root of the point distances.` / `Follows tight curvature, such as the leading edge, more closely.`; `Space the data parameters by the distance along the data.` |
| `Grow points` | check box `Add where the fit is worst` | | unchecked | `On: start from the fewest control points and add them where the` / `fit is worst, refitting after each step.` / `Off: start from the Control points setting (Curve). With a tolerance` / `goal the count can still grow or shrink from there to meet it.` [Rust: no such row.] |

The tolerance spin box and Auto share one row (spin stretches, spacing 6).

**Curve** (caption `CURVE`):

| Label | Widget | Range | Default | Tooltip |
|---|---|---|---|---|
| `Degree` | spin box with sweep (19.21 item 3) | 1 .. UNLIMITED | 5 | `Polynomial degree of B-spline basis functions.` / `Typical: 3 (cubic), 4, or 5 (quintic).` |
| `Control points` (`Start count` in tolerance goal) | spin box with sweep | 2 .. UNLIMITED | 25 [Rust: 10] | `Control points per section.` / `More = more flexibility but more variables.` |
| `Bézier` [Rust] | check box `Single span`, `bezier` | | off | `On: every section is one Bézier curve, a single span whose control` / `points are one more than its degree. Setting the degree sets the` / `control points and the other way round, a sweep of one sweeps both,` / `and a tolerance search raises and lowers the degree with the count.` / `Off: degree and control points are set apart, and a section can have` / `several spans.` |
| `Sections` | spin box with sweep | 1 .. UNLIMITED, maximum reset to `max(1, N - 1)` for each airfoil | 2 | `Number of sections, each its own spline, joined at junctions.` / `2 (default) splits upper and lower surface at the leading edge.` |
| `Continuity` | segmented, 4 items with data G0..G3; texts `C0..C3` or `G0..G3` (19.6) | | index 3 (G3) | item `i`: `{Position, Tangent, Curvature, Curvature rate}[i] matches across junctions` |
| `Type` | segmented `Geometric` (true), `Parametric` (false) | | Geometric | `Geometric: tangent direction, curvature and curvature rate match` / `across the junction (what CAD calls G1/G2/G3).` / `Parametric: the derivative vectors themselves match (C1/C2/C3),` / `which is stricter and needs more control points.` / `Only VarPro LM supports geometric continuity; other optimizers` / `always use parametric.` [Rust: the third and fourth lines `Parametric: the derivative vectors match, each section's per unit` / `of its length (C1/C2/C3), which is stricter and needs more control points.`, 7.4] |
| `Corners` [Rust] | check box `Join with G0`, then, for the open airfoil's corners (4.5) and the junctions of the Sections value (4.2): where a junction sits on a clear corner, `At the leading edge`, `At x 0.500`, `At x 0.500 and the leading edge` (the leading edge is the corner at `find_leading_edge_index`; each place once; `.3f` [Rust: of x/c along the chord, 12.3 [Rust]]; hover: that and `A junction sits on a point where the points bend sharply, far more than beside it.`); else `Unclear, sparse points` when a junction sits on a sparse corner; else `No junction on a corner` when the airfoil has clear corners (hover: that and `The points have a corner at {places}, where the Sections setting places` / `no junction: it is fitted like the rest of its side.`); nothing without corners | | checked | `Join the sections with G0 (C0 with parametric continuity) at a junction` / `that sits on a corner of the data, whatever Continuity is set for it:` / `one smooth curve squeezes a corner into a curvature spike. With two` / `sections that is a sharp nose. The Sections setting alone places the` / `junctions; a corner without a junction on it is fitted like the rest` / `of its side. The run has the continuity it was fitted with.` / `Off: every junction has the Continuity set.` |

**Advanced** (collapsible, header ` ADVANCED`, collapsed):

| Label | Widget | Range | Default | Tooltip |
|---|---|---|---|---|
| `Per junction` | line edit, placeholder `G2, C1  (blank = same everywhere)` (two spaces before the parenthesis) | | empty | `Continuity of each junction in order, overriding the Continuity` / `setting. One entry per junction (sections - 1), each G0-G3 or C0-C3.` / `VarPro LM only.` |
| `Smoothing` | scientific spin box with sweep (19.21 item 4) | 0 .. +∞, step 0.001 [Rust: from 0 one step is the default] | 0.001 [Rust: 5e-12] | `Bending energy weight for VarPro LM (0 turns it off; default 0.001).` [Rust: `Weight of the curve's bending for VarPro LM (0 turns it off; default 5e-12).`] |
| `Junctions` | check box `Optimize positions` | | unchecked | `Optimize the position of every junction, instead of keeping the` / `section split points fixed. The split points are where the junctions` / `start; the data is fitted by the whole curve, so points move between` / `sections with them.` [Rust: `Fit every junction to the point its two sections share, instead of` / `passing through it. Each point stays on its section, the shared point` / `on both.`] |

(` / ` in tooltips marks a line break.)

Start values come from the models `[D7]`. The `Default` columns above show the values for the model defaults of 5.4 and 5.5; the window does not hold them as literals but sets each widget from `SplineConfig()` and `OptimizationConfig()`:

| Widget | Start value |
|---|---|
| `Optimizer` | `optimizer` |
| `Goal` | `Tolerance` when `tolerance` is not `None`, else `Fixed count` |
| `Max deviation` spin | `tolerance` when not `None`, else `1e-5` |
| `Knots` | `knot_placement` |
| `Parameterization` | `parameterization` |
| `Grow points` | `grow_control_points` [Rust: none.] |
| `Knot spacing` | `min_knot_gap` |
| `Degree`, `Control points`, `Sections` | `degree`, `num_control_points`, `num_sections` |
| `Continuity`, `Type` | `continuity`, `geometric_continuity` |
| `Per junction` | `", ".join(junction_continuity)` |
| `Corners` [Rust] | `split_at_corners` |
| `Smoothing` | `smoothing_weight` |
| `Junctions` | `optimize_le_position` |

Only what no model field carries is a literal of the window: `Auto` checked, the `1e-5` and `200` shown while their setting is off, and the collapsed state of Advanced.

[Rust: Restore default settings, an icon (`Glyph::Reset`) just left of Load settings in the settings column's head row and the Fit menu's `&Restore default settings`, sets every fit setting to these start values, the ones the window starts with on a first run (`Settings::default`): Auto checked (its tolerance derived again) and every sweep off; Live preview and the airfoil are not fit settings and stay. It is one undo step (a group, 19.8) with the curve validity rule after (19.7), as a run's settings are applied (19.10), and asks nothing, since Undo takes it back (tooltip `Set every fit setting to its default (Ctrl+Z takes it back)`); status `Restored the default settings.` It is disabled where the fields already hold the defaults (`These fields hold the default settings`; under Auto the tolerance is the airfoil's and does not count) and while a fit runs (`Cancel the fit first (Esc)`). It resets no preference, theme, log column or remembered choice of the load window.]

### 19.5 Run bar

Fixed below the sidebar (`RunBar`), margins and spacing 12:

- `Fit spline` (`PrimaryButton`, pointing-hand cursor) and `Cancel` (hidden and disabled until a fit runs; then the Fit button is hidden and disabled instead). [Rust: Ctrl+Enter presses Fit spline, also from a settings field, whose typed text is committed first; Esc presses Cancel while a fit runs. Tooltips `Fit the spline (Ctrl+Enter)` and `Stop the fit (Esc)` (a sweep, the fits of several airfoils, a tolerance search: `Stop the sweep (Esc)`, `Stop fitting the airfoils (Esc)`, `Stop the search (Esc)`). Fit spline is a split button: a chevron part at its right, a control's height wide (the two as wide as Fit spline was), tooltip `Fit all the airfoils or the selected ones`, opens a menu of Fit all airfoils and Fit the selected airfoils (19.18) above it (below only where the window leaves no room above); with no project it is disabled. Its chevron, as every drop-down's (the combo boxes, the curvature channel's title, the legend strip's arrows), points the way its menu opens while closed and back toward the control while open: up closed and down open here; a combo box's list opens below, down closed and up open, and above where the window leaves no room below, up closed and down open.]
- A result box, hidden until there is a fit: a grid with captions (`Muted`) over readouts (`Readout`): column 1 caption `Max deviation` (or `Error`), column 2 `Control points`, column 3 `Time`; below it buttons `Save .dat` (tooltip `Save fitted airfoil coordinates (.dat)`), `Save spline` (`Save spline control points and knots (.spline.dat)`), `Export CAD` (`Export the exact B-spline curves as STEP, IGES or DXF`), all disabled until there is a fit.

[Rust: the result box stands above the button, not below it: the readouts, 12 px, the three buttons, 12 px, then `Fit spline` (or `Cancel`) at the bar's end. The bar grows upwards when a fit shows and the button stays where it is, before, during and after a fit; in Python's order it moved up by the height of the result box. The button is as wide as the bar, whatever the result box rounds to.]

`set_save_enabled(e)`: the three buttons, the three File actions and View > Fit report take `e`; the result box is shown when `e` and a fit exists. Its readouts: with a report, caption `Max deviation`, value `number(max_deviation, ".2e")`; else caption `Error`, value `format_error(final_error)`. Control points: one section -> its count; all sections equal -> `"{S} × {n}"`; else the sum [Rust: each section's count, `"13, 12"`, as everything that shows a run's control points writes it; the sum counted each shared junction point twice, so the readout said 13 where the status said 12. The curve's count, each junction point once, is the report's note `"{n} in the chain"`]; tooltip `"{c1}, {c2}, ... per section"` when there are several sections, else empty. Time: `format_duration(elapsed_seconds)`. [Rust: when the report has a tolerance, the Max deviation value is in `warn` if the deviation is above it (tooltip `Above the tolerance {t:.2e}`), else in the text colour (tooltip `Within the tolerance {t:.2e}`).] [Rust: without a report the caption is `RMS error`.]

### 19.6 Visibility and enabling (`on_optimizer_changed`)

Runs when the optimizer, goal, Knots, Grow points, Auto, or section count changes, after undo/redo, after applying a run, and from `set_fitting_ui`. Let `varpro` = optimizer is VarPro, `tolerance_mode = varpro and goal is Tolerance`, `has_junctions = sections > 1`, `editable = not is_fitting`, `count_used = not tolerance_mode or not Grow points`. [Rust: there is no Grow points box, so `count_used` is always true: the control-point label and field are enabled in tolerance mode too, where they are the start count, and the rules of 19.7 that ask `count_used` always run.]

1. Shown only for VarPro: Goal, Max deviation row, Knots, Knot spacing, Grow points, Type, Per junction, Smoothing. Shown only for Direct LSQ: Parameterization.
2. `Max deviation` label enabled iff `tolerance_mode`; tolerance spin enabled iff `editable and tolerance_mode and not Auto`; Auto enabled iff `editable and tolerance_mode`. `Knot spacing` label enabled iff `varpro and Knots is Free`; its spin box iff that and `editable` `[D22]`.
3. Control points label text `Start count` if `tolerance_mode` else `Control points`; label enabled iff `count_used`. In tolerance mode, each of the control-point and smoothing sweeps that is on is turned off (`stop_sweep`, which emits its `sweep_changed` and so runs the curve rule with `"count"` for the control-point sweep); a sweep that is already off is left alone, with no signal. Only after that is the control-point sweep toggle's allowed state set (19.21 item 3: disallowing turns a sweep that is on off). Control-point sweep widget enabled iff `editable and count_used`; its sweep toggle is allowed only when not `tolerance_mode`. [Rust: only the control-point sweep is turned off and disallowed; the smoothing sweep stays allowed, since tolerance fits use the smoothing weight.]
4. Continuity and Type labels enabled iff `has_junctions`; their controls enabled iff `editable and has_junctions`. Continuity item texts are `G{i}` when VarPro and Type is Geometric, else `C{i}` (also updated when Type changes).
5. Per junction label and field enabled iff `has_junctions`; Smoothing label and widget enabled iff not `tolerance_mode` [Rust: always enabled]; Junctions label and check box enabled iff `has_junctions`. While a fit runs, the whole Advanced content widget is disabled (`set_fitting_ui`), so every widget inside it then reports disabled regardless of these rules. [Rust: in the method section, below Goal, a Target row (enabled iff `tolerance_mode`) with a segmented choice Max deviation / RMS deviation; the tolerance row is labelled with the chosen one, its tooltip for it. Kept in undo, the sidebar settings and `apply_run`.]
6. Update the Advanced badge (19.9) and run the curve rule (19.7) with `changed = ""`.

[Rust: the rule also runs when `Bézier` changes. With it in tolerance mode the degree sweep is turned off and disallowed too (the search goes through the degrees itself); the degree is then the start degree as the count is the start count. The option is kept in undo, the sidebar settings and `apply_run`, and is disabled while a fit runs.]

`set_fitting_ui(fitting)`: `is_fitting = fitting`; Fit hidden/disabled and Cancel shown/enabled while fitting (reverse otherwise); disabled while fitting: the Open button, Open airfoil, Open project, New NACA, Open recent, Paste airfoil, Batch convert, Undo/Redo, the explorer's Load settings and Delete (otherwise Load settings needs exactly one selected run and Delete at least one), Restore deleted runs, the degree and section sweep widgets, the control-point spin box, Continuity, Type, Optimizer, Goal, the tolerance row, Knots, Parameterization, Grow points and the whole Advanced content; then `on_optimizer_changed`; finally `set_save_enabled(not fitting and fit exists)`.

### 19.7 Curve validity rule (`keep_curve_valid(changed)`)

Keeps degree, control points, sections and continuity fittable. Triggered with `changed = "degree"` (degree value or its sweep changed), `"count"` (control points or its sweep), `"sections"` (sections or its sweep), `"continuity"` (level changed), and `""` (Per junction editing finished, and from 19.6). It does nothing while it is already running (re-entrancy guard, also set until the signals are connected) or when the continuity has no current item.

Definitions: for a sweep widget, `ends()` = `[value box]`, plus `[sweep end box]` while sweeping. `open_sweep` = control points sweeping and (degree or sections sweeping). `low_end(w)` = all ends, or with `open_sweep` only the end of smallest value (the first in `ends()` order, the value box, on a tie); `high_end(w)` likewise with the largest (first on a tie). `junction_orders(S)`: if VarPro and the Per junction text (`,` and `;` replaced by spaces, split on whitespace) has at least one entry and exactly `S - 1` entries (so never with one section), each of 2 characters with first in `CGcg` and second in `0123`: `(their digits, True)`; else `([Continuity order] * (S - 1), False)`. `orders()` = `junction_orders(max value over low_end(sections))`. `need()` = `minimum_control_points(orders, max value over low_end(degree))`. `lower_continuity(k)`: set the Continuity index to `min(k, current order)`. `move(boxes, limit, up)`: set each box below (up) or above (down) `limit` to `limit`.

1. `lowest = min degree end value`. If `max(orders) > lowest` (`max` of no orders, one section, is 0): if `changed` is `"degree"` or `"count"` and the orders do not come from Per junction: `lower_continuity(lowest)`; else raise all degree ends to `max(orders)`.
2. If `count_used` (19.6): `have = min value over high_end(count)`; if `need() > have`:
   - if `changed == "count"`: lower `low_end(degree)` boxes to `have - 1`; then if still `need() > have` and sections are sweeping, lower the sections sweep's last end (the end box) to `max(Sections value, 2)` if it is above that (it is never raised here); then while `need() > have`, the orders are not from Per junction and the Continuity order is above 0: `lower_continuity(order - 1)`;
   - else raise `high_end(count)` boxes to `need()`.
3. Hard minimums: `(fixed_orders, fixed) = junction_orders(Sections value)`; degree minimum (value and sweep end) = `max(fixed_orders)` when `fixed` (so entries all of order 0 give a minimum of 0), else 1; control-point minimum = `minimum_control_points(fixed_orders, that degree minimum)` when `fixed`, else 2.
4. Sweep caps: `degree_cap` = degree spin maximum, `sections_cap` = sections spin maximum. If `count_used` and control points are not sweeping: `have` = control points value; `degree_cap = max(have - 1, degree minimum)`; `fitting` = the section counts `k` in `1..min(sections_cap, 3)` with `minimum_control_points([order]*(k-1), 1) <= have` (order = Continuity order); if `fitting[-1] < 3`, `sections_cap = fitting[-1]`; `sections_cap = max(sections_cap, Sections value)`. The degree sweep end maximum becomes `degree_cap`, the sections sweep end maximum `sections_cap` (the value boxes keep their own maxima).

[Rust: with `Bézier` the rule keeps `control points = degree + 1`, of the values, the sweeps (on or off together) and the sweep ends:
- First the pair: with `changed == "count"` the degree takes `count - 1`, then in every case the count takes `degree + 1` (what the degree's limits made of it).
- A degree `d` fits when `d >= max(orders)` and `d + 1 >= minimum_control_points(orders, d)`, for the orders of the largest section count. If the lowest degree end does not fit: with `changed` `"degree"` or `"count"` and orders that are not from Per junction, the Continuity order is lowered until it does (or is 0); if it still does not, every degree end below the lowest degree that fits is raised to it. Then the pair again from the degree.
- Steps 1 to 4 then run with `changed = ""`, and the sweep caps of step 4 are not applied (a degree is never capped by its own count). If they raised the count above `degree + 1` (a hard minimum), the pair is made again from the count.
- A sweep (19.12): the control points are not an axis of their own; every combination has `num_control_points = degree + 1`.]

### 19.8 Settings history (undo/redo)

Constants `MERGE_MS = 500`, `LIMIT = 200`. Widget values: line edit -> text; check box -> checked; combo or segmented -> current index; spin box -> value; sweep widget -> its sweep state (19.21). Each widget's change signal (text changed, toggled, index changed, value changed, sweep changed) feeds `on_change`.

State: list of states (tuples of all values) starting with the initial one, current index 0, a single-shot 500 ms timer, `pending_quiet`, `latest`.

- `on_change`: ignored while restoring. `quiet = (inside quiet()) or is_quiet()` (`is_quiet` = a fit is running). If the timer is active and `quiet != pending_quiet`: settle `latest` with `pending_quiet` first. Then `pending_quiet = quiet`, `latest = capture()`, restart the timer, emit `changed`.
- `commit()` (timer timeout, or called): stop the timer; settle `capture()` with `pending_quiet`; reset `pending_quiet = False`, `latest = None`; emit `changed`.
- `settle(state, quiet)`: quiet -> replace the current state; else if `state != current`: drop states after the current, append, keep only the last 200, index = last.
- `can_undo = index > 0 or (timer active and not pending_quiet)`; `can_redo = index < last and timer not active`.
- `undo`: commit; if `index > 0`: `index -= 1`, restore. `redo`: commit; if `index < last`: `index += 1`, restore.
- `restore`: with `restoring` set, set every widget in list order, call `after_restore` (`on_optimizer_changed`), then store the widgets' actual values as the current state (limits may clamp); emit `changed`.
- `group()` (a scope) `[D14]`: on entry `commit()`; while inside, `on_change` only emits `changed` (no timer, no step); on exit, `settle(capture(), quiet=False)` and emit `changed`. Everything changed inside a group is one undo step however long it takes. Groups do not nest (an inner group is part of the outer one). Used wherever the application sets several widgets as one action: applying a run's settings (19.10) and applying a sweep's best values (19.13.1) [Rust: and restoring the default settings (19.4)].
- `checkpoint()`: commit, return a copy of `(states, index)`. `rollback(cp)`: stop the timer, clear pending, restore `(states, index)` (widgets untouched), emit `changed`.
- Keyboard: an application event filter consumes the shortcut-override event of the Undo or Redo key sequence when the focus widget is one of the settings widgets or inside one, so the Edit actions receive the key instead of the field.

Quiet changes: the automatic tolerance set when an airfoil loads, `size_sidebar` measuring, restoring after a failed project open, and every change while a fit runs.

### 19.9 Advanced badge

Tracked fields: `("Per junction", text)`, `("Smoothing", spin)`, `("Junctions", check)`. The baseline (value and display text of each) is taken after the section is built and again once the window is constructed. A field counts as changed when it is visible within the Advanced content (regardless of collapse) and its value (text stripped; checked; index; numeric value) differs from its baseline. Badge text `"{k} changed"` (empty when none); tooltip `Changed this session:` followed by one line per field `"{name}: {old} → {new}"` (texts: check boxes `on`/`off`; spin boxes their displayed text; empty text `(blank)`). Updated on every change of these fields and from 19.6.

### 19.10 Building configurations from the sidebar

`spline_config()`: `junctions` = for VarPro, the Per junction text with `,` and `;` replaced by spaces, split on whitespace (as given, upper-cased by `SplineConfig`); else `()`. `SplineConfig(degree, control points, sections, Continuity data, geometric = VarPro and Type is Geometric, junctions)`. Its `ValueError`s reach the user (19.12). [Rust: and `split_at_corners` = the Corners check box. The fit cuts the airfoil by `config.split()` when its `split` differs, and opening or pasting an airfoil cuts it by the Sections value and the Corners check box.]

`optimization_config()`: tolerance = `None` unless VarPro and goal Tolerance; then, if Auto and an airfoil is loaded, the spin box is first set to `default_tolerance(coords, precision)` (any exception ignored), and the tolerance is the spin value. `OptimizationConfig(optimizer, optimize_le_position = checked and sections > 1, smoothing_weight = spin, tolerance, knot_placement, min_knot_gap = spin, parameterization, grow_control_points = checked)`.

`apply_run_settings(run)` (explorer double-click, Load settings, opening a project), each `choose` selects the item with that data if present:

1. optimizer; goal (`tolerance is not None`); if a tolerance: uncheck Auto and set the tolerance; knot placement; knot spacing; parameterization; Grow points; [Rust: not Grow points.]
2. sections value; Continuity; degree; Type (geometric flag); control points;
3. Per junction text `", ".join(junction_continuity)`; smoothing weight; Optimize positions;
4. `on_optimizer_changed`.

Steps 1 to 4 run inside one history group (19.8), so they are one undo step `[D14]`. (The source relied on all changes arriving within the 500 ms merge window, which a slow machine can miss.)

### 19.11 Opening and creating airfoils

#### 19.11.1 From a file

Open dialog: title `Open airfoil`, home directory, filter `Airfoil data (*.dat)`. `load_airfoil(path)`:

1. Extension (lower-cased) not `.dat`: status `Unsupported file type: {ext}`; stop.
2. Status `Loading: {basename}...`; process events.
3. `parse_airfoil_data`; an exception: status `Failed to load: {e}`, error chime; no coordinates: status `No coordinates found in the file`, error chime.
4. `set_airfoil(coords, filename = filename_name or basename, name = content_name or filename_name or "", precision = the int precision or 6, path)`; on success add the path to recent files. [Rust: the precision as read, 0 for whole numbers (3.6), never 6 in its place; and not at once: step 4 waits in the load window, below.]

[Rust, differs on purpose: every airfoil read (opened from the dialog, the recent files or the side bar, dropped, pasted as text or as a file, and in the browser opened from its file picker) waits in the **load window** before it loads; nothing has changed until it loads. Python loaded a file at once, always normalized.

- Title `Open airfoil` (`Paste airfoil` for pasted text) where the reader found no mistakes in the text, `Mistakes in the airfoil file` where it did. Without mistakes it says what was read, `{source} holds {n} points, written with {d} decimals.` (`with 1 decimal`, `as whole numbers` for 0; `{source}` the file's name, `The pasted airfoil` for a paste). With them it lists each mistake with its line and a check box (all checked), and its buttons are `Load corrected` (default), `Load as read` and `Cancel`.
- The preview: every point read where it would load (3.7), the line through the points that load, rings on the points the checked corrections remove (grey rings on the mistakes left in); its axes say `x/c` and `y/c` only where what loads lies at unit chord and level (`ChordFrame::at_unit_chord`: its trailing-edge midpoint within 5e-3 of (1, 0), and either its leading edge, the farthest point, within 5e-3 of (0, 0), or its smallest x within 5e-3 of 0, as its designer placed it: a cambered NACA section drawn by the app reads x/c), else `x` and `y`. The titles are a display matter only: every measure is in the true chord (12.3). Under it the muted line `The line joins the points that are loaded, where they load. Scroll to zoom, drag to pan.` (with mistakes: about the rings and that a click on a row zooms to it).
- The row `Points`: check boxes `Normalize to unit chord` (tooltip `Move the leading edge to (0, 0) and scale the chord to 1,` / `dividing data in percent of the chord by 100 first.`) and `Align the chord with the x axis` (tooltip `Turn the outline about its leading edge until the chord is level.`), both 3.7, the user's last choice (settings keys `load/normalize` and `load/align`, false at first, written when an airfoil loads and its choice differs). Under them a note on the chord that would load: `The chord is {length} long and level.` (`{length}` `.4g`; level within 0.05°), `The chord is {length} long and turned {angle} degrees.` (`.1f`, counterclockwise positive), or `The points have no chord: their ends are farthest apart.` A box changed, or a correction checked or cleared, places the points again and the preview follows them: to the mistake it showed, else the whole airfoil.
- Buttons `Load` (default) and `Cancel` without mistakes. Normalize has the keys first (with mistakes, the table's head); Enter loads, also on a check box (Space toggles it), Esc cancels: status `Cancelled: the airfoil was not loaded`.
- Loading calls `set_airfoil` with the points and decimals in the frame chosen (3.7); its status names after the airfoil the corrections made (`with all 2 corrections`, `with 1 of 2 corrections`, `as read`) and the placing (`normalized`, `aligned`, `normalized and aligned`, after a comma where corrections are named): `Loaded e387 with all 2 corrections, normalized: ...`, `Pasted t normalized and aligned: ...`; a file without mistakes loaded where it has the airfoil, `Loaded e387: ...`.]

[Rust, new: several airfoils at once. The dialog takes several files (multi-select), and so do the side bar's Open and the browser's file picker; one file goes on as above. `File > Open folder of airfoils...` (a folder dialog titled `Open folder of airfoils`, home directory) takes every airfoil file of a folder: names ending in `.dat` (case-insensitive) that do not contain `.spline.`, not its subfolders, sorted by name (byte order). In the browser it needs the File System Access API (Chrome, Edge) and is disabled elsewhere with `Needs Chrome or Edge, which can open folders and files directly`. A folder without one says `No airfoils in {folder}: the folder holds no .dat files.` (an error); a folder with one opens it as one file. Files chosen together are listed by name, a folder's after them. A project among them (the side bar's Open, a drop, 19.11.2) opens alone (19.16.2) and the others are not opened.

- Several files wait together in the **load window for several files**, titled `Open airfoils` and 876 wide: at its left a list of the files (224 wide, as tall as the column beside it, its head `File`, `Points`, `Mistakes`): per file its name, the points read and the count of its mistakes where it has any (in alert), or `Not read` (in pencil) for a file that could not be read; the tooltip says it in words. A click selects a file; the list has the keys first, and Up, Down, Page Up, Page Down, Home and End move the selection. Beside the list the file selected shows as the load window shows one file (what was read, or its mistakes with their check boxes, and the preview); each file keeps its own checks, all checked at first. For a file not read the column says why: `{reason}. It is not loaded; the other files are.`, the reasons being `Cannot open {name}: it is not an airfoil file (.dat).`, `Cannot open {name}: {error}`, `No coordinates in {name}: the file needs x y pairs, one point per line.` and `Cannot read the folder {name}: {error}`.
- `Normalize to unit chord` and `Align the chord with the x axis` place every file (the same `load/normalize` and `load/align`, written when the airfoils load).
- The files are read before the window opens: on the desktop by threads of their own, as many as measure runs (19.17.1: the processor's cores less one), in the browser a slice of 100 ms a frame (the browser has read their bytes already). The window waits for them 100 ms, as a project's first slice is read (19.16.2): read by then, or a tenth of them or more (so read within a second), the rest is read at once and the load window opens. Otherwise a dialog shows the reading: title `Opening airfoils`, the text `Reading {n} files` (`n` all the files, those not read too), the progress bar of 19.16.2 at the share of them read, `Cancel leaves the project as it was.` and `Cancel`; the status line says `Opening {n} files`. The window is drawn meanwhile, the bar moving ten times a second; behind the dialog it takes no input, as behind any modal dialog. `Cancel`, Escape or closing the dialog gives the reading up, as the load window's `Cancel` does: nothing is loaded, the project is as it was, status `Cancelled: the airfoils were not loaded`. Read to the end, the load window opens in the dialog's place, centred at its own size. In the browser, files picked or dropped before a dialog opened that arrive while it is open wait until it closes. The library's 12,407 files are read in about 0.5 s on the desktop (6 cores, 5 threads), within the first slice's tenth, so without the dialog, and in about 2.1 s a slice a frame (the browser's way, measured on the desktop), behind it; before, they were read in one frame of 6.5 to 7.8 s. Each value's decimals are counted once, as it is read (they were counted five times over: twice in reading, twice in placing the preview, once more in loading), and a line of plain numbers is split without copying it.
- Buttons `Load {n} airfoils` (default; `n` the files read, `Load 1 airfoil` for one; disabled with `None of the files could be read` where none was) and `Cancel` (Esc; status `Cancelled: the airfoils were not loaded`). Enter loads, also on a check box.
- Loading adds every airfoil read to the project, with its own corrections checked and placed by the boxes (one the project holds already is not added twice; one the Sections setting cannot split is not added), opens its folder in the log, puts the files in the recent files with the first on top (in the browser only those it keeps: files picked by name in Chrome and Edge), and shows the first with its latest run. Status `Loaded {n} airfoils` with `, normalized`, `, aligned` or `, normalized and aligned` after it, and ` | {k} could not be read` where files were not read or not added: then an error, the message log listing each reason. The points load as the window placed them for its preview where it did (they are placed again only for a file whose placing changed since); the airfoils the project holds are looked up by their points and names, not compared with each new one; the recent files are worked out once. The library's 12,407 files load in 0.23 to 0.27 s (1.2 to 1.7 s before); the load window's list is made once, so a frame of the window with them takes about 2 ms (25 to 35 ms before).]

`set_airfoil(coords, filename, name, precision, path="", verb="Loaded")`:

1. `confirm_discard()` false: status `Cancelled: the project stays open`; return false.
2. `S = min(Sections value, max(1, len(coords) - 1))`; `airfoil = create_airfoil_data(coords, filename, name, precision, S)`. No widget and no state has changed yet, so a failure here leaves the window exactly as it was `[D13]`.
3. Set the Sections maximum to `max(1, len(coords) - 1)` (which lowers the value to `S` when needed; a Sections change has no effect of its own, 19.11.6); the window's airfoil becomes `airfoil`.
4. Clear the fit, `set_save_enabled(False)`, reset the project (19.16.1), show the file card, `plot_airfoil(coords)` (clears fit items and the loss trace, sets the data points, auto-ranges).
5. Quietly (19.8) update the automatic tolerance (if Auto is checked).
6. Status `"{verb}: {name or filename} ({len(coords)} points, {S} sections: {sizes})"` [Rust: `{filename or name}`, 19.5], where `sizes` is the Python list text of point counts per section (e.g. `[81, 81]`). Return true.
7. Any exception in 2-6: status `Failed to load: {e}`, error chime, return false.

`open_path(path)`: while fitting: status `Cancel the running fit to open a file`. Path not a file: status `File not found: {path}`, remove it from recent files, error chime. Extension `.asfproj` (case-insensitive) [Rust: `.splineairfoil` or `.asfproj`, 15]: open the project (19.16.2). Else `load_airfoil`.

#### 19.11.2 Drag and drop

A drag is accepted when not fitting and its URLs include a local file with extension `.dat` or `.asfproj` [Rust: or `.splineairfoil`] (case-insensitive). On drop: activate the window and `open_path` the first such file.

[Rust, differs on purpose: a drop opens what Open would open of the same files (19.11.1): a project among them opens alone; else every `.dat` file and the airfoil files of every folder dropped (as Open folder of airfoils takes them) wait together in the load window for several files, one alone in the load window for one file; files of other types dropped with airfoils are listed there as not read. A drop of nothing the app opens says why (`Cannot open {ext} files. Open an airfoil (.dat) or a project (.splineairfoil).`, which names the extension projects are saved with), and one while fitting `Cancel the fit first (Esc) to open a file`. In the browser the page reads a folder as it is dropped (web/fs.js, where the browser gives the drop's entries), as egui hands it over as a file it cannot read.]

#### 19.11.3 Recent files

QSettings key `recent_files` (a single string read back is treated as a one-item list). `add_recent(path)`: absolute path at the top, others with a different case-normalized path after it, at most 10. `remove_recent(path)` removes case-normalized matches. The submenu is rebuilt each time it opens: with no files, one disabled item `No recent files`; else for `i = 1..`: text `&{i} {basename}` for `i < 10`, else `{basename}` (any `&` in the name doubled), tooltip the full path, action `open_path`; then a separator and `Clear recent files` (sets the list empty).

#### 19.11.4 Paste airfoil

Ignored while fitting. If the clipboard has supported file URLs (as 19.11.2), `open_path` the first. Else take its text (empty if none), `parse_airfoil_text(text)` (an exception counts as no coordinates). Fewer than `MIN_PASTED_POINTS = 5` coordinates: status `No airfoil coordinates on the clipboard: copy x y pairs, one point per line`, error chime. Else `set_airfoil(coords, filename="", name=content_name or "Pasted airfoil", precision=precision or 6, verb="Pasted")`. Pasted airfoils are not added to recent files. [Rust: through the load window (19.11.1), and with the decimals the values use: a text of whole numbers, as of a drawing in millimetres, has 0 decimals, and its automatic tolerance is one unit of the last decimal, not 1e-6 in its units.]

[Rust: A focused text or number field handles its own paste. On the desktop Ctrl+C and Ctrl+V use the system clipboard.]

#### 19.11.5 New NACA airfoil

Dialog `New NACA airfoil` (form with 16 px padding):

- `Digits`: line edit, initial QSettings `naca_code` (default `2412`), validator: exactly four digits; tooltip `Four digits: the camber in percent of the chord, its position in tenths` / `of the chord, and the thickness in percent. 2412 has 2% camber at 40%` / `of the chord and is 12% thick; 0012 is symmetric.`
- `Points per side`: spin box 10 .. UNLIMITED, initial `naca_points` (default 81); tooltip `Spaced closer toward the leading and trailing edge`.
- `Trailing edge`: segmented `Closed` (true; tooltip `Modified thickness coefficient: a sharp trailing edge`), `Open` (false; tooltip `Original thickness coefficient: a thin blunt trailing edge`); initial `naca_closed_te` (default true).
- A button box (19.21 item 13) with `Create` (accept role, default) and `Cancel` (reject role). `Create` is enabled exactly while the digits are acceptable (updated on every edit).

On Create: save the three values to QSettings, then `new_naca_airfoil(code, n, closed)`: ignored while fitting; `NACA4(code, closed).points(n)` rounded to 6 decimals (a `ValueError`: status `Cannot create the airfoil: {e}`, error chime); `set_airfoil(points, filename="naca{code}", name="NACA {code}", precision=6, verb="Created")`.

#### 19.11.6 Section count changes

Changing the Sections value runs the sidebar rules (19.6, 19.7) and nothing else `[D13]`: the airfoil keeps its split, the shown fit stays, nothing is replotted and no status appears. The split belongs to a fit, not to the data on screen (the data plot, the deviation and the report use all coordinates whatever the split), so it is applied when a fit starts (19.12.1 step 4), as a sweep already does for each of its fits (19.13). The project is not reset.

### 19.12 Fitting

#### 19.12.1 Fit (`on_fit`, the Fit spline button)

1. No airfoil: status `Load an airfoil first.`.
2. Build both configurations (19.10); a `ValueError`: status = its message.
3. If any sweep widget is sweeping: run a sweep (19.13) instead.
4. Split `[D13]`: if the airfoil's section count differs from the configuration's, `create_airfoil_data(coords, filename, name, precision, S)` replaces the window's airfoil; a `ValueError`: status = its message, stop (nothing else has changed). Clear the sweep state. Status `"Preparing {size}, degree {p}, {mode} continuity..."` where `size` = `"tolerance {number(tol, '.2e')}"` if a tolerance, else `"{n} control points"`, and `mode = ", ".join(junction_specs()) or continuity name`; process events.
5. `cancel_requested = False`; clear the plot items; reset the loss plot (label `Iterations` or `Time (s)` by the X axis setting, log modes by the scale setting); `reset_iteration_tracking()`; `set_fitting_ui(True)`; start a timer; `logger = OptimizerErrorLogger(airfoil name or filename)`; status `Starting {display name}...`.
6. `live = LiveProgress(...)` (19.12.2). Work (worker thread): `result = run_optimization(config, opt, airfoil, callback=live.callback, should_stop=lambda: cancel_requested)`; `cancelled = cancel_requested` (read once here); `elapsed`; `fit = make_fit_result(...)` (19.12.4). Run it with `run_in_background(work, live.on_tick)` (19.12.3).
7. If `fit` exists: it becomes the current fit; first every earlier fit of a tolerance search is stored as a run of its own `[D23]` (below); `kept = not add_optimization_run(config, opt, fit, loss_history)` (19.16.4; loss history from the logger: `IterationRecord(iteration, error, elapsed)`); plot the fit; refresh the comb. Else redraw the previous fit (if any).
8. `live.show_loss()`.
9. Save the log: `logger.save(optimizer value, "continuity={c}, degree={p}")` with `c` = `"none"` for one section, the single spec when all are equal, else specs joined by `/`; print `Log saved: {path}` when saved (a file is written only with `SPLINE_FITTER_LOG_DIR` [Rust: `SPLINE_AIRFOIL_DESIGNER_LOG_DIR`] set, section 17 `[D11]`).
10. Status: `effort` = tolerance mode: `"{nit} refit(s), {evaluations} evaluation(s)"`; else `"{evaluations} evaluation(s)"` (singular when 1, plural noun `+s`; `evaluations = get_evaluation_count()`). Cancelled: `"Cancelled: {effort} in {format_duration(elapsed)} | Best error {format_error(result.fun)}"`; else `"Completed ({display name}): {effort} in {duration} | Error {format_error(result.fun)}"`. Then `" | " + summary_line(report)` when the fit has a report; `" | Solver did not converge: {message}"` when not successful and not cancelled [Rust: a message starting `Tolerance not reached` follows `" | "` alone: the search's fits converged, it is the tolerance that was missed]; `" | The project keeps its finished run of these settings"` when `kept`. [Rust: `Error {e}` reads `RMS error {e}` and `Best error` reads `Best RMS error`; a tolerance search's effort is `{fits} fit(s), {evaluations} evaluation(s)`.]
11. Completion chime unless cancelled.
12. Any exception in 6-11: print the traceback, status `Fitting error: {e}`, error chime, redraw the previous fit.
13. Always `set_fitting_ui(False)`.

Cancel button: `cancel_requested = True`; status `Cancelling... please wait`. [Rust: Cancel (the button, Esc, Fit > Cancel) stops a single fit at once. A job of several fits asks first, a question over the scrim while the job goes on: a sweep `Cancel sweep`, `{done} of {n} runs are fitted. Cancelling stops the sweep; the runs fitted so far are kept.`; the fits of several airfoils (19.18) `Cancel fitting`, `{done} of {n} airfoils are fitted. Cancelling stops the others; the runs fitted so far are kept.` (`0 of 1 airfoil is fitted. ...` for the selection's one airfoil; with a sweep on, `{done} of {n} runs are fitted. ...`, counting the runs of all of them); a tolerance search `Cancel search`, `The tolerance search has made {n} fit(s). Cancelling stops the search; the fits made so far are kept.` Its buttons are the title (it cancels) and `Keep fitting`, the default, which Enter, Esc and closing the question press, so a second Esc does not end the job. The job's end, while it asks, closes the question. Closing the window still cancels without this question (after the one about unsaved runs). Python asked nothing.]

#### 19.12.2 Live preview (`LiveProgress`)

Modes (combo `Live preview`: `Minimal`, `Moderate`, `Detailed`; default `Moderate`; tooltip `How often the plots update while fitting.` / `Minimal: only at the end. Moderate: once a second.` / `Detailed: every iteration (slower).`) [Rust: a segmented choice `Minimal | Moderate | Detailed` in the settings column, the row over Fit spline, each cell with its own tooltip: `Update the plots only when the fit ends`, `Update the plots once a second while fitting`, `Update the plots at every iteration while fitting (slower)`; Fit > Live preview holds the same three]. The current index is copied into a plain integer on every change and may change during a fit. `MODERATE_INTERVAL = 1.0` s, `STATUS_INTERVAL = 0.5` s. Constructed with the window, configs, logger, start time, `status_prefix` (default `""`) and the airfoil (default the window's).

`callback(x, error, preview=None, step=False)` (worker thread), returns true to stop:

1. `cancel_requested`: return true.
2. If `step`: mark that steps arrive. Else if steps have arrived: remember `error` as the last refit's deviation; return false.
3. Record: `iteration = increment_iteration()`; `logger.log(iteration, get_evaluation_count(), error, now - start)`.
4. Status text: `"{prefix}Fitting... {format_duration(elapsed)} | Evaluations {count} | "` + (steps arrive: `"RMS error {format_error(error)}"` [Rust: `"Control points {count} | RMS error ..."`, with the step's control points per section as in the count readout (`25`, `2 × 10`, or each section's, `13, 12`), since the search adds them as it goes] plus `" | Max deviation of last refit {format_error(dev)}"` [Rust: `of the last fit`] when known; else `"Best error {format_error(min of logged errors)}"`).
5. Clear the "drawn" event; publish `{x copy, preview, new: True, status}`.
6. Detailed mode: request an immediate tick (19.12.3) and wait for the "drawn" event in 50 ms slices, returning true if a cancel is requested meanwhile.
7. Return false.

`on_tick()` (GUI thread): nothing new -> return. If Detailed, or Moderate and at least 1.0 s since the last drawing: draw (show the loss, `update_live_plot(x, config, preview, tolerance)` (19.14.4), status = the published text), mark drawn. Otherwise mark drawn (releasing a waiting worker) and, if at least 0.5 s since the last status, show the status text.

`show_loss()`: put the logger's iterations, times and errors on the loss plot and refresh the trace if there is data.

#### 19.12.3 Background work (`run_in_background(work, on_tick=None)`)

Runs `work` on a daemon thread named `spline-fitter-work` [Rust: `spline-airfoil-designer-work`] while a local Qt event loop keeps the GUI responsive. A 50 ms timer (`TICK_MS`) calls `on_tick` (exceptions printed, not raised) and quits the loop when the thread has ended; `request_tick()` (callable from any thread) makes every running background job tick at once via a queued signal. During the work the interpreter thread switch interval is 0.0005 s (restored after). After the thread joins, `on_tick` runs once more. An exception from `work` is re-raised on the caller; otherwise its value is returned. Jobs may nest (a report measured during a fit).

#### 19.12.4 From optimizer result to fit (`make_fit_result`, worker thread)

`result.x is None` -> no fit. Else `FitResult(section_control_points, degree, final_error = fun, num_iterations = nit, num_evaluations = get_evaluation_count(), elapsed_seconds, converged = success and not cancelled, cancelled, section_knots, rms_error)`, then `report = fit_report(airfoil.sections, fit, precision=airfoil.precision, tolerance=opt.tolerance)`; a report exception prints `Fit report failed: {e}` and leaves `report = None`.

### 19.13 Parameter sweeps

A sweep runs when Fit is pressed with at least one sweep widget sweeping. Axes, in sidebar order (degree, control points, sections, smoothing):

| Widget | Axis name | Values | Applied as |
|---|---|---|---|
| degree | `Degree` | integers from min to max of (value, end) | `degree` |
| control points | `Control points` | same | `num_control_points` |
| sections | `Sections` | same | `num_sections`; Per junction entries are dropped when their count does not fit |
| smoothing | `Smoothing weight` | `sweep_values()` (19.21 item 4) | `smoothing_weight` |

1. Combinations: Cartesian product in axis order; a combination whose configuration has fewer control points than its `minimum_control_points` is left out and counted.
2. Reset cancel, results; the comparison x axis is the axis with the most values (first on ties); show its name on the comparison plot (x label, y `Error`, log y, linear x) without redrawing; clear the plot items, the comparison trace and its marker. [Rust: y `RMS deviation`; the step status ends `, RMS deviation {e}` and the final `Best: {values}, RMS deviation {e}`.]
3. `left_out` = `" | Left out {k} combinations with too few control points for their degree and junctions"` when `k > 0`. Status `"Sweep: fitting {count} splines ({names joined by ', '}){left_out}..."`.
4. `set_fitting_ui(True)`; for each combination `i` (1-based of `T`):
   1. cancel requested: mark cancelled, stop;
   2. `label` = `"{name} {value}"` pairs joined by `", "` (floats as `number(v, '.5g')`);
   3. airfoil: the current one if its section count matches, else re-split a copy;
   4. clear plot items, `reset_iteration_tracking()`, reset the loss plot, new logger, `LiveProgress` with prefix `"Sweep {i}/{T} | {label} | "`;
   5. run the fit in the background (as 19.12.1 step 6) and show the loss;
   6. a fit exists: store the earlier fits of a tolerance search `[D23]` (19.16.4), then `add_optimization_run(..., replot=False)`; if not cancelled, append `(values, fit)` to the sweep results; any exception: traceback printed, counted as failed;
   7. a cancelled fit marks the sweep cancelled; a finished fit becomes the current fit, is plotted with its comb, and the sweep comparison is redrawn (exceptions printed only);
   8. status `"Sweep: {i}/{T} ({number(100i/T, '.0f')}%) | {label}"` + `" | Failed: {e}"` or `" | Cancelled"` or `", error {format_error(comparison_error)}"`, then `" | {format_duration(elapsed)}"`; process events.
5. `set_fitting_ui(False)`.
6. With finished results: redraw the sweep comparison (marking the best: least `comparison_error`, first on ties); if not cancelled, apply the best values (19.13.1); the best fit becomes the current fit (plotted, comb refreshed, saving enabled); status `"Sweep {cancelled|complete}: {count} fits in {duration} | Best: {describe(best)}, error {format_error(best comparison error)}"`. Without results: redraw the previous fit; status `Sweep cancelled: no fit finished` or `Sweep failed: no fit succeeded`. Append `left_out`, then `" | {k} failed"` when any failed.
7. Error chime if any failed; else completion chime if not cancelled and results exist.

**Sweep comparison**: `sweep_series(config, opt, swept names, x axis)` over the project's runs [Rust: the continuity is compared as fitted, as a refit compares it (19.16.4): the run's settings and the configuration at the run's section count (without a per-junction list at another section count than the configuration's), each `as_fitted` on the run's own cut (15.4), and as they are for a run whose cut is not known]: a run belongs when its optimizer equals, its junctions equal (with `Sections` swept: Continuity and Type equal; otherwise `junction_specs()` equal), its tolerance presence equals, knot placement and parameterization equal, and every non-swept setting equals the sweep's base configuration, compared as configured: `num_control_points` (the configured count, also for tolerance runs), `degree`, `num_sections`, `smoothing_weight`. Points keyed by the run's swept values (later runs replace earlier ones with the same values) with `(axis value of the run, comparison_error)`; the points are sorted as `(x, error)` tuples (by x, then by error). Axis value (used for the keys and the plotted x value, not for the membership test above): smoothing -> weight; degree; sections; control points -> the fitted chain's count for tolerance runs, else the configured count. Plotted connected iff the x values are unique; the marker at the best result's x value of this sweep.

#### 19.13.1 Applying the best values

Inside one history group (19.8) `[D14]`: turn off every swept widget's sweep (sections first, then degree, then the others), then set their values in the same order. One undo step returns to the sweep settings.

### 19.14 Plots (`PlotManager`)

#### 19.14.1 Plot toolbar (above the main plot)

A reflowing row (spacing 6) of two groups: (a) `Knots` toggle (tool button, checkable; tooltip `Mark the curve points at the knots of every section.`), the `Curvature comb` split toggle with a drop-down arrow button, the `Deviation` split toggle with its arrow, stretch; (b) `Live preview` label and combo (19.12.2), stretch. [Rust: a `Curvature points` toggle (tooltip `Mark the curvature extrema the fit report counts (dots) and the inflections, where the curvature changes sign (rings).`) follows Curvature comb; on, every extremum `fairness` counts (the same samples and threshold; at the arc-length middle of the samples next to the one it turns from whose curvature is within the threshold of it, so that an extremum where the curvature is level, exactly or to within rounding, as on a straight stretch between two bends of one sign, is the middle of the level whichever way the curve runs, where the first such sample in travel order put it at the near end) is a dot of 8 px in its section's comb colour with a 2 px canvas ring, and every inflection is a canvas-filled ring of 8 px with a 2 px stroke in that colour, both drawn on top of the knots; kept as `display/extrema`. Inflections: walking the chain's samples in order, a sign counts once `|κ|` exceeds the same threshold; where it differs from the last counted sign, the samples between the two counted ones run within the threshold of zero, where rounding can flip the raw sign many times, or are exactly zero, which has no sign (a straight stretch along an axis computes +0.0 one way and a mix of +0.0 and -0.0 the other): a raw flip is a step between samples of opposite strict sign, or a stretch of exact zeros between them. Of those raw flips the one nearest the run's middle by arc length counts (its distances from the two ends of the run, each summed from its own end, differ least; two equally near, one each side, give the middle of the run itself), so that the inflection does not depend on the direction of travel (the first raw flip, as before, put the inflection of an S with a straight middle at the near end of the straight part, 2.08 from its middle where it now is within a sample step); the zero is bisected between that flip's samples, is the arc-length middle of its stretch of zeros, or is placed at the start of the next section when the flip is across a junction.] [Rust: two toggles stand before Knots, both checked unless the last session left them otherwise. `Curve`, a split toggle (tooltip `Display the fitted curve.` / `Use the arrow for its sampling density.`, arrow tooltip `Curve settings`): off, the curve is not drawn; its drop-down holds `Density`, a whole number 2..100 000, default 1000, stepping along 1, 2, 5, 10, ... (tooltip `Points the curve is drawn through in each section, evenly spaced` / `along its parameter. More keeps it smooth when zoomed in far.`), the number of parameter values `linspace(0, 1, density)` each section is drawn through (19.14.2 draws 1000). `Control polygon` (tooltip `Display the control points of every section` / `and the lines joining them.`): off, neither the control points nor their lines are drawn. Knots, comb, curvature points and deviation are of the fit whether the curve is drawn or not. Kept as `display/curve`, `display/curve_density` and `display/polygon`. The row's toggles are, in order, Curve, Control polygon, Knots, Curvature comb, Curvature points, Deviation; where the plot is too narrow for all, they take as many rows as needed, as many to a row as fit, and Live preview stands at the right of the last row, or under it when that has no room.]

Curvature comb toggle tooltip: `Display curvature as perpendicular lines from the curve,` / `blue and pink on alternate spline sections.` / `Use the arrow for quantity, height and density.` Its drop-down (arrow tooltip `Curvature comb settings`) holds a form (12 px padding): `Quantity` combo `Curvature (κ)` (0), `Gradient (dκ/ds)` (1), `Acceleration (d²κ/ds²)` (2), `Jerk (d³κ/ds³)` (3); `Height` spin 0..1000, 4 decimals, step 0.01, default 0.05, tooltip `Length of a tooth, in chords, where the quantity is 1 on the airfoil` / `scaled to a unit chord. The comb looks the same at any size of the data.`; `Density` spin 5..2000, default 250. [Rust: the row `Height` is named `Scale`, as the Deviation toggle's, and the tooltip's last line reads `Use the arrow for quantity, scale and density.` The drop-down stays open while a quantity is chosen from its list, and until its arrow or Escape closes it. The toggles stand in the legend strip under the profile, so every toggle's drop-down opens upward, over the profile (downward only where the window leaves no room above), and its arrow's chevron points the way it opens while closed and back toward the arrow while open.]

Deviation toggle tooltip: `Display the distance of every data point from the curve, magnified` / `along the normal, outward for a point outside, in the color of its` / `nearest spline section (as the curvature comb). The dashed lines` / `are the tolerance. Use the arrow for the height.` Drop-down (arrow tooltip `Deviation settings`): `Height` spin 0.001..1.0, 3 decimals, step 0.01, default 0.05, tooltip `How far outside the curve the tolerance is drawn, as a share of the chord` / `(the largest deviation when there is no tolerance).`

[Rust: `Deviation` shows the whiskers and the tolerance line together (19.14.5). Its tooltip reads `Display each data point's distance from the curve, drawn outward:` / `a dot for a point outside the curve, a ring for one inside,` / `in alert beyond the tolerance. The phantom line is the tolerance.` / `Use the arrow for the scale.` The `Scale` choice is `Auto` or `Fixed`. Only Fixed enables `Fixed scale` (0.001..1e9, shown in `g`, steps along 1, 2, 5, 10, ..., default 100). Both settings are kept as `display/deviation_auto` and `display/deviation_scale`.]

Drop-downs are `DropDownPanel`s (19.21 item 7).

Changes: Knots toggled -> show/hide knot markers of the current fit. Comb toggled off -> comb hidden and its settings cleared; on, or any comb setting changed while on -> comb redrawn from `(height, density, quantity)` of the current fit. Deviation toggled or its height (Rust: scale) changed -> deviation height = the value when checked, else none; redrawn for the current fit.

#### 19.14.2 Main plot

Aspect ratio locked 1:1; axis labels `x` (bottom) and `y` (left) [Rust: `x/c` and `y/c` where the airfoil lies at unit chord and level (19.11.1), else `x` and `y`]; the view box is a `SmoothViewBox` (19.20). Items (each holds all sections, separated by NaN gaps):

| Item | Style | Z |
|---|---|---|
| data points | no line; circles, size 4, brush `Ink.DATA` alpha 220, no pen | 5 |
| fitted curve | pen `Ink.CURVE`, width 2 | 10 |
| control polygon | dashed pen `Ink.CONSTRUCTION` alpha 170; squares size 6, brush `Palette.CANVAS`, pen `Ink.CONSTRUCTION` | 0 |
| knots | no line; diamonds size 8, brush `Ink.KNOTS`, pen `Palette.CANVAS` | 30 |
| comb teeth (parity 0, 1) | pen `Ink.COMB_EVEN`/`COMB_ODD`, alpha 90 | -10 |
| comb envelope (parity 0, 1) | pen same colour, width 1.5 | -10 |
| deviation whiskers (parity 0, 1) | pen `Ink.DEVIATION_EVEN`/`ODD`, alpha 90 | -10 |
| deviation envelope (parity 0, 1) | pen same colour, width 1.5; circles size 4, brush same colour, no pen | -10 |
| tolerance band | dashed pen `Ink.CONSTRUCTION`, alpha 110 | 0 |

Pens are cosmetic (width in pixels). Lines connect only finite consecutive values. Items hold exactly the values computed here; pyqtgraph's per-item `dynamicRangeLimit` (default 1e6) may clip far off-screen y values when drawing, which is the library's rendering, not the data.

- `plot_airfoil(coords)`: clear curve, polygon, comb, knots, deviation (and the live foot points); clear the loss data and trace; remember `coords`; set the data points; auto-range. [Rust: auto-range only into an empty plot. Where an airfoil shows already, the view stays as it is, zoomed or not, so that one airfoil after the other shows in the same frame (a project holds many, and a run selected in the table shows its own); the view is then held as after a zoom: the autoscale button shows, and it or a double-click fits the airfoil on screen. Only an airfoil of about the size of the one the view was last fitted to (neither more than twice the other across) that the view shows some of keeps the view; one elsewhere, or of another size (a drawing in millimetres after one at unit chord), is fitted. The left gutter is as wide as the y labels in view need (44 px at least, so `3000.05` fits).]
- `draw_spline(curves)`: curve = per section `curve.sample(1000)`; polygon = per section its control points.
- `plot_fitted_spline(fit)`: draw the fit's curves (built once per fit and cached); on an exception clear curve and polygon; refresh knots; refresh deviation; settle the range.
- Knots: for each section, the curve points at the distinct values of its knot vector (exceptions ignored).
- `clear_plot_items()`: curve, polygon, comb, knots, deviation (not the data points).

[Rust: The profile, trace and Points table share one probe. A click or tap on a data point, curve or trace station selects its row. A table click keeps the chosen cells and pins the last point of the range. Each selected data point is marked in both plots. Another point replaces the pin. A blank click or Escape clears the selection when no popup owns the key. A change of run keeps the station at the nearest available point, even when the trace is folded. Control rows select control points separately. Ctrl+C copies the selected cells, including a row picked in a plot while the table is folded away.]

#### 19.14.3 Curvature comb

`COMB_FINE_SAMPLES = 4000`, `COMB_TURNING_SHARE = 0.5`. For `density = max(5, density)`, `chord` = the x range of all curves evaluated at `linspace(0, 1, 200)` each (their domain is `[0, 1]`; 1 if the range is 0) [Rust: the chord of those samples (12.3 [Rust]), whatever their place and tilt]; for each section `i` (parity `i mod 2`; parity 0 = first, third, ... in `COMB_EVEN` blue, parity 1 in `COMB_ODD` pink):

1. `comb_parameters(curve, n)`: fine grid `linspace(0, 1, max(4000, 20n))` (the curve's whole domain, `[0, 1]` for the application's clamped knots); speed `|C'|`; `κ` (2.4 application guard); `s` = cumulative trapezoid of speed; `turn` = cumulative trapezoid of `|κ|·speed`, where NaN values of `κ` are replaced by 0 before the product is formed and integrated. If `s_last <= 0`: `linspace(0, 1, n)`. Else `measure = s/s_last`, and if `turn_last > 0`, `measure = 0.5·measure + 0.5·turn/turn_last`. Teeth at `interp(linspace(0, 1, n), measure, grid)`.
2. `comb_values(curve, t, q)`: `q <= 1`: `κ` or `dκ/ds` at `t` (comb guard of 2.4). `q >= 2`: on the fine grid of `len(t)`, `dκ/ds` and arc length `s`; keep the first grid point and every point whose `s` is strictly greater than that of the grid point immediately before it (compared with its neighbour on the full grid, not with the last kept point); apply `q - 1` times NumPy `gradient(values, s, edge_order=2)`; interpolate at `t`.
3. Tooth: base `C(t)`, unit normal `(y', -x')/|C'|` (zero where `|C'| <= 1e-12`), tip `base + value·height·chord^(q+2)·normal`. [Rust: for `q` = 1 and 3 the tip is `base + side·value·height·chord^(q+2)·normal`, `side` = +1 when the curves, at `linspace(0, 1, 200)` each in chain order, enclose a positive shoelace area (counterclockwise, Selig order), -1 a negative one; an area within `1e-12·size²` of zero (`size` the largest `|p|` of the samples: a straight line, or a point-symmetric S) has no turning sense and rounding gave it a sign, often the same both ways round, so `side` is then the sign of the run from the first sample to the last, its x, or its y when the x is within `1e-12·size` of zero (+1 where that is 0). The same `side` orients the data outward for the deviation whiskers and the tolerance line. Listed the other way the right normal turns round, κ and d²κ/ds² change sign with it, but dκ/ds and d³κ/ds³ do not (an odd number of derivatives along an arc length that runs the other way), so their combs changed sides; with `side` every comb is where it is for counterclockwise points whichever end they are listed from. The same tip is `base + shown·height·chord^(q+2)·outward`, `outward = side·normal` and `shown = side^(q+1)·value` (`overlays::shown_sign`): κ times `side` is positive where the outline is convex, and its derivatives are taken along the arc run counterclockwise, which is the arc as listed times `side`. `shown` is the value the comb's tooth holds and every curvature the application shows is so signed: the trace's curvature channel and its readout, the curvature points' values there and the data's own curvature (its Menger curvature times `side` of the data before a fit, of the curves after one). So every curvature shown is the same at the same place of the outline whichever end its points are listed from, and as before for counterclockwise points. The report's curvature figures (12.3) are sizes or counts, the same either way.]
4. Teeth item: per section, the x (and y) values are, for every tooth in order, `base, tip, NaN` (three entries per tooth, so a section's list ends with a NaN); the sections of one parity are concatenated with one further NaN between consecutive sections. Envelope item: per section the tips as a polyline (no NaN), sections of one parity joined with one NaN between them.

Any exception clears the comb.

#### 19.14.4 Live drawing (`update_live_plot(x, config, preview=None, tolerance=None)`)

Curves from `preview = (control points per section, knots per section or None, degree)` when given, else from `x` decoded as `S` sections of `n` points (`x[2k], x[2k+1]`) on open uniform knots. Draw the spline; the comb if enabled; knots if enabled; the deviation (live mode) if enabled, from a temporary fit with those control points and knots. All exceptions are swallowed.

#### 19.14.5 Deviation

Hidden when the height is none or fewer than 2 data points. With the data `coords` and a fit:

1. Foot points (12.5): live mode refines the previous live step's parameters (`start`) and stores the new ones; finished fits are measured once and cached per (fit, coords). [Rust: every shown curve, live or finished, is searched once and cached until the curves change.]
2. `reference = tolerance` (without a tolerance, `max|signed distance|`); `chord` = x range of `coords`; if either `<= 0`, hide. [Rust: the tolerance, in chords, is drawn in the units of the points: times the airfoil's chord (12.3 [Rust]).]
3. `scale = height·chord/reference`; tips `foot + scale·distance·normal`.
4. Split the points into runs of equal nearest section; each run after the first begins at the last point of the previous run; a run goes to the parity of its section. Whiskers foot→tip, laid out exactly like the comb teeth of 19.14.3 step 4 (`foot, tip, NaN` per point, one further NaN between runs); envelope through the tips, like the comb envelope (runs joined with one NaN).
5. Tolerance band (only with a tolerance): for each section, 400 parameters over its domain; offsets `±(scale·tolerance)` along the right normal `(y', -x')/|C'|` (denominator floored at 1e-300); the lines in the order section 1 `+`, section 1 `-`, section 2 `+`, ..., joined with one NaN between consecutive lines.

[Rust: steps 3 to 5 differ. Auto draws the reference at 14 screen points at any zoom. Fixed multiplies each distance in data units by the chosen scale. Every whisker uses that same scale, including misses. With `outward = +1` for counterclockwise data and `-1` otherwise, the tip is `foot + scale?|distance|?outward?normal`. It is a dot outside the curve (`outward?distance > 0`) and a ring inside. A miss changes the stroke and tip to alert and makes them thicker. The envelope runs through the tips in data order and splits where the side changes, both pieces ending at the interpolated foot at zero distance.

The profile shows the phantom line only with Deviation on and a maximum-deviation tolerance. It runs through the data points offset by `scale?tolerance` along the data polygon's outward normal. The reference comes from the settings before and during a fit and from the shown run thereafter. The trace has its own tolerance corridor. A missed worst point keeps its target and callout even with Deviation off.]

6. Any exception hides the deviation.

For a finished fit, the tolerance is `report["tolerance"]` (none without a report); live, the running fit's tolerance.

#### 19.14.6 Loss plot

Toolbar: caption `CONVERGENCE`, stretch, `X axis` combo `Iterations` ("iters", default), `Time` ("time"); `Log scale` combo `None`, `X only`, `Y only` (default), `Both`. [Rust: in the report column's Solver group, under the chart: `X axis` a segmented choice `Iterations | Time`, then `Log scale` a segmented choice of four, `None | X | Y | Both` (Y the default), each cell with a tooltip saying which axes are logarithmic.] Axis labels: bottom the X axis text at start, then `Iterations` or `Time (s)`; left `Error`. One trace: no line, circles size 4 in `Ink.TRACE`. [Rust: left label `RMS error`.]

Data: iteration numbers, times, errors floored at `1e-12`. `set_loss_curve_data(mode)`: x = iterations or times; empty -> empty trace; else `n = min(lengths)`, indices `unique(round(linspace(0, n-1, min(n, 100000))))` (`MAX_PLOT_POINTS = 100000`). Changing the X axis relabels, auto-ranges and redraws; changing the scale sets log modes and auto-ranges. `reset_loss_plot` clears the plot and data and recreates the trace.

#### 19.14.7 Comparison plot

Toolbar: caption `RUNS`, stretch, `X axis` combo listing every explorer column name (default `Control points`; tooltip `The explorer column the runs are plotted along.` / `Only the runs that pass the explorer's filter are shown.`), `Y axis` combo listing the metric columns (default `Error`; tooltip `The fit metric plotted for each run`). Both combos are compact (minimum 4 characters) and their lists as wide as the longest name plus 24 px. [Rust: the combos are as wide as their longest name and sit at the right of the header, the caption at the left, as in the convergence block's header.] Initial axes: bottom `Control points`, left `Error`, log y. [Rust: default y axis `RMS deviation`; there is no Error column.]

[Rust: the `Y axis` combo stands first, then the `X axis` combo. The y axis lists every column (tooltip `The column plotted for each run`), not the metric columns alone, so any column plots against any other; the columns have no Metric flag. The x axis lists `Sorted` and then every column (tooltip `The column the runs are plotted along, or Sorted: the runs one after` / `the other, in the order of their y values.` / `Only the runs that pass the explorer's filter are shown.`). A run with a blank cell in a plotted column is left out. A column whose plotted cells are not all numbers (text, `yes`/`no`) is categorical on either axis: its distinct texts, sorted without regard to case, at 0, 1, 2, ... with the texts as the axis' labels, and no log scale. Of a categorical axis' labels in view, from the first on, each is drawn that keeps 6 px clear of the one drawn before it; a category without a label has no tick or grid line. A y axis of whole numbers ticks only whole numbers, as the x axis does. `Sorted`: the runs' x values are 1, 2, 3, ... in the order of their y values, the smallest first, runs of one value in the table's order; the axis is labelled `Runs sorted by {y column in lower case}` and the points are connected. The tooltip's value is the cell's text for a categorical y column. The choice is kept as `display/runs_x` (`Sorted` or a column's name) and `display/runs_y`.]

Items: a trace (line `Ink.TRACE` width 1.5 when connected, else no line; circles size 6 in `Ink.TRACE`) and a marker (circles size 13, brush `Ink.MARKER` (orange), pen `Palette.CANVAS` width 2), the marker excluded from auto-range while the trace reserves room for it. [Rust: hovering within 8 px of a run's point shows a pointing hand and the tooltip `"Run {number}: {n} control points, {y column in lower case} {value}"`; a click selects that run as a plain click on its row does (19.16.6), loads it into the plots and scrolls its row into view. A sweep's points have no tooltip. While a tolerance search runs, the plot follows its refits instead: x `Control points` (each junction point once), y `Max deviation` (log), a point per finished refit in order of x, the latest one marked, and the tolerance line; at the search's end it shows the project's runs again.]

`refresh_comparison_plot()` (on explorer filter changes, combo changes, run list changes, after adding runs with `replot`):

1. Rows = the explorer's visible rows in table order; points `(x, y, run)` where `x` is not `None` and `y` is a number (bools are not numbers). [Rust: along `Control points`, a tolerance run's `x` is its fitted chain count (`result.num_control_points`), as in the sweep comparison (19.13); the column itself still shows the configured count.]
2. If any `x` is not a number: labels = the distinct `x` texts sorted case-insensitively; `x` becomes the label's index; tick labels at those positions.
3. `log_x` = the column is a log column, no tick labels, and all `x > 0`; `log_y` = the column is a log column and all `y > 0`.
4. Sort points by `(x, y)`; set axes (labels = column names, log modes, ticks), the trace (connected iff `x` values are unique), auto-range; remember the points; mark the selected runs (marker at their points).

Refilling the explorer forgets the remembered points without redrawing. Marking the selection (on every selection change) redraws the whole plot first when no points are remembered; otherwise it only moves the marker. A sweep draws its own series (19.13) and leaves no points remembered, so the next selection change, filter change, axis change or `replot` run addition replaces the sweep series with the explorer's runs.

### 19.15 File actions

#### 19.15.1 Save fitted airfoil

No fit or no airfoil: status `No fitted spline to save.`. Integer dialog title `Save fitted airfoil`, label `Points per side, spaced closer toward the leading and trailing edge`, default `max(20, (N + 1)//2)`, range 3..100000; cancel -> status `Save cancelled.`. Points = `resample(curves, n, "cosine")` (13.4). Save dialog title `Save fitted airfoil`, default `<home>/{file_stem(filename or name or "airfoil")}_fitted.dat` `[D16]`, filter `Airfoil data (*.dat)`; cancel -> `Save cancelled.`. Write with `export_airfoil_data(path, points, name=name or filename, precision=max(6, precision))`. [Rust: where the airfoil was loaded, in its units, with `precision = max(precision, d)`, `d` the fewest decimals that resolve a millionth of the chord, `max(0, ceil(6 - log10(c)))` (6 at unit chord, 4 for a chord of 250).] Status `Saved: {path}`; any exception: `Save failed: {e}`, error chime.

#### 19.15.2 Save spline

No fit: `No fitted spline to save.`. Default `<home>/{file_stem(filename or name or "airfoil")}.deg{p}.spline.dat` `[D16]`, dialog title `Save spline control points`, filter `Spline data (*.spline.dat)`; cancel -> `Save cancelled.`. Continuity = `junction_specs()` of the run whose result is the shown fit, else of the sidebar's spline configuration (a `ValueError` -> no continuity). `export_spline_data(path, p, control points, name=name or (filename or name), precision=12, section_knots=[knots(i) as lists], continuity)`. `Saved: {path}` / `Save failed: {e}` + error chime.

#### 19.15.3 Export CAD

No fit: `No fitted spline to export.`. Dialog `Export CAD` (form):

- `Format` combo: `STEP AP214 (*.step)` (`.step`), `IGES 5.3 (*.igs)` (`.igs`), `DXF R2000 (*.dxf)` (`.dxf`); initial index QSettings `cad_format` (default 0).
- `Units` segmented `mm`, `m`, `inch`; initial `cad_units` (default `mm`; unknown -> first).
- `Scale` scientific spin `1e-6 .. +∞`, initial `cad_scale` (default 1.0); tooltip `Coordinates are multiplied by this factor, for example the chord length.` [Rust: the scale is the chord length of the exported airfoil, whatever units its points are in: the coordinates are multiplied by `scale / c`, `c` the airfoil's chord (12.3 [Rust]; 1 at unit chord, as before), so a remembered 250 makes a 250 mm chord of a file in millimetres too. Tooltip `The chord length of the exported airfoil, in these units.`; a note under it gives the factor, `The coordinates are multiplied by {scale / c:.4g}`.]
- `Sections` check box `Merge sections into one curve`, initial `cad_merge` (false); tooltip `Write the whole chain as a single B-spline (junctions become knots).` / `Otherwise every section is its own curve.`
- `Trailing edge` check box `Close a blunt trailing edge with a line`, initial `cad_close_te` (true).
- A button box (19.21 item 13) with `Export...` (accept role, default) and `Cancel` (reject role). Cancel -> status `Export cancelled.`.

On accept: store the five values; save dialog `Export CAD` with default `<home>/{file_stem(filename or name or "airfoil")}{suffix}` and the format's text as filter; cancel -> `Export cancelled.`. Export: `curves = scipy_curves(fit)`; merged into one (14.7) when asked; when closing is asked and `trailing_edge_segment(curves)` is not `None`, append it; `write(path, curves, name=name or filename or "airfoil", units, scale)` [Rust: `scale / c`]. Status `Exported: {path}`; exception: `Export failed: {e}`, error chime.

#### 19.15.4 Fit report

[Rust: no window. The bottom-left block (the convergence plot) has three caption tabs in its header, `CONVERGENCE`, `REPORT` and `SHAPE` (the chosen one in the text colour, the others in the caption grey, lighter on hover; the X axis and Log scale combos only with Convergence). Report shows the document below for the shown fit (the current fit or the run picked in the explorer), framed as the plots; Shape shows the shape plot filling the block (legend 8 px and 16 px apart when the chart is under 160 px high). Without a fit, or while fitting, a centred hint in the caption grey. View > Fit report (no ellipsis; Ctrl+R) chooses Report; no fit: `No fitted spline.`. The chosen tab is kept between sessions (settings key `view/bottom`). With Report a copy button at the right of the header (a flat glyph of two sheets, `CONTROL_HEIGHT` square, named `Copy` for assistive tools; after it copied it shows a check for 1.5 s and is named `Copied`; tooltip `Copy the report as text: a line per value, tab separated, so it` / `pastes into a spreadsheet as cells`) puts the report on the clipboard: the title, then `label<TAB>value` (a note in parentheses after the value), then a blank line and the junction table with tab separated columns; status `Copied the fit report`. Rows are 24 px apart.]

No fit: `No fitted spline.`. If the fit has no report: status `Measuring the fit...`, compute `fit_report(sections, fit, precision)` in the background and store it on the fit; else, if the report lacks `max_thickness`, add the shape keys (12.3) [Rust: a stored report (15.4) is shown as it was measured, at once: a measure it holds is never taken again, whether the way it was taken has changed since or not, as there is no version to tell. What it lacks is measured now, on its own copy, the worst point on the airfoil's points (`Report::complete`): a run of an older file shown before the background measuring reached it (15.4, 15.9). The Shape chart's curves are measured when the chart is first drawn, not with the report. The junction caution reads each junction's jumps and its stored size (12.3); only a report without sizes has them measured. With the library's 12,407 runs a run's report shows in about 25 ms once measured, where it took about 45 ms when every showing measured the curvature measures and the shape again (about 100 ms for a run not measured yet, its worst point measured too); each run's curvature measures were taken again on every showing before, as a report of Python or of format 2 had each section's extrema, which beside the curvature points that count along the chain (12.2) showed, for the NACA 0012 default fit of two sections, 2 extrema next to 3 dots: the import now leaves those out (15.9)]. Title `name or filename or "Fit report"`. Shape = `airfoil_shape(fit)`; chart = the shape plot when available. Show a modal document (19.21 item 10) titled `Fit report`, 560 × 520 px (720 px high with the chart). Exception: `Report failed: {e}`, error chime.

Shape plot: axis labels `Chord (%)` and `Percent of the chord`; minimum height 200 px; legend at offset (-12, 12); `Thickness` line (`Ink.TRACE`, width 1.5, solid) and `Camber` line (`Ink.CONSTRUCTION`, width 1.5, dashed) over `100·x`, `100·value`; a dot (size 7, brush the line colour, pen `Palette.CANVAS` width 2) at each maximum (`100·max_x`, `100·max`); restyled on theme changes.

#### 19.15.5 Export runs as Parquet

[Rust, desktop only: the browser version has no such entry (its build leaves the Parquet writer out). File > `Export runs as Parquet...`, in the project group after `Save project as...`, is enabled while the project has a run (disabled with the tooltip `No runs yet: fit an airfoil first`); also while a fit runs, as the file is of the runs the project holds then. Without runs: status `No runs to export`. A save dialog titled `Export runs as Parquet`, in the home folder, with the default name `{stem}_runs.parquet` (`stem` the project file's name without its extension, else the file base of its only airfoil, else `project`; `file_stem` sanitized) and the filter `Parquet (*.parquet)`; cancel: `Export cancelled`. The file (17.1) holds every run of the project, a row a run by number, and every column of the run table (19.17.1), the hidden ones too, in the order the log shows them (`Run` and `Airfoil`, then the others in the user's order). A measure the background measuring (15.4) has not reached yet is null. It takes the target's place only when it is whole. The file is written on a thread of its own, from a copy of the project as it is when the export starts (its lists share the runs, so the copy costs nothing worth measuring): about 0.3 s for the 12,407 runs of a library project, which held the window before. Status `Exporting {n} run(s) to {path}` meanwhile, with nothing disabled but the entry itself (tooltip `The runs are still being exported`, which is also the status if an export is started again); then `Exported {n} run(s) to {path}`; an error: `Could not export the runs: {e}` with the error chime. No progress bar: the window goes on meanwhile, so nothing waits behind a dialog, and the export does not change the project. Closing the window meanwhile (after the question about unsaved changes, if any) waits for the file, which the process would otherwise cut off as it ends: the window stays, with the status `The window closes once the runs are exported` (again if it is told to close again), and closes once the file is written; a running fit is cancelled then, as closing does. If the export fails the window stays, shown again, with the error.]

#### 19.15.6 Save splines of the selected runs

[Rust. File > `Save splines of the selected runs...`, after `Save spline (.spline.dat)...`, writes a spline file of each run the log's selected rows show into a folder: a run's row its run, a search's row the fit it ended on (19.16.6), an airfoil's row its best run (19.17), each run once however many rows show it, in the order of the log's rows (selected rows its filters hide, or a closed folder holds, after them). It is not available with nothing selected (`Select runs in the log first`) and in a browser without the File System Access API (`Needs Chrome or Edge, which can open folders and files directly`); it is available while a fit runs, as the files are of the runs the project holds then. Nothing selected: status `Select runs in the log first`.

A folder picker titled `Save splines of the selected runs`, in the home folder (in Chrome and Edge the browser's folder picker); cancel: `Save cancelled`. Each file is named by 16 and written exactly as Save spline (19.15.2) writes the run when it is shown: its curve as shown (mapped by its transform where it has one), the airfoil's name, degree, control points, knots and the continuity of its junctions, 12 decimals.

Where files of those names are in the folder already (told apart whatever their case), a question asks once: title `Save splines`, text `{k} of the {n} spline files are already in {folder}. Replace them, or skip them and save the others?` (`{name} is already in {folder}. Replace it, or skip it and save the others?` for one of several, `All {n} spline files are already in {folder}. Replace them?`, `{name} is already in {folder}. Replace it?` for the only one), buttons `Replace {k} files` (`Replace {name}` for one, its noun `file` where the name is longer than 16 characters; destructive), `Skip existing` (the default, which Enter presses) and `Cancel` (status `Save cancelled`). Replace writes over them, Skip existing writes the others.

On the desktop the folder is listed once to find the files there already: a name is there where the listing has it, or has it in other case and the folder takes it for the name (asked of the folder for those alone), so a folder that tells names apart by their case is asked as it tells them. (Each name was asked of the folder before: 1.1 to 1.4 s for the library's 12,407 files, against 23 ms for the listing.)

The files are written as a project is saved (19.16.3): on the desktop each is made and written by threads of their own, as many as measure runs (19.17.1); in the browser each is made a slice of 100 ms a frame, and the browser writes them all together at the end. The window waits for them 100 ms: written by then, or a tenth of them or more, the rest is written at once. Otherwise a dialog shows the writing: title `Save splines`, the text `Writing {n} spline files to {folder}` (the folder cut in the middle where it is long), the progress bar of 19.16.2 at the share of the files done, `Cancel keeps the files written so far.` (in the browser `Cancel saves none of them.`) and `Cancel`; the status line says `Saving {n} splines to {folder}`. The window is drawn meanwhile; behind the dialog it takes no input. A file is whole once written, so `Cancel`, Escape or closing the dialog stops the writing and keeps the files written: the status below with ` | cancelled, {k} not saved` after the skipped files (in the browser, where none is written yet, `Save cancelled`). The library's 12,407 files took 11 to 29 s in one frame before, nearly all of it the writing.

Status `Saved {n} spline(s) to {folder}` (the folder's path; in the browser its name), then ` | skipped {k} already there` where files were skipped, then ` | cancelled, {k} not saved` where the writing was cancelled, then ` | {f} failed: {name}: {why}` (the first failure) where files could not be written, an error with the error chime, the message log listing each failure (`Could not save {name}: {why}`).]

### 19.16 Projects in the window (`ProjectManager`)

State: project, path, `modified`, selected runs, a stack of deletions, `last_number` (highest number given), comparison points.

[Rust: a project holds several airfoils, and one of them is on screen (`current`). State also: the current airfoil's key and, for the session, the file each airfoil was read from. There is no `last_number`: the project holds its counters `next_run` and `next_search` (15.6), so a number is never given twice, also after reopening; at the counter's end the fit or search is not added and the status says so.

- Opening, pasting or creating an airfoil (19.11) does not ask about unsaved runs and does not reset the project: the airfoil is added to it (a project is made when there is none) and shown without a fit. An airfoil the project holds already (the same coordinates bit for bit, name and file name, however it is split; the decimals are not compared, as they are how the points were read, and the airfoil keeps those it was fitted with) is not added again: it is shown, with its latest run. The coordinates are those that load (3.7): the same file loaded with other Normalize or Align choices is another airfoil, and so is a file opened in its own frame that the project holds normalized by an earlier build (15.3). Adding an airfoil sets `modified`: it is a change to the project.
- `File > New project` (Ctrl+Shift+N, enabled with a project and no running fit): `confirm_discard()` (status `Cancelled: the project stays open`), then no airfoil, no fit and `reset()`; status `New project`.
- The Data section (19.5) names the airfoil on screen, as with one airfoil; it has no list of the project's airfoils. Another airfoil is put on screen by selecting one of its runs in the run table (19.17), whose Airfoil column names and filters them; one without runs, by opening it again (19.11), which shows the one the project holds. `switch_airfoil(id)` shows an airfoil with its latest run, status `Showing {name} ({N} points), run {number}` or `..., not fitted yet`: for the airfoil that takes a removed one's place, and a restored one. The sidebar's settings stay.
- Normalize and align to curve (the report's notice, `NoticeAction::NormalizeAndAlign`), of one run: offered for the shown run (a run of its own, or a fit of a search, also on its search's row), not while fitting nor for a cancelled or failed fit nor for a fit no run keeps, where the run has no transform, its points lie at unit chord (their chord, 3.7, within 5e-3 of (0, 0) to (1, 0): normalized and aligned by the load window, or written so) and its curve has a chord (13.2, `Chord::of_curves`) whose nose lies more than `r` from (0, 0), whose trailing edge lies more than `r` above or below its nose, or whose length is off 1 by more than `r`, `r = max(0.5·10^-decimals, 1e-12)` (half a unit of the points' last decimal: the data cannot tell less). Points in their own units (millimetres, percent, turned) get no notice: there its numbers would only say that the outline is not normalized. Its text is one sentence that names the fitted curve first and gives only the clauses that are off, each by more than `r`, joined with commas and a final `and` (the chord's two parts share `the chord is`), then the scope: `On the fitted curve, the nose is {|le|:.3g} from (0, 0), the chord is {angle:.3g} degrees off level and {length:.6g} long. This moves this run only.`; one clause: `On the fitted curve, the chord is {angle:.3g} degrees off level. This moves this run only.`; two: `On the fitted curve, the nose is {|le|:.3g} from (0, 0) and the chord is {length:.6g} long. This moves this run only.` (`{angle}` the chord's angle to the x axis, whichever way). Its button `Normalize and align to curve`, with the tooltip `Transform this run, its curve and its data together, so the fitted curve's nose lands on (0, 0) and its trailing edge on (1, 0). Other runs and the airfoil's points stay as they are.` Applying it (`ProjectFile::transform_run`) sets the run's `transform` (15.4) to the chord of its curve as fitted (`Run::curve_chord`), the similarity `Chord::place` that puts that nose on (0, 0) and that trailing edge on (1, 0). Nothing else changes: the airfoil's points, the run's curve as stored (its control points stay as fitted), its cut and report, and every other run and search. Everything shown, measured, exported or copied of the run goes through the map: its curve as shown (`Run::shown_result`: the control points mapped, knots, errors and report kept, a similarity keeping every measure in chords; values in units scale) and its sections (`ProjectFile::sections_of`: the points, the sections and an inserted junction mapped, the indices kept, the decimals `scaled_precision(decimals, 1/length)`, 3.7). So the profile and the trace draw the points and the curve transformed, the report and the Points tab measure and list them so, and Save fitted airfoil, Save spline and Export CAD write them so. A run compared with the shown run (a selected run drawn with it on the profile) is drawn in the frame of the points on screen: its curve as fitted, mapped by the shown run's transform where that has one, so every curve lies on the points it fitted. The run table, the runs plot and Export runs as Parquet give its stored values, which are in chords and hold under the map. The map is the stored curve's chord, which it maps to the shown curve's: applying it again sets the same transform, and the shown curve's nose is at (0, 0) and its trailing edge at (1, 0) to 1e-12. `modified` is set and the run is shown again; status `Run {n} normalized and aligned to its fitted curve.`, message log `Run {n} normalized and aligned to its fitted curve (nose {|le|:.3g} from (0, 0), chord {angle:.3g} degrees off level and {length:.6g} long before).` The report of a transformed run says, where the notice was (after its verdict, in Reading ink without the alert bar), `Normalized and aligned to its fitted curve. The airfoil's points are unchanged; this run shows them moved with it.` with the secondary button `Revert` (tooltip `Show this run as fitted, on the airfoil's points as they are.`), which clears the transform (`ProjectFile::revert_transform`): the run is shown as fitted again, exactly; status `Run {n} reverted to the airfoil's points as they are.` A fit made while a transformed run is on screen is of the airfoil's points as stored (and of their decimals, which the automatic tolerance takes), and its run has no transform. Neither is a settings change: undo (19.8) does not take them back.
- Every run and search is of one airfoil (in the file it is nested in it, 15.3). The project's containers are these two, airfoil > runs and searches, search > fits (a sweep is runs only), and the run table shows both as folders (19.17.3). An airfoil added in the session (opened, pasted, created) opens in the table, and a fit of the airfoil on screen opens its airfoil, so the new run or search is listed. Loading a run into the plots (19.16.7), also by selecting it, first shows its airfoil when another is on screen. A run or search replaces one of the same settings (19.16.4) only of the same airfoil. A sweep's comparison series (19.13) are the runs of the airfoil on screen.
- `Edit > Remove airfoil from project` (enabled with an airfoil and no running fit) removes the airfoil on screen with its runs and searches, as one deletion that `Restore deleted runs` brings back (status `Restored {name} and its {k} run{s}`, the airfoil on screen again). With runs it asks first: title `Remove airfoil`, text `Remove {name} and its {k} run{s} from the project? Edit > Restore deleted runs brings them back.`, buttons `Remove` (default) and `Cancel`. [Rust: the question offers to keep the airfoil too: text `Remove {name} and [its run|its {k} runs] from the project, or delete [its run|its {k} runs] and keep the airfoil? Edit > Restore deleted runs brings them back.`, buttons `Remove {name}` (destructive, default: what the command names; a name longer than 16 characters gives way to `airfoil`, as does a shorter one where the three buttons would not fit the question's 380 width: the text names what goes with it), `Delete {k} run{s}` (destructive) and `Cancel`: the buttons of Delete's question below. Delete deletes every run and search of the airfoil, which stays on screen, not fitted (status as Delete's below; restoring them says `Restored {k} run{s}`).] Then the airfoil that took its place in the list shows (else the one before, else none); status `Removed {name}[ and its run| and its {k} runs] from the project; Edit > Restore deleted runs brings them back`. Removing and restoring set `modified`, with runs or without. [Rust: runs never take their airfoil along: an airfoil goes only where the user asks to remove it (Remove airfoil, or Remove in the question of 19.16.6), and stays, with its points, listed `not fitted`, saved and selectable, when its last run goes.]
- Opening a project selects the first row of the run table that shows a run (an airfoil not fitted is passed over), as a click on it does (19.16.6): that run (a search's row: the fit it ended on; an airfoil's row, 19.17.3: its best run) shows in the plots, on its airfoil, and in the info box, so that the table, the plots and the info box are of one run. The table's folders (airfoils and searches) start closed, except those that hold the run shown, which open; the selected row is brought into view. The sidebar is set to the last run's settings (19.16.2, step 4.3), as the work was left. Before, the last run showed in the plots without being selected, so the info box named its airfoil and asked for a run to be selected. A project without runs, or whose rows the filters all hide, shows its first airfoil without a fit. Status `Loaded project with {a} airfoils and {k} run{s}, showing {optimizer}` (`{a} airfoils and ` only when `a != 1`; `{optimizer}` of the run shown, and without `, showing ...` when none shows). The warnings of an import (15.9) follow, each after ` | `.
- `Save project as` proposes the project's own name with `.splineairfoil`, in its folder, for a project that has a file (`library.asfproj` of an older version: `library.splineairfoil` beside it); else `{file base of the airfoil}.splineairfoil` for a project of one airfoil, else `project.splineairfoil`, in the home folder. A name chosen without `.splineairfoil` or `.asfproj` (any case) gets `.splineairfoil`, and the question about replacing a file follows as before; a name typed with `.asfproj` is kept, as chosen.
- The label (19.16.5) is `"{name}{'*' if modified}\n{a} airfoil{s}, {k} optimization run{s}{searches}"`. A project exists from the first airfoil on, so with an airfoil and no run it reads `Unsaved project\n1 airfoil, 0 optimization runs`.
- The run table (19.17.1) has a second column `Airfoil` (the airfoil's name, tooltip `The airfoil the run fitted`), and the info box under the table names the airfoil of the run or search selected (below). The table and the runs plot show the runs of every airfoil; the column's filter narrows them to one. A column order stored without a column places it after the column it usually follows.
- The run table's box is as tall as the pivoted table needs (a row of 28 px per column, 10 px for its scroll bar and the 1 px border), pivoted or not, so it does not change when Pivot is switched; where the panel is too short for that, it takes what the info box and the buttons leave (at least 80 px). The button row stands at the panel's end, and one info box in place of the run details (19.16.6) takes all the room between the table and the buttons, whatever is selected, so nothing moves when the selection changes. It has no border and no fill of its own, and its content stands at its top, flush with the table at the left: the airfoil's name (19.5) as its title; muted and wrapped, the first line of the airfoil's file (not for an airfoil whose first line says no more than its file name, or that has no file); then what is selected: the message of no or several runs, or the pairs of the one run or search. Every value has its label, and the airfoil is named once, by the title: a run's pairs begin with `Optimizer` (the optimizer's display name, Python's title of the details), a search's with `Tolerance search` (its number), and neither has an `Airfoil` pair. The airfoil is the one of the run or search selected, else (none or several selected) the airfoil on screen; without an airfoil the box has only the message. The hint of the empty table is centred where the cells will be: beside the row names when pivoted, below the header otherwise.
- The rows of the run table and its column widths are made when the project, the filters, the sorting or the open searches change, not on every frame (a project of 12 000 runs draws in under 10 ms). Each row's cells are written and measured once for what the row is made of (its run and airfoil; a search, its fit and airfoil; an airfoil, its run count and best run): a run added or changed writes and measures its own row alone, the others keep theirs. The runs plot's tooltips are written when a point is hovered.]

#### 19.16.1 Reset and unsaved changes

`reset()` (on a new airfoil): clear project, path, modified, deletions and `last_number` [Rust: the counters go with the project]; label and title (19.16.5); disable Save project actions; empty the explorer; refresh the comparison plot; update run buttons.

`confirm_discard()`: true without a project or without unsaved changes. Else a message box: title `Unsaved runs`, text `Save the changes to {basename of path, or "the project"}?`, informative `Runs that are not saved are lost.`, buttons `Save` (default), `Don't save` (Discard), `Cancel` (escape). Save -> save (19.16.3), true iff no longer modified; Don't save -> true; Cancel -> false. [Rust: the question is a dialog of the app (`dialogs::Confirm`) with the text in one paragraph and the buttons `Save` (default), `Don't save`, `Cancel` at the right; it does not block, so the action that asked returns and is repeated with the answer (Save once saved, Don't save at once); Cancel sets the action's cancelled status. The title is `Unsaved changes` and the informative text `Changes that are not saved are lost.`, as adding or removing an airfoil is a change too. Replacing a file (`Replace`, `Cancel` the default) and deleting runs (`Delete` the default, `Cancel`) ask in the same dialog.]

#### 19.16.2 Opening a project

Dialog title `Open project`, home directory, filter `Spline project (*.asfproj);;All files (*)` [Rust: `Spline project (*.splineairfoil, *.asfproj)`, one filter for both extensions (15)]. `open_project(path)`:

1. Fitting: `Cancel the running fit to open a file`; false.
2. `load_project` and a pre-check (computing every explorer cell of every run, splitting the airfoil at its own and the last run's section counts, building the last run's curves); exception: `Failed to load project: {e}`, error chime; false. A broken file closes nothing. [Rust: the file is read as 15.7 says (format 3) or read and imported (15.9, formats 1 and 2), and the reader's checks are all there is: no pre-check, no cut of the airfoils (each run has its own cut).]
3. `confirm_discard()` false: status `Open cancelled.`; false.
4. Capture everything opening changes (project state, airfoil, fit, sections maximum, all settings values, history checkpoint, file card texts, selection), then show the project:
   1. project, path, not modified, no deletions, `last_number` = highest run number [Rust: the counters are the file's];
   2. the airfoil becomes the project's; no fit; saving disabled; sections maximum `max(1, N - 1)`; file card with the path; Sections value = the airfoil's section count; label; Save project actions enabled; clear plot items; plot the airfoil;
   3. with runs: apply the last run's settings (19.10), load it into the plots (19.16.7), status `"Loaded project with {k} run{s}, showing {optimizer display name}"`; without runs: `"Loaded project: {basename}"`;
   4. fill the explorer, refresh the comparison plot, update run buttons.
5. An exception while showing: restore the capture (settings quietly and in order, then `on_optimizer_changed`, history rolled back so the failed open leaves no undo step, airfoil, file card, explorer and selection, plots and fit), status `Failed to load project: {e}`, error chime; false.
6. Success: add to recent files; true.

[Rust: the project is read in steps, a unit of the file a step (15.7: a member of the head or of an airfoil's head, a run, or a search with its fits; a file of format 1 or 2 is read, then imported an airfoil a step, 15.9). `open_project` reads for 100 ms. Has that read the file, or a tenth of it or more (such a file is read within a second), the rest is read at once and the project opens as above, without a dialog. Otherwise a dialog shows the reading, and the status line says `Opening {file name}`: title `Open project`, the text `Reading {file name}`, a progress bar at the share of the file that is read (6 px tall and as wide as the dialog's content, the track in the field colour, the share read in the second text grey) and a `Cancel` button. Each frame reads on for 100 ms, so the bar moves ten times a second. `Cancel`, Escape or closing the dialog gives the reading up: status `Open cancelled.`, and the window is as it was. Read to the end, the dialog closes and step 2's errors and steps 3 to 6 follow; the question of step 3 is asked once the file is read, and its answer opens the project read, which is not read a second time.

What is wrong with a file does not depend on the steps: the first error in the order of the file is the reading's (15.7). The sidebar's section count is the one of the last run's settings it is set to. The 96 MB library of format 2 (12 407 airfoils and as many runs) opens in about 3.6 s in the window under test (2.0 s of it reading and importing the file); in format 3 (56.6 MB) it is read in about 1.6 s.]

#### 19.16.3 Saving

`Save project`: without a project or path, does `Save project as`. Else `save_project`; success: not modified, label, `Saved: {path}`; failure: `Save failed: {e}`, error chime.

`Save project as`: no airfoil: `No airfoil loaded to save.`. Create a project when there is none. Dialog title `Save project as`, default `<home>/{file_stem(filename or name or "project")}.asfproj` `[D16]`, filter `Spline project (*.asfproj)`; cancel -> `Save cancelled.`. If the chosen path does not end with `.asfproj` (case-insensitive), append it; if that file exists, ask (title `Save project as`, text `{basename} already exists. Replace it?`, Yes/No, default No); No -> `Save cancelled.`. Save; success: path set, not modified, label, Save actions enabled, recent files, `Saved: {path}`; failure: `Save failed: {e}`, error chime.

[Rust: the default, the filter (`Spline project (*.splineairfoil)`) and the extension appended are `.splineairfoil` (19.16 [Rust]); `Save project` writes the file the project was opened from, of either extension (15). In the browser the picker suggests the name and offers both extensions.]

[Rust: the file is written in steps from a copy of the project taken when the saving begins, its bytes going to the file as they are made (15.8): what happens to the project meanwhile (a fit that ends) is not in the file. A file that is read-only is refused first (`Save failed: {path} is read-only.`); in the browser, Save as asks where to save before anything is written. Saving writes for 100 ms. Has that written the file, or a tenth of the project or more (such a project is saved within a second), the rest is written at once, without a dialog. Otherwise a dialog shows the writing, and the status line says `Saving {file name}`: title `Save project`, the text `Writing {file name}`, the progress bar of 19.16.2 at the share of the project that is written, and a `Cancel` button. Each frame writes on for 100 ms. `Cancel`, Escape or closing the dialog gives the saving up: status `Save cancelled.`; the target is changed only when the file is whole (15.8), so none is made or changed, and the project stays modified. Written to the end, the dialog closes, the file takes the target's place and the success or failure above follows; the project is not modified only when it did not change since the saving began. A project the reader would refuse is not saved (`Save failed: {place}: {problem}.`). `Save` in the question of 19.16.1 goes on with the action that asked once the file is written. The 96 MB library is saved in format 3 in about 1.1 s in the window under test (0.6 s of it writing the file).

Saving over a file of format 1 or 2 asks first, since format 3 is what versions before 0.3 cannot open: title `Save project`, text `{file name} was saved by an older version. Saving converts it to format 3, which versions before 0.3 cannot open.`, buttons `Convert` (default), `Save as...` and `Cancel`. `Convert` saves over the file; `Save as...` asks for another file as `Save project as` does, and the old one stays as it was; `Cancel` saves nothing (`Save cancelled.`). Asked between the question of 19.16.1 and the action that asked, the action goes on once the file is saved. Once saved, by either, the project counts as format 3 and a later `Save` does not ask; `Save project as` to another file never asks.]

#### 19.16.4 Adding runs (`add_optimization_run(config, opt, fit, loss_history, replot=True)`, returns whether added)

1. No airfoil: false.
2. `fit.cancelled` and a project run exists that is not cancelled and matches: false.
3. No project: create one from the airfoil; enable Save project actions.
4. `run = create_optimization_run(...)`.
5. The first matching run is replaced in place and `run.number` = its number; otherwise append and `last_number = number_runs(runs, last_number)`. [Rust: otherwise the run takes `next_run` (15.6) and is added in number order.]
6. Modified; label; fill the explorer; refresh the comparison plot if `replot`. Return true.

Match: equal `degree`, `num_control_points`, `num_sections`, `continuity`, `geometric_continuity`, `junction_continuity`, `tolerance`, `knot_placement`, `parameterization`, `optimize_le_position`, `grow_control_points`, `optimizer`; only when the new run has free knots, `min_knot_gap` `[D22]`; only when the new run has no tolerance, `smoothing_weight`; and, when it has a tolerance, the same number of control points in every section of the two fits `[D23]`. [Rust: `smoothing_weight` is compared for tolerance runs too.] [Rust: only runs of their own match; runs of a search are replaced with their search.] [Rust: and `split_at_corners`.] [Rust: a run and a search store the settings as they were set, with the cut they were fitted on (15.4). A fit matches a run of its own airfoil and cut whose settings equal its own as far as they can change the fit (`same_fit`): the continuity compared as fitted on that cut (`as_fitted(seams)`, 5.4: a G3 and a G2 set for two sections at a sharp nose are both G0 there), `min_knot_gap` only with free knots, and `bezier` and `tolerance_metric` only with a tolerance. Loading a run's settings (19.10), and opening a project, whose last run's settings show (19.16.2), sets the sidebar to what was set, G3 at a sharp nose included; the run table, the info box and a spline file show the continuity the curve has (15.4).] [Rust: not `grow_control_points`.]

Earlier fits of a tolerance search `[D23]`: a tolerance search is a sequence of fits like a sweep of the control point count, and each is kept. For every entry `raw` of the optimizer result's `fits` (11.3), in order, the worker builds `FitResult(section_control_points, degree, final_error = raw.fun, num_iterations = raw.nit, num_evaluations = raw.evaluations or 0, elapsed_seconds = raw.seconds or 0, converged = raw.success, cancelled = False, section_knots, rms_error)` and attaches its report like any fit's. On the GUI thread, before the search's last fit is stored, each is added with `add_optimization_run(config, opt, fit, loss history up to its elapsed_seconds, replot=False)`. [Rust: the loss history of its own refit only, after the elapsed_seconds of the fit before it; the last fit keeps the whole history. The search adds one control point a round, so histories up to each fit held its evaluations many times over: one search on Darkstar root saved 7.3 MB, now 1.5 MB.] The fits of one search differ in their control point counts, so each is a run; a later fit of the same search with the counts of an earlier one replaces it, as does the same search run again. Fits the search tried and rejected (removal trials that left the tolerance) are not recorded and not stored. Batch conversion writes the last fit only. [Rust: a search is stored as a folder (15.5): a search record (number `Search N`, taken from `next_search`, its date, the sidebar's settings with the start count and tolerance, its cut, its outcome as it measured it: count per section, largest deviation, the deviation of its metric, met, message, fits, evaluations, seconds, cancelled; and the fit it ended on) and its fits as runs: each a fixed-count run (`num_control_points` = its count, `tolerance` None, the other settings of the search) of the search, with the search's date and the loss history and the elapsed time of its own fit. A new search of the same airfoil, cut and settings (`same_fit`, above) replaces the old one with its runs, in its place, and keeps its number; a cancelled search does not replace a finished one. Runs of a search never replace runs of their own, nor these them.]

#### 19.16.5 Label and title

No project: label `No project`; title `Airfoil Spline Fitter`; window not modified. Else `name` = basename of the path or `Unsaved project`; label `"{name}{'*' if modified}\n{k} optimization run{s}"`; title `"{name}[*] - Airfoil Spline Fitter"` with Qt's window-modified flag = modified (Qt shows `*` in place of `[*]` while modified, else nothing). [Rust: `SplineAirfoilDesigner` in place of `Airfoil Spline Fitter` in both titles.]

#### 19.16.6 Selection, details, deletion

- Filling the explorer keeps selected runs that still exist; if the selection changed, re-read it.
- Selection change: buttons; details: none -> message `Select a run to view details`; several -> `"{k} runs selected"` [Rust: what is selected by kind, as the report's selection line writes it: `"2 runs and 1 search selected"`, `"2 airfoils selected"` (`App::selection_words`)]; one -> title = optimizer display name over pairs `Degree`, `Control points` (fitted chain count for tolerance runs, else configured), `Continuity` (`", ".join(specs)` or the continuity name), `Tolerance` (`number(tol, '.3e')`, tolerance runs only), `Error` (`number(final_error, '.3e')`), with a report `Max deviation` and `RMS deviation` (`.3e`), `Iterations`, `Evaluations`, `Time` (`format_duration`), `Converged` (`yes`/`no`). With one run selected and no fit running, that run is loaded into the plots (19.16.7). Selected runs are marked on the comparison plot. [Rust: the pairs say what the run did, under the names of the table's columns, and a pair that does not apply is left out. In order: `Optimizer`; `Degree`; `Control points`, the sections of the fitted curve and their control points as the sidebar's readout writes them (`2 × 7`); `Continuity`, the continuity the curve has at each junction from the start of the outline on, joined by `, `: the fitted continuity of 15.4, from the run's own cut: `G0` (`C0`) at a junction that sat on a corner, else what the settings give that junction (by Direct LSQ `C` of the continuity's order), and no pair for a curve of one section, nor for a run whose cut is not known and whose settings place another number of junctions than its curve has; `G0 at corners` (`yes`/`no`: whether the run looked for corners, the table's column); for a tolerance run `Target` (the metric's name) and `Tolerance`; with a report `Max deviation` and `RMS deviation`, and only without one `RMS error` (`final_error`), as the sidebar's readout; `Iterations`, `Evaluations`, `Time`, `Converged`. Before, the pairs said the settings: `Continuity` the setting also where the junction is a corner joined with G0 or the curve has one section, and with it a pair `Corners` `G0` whenever corners were looked for, found or not. A search's `Control points` are written as a run's.]
- Double-click a run, or `Load settings` with one selected: while fitting `Cancel the running fit to load a run`; else apply its settings (19.10), load it into the plots, status `"Applied the settings of run {number} ({optimizer}, degree {p}, {n} control points, {S} sections)"`.
- Delete (button or the Delete key while the table has focus; not while fitting): a message box titled `Delete runs`, text `"Delete {k} run{s} from the project?"`, informative `Edit > Restore deleted runs brings them back.`, buttons `Delete` (destructive, default) and `Cancel`. Confirmed: remove the selected runs (by identity), push `[(index, run)]` on the deletion stack, modified; if the shown fit belonged to a deleted run, clear it (fit none, plot items and loss trace cleared, saving disabled); fill the explorer, label, re-read the selection; status `"Deleted {k} run{s}; Edit > Restore deleted runs brings them back"`. [Rust: a selected search goes with its runs, and a search left without runs goes too (status `... and {n} tolerance search[es]`). The question counts what goes, as the status does after: `Delete {k} run{s}[ and {n} tolerance search[es]] from the project?`, button `Delete {k} run{s}`, with `k` the runs that go (a search's row stands for its fits) and `n` the searches; before, `k` was the number of rows selected, so a search's row with 5 fits asked `Delete 1 run`. A search that keeps its runs but loses the fit it ended on keeps no `ended_on` (15.5) and shows its last fit; Restore gives the fit and the `ended_on` back. An airfoil's row selected (19.17.3) stands for the airfoil: Delete asks one question for all the airfoils selected, title `Delete runs or airfoil` (`... or airfoils` for several), text `Delete [the run|the {n} runs] of {name|the {a} airfoils} and keep [the airfoil|the airfoils], or remove {name|the {a} airfoils} from the project with [its|their] runs?`, then where other runs or searches are selected ` {m} other run{s}[ and {j} tolerance search[es]] go[es] either way.` (with airfoils not fitted among other runs: `Delete {m} run{s} and keep {name}, or remove {name} from the project too?`), then ` Edit > Restore deleted runs brings them back.`; buttons `Delete {r} run{s}` (destructive, default: every run of those airfoils and the other runs selected; the airfoils stay), `Remove {name}` or `Remove {a} airfoils` (destructive: the airfoils with their runs and searches, and the rest selected; `{name}` by its noun, `Remove airfoil`, where it is longer than 16 characters or the three buttons would not fit the question's width) and `Cancel`; Enter presses the default and Esc cancels, as in every question. Removing says `Removed {name} and its {k} runs[, and {m} other runs,] from the project. Edit > Restore deleted runs brings them back.`, restoring `Restored {name} and its {k} run{s}` with the airfoil on screen again. Airfoils without runs and nothing else selected have no run to delete: the question is title `Remove airfoil[s]`, text `Remove {name} from the project? Edit > Restore deleted runs brings them back.`, buttons `Remove {name}` and `Cancel` (the default: Delete then Enter never removes an airfoil, also not one a deletion just emptied of runs). After a deletion the selection keeps the rows that stay (an airfoil whose runs went). Before, Delete on an airfoil's row removed the airfoil with Enter, also where the row was selected only as the first row of an opened project, a closed folder showing its best run, by Ctrl+A, or by a Shift range passing over its open folder.]
- Edit > Restore deleted runs (enabled while the stack is non-empty and no fit runs): pop the last deletion, insert each run at `min(index, len)` in the stored order [Rust: each airfoil, run and search at its place by its number or key], modified, fill the explorer, label, select the restored runs, status `"Restored {k} run{s}"`.

`{s}` is `s` unless the count is 1.

#### 19.16.7 Loading a run into the plots

The run's result becomes the current fit; the loss data become its history (iteration numbers, times, errors); plot the fit; refresh the loss trace and the comb; enable saving.

### 19.17 Project explorer table (`RunTable`)

[Rust: under the project's line the explorer has three tabs (captions in a row, the chosen one in the text colour): `RUNS`, the table of this section with its filter row, info box and buttons; `COORDINATES`; and `CONTROL POINTS`. The tab is kept as `explorer/tab` (0, 1, 2). Coordinates lists the points of the airfoil on screen as it is loaded: columns `Point` (from 1), `x`, `y`, with as many decimals as the airfoil's precision; above it the line `{name}: {n} points`; without an airfoil the box says `Open or create an airfoil to see its coordinates`. Control points lists those of the fit on screen in a table a section, each under its title (`SECTION 1`, `SECTION 2`, ..., a caption) and all under the one band of heads (a junction's point ends one section's table and begins the next): columns `Point` (from 1 in every section), `x`, `y` with 12 decimals; above it `{name}: degree {p}, {counts} control points` (counts as in the readout, `2 × 10`); without a fit `Fit the airfoil to see the control points of its curve`. A value that is nothing at its decimals is written without a sign. Numbers are monospaced and right-aligned, each column as wide as its widest text; the heads stay in view; only the rows in view are laid out. A click on a cell selects it, a Shift-click all the cells from the one the selection began at to that one (a rectangle across and down, titles left out), a click beside the columns the whole row; selected cells are in the selection grey. From a click in the table until a click elsewhere the table has the keys: Ctrl+A selects every cell, Ctrl+C puts the selected cells on the clipboard, a line a row, tab separated across; status `Copied {n} value(s)`. Other points (another airfoil, another fit) clear the selection. [In the run table, while it has the keys, Ctrl+C copies the selected runs: the heads of the columns in the order shown, then a line a run, tab separated; status `Copied {n} run(s)`. The values outside the tables are text selected with the pointer (a double-click a word, a drag a stretch) and copied with Ctrl+C: the info box's values, the result's readouts, the report's values and those of its junction table, the status line. In the window of a file's mistakes Ctrl+C copies the row shown in the preview: line, x, y and the mistake, tab separated.] The line over either table is the block's header row, `CONTROL_HEIGHT` tall: the text at its left, and at its right end, over the table's right edge, the copy button, the same glyph as the report's (a table without rows has no such line; the table reaches down to the panel's end; tooltip `Copy the table as text: a line per point, tab separated, so it` / `pastes into a spreadsheet as cells`) puts the heads and the rows on the clipboard, a line each, tab separated (the control points a table after the other, each with its title line and the heads, an empty line between); status `Copied {n} points` or `Copied {n} control points`, or `Copy failed: {e}` (error chime).]

#### 19.17.1 Columns

| # | Name | Value | Format | Log | Metric | Blank unless | Tooltip |
|---|---|---|---|---|---|---|---|
| 1 | `Run` | run number [Rust: a search's row `Search {n}`, which sorts by its number among the searches (`Search 2` before `Search 10`), after the runs' numbers in ascending order; a number is never given twice (15.6)] | | | | | `Order in which the runs were done; a number stays when other runs are deleted` |
| 2 | `Optimizer` | display name | | | | | |
| 3 | `Goal` | `Tolerance` / `Fixed count` | | | | VarPro | |
| 4 | `Tolerance` | tolerance [Rust: in chords of the airfoil, as every length of the table (12.3 [Rust])] | `.3g` | yes | | VarPro with tolerance | `Max deviation the tolerance goal had to meet` |
| 5 | `Knots` | placement capitalized (`Uniform`, `Free`) | | | | VarPro | |
| 6 | `Knot spacing` `[D22]` | `min_knot_gap` | `.3g` | | | VarPro with free knots | `Smallest spacing of the free knots, as a fraction of a section` |
| 7 | `Parameterization` | the stored value with `_` replaced by a space, then Python `str.capitalize()` (`Centripetal`, `Arc length`) | | | | Direct LSQ | |
| 8 | `Grow points` | bool | | | | VarPro | [Rust: no such column; the table has 35, 26 to 35 below.] |
| 9 | `Degree` | degree | | | | | |
| 10 | `Control points` | configured count | | | | | `Control points per section as set (the start count of a tolerance goal)` |
| 11 | `Sections` | sections | | | | | |
| 12 | `Continuity` | `G0`..`G3` (enum name) | | | | sections > 1 | |
| 13 | `Type` | `Geometric` / `Parametric` | | | | VarPro and sections > 1 | |
| 14 | `Per junction` | entries joined by `", "` [Rust: the continuity the curve has at each junction (15.4), joined by `, `: `G0` (`C0`) at a corner, Direct LSQ runs with `C` labels (`C2` for a G2 setting); empty for one section, and for a run whose cut is not known where its settings place another number of junctions than its curve has] | | | | VarPro [Rust: every run] | [Rust: `The continuity the curve has at each junction, from the start of the outline on:` / `G0 (C0) where a junction sits on a corner of the data; Direct LSQ joins with C continuity`] |
| 14a | `G0 at corners` [Rust] | bool, `split_at_corners` | | | | | `A junction that sits on a corner of the data is joined with G0:` / `the Continuity of a run that had one says so` |
| 15 | `Smoothing` | smoothing weight | `.3g` | yes | | VarPro without tolerance [Rust: VarPro] | |
| 16 | `Optimize junctions` | bool | | | | sections > 1 | |
| 17 | `Error` | `comparison_error` | `.3e` | yes | yes | | `RMS distance of the points to the curve, the same measure for every run` | [Rust: no such column. The method is `rms_deviation`; the runs are compared by Max deviation and RMS deviation, the RMS deviation column is the runs plot's default y axis and the column a numeric filter term compares.]
| 18 | `Max deviation` | report value | `.3e` | yes | yes | | |
| 19 | `RMS deviation` | report value | `.3e` | yes | yes | | |
| 20 | `Fitted control points` | `result.num_control_points` | | | yes | | `Distinct control points of the fitted chain, junction points counted once` | [Rust: gone; `Control points` (9) is the fit's count per section written as the count where every section has it, else each section's (`13, 12`: a section at a corner takes of the count what its points determine); sorted by the total of the sections, and as a number (a condition, the runs plot) the most of any section (`result.control_points_per_section`); a metric, tooltip `Control points per section of the fit (a tolerance search: of the fit it ended on).` and lines on sections that differ and on the sort.]
| 21 | `Iterations` | `num_iterations` | | | yes | | |
| 22 | `Evaluations` | `num_evaluations` | | | yes | | |
| 23 | `Time` | elapsed seconds | duration | yes | yes | | |
| 24 | `Converged` | bool | | | | | |
| 25 | `Date` | `timestamp[:16]` with `T` replaced by a space [Rust: sorted by the instant the date names, by its UTC offset where it has one, else as local time (15.6)] | | | | | |
| 26 | `Worst point` [Rust] | where `max_deviation` is (12.3): the x/c of `points[worst_point]` along the chord (12.3 [Rust]; `.3f`) and its side, `0.570, upper` / `0.570, lower`, or `nose`; sorted by the x/c | | | | | `Where the max deviation is: the x/c of the point farthest from the curve, along the chord, and its side` |
| 27 | `Curvature extrema` [Rust] | report value (12.2) | | | | degree >= 2 | `The peaks and dips of the curvature along the curve (wiggles)` |
| 28 | `Inflections` [Rust] | report value | | | | degree >= 2 | `Where the curvature changes sign along the curve` |
| 29 | `Max curvature` [Rust] | report value (times the chord, 12.3 [Rust]) | `.3e` | yes | | degree >= 2 | `The largest curvature of the curve, on the airfoil scaled to a unit chord` |
| 30 | `Roughness` [Rust] | report value | `.3e` | yes | | degree >= 2 | `The integral of the square of the curvature's slope along the curve, ∫(dκ/ds)² ds` |
| 31 | `Junction gap` [Rust] | the largest of the junctions' that is a number | `.2e` | yes | | degree >= 2 and sections > 1 | `The largest gap between the ends of two sections at a junction` |
| 32 | `Junction angle` [Rust] | likewise, `tangent_angle_deg` | `.2e` | yes | | degree >= 2 and sections > 1 | `The largest angle between the tangents of two sections at a junction, in degrees` |
| 33 | `Junction Δκ` [Rust] | likewise, `curvature_jump` | `.2e` | yes | | degree >= 2 and sections > 1 | `The largest jump of the curvature at a junction` |
| 34 | `Junction Δ dκ/ds` [Rust] | likewise, `curvature_slope_jump` | `.2e` | yes | | degree >= 2 and sections > 1 | `The largest jump of the curvature's slope at a junction` |
| 35 | `Junction caution` [Rust] | bool: a junction jumps against the continuity fitted, as the report's junction caution judges it (19.15.4), from the stored jumps and sizes on the airfoil's chord | | | | degree >= 2 and sections > 1, the fitted continuity known | `Whether a junction's curvature, or its slope, jumps where the continuity it was fitted with rules that out:` / `the report's caution on that junction` |

[Rust: columns 26 to 35 are the stored report's (15.4), never measured for the table. A measure not measured yet (a run of an older file, while the background measuring takes it) is a blank cell, which sorts last in either order, as an en dash does, and which a condition rules out; an en dash is a measure the run has none of. The measuring begins after the opened project's first three frames, so they are drawn as fast as without it, on as many threads as the processor has cores less one (not its hardware threads: the window keeps a core of its own). It measures copies of each run's curve and report, so the project's runs take their measures in place, none of them copied (a run whose row the log has written moves to another place in memory, uncopied, as the log holds what it wrote it from by its place; one that took only its shape keeps its row); a run deleted meanwhile takes them where it waits for Edit > Restore deleted runs. It hands the project its measures at the end of the curvature pass and every 5 s of the shape pass; only the curvature measures and worst points make the table's cells again, as the shape is in no column: with the library, one frame of 0.5 to 0.9 s (the log alone is made again in about 0.35 to 0.45 s, its new texts measured besides) at the end of the curvature pass, 23 s after the opening beside another busy program, the whole measuring ending at 86 s (6 cores, 5 threads); since each row's cells are kept by what they are made of, that frame takes 0.38 to 0.44 s in the frame time harness (`perf_tests`, 0.54 to 0.60 s before), and the shape pass's deliveries write no cells again. Before, the project's runs were copied whole at that delivery, a frame of 1.7 to 1.9 s, and every delivery of the shape pass copied thousands of them. Cell widths are measured per shape of text, its digits as 0 (B612's digits share one advance and are not kerned): with every measure in the library's runs, 39,380 texts are 2,260 shapes, and the log is made in about 0.3 s (0.2 s before, with 25 columns, every text laid out). The library imported opens to its first frame in 2.2 s, as before; saved with every measure (format 3, 57.8 MB) in 1.1 s (1.2 s before, 56.6 MB).]

Cell text: `None` -> empty; bool -> `yes`/`no`; duration -> `format_duration`; float with a format -> `number(v, spec)`; else `str(v)`. Numbers (int or float, not bool) use the monospace font and align right; other cells align left (all centred when pivoted). Rows have no grid lines and no word wrap; columns resize to contents when runs are set.

#### 19.17.2 Filter syntax

`parse_filter(text)`: strip; remove whitespace after any operator (`<=`, `>=`, `!=`, `<`, `>`, `=`); split on whitespace. A word matching `^(<=|>=|!=|<|>|=)(.+)$` whose operand parses as a float (the display decimal point replaced by `.`, then Python `float`, so `inf` and `nan` count as numbers) is a numeric comparison; a word with `=`/`!=` and a non-numeric operand is a whole-cell match (`=text` / `!=text`, case-folded); any other word is a case-folded substring.

`term_matches(term, value, text)`: substring -> in `text.casefold()`; whole-cell -> `(text.casefold() == operand) == (op is "=")`; numeric -> `value` is a number and `value op operand`.

Row filter: with no global terms and no column exclusions every row passes. Else a row matches when every global term matches, and for every filtered column its cell text is not excluded. A global term matches a row as follows `[D15]`: a numeric term is compared with the `Error` column only; a substring term or an `=text` term matches when it matches in at least one column; a `!=text` term matches when no column's cell equals `text`, so it is the exact opposite of `=text`. (In the source `!=x` matched as soon as any one cell differed from `x`, which is true of every row with two different cells, so the term filtered nothing.) `Invert` shows exactly the non-matching rows (when any filter is set). [Rust: a numeric term compares the `RMS deviation` column.]

#### 19.17.3 Table widget

[Rust: The pinned Run and Airfoil columns share the vertical scroll position of the rows. The wheel scrolls the rows over either column.]

Above the table: a line edit (placeholder `Filter all columns`, clear button; tooltip `Show the runs that match in any column, and pass the filter of every` / `column (the drop-down at the right of a column header).` / `Every word must match.` / `Text matches a part of a cell, for example varpro or tolerance.` / `A number with a comparison compares the error:` / `>1e-5 or <=3e-4. =free matches a whole cell.`), checkable `Invert` (tooltip `Show the runs the filters do not match`), checkable `Pivot` (tooltip `Swap rows and columns: one column per run, one row per setting`). [Rust: the pivoted table is the log's Columns view, chosen in the segmented choice Rows | Columns | Chart of the log's top row (or R and C, and P, which pivots the table between Rows and Columns; tooltip `A column per run and a row per setting and result (P; P again pivots back to Rows)`), and the view is kept between sessions (settings keys `explorer/columns_view` and `explorer/chart`; a choice kept under `explorer/pivot`, the key of the view's former name Pivot, is still read and replaced at the next choice).]

Table: extended selection of whole rows (whole columns when pivoted), not editable, horizontal per-pixel scrolling. Header sections are movable and clickable [Rust: the order they are dragged to is kept between sessions, by column name]; clicking a section sorts by it (toggling order); the run header is hidden. Initial sort: `Run` ascending. Sorting: `None` cells last in both orders; numbers by value; others by case-folded text. Double-click emits the run.

Header drawing (`FilterHeader`): each section shows, right-aligned (glyph size 10, 6 px from the right edge), a `chevron_down` glyph (`TEXT_3`), or a `filter` funnel (`TEXT`) when the column is filtered; the sorted section also shows `sort_up`/`sort_down` to the left of it (10 + 4 px further left). A left click within the glyph's horizontal extent (widened by 4 px left and 2 px right, full height) opens the column filter instead of sorting. Selecting runs does not highlight header sections.

Header context menu: `Plot as x axis`; `Plot as y axis` (metric columns only) [Rust: any column]; separator; `Filter this column...`; `Clear all filters` (empties global text and all column filters). Plot items set the comparison combo.

Pivot (`set_pivoted`): keeps the selected runs selected, the visual column order (applied to the row names), filters and sorting; resizes columns to contents; scrolls to the first selected. [Rust: the table is one grid for both views: the runs along one axis, their settings along the other, and the settings' names in a band that stays in view (as rows, the header above the cells; in the Columns view, the row names at their left), ruled off from the cells. As rows a run is 28 px tall and a column as wide as its header or its widest cell; in the Columns view a setting is 28 px tall and a run's column as wide as its widest cell and 12 px. The sizes are measured when the rows change (19.16), not on every frame, and only the cells in view are laid out, along both axes: with a project of 12 407 runs either view adds 0.3 ms to a frame (before, the rows 4.5 ms, with every column of the rows in view laid out; the Columns view 240 ms, with every column measured and drawn on every frame). Every cell in view has its text for a screen reader. A selected run is filled in `select`, the run under the pointer in `field_hover`. The scroll bars are the table's own, at the box's right and lower edge, the lower one along the whole box, under the band too, so that scrolled to the start its thumb starts at the box's left edge, each 10 px and there only when the cells do not all show; a click on a bar's track scrolls a page. The wheel scrolls through the runs in both views, a notch as far in points (19.20): the rows down, the Columns view's columns sideways. Where the Columns view shows all its rows there is nothing to scroll down to, and the wheel turned up or down scrolls it sideways, as the wheel tilted or turned with Shift does; where the box is too short for its rows, the wheel scrolls them and Shift or a tilt scrolls sideways. Delete deletes the selected runs in either view. Folders: a tolerance search is a row (in the Columns view a column) `Search {n}` that opens to its fits, and an airfoil is one too, always (no setting turns it off), in the Rows and the Columns views; the Chart shows runs, and an airfoil's row in the selection becomes its best run's there. An airfoil's row reads its run count in the Run column (`4 runs`, `1 run`, `not fitted`, sorted as the count), its outline and name, and its best run's Max deviation and Control points (the smallest max deviation, the latest of ties), the other cells blank, the lamp its best run's; the airfoils are sorted by their own cells and an open one lists its runs and searches below it (in the Columns view, after it), sorted the same way. A chevron before the name opens and closes a folder (tooltips `Show the runs of this airfoil (Right)`, `Hide the runs of this search (Left)`; in the Columns view the chevron stands in the column's head and the keys are Down and Up, `Show the runs of this airfoil (Down)`), and Left on a row inside one goes up to it (Up in the Columns view). The count reads `{a} airfoils, {k} runs` (`{shown} of {a} airfoils, ...` with a filter set). A filter shows an airfoil when one of its rows passes; one not fitted, by its name alone (the words of the filter text and the Airfoil column's filter, whose list holds it); with none shown the table says `No airfoil matches these filters.`. Selecting an airfoil's row shows its best run (it stays closed; the shown run's bar stands on the nearest row listed that holds it), or the airfoil not fitted; while a fit runs it says `Cancel the fit (Esc) to show another airfoil`. Delete on airfoil rows asks whether to delete their runs, keeping them (the default), or to remove them with their runs (19.16.6). A Shift range covers what lies between its ends: an open folder's row there is passed over, as its rows are listed below it and the range takes those; a closed folder's row, which holds its rows, is taken, and either end always is (in the Columns view too). Open folders are the project's: another project starts with them closed, and they are not kept between sessions. The table stays where it is scrolled to, along both axes, when its rows change (sorted by another column or the other way round, filtered, a run added): the columns in view stay in view, and the header clicked to sort stays under the pointer. Opening a project brings its first row, which it selects, into view.]

#### 19.17.4 Column filter drop-down

Popup (closes on outside click, deleted on close), 12 px padding, width `max(260, natural)`, placed under the header section's left edge, or right-aligned to the section's right edge when it would pass the window's right edge, kept on screen (pivoted: right of the row name). Contents:

1. caption = column name upper-cased;
2. buttons `Sort ascending`, `Sort descending` (sort and close);
3. `Condition` line edit (placeholder `Condition`, clear button; tooltip `Unchecks the values it does not match. Enter keeps the result,` / `Shift+Enter checks the values it matches instead.` / `Every word must match.` / `Text matches a part of a cell, for example varpro or tolerance.` / `A number with a comparison compares the value:` / `>1e-5, <=12, =5 or !=3. =free matches the whole cell.`), focused on open;
4. buttons `Keep matching` (tooltip `Uncheck the values the condition does not match (Enter)`) and `Add matching` (`Check the values the condition matches (Shift+Enter)`), enabled while the condition has terms;
5. `Select all` tri-state check box;
6. a checkable list of the column's distinct values (empty shown as `Not used`), at most 10 rows high; values = cells of rows passing all other filters plus currently excluded ones, ordered: blanks last, numbers before text, numbers by value, text case-folded;
7. `Clear filter` (remove this column's filter and close).

Behaviour: `excluded` starts as the column's current exclusions. While a condition is typed, the values it rules out show unchecked and greyed (`TEXT_3`) and the table filters live with `excluded ∪ ruled out`. `keep(add=False)`: with terms, `excluded ∪= ruled out` (or with `add`, `excluded -= values it matches`); clear the condition; apply. Enter in the condition = keep (Shift+Enter = add); the clear button keeps what the condition showed, then empties the field; clicking a value first keeps, then includes the value if it is now checked or excludes it if unchecked; clicking Select all first keeps, then includes every value if any value is excluded, else excludes every value; closing the drop-down keeps; Enter pressed while the focus is not in the condition closes it. `Select all` shows checked when all values are checked, partially checked when some are, unchecked when none are. A column filter with no exclusions is removed. A filtered column shows the funnel.

### 19.18 Fit all airfoils [Rust]

Python's `Batch convert` (a dialog over a source and a target folder that fitted every `.dat` file of the source with the current settings and wrote each fit as a `.spline.dat` into the target, 16) is not in the Rust version, nor its settings keys. Instead the airfoils of a folder join the project (`File > Open folder of airfoils...`, 19.11.1; one starts when none is open), they are fitted in it, and the spline files of the runs chosen in the log are written by File > `Save splines of the selected runs...` (19.15.6):

- `Fit > Fit all {n} airfoils` (`Fit all airfoils` while the project holds fewer than two) fits every airfoil of the project; `Fit > Fit the {k} selected airfoils` (`Fit the 1 selected airfoil` for one, `Fit the selected airfoils` for none) the airfoils the log's selection is of: a selected run or search stands for its airfoil, a selected airfoil folder for itself. The chevron part of Fit spline (19.5) opens a menu of the same two items. Each is disabled, its reason in its tooltip, while a fit runs (`Cancel the fit first (Esc)`), with no project (`No project yet: open an airfoil first (Ctrl+O)`) and while the project holds one airfoil (`The project holds one airfoil`; Fit spline fits it); Fit the selected airfoils also with nothing selected (`Select runs or airfoils in the log first`).
- One job fits the airfoils one after another in the order of the log's Rows view (airfoils its filters hide follow in the project's order). Each is fitted with the settings column exactly as Fit spline would fit it on screen (19.12.1): cut by the Sections value and the corners setting, its automatic tolerance from its own points where Auto is checked, a fixed-count fit or a tolerance search; with a sweep on (19.13), each airfoil gets the whole sweep, and the sweep's settings are not changed afterwards. Each result is added as Fit spline adds it: a run, or a search with every fit it went through (19.16.4). An airfoil whose outline the settings cannot cut, or whose fit fails, is said in the message log in its name (as 19.12.1 says it) and counts as failed; the job goes on.
- While it runs the plots show the airfoil being fitted with the live preview (19.12.2), and the log follows the runs as they come (Logbook, Following). Per step the status is `[{i}/{n}] Fitting {name}...`, on the status line only: the message log does not keep the steps, so those of a long job do not push its failures out of it; the plan line says `Fitting {name}, the {ordinal} of {n} airfoils.` (`Fitting {name}.` for the selection's one airfoil; with a sweep, `: {combination}` before the stop); the busy button counts the steps (`{done} of {airfoils × combinations}`).
- At the end the airfoil that was on screen shows again, with its new run if it was fitted (of a sweep, the one with the lowest RMS deviation), and with none on screen before, the last airfoil fitted. Final status: `Fitted {n} airfoils in {duration}` (the airfoils fitted without a failure), with ` ({failed} failed)` and a sentence on the message log when any failed (an error); cancelled, `Cancelled after {duration}: {done} of {n} airfoils fitted`. Cancel asks first (19.12.1, `Cancel fitting`); the fit it stops is kept, as a sweep keeps it.

### 19.19 Theme

#### 19.19.1 Tokens

Greys are generated in OKLab from a lightness and the temperature `T ∈ [-1, 1]` (setting / 100):

```
grey(L, T):
  hue    = radians(95 if T >= 0 else 255)
  chroma = |T| * 0.035 * L * min(1, (1 - L) * 20)
  a, b   = chroma cos(hue), chroma sin(hue)
  l_ = (L + 0.3963377774 a + 0.2158037573 b)^3
  m_ = (L - 0.1055613458 a - 0.0638541728 b)^3
  s_ = (L - 0.0894841775 a - 1.2914855480 b)^3
  R =  4.0767416621 l_ - 3.3077115913 m_ + 0.2309699292 s_
  G = -1.2684380046 l_ + 2.6097574011 m_ - 0.3413193965 s_
  B = -0.0041960863 l_ - 0.7034186147 m_ + 1.7076147010 s_
  each channel: clamp to [0,1]; sRGB encode (12.92c if c <= 0.0031308 else 1.055 c^(1/2.4) - 0.055);
  round(c * 255); format "#RRGGBB" upper-case hex
```

Lightness (dark, light) and the neutral (`T = 0`) results:

| Token | Dark L | Light L | Dark | Light |
|---|---|---|---|---|
| `CANVAS` | 0.213 | 0.995 | `#191919` | `#FDFDFD` |
| `WINDOW` | 0.236 | 0.970 | `#1E1E1E` | `#F5F5F5` |
| `PANEL` | 0.268 | 0.950 | `#262626` | `#EEEEEE` |
| `FIELD` | 0.309 | 1.000 | `#303030` | `#FFFFFF` |
| `FIELD_HOVER` | 0.344 | 0.965 | `#393939` | `#F3F3F3` |
| `RULE` | 0.360 | 0.870 | `#3D3D3D` | `#D4D4D4` |
| `RULE_STRONG` | 0.434 | 0.780 | `#515151` | `#B7B7B7` |
| `TEXT` | 0.982 | 0.250 | `#F9F9F9` | `#222222` |
| `TEXT_2` | 0.807 | 0.430 | `#C0C0C0` | `#505050` |
| `TEXT_3` | 0.686 | 0.580 | `#9A9A9A` | `#7A7A7A` |
| `SELECT` | 0.405 | 0.895 | `#494949` | `#DCDCDC` |
| `SELECT_LINE` | 0.609 | 0.600 | `#838383` | `#808080` |
| `CONSTRUCTION` (plot) | 0.639 | 0.620 | `#8C8C8C` | `#868686` |

Checks at `T = +1`: dark `CANVAS #1A1915`, light `WINDOW #F9F5E6`; at `T = -1`: dark `CANVAS #17191C`, light `PANEL #E0F0FF`.

Mode colours (dark, light): `OK #4FBF85/#1A7A4A`, `WARN #F2B84B/#8F5E00`, `ERROR #F0605D/#C02F2B`, `KNOTS #F2C94C/#C99A06`, `COMB_EVEN #49B6E8/#1E88C7`, `COMB_ODD #E5689A/#CC3F78`.

Fixed ink: `INK #FF6E10`, `INK_HOVER #FF8636`, `INK_PRESSED #E05E08`, `INK_DEEP #AD4200`, `ON_INK #1A0C02`.

Palette (UI) tokens: the twelve greys of the table other than `CONSTRUCTION` (`CANVAS` to `SELECT_LINE`), the four `INK*` colours, `ON_INK`, `OK`, `WARN` and `ERROR`. Plot (`Ink`) tokens: `CONSTRUCTION`, `KNOTS`, `COMB_EVEN`, `COMB_ODD` (RGB of the above), `DATA = TEXT`, `TRACE = GRID = TEXT_2`, `DEVIATION_EVEN/ODD = COMB_EVEN/ODD`, `CURVE = MARKER = INK`, `COMB_TEETH_ALPHA = 90`, `GRID_ALPHA = 0.10`.

`Z`: `COMB -10`, `CONSTRUCTION 0`, `DATA 5`, `CURVE 10`, `KNOTS 30`.

`Size`: `TIGHT 4`, `GAP 6`, `GROUP 8`, `PAD 12`, `PAD_LARGE 16`, `CONTROL_HEIGHT 26`, `GLYPH 10`, `GLYPH_LARGE 16`, `RADIUS 3`, `LABEL_WIDTH 92`, `FIELD_MIN_WIDTH 70`, `SIDEBAR_MIN_WIDTH 300`, `EXPLORER_MIN_WIDTH 180`, `SLIDER_WIDTH 220`, `DIALOG_MIN_WIDTH 480`, `POPUP_MIN_WIDTH 260`, `CURVE_WIDTH 2`, `LINE_WIDTH 1`, `DATA_SIZE 4`, `CONTROL_SIZE 6`, `KNOT_SIZE 8`, `TRACE_POINT 4`, `MARKER_SIZE 13`, `PLOT_MARGIN 24`, `SHAPE_PLOT_HEIGHT 200` [Rust: none; the chart fills the bottom block].

`Type`: `MONO = "Cascadia Mono, Consolas, Menlo, monospace"`, families `Cascadia Mono`, `Consolas`, `Menlo`, `DejaVu Sans Mono`; `BASE_PT 9`; `CAPTION_PX 10`; `READOUT_PX 15`.

#### 19.19.2 Applying the theme

`apply_theme(app)` (once per application; later calls do nothing):

1. Read QSettings `theme/mode` (`system`, `light`, `dark`; anything else -> `system`), `theme/temperature` (integer, unreadable -> 0, clamped to -100..100), `motion/scroll_ms`, `motion/zoom_ms` (19.20).
2. `platform_dark` = the application's default palette window colour has lightness `< 128`.
3. Style `Fusion`. Locale: the system locale without group separators becomes the default; the display decimal point (18) = its decimal point.
4. Application font point size 9; window icon: one `QIcon` with both `assets/app_icon.ico` and `assets/app_icon.png` added (each only if the file exists). Both files are given byte for byte, with checksums, in Appendix B (`spec-appendix-icons.md`, part of this specification).
5. Restyle whenever the system colour scheme changes; restyle now.

`restyle`: decide dark: mode `light`/`dark` -> that (and tell Qt the colour scheme, so title bars and native dialogs match); `system` -> hand the decision back to Qt (scheme Unknown) and use Qt's reported scheme, or `platform_dark` when Qt reports none. Set the tokens; set the Qt palette (Window `WINDOW`, WindowText `TEXT`, Base `FIELD`, AlternateBase `PANEL`, Text `TEXT`, Button `FIELD`, ButtonText `TEXT`, Highlight `SELECT`, HighlightedText `TEXT`, ToolTipBase `FIELD`, ToolTipText `TEXT`, PlaceholderText `TEXT_3`, Link `TEXT_2`, Mid `RULE`, Midlight `RULE`, Dark `WINDOW`, Light `RULE_STRONG`; disabled WindowText, Text, ButtonText `TEXT_3`); set the stylesheet (Appendix A); pyqtgraph defaults background `CANVAS`, foreground `TEXT_2`, antialiasing on; emit `theme_changed`. Plots and items not covered by the stylesheet restyle on that signal (the window's three plots, every plot item, open reports and charts, readout titles, filter drop-downs).

`set_theme(mode=None, temperature=None)`: store given values in the scheme and QSettings, then restyle (if the theme was applied).

#### 19.19.3 Plot styling

`style_plot(plot)`: plot item margins (4, 24, 24, 4); left and bottom axes are decade axes (below); every axis pen `Ink.GRID` width 1, text `TEXT_2`, tick font 8 pt, no SI prefix scaling, label colour `TEXT_2`; grid on both axes with alpha 0.10; background `CANVAS`. `label_plot(plot, side, text)`: label in `TEXT_2`, 9 pt.

Decade axis: tick texts use the display decimal point; on a log axis, if at least one integer decade is in view, only ticks at integer decades are labelled; cached as a pixmap.

Framed plot: the plot item fills the viewport inside the 1 px frame, inset by 2 px on every side.

Rich text (reports): document margin 16; CSS: `body` colour `TEXT`, line height 1.45; headings `TEXT` weight 600; `td, th` padding `3px 12px 3px 0`; `th` colour `TEXT_3`, weight 600, left, bottom border 1 px `RULE`; `pre, code` monospace on `FIELD`; `.num` monospace; `a` `TEXT_2`; `b` `TEXT`; `.muted` `TEXT_3`; `.ok` `OK`; `.warn` `WARN`; `.error` `ERROR`. On a theme change the HTML is re-parsed keeping the scroll position. Readout titles are `<span style='color: {TEXT}'>{escaped title}</span>`.

#### 19.19.4 Theme dialog (View > Theme...)

Title `Theme`, deleted on close, form with 16 px padding:

- `Mode`: segmented `System`, `Light`, `Dark` (tooltip on System: `Follow the light or dark setting of the system`), initially the current mode; selecting applies at once (`set_theme(mode)`).
- `Temperature`: `Cool` label, slider -100..100 initially at the current temperature (page step 10, minimum width 220, object name `TemperatureSlider`, tooltip `Tint the greys cool (blue) or warm (sand); neutral in the middle`), `Warm` label. While dragging, a value with `0 < |v| <= 4` snaps to 0. Each change (re)starts a 60 ms single-shot timer; on timeout, if the value differs from the current temperature, `set_theme(temperature=v)`. Closing applies a pending value.
- A button box (19.21 item 13) with `Close` (reject role) and `Neutral` (reset role; tooltip `Untinted greys (the default)`; sets the slider to 0).

### 19.20 Motion

On Windows, vertical wheel movement follows the system's lines per notch
and horizontal wheel movement follows its characters per notch, permanently
in both focused and unfocused windows. Both preserve fractional ticks. As
in Chrome, three lines or characters count as one default wheel step. One
line gives a third of the scrolling distance and a third of the logarithmic
zoom. The system's page setting applies to vertical scrolling. Scrolling,
horizontal panning and zooming use the same critically damped glide so
consecutive wheel turns build velocity and coast smoothly to rest over the
configured duration, on every mouse and platform, focused or not. Number
fields accumulate a full physical notch of the main wheel before stepping.
Both axes scroll the Project Explorer over pinned names and headers as well
as cells, in the Rows and Columns views. The horizontal wheel pans the
profile, standalone charts and the zoomed trace without interrupting a
vertical wheel zoom.

On Windows, when a mouse already reports diverted high-resolution main
wheel or thumb wheel movement over HID++ while Windows receives whole
notches, the app observes those reports automatically over its window,
focused or not, preserving physical fractions and matching Windows' scroll
direction on both axes. Each axis falls back independently to standard
Windows input, and the app leaves all mouse settings unchanged.

`Motion`: `DEFAULT_SCROLL_MS 350`, `DEFAULT_ZOOM_MS 650`, `MAX_MS 1000`; current values from QSettings clamped to `0..1000`. `set_motion(scroll_ms, zoom_ms)`: clamp, store in QSettings (`motion/scroll_ms`, `motion/zoom_ms`), used by the next wheel step.

#### 19.20.1 Smooth scrolling (application event filter)

- Every item view is switched to per-pixel scrolling when polished.
- A wheel event on a widget is taken over only when: no keyboard modifiers; no pixel delta (touchpads keep Qt's handling); the angle delta's larger axis (`|y| >= |x|` = vertical) gives `notches = delta / 120 ≠ 0`; the widget is a scroll bar, or the viewport of a scroll area that is not a graphics view (plots zoom instead); the bar is enabled with a non-empty range. Horizontal bars in right-to-left widgets invert the direction.
- Distance `= -notches · wheelScrollLines · singleStep`. The bar's animation (created on first use, out-cubic easing): `current` = the animated value if running, else the bar value; `start` = the running target, else `current`; `target = clamp(start + distance, min, max)`. If not running and `round(target) == round(current)`, the event is not taken (it passes on to an enclosing scroll area). Else stop, duration = `SCROLL_MS`; duration 0 sets the bar at once; otherwise animate `current → target`, setting `round(value)` on each frame. A slider press, or a bar value change not made by the animation while it runs, stops it.

#### 19.20.2 Smooth zoom (`SmoothViewBox`)

On a wheel event (optionally restricted to one axis, honouring mouse-enabled axes): `log = ln(1.02) · delta · wheelScaleFactor` (pyqtgraph's own factor); if a glide is running, add what remains of it (`total · (1 - done)`); centre = the cursor in view coordinates. Animate progress 0→1 over `ZOOM_MS` with out-cubic easing; each step scales by `exp(total · (progress - done))` about the centre and records the range; if the view range changed by anything else meanwhile (auto-range, panning), the glide stops. Duration 0 applies the whole zoom at once. The event is accepted and reported as a manual range change. [Rust: every plot keeps the data bounds it last fitted; zooming or panning stops it following its data, and then an autoscale button (pyqtgraph's `A`, drawn as the four corners of a frame, tooltip `Autoscale: show all the data again (or double-click the plot)`) sits in the lower left corner of the plot frame; it, or a double-click, shows those bounds again and follows the data.]

[Rust: The profile, framed charts and trace advance the glide on every frame, including consecutive wheel events. The first step takes at most one predicted frame, excluding idle time before the event. Later steps take at most 100 ms. Fractional notches retain their fraction of the zoom. A pinch zooms directly about the fingers or trackpad pointer, with the trace keeping the station under that position. Only the visible plot that owns the gesture responds. The web canvas handles touch gestures itself.]

#### 19.20.3 Scrolling and zooming dialog

Title `Scrolling and zooming`, deleted on close, form with 16 px padding: `Scrolling` and `Zooming` spin boxes 0..1000 step 25, initially the current `SCROLL_MS` and `ZOOM_MS`, suffix ` milliseconds`, 0 shown as `Off`; tooltips `How long a wheel step glides in lists, tables, panels and documents; off jumps at once` and `How long a wheel step glides when zooming a plot; off jumps at once`; changes apply at once. A button box (19.21 item 13) with `Close` (reject role) and `Default` (reset role) (tooltip `350 milliseconds scrolling, 650 zooming`; sets both defaults).

### 19.21 Widgets

1. **SidebarSection**: caption (title upper-cased, `SectionCaption`) above content; margins 12, 10, 12, 12; spacing 8 (content spacing 6); bottom rule.
2. **CollapsibleSection**: header is a flat button with text `" " + TITLE` and a `chevron_down` (open) / `chevron_right` (closed) icon, pointing-hand cursor, toggling the content; a badge label (`SectionBadge`) at the right.
3. **SweepableSpinBox(spin, group)**: the spin box (stretch), a 26×26 checkable toggle with the `range` glyph (16 px; checked colour `TEXT`; tooltip `Sweep a range of values: one fit per value, or per combination with the other swept settings`), and a hidden end spin box (same range and step, initial `min(2·value, max)`). Toggling on shows the end box, sets its minimum to the value box's minimum and its value to `min(2·value, value maximum)`; off hides it; both emit `sweep_changed`, as do end value changes. `sweep_state() = (active, end)`; `set_sweep_state` toggles if needed then sets the end. `set_sweep_allowed(False)` turns a sweep off and disables the toggle. `set_minimum(m)` sets both boxes' minimum; `set_sweep_maximum(m)` the end box's maximum. `sweep_range = (value, end)`.
4. **SweepableDoubleSpinBox**: as 3 with an end box and a `Step` label and step box of the same spin type (step box range `singleStep/1000 .. max`, tooltip `Distance between the swept values`). Toggling on: `start = value or singleStep`; end minimum = value minimum; end = `min(10·start, max)`; step = `start`. State `(active, end, step)`. `sweep_values(limit=1000)`: `low, high = sorted(value, end)`; `count = min(floor((high - low)/step · (1 + 1e-9)) + 1, limit)`; values `float(f"{low + i·step:.12g}")`.
5. **SegmentedControl**: joined checkable buttons (`Segment`, expanding, `position` property `first`/`last`/empty), exclusive; combo-box API (`addItem(text, data)`, `count`, `itemData`, `itemText`, `setItemText`, `setItemToolTip`, `findData` (-1 if absent), `currentIndex`, `currentData`, `setCurrentIndex` (ignores out-of-range; emits `currentIndexChanged` only on change)). The first added item becomes current.
6. **ScientificSpinBox** (double spin box with 323 internal decimals): shows `f"{v:.6g}"` with the locale decimal point; parses text made only of digits, `eE+-.` and the locale decimal point, finite; invalid text keeps the old value. Validation: parseable and within range -> Acceptable; parseable outside range -> Intermediate; unparseable but only number characters and not overflowing -> Intermediate; else Invalid. Stepping by `k` steps applies `k` single ladder steps (each from the previous unclamped value) and then clamps the result to `[minimum, maximum]` once; the starting value is the box's value, which Qt always keeps within the range. One ladder step: from `v <= 0` up -> single step, down -> 0; else with `e = floor(log10 v)`, ladder of the nine values `m * 10.0 ** k` (`m` in `1.0, 2.0, 5.0`, `k` in `e-1, e, e+1`, Python floats); up -> smallest `> v(1 + 1e-9)`; down -> largest `< v(1 - 1e-9)` if it is `>=` the minimum, else the minimum; clamped to the range. `setDecimals` is ignored.
7. **DropDownPanel(button, content, window)**: a frameless tool window below the button's bottom-left, toggled by the (checkable) button, following the window when it moves or resizes; Escape unchecks the button. It does not grab the mouse.
8. **ReadoutList**: a muted title (rich text when pairs exist) above label/value pairs (`Muted` labels, `ReadoutValue` plain-text values with an 8 px left margin) in a grid; it uses the largest column count `k` (from the number of pairs down to 2, else 1) for which `Σ_columns (max label width + max value width) + (k-1)·16 <= width`; pairs fill rows left to right; an empty stretch column of at least 16 px between pairs. With no pairs, only the message.
9. **ReflowRow(spacing)**: side by side when the width is at least the sum of the children's minimum widths plus spacing, else stacked; its minimum width is the largest child minimum.
10. **show_document(parent, title, html, width, height, extra=None)**: modal dialog deleted on close; margins 0, 0, 0, 16; spacing 16; a themed text browser (opens external links) with the HTML (stretch 1); `extra` in a holder with 16 px side margins (stretch 1); a `Close` button box with 16 px side margins.
11. **ResettableSplitter**: reports double-clicks on a handle with the handle index.
12. **Glyphs**: stroked paths on a 12×12 grid, stroke 1.4, round caps and joins, painted in a palette token (disabled: `TEXT_3`; checked: the checked token): `chevron_down M2.5 4.5 L6 8 L9.5 4.5`, `chevron_up M2.5 7.5 L6 4 L9.5 7.5`, `chevron_right M4.5 2.5 L8 6 L4.5 9.5`, `chevron_left M7.5 2.5 L4 6 L7.5 9.5`, `check M2.5 6.2 L5 8.6 L9.5 3.6`, `dash M3 6 L9 6`, `sort_up M6 10 L6 2 M3 5 L6 2 L9 5`, `sort_down M6 2 L6 10 M3 7 L6 10 L9 7`, `filter M1.5 2.5 L10.5 2.5 L7 6.5 L7 10 L5 9 L5 6.5 L1.5 2.5`, `range M1 3 L1 9 M11 3 L11 9 M3 6 L9 6 M4.6 4.4 L3 6 L4.6 7.6 M7.4 4.4 L9 6 L7.4 7.6`. Default token `TEXT_2`. For the stylesheet, glyph SVG files are written (creating the folder; a file is written when it does not exist or when its bytes differ from the content below `[D12]`, so a stale or damaged file left by another version is repaired instead of being used for ever) to `<temp>/spline_fitter_glyphs/{name}_{colour}_{pad}.svg`, where `<temp>` is the system temporary directory, `{colour}` is the token's hex value without `#` in lower case, and the path is written with forward slashes. Their whole content, UTF-8, no line break: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="{-pad} {-pad} {12+2pad} {12+2pad}"><path d="{path data}" fill="none" stroke="{#RRGGBB as in the palette}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>` (numbers as integers, for example `viewBox="-6 -6 24 24"`).
13. **Button boxes**: dialog buttons sit in a `QDialogButtonBox`, which orders them by role following the style's button layout (the application's `Fusion` style on Windows uses Qt's Windows layout: reset-role buttons at the left, then a stretch, then accept-role, then reject-role buttons). Accepting closes the dialog with its accept code, rejecting or closing with its reject code.

### 19.22 Chimes

`completion` plays the `chime` library's `success()` and `error` its `error()`, theme `material`, synchronously on a daemon thread named `chime`; every failure (missing library, no audio) is ignored.

### 19.23 Persisted settings

`QSettings("MSFra", "AirfoilSplineFitter")` keys: `recent_files` (list), `naca_code` (`2412`), `naca_points` (81), `naca_closed_te` (true), `cad_format` (0), `cad_units` (`mm`), `cad_scale` (1.0), `cad_merge` (false), `cad_close_te` (true), `theme/mode` (`system`), `theme/temperature` (0), `motion/scroll_ms` (350), `motion/zoom_ms` (650). Nothing else is persisted: the sidebar, display toggles, live preview mode, loss and comparison axes, splitter sizes and batch folders start at their defaults in every session. [Rust: the sidebar's fit settings are kept too, as one JSON object under the key `sidebar` (optimizer, goal, Auto, tolerance, knot placement, parameterization, grow, sections, degree, continuity, type, control points, per junction, knot spacing, smoothing, junctions), written whenever one changes and restored at start through the settings' rules; an unreadable entry keeps its default. Sweeps are not kept: they start off. The Advanced badge counts changes from the settings the session started with.] [Rust: the sidebar's stored values have no `grow`; one stored by an earlier version is ignored.] [Rust: also `load/normalize` and `load/align` (false), the load window's boxes (19.11.1),; in the browser in its local storage. No batch folders and no `batch/*` keys: the Rust version has no batch conversion (19.18). The tolerance kept is in chords of the airfoil (12.3 [Rust]), and `cad_scale` is the chord of the exported airfoil (19.15.3), so both mean the same for the next airfoil whatever its units.] [Rust: the desktop keeps them in `settings.json` in the configuration folder's `SplineAirfoilDesigner` (the app id), and eframe keeps egui's memory in `app.ron` in its own folder for that id. Versions up to 0.2.1 used the id `AirfoilSplineFitter`: at start, before either is read, each of the two files that the app does not have yet is copied from the earlier id's folder, and the earlier file is left in place (`migrate.rs`).]

---

### 19.24 Updates [Rust, desktop]

The Python application has none of this, and the browser version neither: its page is the latest release.

**The check.** When the app starts, unless `updates/on_start` is false (Help > `Check when the app starts`, checked unless unchecked before), and on Help > `Check for updates`, the app asks `https://api.github.com/repos/marc-frank/SplineAirfoilDesigner/releases/latest` (header `Accept: application/vnd.github+json`, at most 20 s) beside the window. The request is made by the system's `curl`, or `wget` where there is no `curl`; with neither, nothing is checked. It carries nothing of the user, the project or the computer. The answer is a newer release when it is neither a draft nor a pre-release and the numbers of its `tag_name` (a leading `v` and anything from a `-` or `+` dropped, missing numbers 0) are greater than the app's version's, compared number by number. A check at the start says nothing when there is none or it fails. A check from the menu sets the status `Checking for updates...`, then opens the window, or says `SplineAirfoilDesigner {version} is the latest release`, or fails with `Could not check for updates: {why}` (error chime).

**The file of this copy.** The release's asset whose name ends with `-{system}-{arch}.{ext}` and whose address starts with `https://github.com/marc-frank/SplineAirfoilDesigner/releases/download/` (a name with a path separator or a leading dot is none): Windows `windows-{x64|x86|arm64}` with `.msi` when the folder of the running program is the one the installer recorded (`HKLM\Software\SplineAirfoilDesigner`, `InstallDir`), else `.exe`; macOS `macos-universal.dmg`; Linux `linux-{x86_64|aarch64}` with `.deb` when the program runs from under `/usr` and `APPIMAGE` is not set, else `.AppImage`.

**The version.** At the right end of the menu bar, always, stands the version of the running copy, `v{version}`, in the third text grey and flat as a menu's title. In the desktop app it is a button that checks as Help > `Check for updates` does (tooltip `SplineAirfoilDesigner {version}. Click to check for a newer release.`, or, while a newer release is known, `SplineAirfoilDesigner {version}. {newer} is available. Click to check again.`); in the browser it is a text (tooltip `SplineAirfoilDesigner {version}`): the page is the release.

**The offer.** While a newer release is known, a button `Update to {version}` stands left of the version, flat as a menu's title (tooltip `SplineAirfoilDesigner {version} is available: see what changed and download it.`). It opens the window.

**The window.** Title `Update`, 560 wide: the line `SplineAirfoilDesigner {version} is available. This is {app version}.`; the release's notes as a document in a box of the field colour, at most 320 tall and scrolled beyond that (headings as captions, list items with a dot, tables with a head in the third text grey and the last column wrapped, `**strong**` semibold, `` `code` `` monospaced, of a link its text); then the buttons: the default one `Download and install` (`.msi`), `Download and open` (`.dmg`, `.deb`), `Download` (`.exe`, `.AppImage`) or, when the release has no file for this copy, `Open the release page` (opens the latest release's page in the browser, status `Opened the release's page in the browser`, and closes the window); and `Later`, which closes it. The offer in the menu bar stays.

**The download** goes into the Downloads folder (the home folder without one) as `{name}.part`, by `curl --location --fail` (or `wget`). Meanwhile the window shows `Downloading {name}`, the progress bar of 19.16.2 at the share of the file's size that has arrived, and `Cancel`, which stops it and removes what arrived; the window stays. Closing the window does the same. A download that fails, or ends with another number of bytes than the release says, removes what arrived and says `The download failed: {why}.` in the error colour above the buttons. Whole, the file takes its name (replacing a file of that name) and the window closes: `.msi`: `msiexec /i {file}` is started, status `Installing SplineAirfoilDesigner {version}: the app closes for it`, and the window is asked to close as by its close button (19.16.1 asks about unsaved runs); `.dmg` and `.deb` are opened (`open`, `xdg-open`), status `Opened {file}`; `.exe` is shown selected in its folder and `.AppImage` made executable and its folder opened, status `Downloaded: {file}`. What does not start: `Downloaded {file}, which did not open: {why}` (error chime).

**Copies from before the rename.** Versions up to 0.2.1 (named Airfoil Spline Fitter) ask `https://api.github.com/repos/marc-frank/airfoil-spline-fitter/releases/latest` and take only a file whose address starts with `https://github.com/marc-frank/airfoil-spline-fitter/releases/download/`. GitHub forwards the old address of a renamed repository, so they find the newer release and offer it, but the addresses of its files carry the new name, so no file is theirs whatever its name: their window offers `Open the release page`, whose old address GitHub forwards too, and the file is downloaded there by hand. No release can change that. Installed, the new version replaces the old one: the `.msi` has the same UpgradeCode and removes the old program, its Start menu shortcut, its folder (when nothing else is in it) and its registry key; it installs into the default folder `SplineAirfoilDesigner`, since the folder of the old one is recorded under the old key. The `.deb` and `.rpm` replace the package `spline-fitter`; the AppImage removes the menu entry an old AppImage wrote. On macOS the `.dmg` holds an app of another name and bundle identifier, so the old app stays beside it until it is moved to the Bin. The settings come along on every system (19.23 [Rust]).

## 20. Error handling summary

| Situation | Behaviour |
|---|---|
| Open: unsupported extension | status `Unsupported file type: {ext}`; nothing changes |
| Open: missing file (recent, drop) | status `File not found: {path}`; removed from recent files; error chime |
| Open while fitting | status `Cancel the running fit to open a file` |
| Airfoil unparseable / empty | status `Failed to load: {e}` or `No coordinates found in the file`; error chime; nothing changes |
| Clipboard without an airfoil | status `No airfoil coordinates on the clipboard: copy x y pairs, one point per line`; error chime |
| Invalid sidebar combination | prevented by 19.7; a remaining `ValueError` from `SplineConfig`/`OptimizationConfig` is shown as the status text and no fit starts |
| Fit raises | traceback printed; status `Fitting error: {e}`; error chime; the previous fit is redrawn |
| Solver did not converge | the fit is kept; status gains ` | Solver did not converge: {message}` |
| Fit report fails during a fit | `Fit report failed: {e}` printed; the fit is kept without a report |
| Log cannot be written | `Failed to save optimizer log: {e}` printed; the run continues |
| Project file invalid | status `Failed to load project: {e}` (`ProjectFormatError` naming the part [Rust: the error names its place, 15.7]); error chime; the open project and settings are unchanged |
| Project of a newer major version | `ValueError`: `... is not supported. Please update the application.` shown as above |
| Project read-only on save | status `Save failed: {path} is read-only.`; error chime; the file is untouched |
| Save, export or report fails | status `Save failed: {e}` / `Export failed: {e}` / `Report failed: {e}`; error chime |
| Batch file fails | counted as failed; status `[{i}/{T}] Failed: {file} - {e}`; error chime; the batch continues [Rust: no batch; an airfoil that Fit all cannot fit is said in the message log and the job goes on (19.18)] |
| Drawing error during a live preview | swallowed (the plot keeps the last good state); background tick errors are printed |

---

## 21. Acceptance examples

Each item must hold exactly unless a tolerance is stated; for the items that run an iterative fit (11, 12, 17), "exactly" applies to the reference build and 0.3 says what another build or language must reproduce. Every item was checked by running the reference implementation (the reference build: Windows 11, Python 3.12, NumPy 2.2.5, SciPy 1.15.2 on OpenBLAS 0.3.28, PyQt6 with Qt 6.9.0, offscreen); see 23.2. Items marked "(run)" give values measured there.

1. `open_uniform_knots(3, 5) = [0, 0, 0, 0, 0.5, 1, 1, 1, 1]`.
2. `format_error(0.0000123) = "1.230e-05"`, `format_error(0.00456) = "0.004560"`, `format_error(12345.6) = "1.235e+04"` (decimal point `.`).
3. `format_duration`: `0.000123 -> "123 µs"`, `0.456 -> "456 ms"`, `12.34 -> "12.34 s"`, `123.4 -> "2m 3s"`, `3723.0 -> "1h 2m 3s"`.
4. `get_precision`: `"0.0123" -> 4`, `"1.2346e-03" -> 7`, `"1.23e+01" -> 1`.
5. `_number_fields`: `"0.95000-0.01200" -> ["0.95000", "-0.01200"]`; `"0,5 0,01" -> ["0.5", "0.01"]`; `"1.0, 0.5" -> ["1.0", "0.5"]`; `"1.0D-03 2.5d+00" -> ["1.0e-03", "2.5e+00"]`; `'(1.0; "2.0")' -> ["1.0", "2.0"]` (run).
6. `parse_airfoil_text` with filename name `"f"` (run):
   - `"NACA test\n1.0000 0.0000\n0.5000 0.0500\n0.0000 0.0000\n0.5000 -0.0500\n1.0000 0.0000\n"` -> `("f", "NACA test", [(1,0), (0.5,0.05), (0,0), (0.5,-0.05), (1,0)], 4)` (already unit chord: kept exactly) [Rust: precision 2, the decimals the values fill (3.6); the same points with Normalize, Align or both];
   - `"NACA test\n100 0\n50 5\n0 0\n50 -5\n100 0\n"` -> same points, precision 2 (0-100 rule: `0 - log10(0.01)`) [Rust: as written, `[(100,0), (50,5), (0,0), (50,-5), (100,0)]`, precision 0; with Normalize (3.7) the points and precision given here];
   - Lednicer `"T\n3 3\n0 0\n0.5 0.06\n1 0\n0 0\n0.5 -0.05\n1 0\n"` -> `("f", "T", [(1,0), (0.5,0.06), (0,0), (0.5,-0.05), (1,0)], 2)`;
   - numeric name `"0012 64\n1 0\n0.5 0.06\n0 0\n0.5 -0.06\n1 0\n"` -> content name `"0012 64"`, five points, precision 2;
   - non-finite first line `[D3]` `"inf 5\n1 0\n0.5 0.06\n0 0\n0.5 -0.06\n1 0\n"` -> content name `"inf 5"`, the same five points, precision 2, no exception; a line `nan nan` between the points is skipped;
   - escaped name: a comment line `#c`, then the line `\#name`, then the five points -> content name `"#name"`;
   - `"x\n2 0.2\n1 0.1\n0 0\n1 -0.1\n2 -0.2\n"` -> `[(1,0.1), (0.5,0.05), (0,0), (0.5,-0.05), (1,-0.1)]` (divided by chord 2), precision 1 (`1 - log10(0.5) = 1.30` floored) [Rust: as written, precision 1; with Normalize as given here, the leading edge (0, 0) being the point farthest from the trailing-edge midpoint (2, 0)].
7. `scaled_precision(4, 0.01) = 6`, `scaled_precision(5, 0.5) = 5`, `scaled_precision(6, 1/0.98) = 6` (run).
8. `output_name` (run):
   - `("naca0012", SplineConfig(degree=5, num_control_points=30, num_sections=3, junction_continuity=("G2","C1")), OptimizationConfig(tolerance=1e-4, knot_placement="uniform", grow_control_points=False))` -> `naca0012.deg5.n30.s3.G2-C1.tol1e-4.spline.dat`;
   - the reference settings -> `naca0012.deg5.spline.dat`;
   - reference spline, `OptimizationConfig(tolerance=1e-5, knot_placement="free", grow_control_points=True)`, auto -> `naca0012.deg5.tol-auto.knots-free.grow.spline.dat`;
   - `("x", SplineConfig(degree=3, continuity=G2, geometric_continuity=False), OptimizationConfig(optimizer=DIRECT_LSQ, parameterization="arc_length", knot_placement="uniform", grow_control_points=False, smoothing_weight=0.01, optimize_le_position=True))` -> `x.deg3.C2.lsq.arc-length.smooth0.01.free-le.spline.dat`;
   - one section, otherwise reference -> `x.deg5.s1.spline.dat`.
9. `num`: `1e-4 -> "1e-4"`, `2.5e-5 -> "2.5e-5"`, `0.001 -> "1e-3"`, `0.0123 -> "0.0123"`, `0.5 -> "0.5"`, `1e-6 -> "1e-6"`, `3.33333e-7 -> "3.33e-7"`.
10. `sanitize_filename("a b/c") = "a_b_c"`; `file_stem("NACA 2412 t/c 12%") = "NACA 2412 t_c 12%"`; `file_stem("") = "airfoil"`.
11. Reference fits on `NACA4("2412", closed_te=True).points(81)` rounded to 6 decimals (161 points), two sections (81 + 81), degree 5, 25 control points (run; regression targets, relative tolerance 1e-3 on errors, exact on counts):
    - `default_tolerance(points, 6) = 1e-6`;
    - VarPro LM, G3 geometric, uniform knots, no growth, smoothing 1e-3: `fun = rms_error ≈ 8.978e-7`, `nit = 33` [Rust: at the default 5e-12 of the curve's bending against the mean squared distance (8.4), 0.77 times the source's weight on this fit, `8.889e-7` in 32], success, message ``"`ftol` termination condition is satisfied."``, counts `[25, 25]`; report `max_deviation ≈ 4.587e-6` [Rust: `4.509e-6`], `rms_deviation ≈ 8.978e-7` [Rust: `8.889e-7`], `max_thickness ≈ 0.12004` at `≈ 0.2988`, `max_camber ≈ 0.020000` at `≈ 0.4065` [Rust: `0.120047` at `0.29873`, `0.019069` at `0.41672`, measured along the chord, 13.3], `leading_edge_radius ≈ 0.015698`, `curvature_extrema = 5`;
    - Direct LSQ, C2 `[D10]`: `fun ≈ 1.897e-5` [Rust: `1.893e-5`, with the parametric junction of 7.4], `nit = 1`, one evaluation, success, message `""`, counts `[25, 25]`; report `max_deviation ≈ 4.722e-5` [Rust: `4.313e-5`], `rms_deviation ≈ 8.807e-6` [Rust: `8.747e-6`], `curvature_extrema = 8` [Rust: 9: the leading edge's peak, κ = 70.86, sits on the junction and is counted (12.2)];
    - VarPro LM, tolerance `1e-6`, G2 geometric, free knots, growth: success, 9 refits (`nit = 9`), control points `[11, 11]`, `fun` (max deviation) `7.9338e-7` (relative tolerance 1e-3; about 8 minutes on the reference machine), and the optimizer result carries the 8 earlier fits `[D23]` [Rust: at the library's smoothing 5e-16 of the curve's bending (8.4), 8 refits `[6, 6]`, `[7, 7]`, `[8, 8]`, `[9, 9]`, `[9, 10]`, `[10, 11]`, `[10, 10]`, `[9, 10]`, control points `[9, 10]`, max deviation `9.3179e-7`; the same search on uniform knots ends at `[11, 12]`, `8.3929e-7`, where the penalty of 2.3's step 3 took it to `[19, 18]`].
12. CAD export of the VarPro fit of item 11 (run): STEP contains 2 `B_SPLINE_CURVE_WITH_KNOTS`; every IGES record is 80 characters and the last is `S      1G      4D      4P    112` + 40 spaces + `T      1`; DXF contains 2 `SPLINE` entities; `merge_curves` gives one degree-5 curve with 54 knots.
13. STEP reals: `1e-7 -> "1.E-7"`, `3.0 -> "3.0"`, `0.5 -> "0.5"`, `2.5e16 -> "2.5E16"`, `-1e16 -> "-1.E16"` (run).
14. Spline file round trip: `export_spline_data` then `parse_spline_data` returns the same degree, counts, continuity, knots (exactly, `repr`) and control points (to the written decimals).
15. Project round trip: `save_project` then `load_project` keeps run numbers, settings, control points (exactly), result fields and loss history; a run with optimizer `"bfgs"` loads as VarPro LM. [Rust: saved as format 3 and opened again, a project is the same, every float bit for bit (15.6); the Python application's `python.asfproj` imports with its runs 1 and 2, the cut at point 40 and its curves bit for bit (15.9); and the user's library and AG 25 import, save and reopen equal (`a_real_project_is_imported_whole`, `the_ag_25_project_is_imported_whole`, `a_real_project_opens_and_is_saved_in_the_window`, ignored tests named by `SPLINE_AIRFOIL_DESIGNER_LIBRARY` and `SPLINE_AIRFOIL_DESIGNER_AG25`).]
16. Theme greys: table of 19.19.1 (run).
17. Window (run, offscreen Qt, decimal point `.`): at start status `Ready`, title `Airfoil Spline Fitter` [Rust: `SplineAirfoilDesigner`]; defaults VarPro LM, Fixed count, degree 5, 25 control points [Rust: 10, which the session sets to 25 before it fits], 2 sections, G3, Geometric, Uniform, Grow off, Auto on, Live preview Moderate. New NACA 2412 (81 per side): status `Created: NACA 2412 (161 points, 2 sections: [81, 81])`, automatic tolerance `1e-06`. Fit: status `Completed (VarPro LM): 33 evaluations [Rust: 32] in {duration} | Error 8.978e-07 | max deviation 4.59e-06, RMS 8.98e-07, 49 control points` [Rust: `RMS error 8.889e-07 | max deviation 4.51e-06, RMS 8.89e-07`, 8.4]; project label `Unsaved project*` / `1 optimization run`; title `Unsaved project[*] - Airfoil Spline Fitter`; no log file `[D11]` (with `SPLINE_FITTER_LOG_DIR` set to a folder: one log `{YYYYmmdd_HHMMSS}_NACA_2412_gn-varpro.csv` in it); readouts `Max deviation`, `4.59e-06` [Rust: `4.51e-06`], `2 × 25`. Then Direct LSQ with C2: `Completed (Direct LSQ): 1 evaluation in {duration} | Error 1.897e-05 | max deviation 4.72e-05, RMS 8.81e-06, 49 control points` `[D10]` [Rust: `RMS error 1.893e-05 | max deviation 4.31e-05, RMS 8.75e-06`, 7.4], two runs. Undo returns the optimizer and continuity to VarPro LM and G3 in one step. A control-point sweep 25..26 (VarPro, G3): `Sweep complete: 2 fits in {duration} | Best: Control points 25, error 8.978e-07` [Rust: `RMS deviation 8.889e-07`], after which the sweep is off and the count is 25. Changing Sections from 2 to 3 and back leaves the shown fit, its readouts and the status text unchanged `[D13]`. Help > About: status `Airfoil Spline Fitter 2.0.0` `[D5]`.
18. Batch: two `.dat` files converted into a target folder produce two `.spline.dat` files named by item 8; running again skips both (`Skipped 2 already in the target folder with these settings`). [Rust: no batch conversion; Fit all over three NACA airfoils adds a run to each (`Fitted 3 airfoils in {duration}`), and with a sweep of 12 control point counts on, 36 runs (19.18).]
19. Line ends `[D1]`: a `.dat`, a `.spline.dat`, a project and a log written on any platform contain no `\r` byte.
20. Non-finite numbers `[D2]`: a project with a run whose `final_error` is NaN and whose report holds `leading_edge_radius = inf` is written with the strings `"NaN"` and `"Infinity"`, is accepted by a JSON parser that rejects non-standard tokens, and loads back with NaN and `inf`. A file of an earlier version with the bare tokens loads to the same values.
21. Global filter `[D15]`: with runs whose `Knots` cells are `Uniform`, `Free` and blank, the text `=free` shows exactly the `Free` runs and `!=free` exactly the others.
22. Undo grouping `[D14]`: applying a run's settings with the 500 ms merge timer made to expire between any two widget changes still adds exactly one undo step.
23. Project redundancy `[D17]`: a project whose stored `airfoil.sections` were edited to differ from its coordinates loads with the sections rebuilt from `coordinates` and `junction_indices`; `junction_indices` of `[0]` or out of order give `Failed to load project: Airfoil: the junction indices do not split the coordinates.` [Rust: format 3 stores nothing twice, and a run's cut is checked against its outline (15.4); the import reads files of format 1 as this item says (15.9).]

Items 19 to 23 and the tagged parts of items 6, 8, 11 and 17 state revision 3 behaviour. They have not been run: the source does not behave so yet (section 24). The Direct LSQ values of items 11 and 17 were measured on the source at `6db8ad3` with its `solve_joint` call replaced by a function that returns its input, which leaves exactly the single solve.

Test suites covering these rules: `tests/` (application) and `packages/bspline-varpro/tests/` (library). `tests/test_design_language.py` checks the theming rules (no colour literals or stylesheets outside the theme, control heights, label wording).

---

## 22. Known inconsistencies and their resolution

1. **README vs window defaults.** The README describes Tolerance goal and Auto tolerance as defaults. The window starts in the Fixed count goal (first segment) with Auto checked. This spec requires the window behaviour.
2. **Model vs window defaults (resolved, `[D7]`).** The models defaulted to free knots, growth and G1 parametric continuity while the window started with uniform knots, no growth and G3 geometric. The models now carry the values the window started with (5.4, 5.5), and the window reads its start values from them (19.4).
3. **Smoothing in tolerance mode.** The sidebar Smoothing value is disabled and ignored in the tolerance goal; tolerance fits use `1e-7`. [Rust: resolved the other way: tolerance fits use the sidebar value, which stays enabled; format 1.1.0 records it.]
4. **`fit_to_tolerance` subsampling default (resolved `[D21]`).** The library defaulted to 200 points per section while the application passed `None`; there is no subsampling any more.
5. **Two airfoil readers.** The application uses only section 3; the library's `read_dat` (3.9) differs and is not used.
6. **Direct LSQ junction type.** Always parametric; the Type control is hidden and the configuration's geometric flag is false for Direct LSQ.
7. **Continuity labels.** Shown as `C0..C3` or `G0..G3` by the type (19.6); the stored value is always the `ContinuityMode` name `G0..G3`.
8. **Retired fields (resolved, `[D6]`).** `smoothing_factor`, `early_stop_patience` and `relative_tolerance` are gone from the model and from batch naming. In old project files they are unknown keys and ignored (15.9).
9. **Two knot checks (resolved, `[D8]`).** `BSplineCurve2D` uses the library's `validate_knots` (2.1, 6.1). Every knot vector the application produced passed both checks, so no existing file is rejected.
10. **Curve objects.** `FitResult.curves()` returns `BSplineCurve2D` (no SciPy attributes); everything passed to the library uses `scipy_curves(result)`.
11. **About (resolved, `[D5]`).** Help > About shows the package version (19.3), not `v1.0`.
12. **Comb chord vs deviation chord.** The comb scales by the x extent of the fitted curves (sampled), the deviation by the x extent of the data points (19.14.3, 19.14.5). [Rust: the comb takes the chord of 12.3 [Rust] of the sampled curves, from the leading edge to the trailing-edge midpoint, whatever their place and tilt; the deviation is drawn by no chord (a multiple of its size, or against the tolerance), and the tolerance and deviations it names are in chords of the data.]
13. **Quiet undo merge.** The history keeps a quiet change and a user change that arrive within 500 ms apart: the quiet one merges into the state before the user's step (19.8).
14. **Exit (resolved).** The reference implementation at `2febd13` returned the exit code from `main()` and let interpreter shutdown destroy the window and the `QApplication`; the process then usually crashed (exit status 139: 5 of 6 offscreen runs, 4 of 6 native Windows runs). `main()` now ends the process itself as section 1.1 step 5 describes. This spec requires that behaviour.
15. **Line ends of written files (resolved, `[D1]`).** Every writer writes `\n` (section 1, "Text files"). Files written by earlier versions on Windows carry `\r\n` and load unchanged, because every reader splits on any line end (3.2, 14.2, 15.4).
16. **Non-finite numbers in project files (resolved, `[D2]`).** Written as the strings `"NaN"`, `"Infinity"`, `"-Infinity"`, so a project is standard JSON; the bare tokens of earlier versions are still read (15.6, 15.9).

---

## 23. Review and verification record (informative)

### 23.1 External-developer review

The document was re-read as an engineer holding only this file, asking at each rule "what exactly happens, with which numbers and which text?". The previous draft of this file was compared line by line with the source; corrections made:

- Sidebar (19.4): row labels are `Max deviation`, `Knots`, `Per junction`, `Subsample`, `Smoothing`, `Junctions`; the Curve rows are ordered Degree, Control points, Sections; the optimizer is a segmented control; Live preview and the loss axes are plot toolbars, not sidebar rows.
- Help > About shows a status message, not a dialog.
- The comb's length scale uses the curves' x extent, not the data's; comb colours are by section parity, blue first.
- The settings history keeps quiet and user changes in separate steps (the earlier draft merged them).
- QSettings persist only the keys of 19.23 (the earlier draft listed sidebar values).
- VarPro speed rows, joint refinement damping floors, the polish floor formula, restart rule, `fit_to_tolerance` stop and record semantics, and LM ftol test (uses the new cost) are now stated exactly.
- The curve validity rule (19.7), visibility rules (19.6), Advanced badge (19.9), sweeps (19.13), explorer filters and pivot (19.17), project open rollback (19.16.2), batch statuses (19.18), theme maths (19.19) and motion (19.20) were added in full; they were summaries before.
- STEP real formatting examples and the DXF layer-name message were corrected.

Ambiguities found and resolved in the text:

| Question | Resolution |
|---|---|
| Which rows count for file precision? | Rows remaining after the name/Lednicer header is removed, before outlier filtering (3.6). |
| Is the BOM removed per line? | Only at the start of the text (3.2). |
| What does the Paste shortcut do in a text field? | The field pastes text; the action is not triggered (19.3). |
| Which knots does Save spline write for Direct LSQ? | The open uniform knots of each section (`FitResult.knots`). |
| Which continuity does Save spline write? | The shown run's, else the sidebar's (19.15.2). |
| Which smoothing does a sweep vary in tolerance mode? | None: smoothing and control-point sweeps are off in tolerance mode (19.6). [Rust: the smoothing weight of the tolerance fits; only the control-point sweep is off.] |
| What happens to the project when the section count changes? | Nothing. In the source the airfoil was re-split and the fit cleared; from revision 3 a Sections change touches neither (19.11.6, `[D13]`). |
| Does a cancelled fit replace a finished run? | No (19.16.4). |
| Is the evaluation count of Direct LSQ 1? | Yes `[D10]`: one solve, one evaluation, `nit = 1` (10). The source counted 2, or 3 with free junctions, because it ran refinement stages. |

### 23.2 Verification by execution

The verification results are recorded in `spec-verification.md`, beside this file, together with the SHA-256 of the exact `spec.md` they were run against. That hash is of revision 1 of this file as stored in git, with `\n` line ends (commit `000f500`; a Windows checkout with line-end conversion hashes differently). Revision 2, this text, was edited after those runs; 23.4 lists the edits and what was re-run. The checks, all run on the reference build (Python 3.12, NumPy 2.2.5, SciPy 1.15.2 on OpenBLAS 0.3.28, PyQt6 with Qt 6.9.0, offscreen platform) against the source at `2febd13` with the exit fix applied (the tree that is now commit `6db8ad3`):

1. **Acceptance:** every item of section 21 is asserted literally by one script. Item 16 parses the grey table out of this file. Items 17 and 18 drive a real `SplineFitterWindow`.
2. **Clean-room differential test:** components were reimplemented following the text of this document (sections 2.1, 2.3, 2.6, 3, 4.1, 4.2, 5.2, 7.1, 7.3, 7.4, 8.2, 8.4 residual, 8.5, 9.3, 9.7, 12.6, 13.1, 14.2, 14.4, 16, 18, 19.17.2, 19.19.1, 19.21 items 4 and 6). Each reimplementation was compared with the source on random inputs: exact equality for discrete results and text, and floating-point agreement within 1e-6 relative for the VarPro residual (its solver is a different LAPACK routine) and within 1e-9 to 1e-15 elsewhere. The airfoil parser was fuzzed with Selig and Lednicer files in many number formats, scales, separators and name forms.
3. **Blind reimplementation:** a separate agent that was given only this document (and instructed to read no other file of the repository, and to record every place where the text was unclear) implemented the same components as item 2 (`spec-verification/blind/blind_impl.py`) and the GUI rules of items 5 and 6 (19.6, 19.7, 19.8, 19.13, 19.16.4, 19.17.1, 19.17.2; `spec-verification/blind/blind_gui.py`); the same harnesses compare them with the source, the GUI harnesses keeping only Qt's value clamping and signal routing and taking every application rule from the blind module. The same agent also wrote, from this document alone, the expected values of items 7 to 10: the stylesheet, palette and glyph files (`blind_theme.py`), the comb and deviation geometry (`blind_plot.py`), and the status texts, dialog arguments and contents, file defaults and texts of the file flows, interactions and dialogs (`blind_expect.py`); items 7 to 10 are run with these in place of their own expectations as well. Its notes on unclear text were resolved in this document, after which the agent revised its implementation from the revised text alone.
4. **Bit-for-bit reproducibility:** three separate processes computed the item-11 fits and hashed every output.
5. **GUI rule model test:** sections 19.6 and 19.7, including the signal cascades they name, are implemented as a model following this document (`spec-verification/gui_model.py`). Random user actions (optimizer, goal, Grow points, Auto, degree, control points, sections, continuity, type, Per junction text, sweep toggles and sweep ends) are applied to the model and to a real `SplineFitterWindow`, and after every action 25 widget states must be equal: values and ranges of the degree, control-point and section boxes and their sweep ends, the continuity level, the sweep states, and the 19.6 visibility, enabling and label flags. Deliberately wrong models (the 5.2 rule off by one, the degree sweep cap without its `- 1`, a wrong label) must be detected.
6. **GUI logic model test:** sections 19.8 (settings history: steps, quiet merging, undo/redo availability, the 200-step limit, checkpoint and rollback, and the widget values each undo or redo restores), 19.17.1 (all 25 column values and texts), 19.17.2 (row filter with global terms, column exclusions and Invert), 19.17.3 (sort order), 19.16.4 (run matching) and 19.13 (sweep comparison series) are implemented following this document (`spec-verification/gui_logic.py`) and compared with the source on random runs and random action sequences.
7. **Theme check:** the stylesheet the running application installs is compared with Appendix A filled in from the token tables of 19.19.1 (whitespace and comments ignored), with every Qt palette role of 19.19.2 and with the content of every glyph file of 19.21 item 12, after real theme switches in light and dark mode at temperatures -100, -40, 0, 25 and 100 (`spec-verification/theme_check.py`).
8. **Plot geometry check:** the curvature comb (19.14.3, all four quantities) and the deviation whiskers, envelopes and tolerance band (19.14.5, with the projection of 12.1 and the foot points of 12.5) are computed following this document and compared with the data the real plot manager sets, for random fits of 1 to 4 sections (`spec-verification/plot_check.py`).
9. **File and project flow check:** a real window runs the flows of 19.11, 19.15 and 19.16 (saving without a fit, unsupported and missing files, a bad paste, save fitted airfoil, save spline, CAD export with each cancel, the fit report window, project save-as with the added suffix and the replace prompt, the recent-files menu, deleting and restoring runs, cancelling at the unsaved-changes prompt, a broken project file) with dialogs replaced by stubs, and its status texts, dialog titles, default paths, filters and written files are compared with the literals of this document (`spec-verification/file_flows_check.py`).
10. **Interaction and dialog check:** drag and drop (19.11.2), pivoting the explorer (19.17.3), the column filter drop-down (19.17.4: values and their order, condition, Keep matching, Add matching, Select all, single values, Clear filter), the easing curve and parameters of scrolling and zooming (19.20), the button-box order (19.21 item 13) and the rows, items, ranges and buttons of the New NACA airfoil, Export CAD, Batch convert, Theme and Scrolling and zooming dialogs, in a real window (`spec-verification/ui_extras_check.py`).
11. **Exit status:** `main()` is run with its window closed by a timer (or the event loop ended with `QApplication.exit(3)`), on the offscreen and on the native Windows platform. The exit status must equal the event loop's code, and a QSettings value written just before the window closes must be readable by a new process (`spec-verification/exit_probe.py`).
12. **Full test suites:** `python -m pytest tests packages/bspline-varpro/tests`.

### 23.3 Completeness statement

The aim is that every behaviour of the application is specified and nothing is left to the implementer's choice. No finite set of checks proves that for a document of this size: the checks of 23.2 show it for the behaviours they compare, and the review of revision 2 (23.4) still found behaviours that revision 1 stated wrongly (line ends) or not at all (non-finite numbers in project files) because no check compared them. A reader who finds a rule that admits two readings should treat it as a defect of this document, not as a freedom. The boundaries below are deliberate dependencies, specified as such:

- **Iterative fits.** Every iteration is specified exactly: unknowns, residual rows and their order, Jacobians, damping updates, acceptance and stopping tests, constants (sections 8-10). The dense linear algebra is pinned to these LAPACK routines (double precision), as called by the reference build (NumPy 2.2.5 and SciPy 1.15.2, both on OpenBLAS 0.3.28):

  | Operation | Routine |
  |---|---|
  | KKT LU factor and solve (8.3) | `dgetrf`, `dgetrs` |
  | Cholesky step of LM (8.5) | `dpotrf`, `dpotrs` |
  | `matrix_root` Cholesky / fallback (8.4) | `dpotrf` / `dsyevd` [Rust: no matrix root; the penalty's rows are its quadrature, 8.4 step 3] |
  | Direct LSQ KKT solve (10, `scipy.linalg.solve` with the default structure detection, which finds the KKT matrix symmetric) | `dsysv` (Bunch-Kaufman, lower triangle) with a `dsycon` condition estimate; a singular matrix raises, an ill-conditioned one only warns [Rust: the KKT solver of 8.3, 10 step 5] |
  | pseudo-inverses (8.3, 12.6) | `dgesdd` [Rust: 8.3's fallback takes complete orthogonal decompositions (Householder QR with column pivoting), 8.3] |
  | knot removal fit (14.7) | `dgelsd` |
  | bounded leading-edge search (13.2) | Brent's bounded minimization (`fminbound`, `xatol = 1e-14`) [Rust: bisection of the distance's derivative, 13.2] |
  | Gauss-Legendre nodes (2.5) | `numpy.polynomial.legendre.leggauss` (companion-matrix eigenvalues, one Newton correction, symmetrized) |

  On the reference build, repeated runs give bit-identical results (23.2: three processes, identical hashes of all outputs of the item-11 fits). With another correct LAPACK implementation, the rounding inside these routines differs in the last bits. Because the solvers stop on relative tests (`1e-10`, `1e-12`), results then agree to the tolerances of section 21 item 11, which is the conformance test for such builds.
- **Widget drawing.** The application sets Qt's `Fusion` style, the full palette (19.19.2), the complete stylesheet (Appendix A), all fonts, sizes, plot pens and brushes, and z-order. How Qt and pyqtgraph rasterize those (anti-aliasing, glyph shapes) is the toolkit's behaviour, a declared dependency (section 1).
- **Icons.** Appendix B gives both files byte for byte.

### 23.4 Revision 2 (2026-11-10)

Revision 2 is a review of revision 1 against the source at `6db8ad3`. It changes no algorithm, constant, label or message. What it changes, and how each change was checked:

| Change | Sections | Checked by |
|---|---|---|
| Line ends of the application's written files follow the platform (`\r\n` on the reference build); revision 1 said `\n` | 1, 14.1, 14.2, 17, 22 item 15 | writing a `.dat`, a `.spline.dat`, a log and a project with the source on Windows and reading the bytes |
| Project files carry `NaN` / `Infinity` tokens and no final line end; the JSON blocks are key lists, not literal content | 15.1, 22 item 16 | saving and reloading a project with a NaN error and an infinite leading-edge radius |
| Conformance: the fit regression item is 21 item 11 (revision 1 named item 10); byte equality is scoped to the writers given equal values; two levels for results of iterative fits, which removes the conflict between "bitwise identity is not required" and exact evaluation counts | 0.3, 21 | reading 0.3, 21 and 23.3 side by side |
| Baseline named as commit `6db8ad3`; revision line; statement that this file is not edited after the runs replaced | header, 23.2 | `git show --stat 6db8ad3`; the SHA-256 of the committed revision 1 equals the recorded one |
| Library `read_dat` stated as a procedure (it was a summary) | 3.9 | `bspline_varpro/airfoil.py` |
| Definitions that were used but missing: `L_node`, `JointProblem.control_points`, the `data` argument of `validate_chain_parameters` | 7.3, 8.1, 9.7 | `constraints.py`, `joint.py`, `chain.py` |
| Wording: Direct LSQ continuity level and its unreachable guards; the twelve palette greys; the slider gradient's out-of-range temperatures; command-line arguments and Qt; the `.spline.dat` layout block | 10.1, 19.19.1, Appendix A, 1.1, 14.2 | the source files named in those sections |
| Contents table, normative/informative statement, note on reused symbols; signatures moved out of the longest headings; completeness statement reworded as an aim | header, 8-9, 13.6, 14.2, 23.3 | no behaviour involved |

Of the checks of 23.2, only the theme check (item 7) and acceptance item 16 read this file; the theme check was re-run on revision 2 (30 of 30), and the grey table that item 16 parses is unchanged (13 rows). `spec-verification.md` itself was not regenerated: its hashes and results describe revision 1. The blind reimplementation (item 3) was not repeated for the changed passages: the line-end and non-finite-number rules have no blind confirmation.

### 23.5 Revision 3 (2026-11-10)

Revision 3 changes what the document is for: it now states the behaviour the system is to have, and section 24 lists where the source at `6db8ad3` differs. None of the checks of 23.2 has been run against the `[Dk]` rules, because no implementation of them exists yet; the checks that will need new expectations are named in the last column of the table in section 24. The untagged rules are unchanged from revision 2 and remain covered as 23.4 says. The theme check, which reads this file, still passes on revision 3 against the unchanged source (the one tagged rule it touches, `[D12]`, changes when a glyph file is written, not what it contains).

---

## 24. Design changes of revision 3: the work list for the code

Each row is one design change. "Was" is the behaviour of the source at `6db8ad3` (and of revisions 1 and 2 of this document). The rules themselves are in the sections named; this table adds none.

| # | Change | Was | Why | Sections | Code and tests to change |
|---|---|---|---|---|---|
| D1 | Every writer writes `\n` line ends | The application's writers followed the platform: `\r\n` on Windows | The same fit produced different bytes on different machines; files could not be compared or hashed across platforms; the library's writers in the same program already wrote `\n` | 1, 14.1, 14.2, 17 | `newline="\n"` in `io.export_airfoil_data`, `io.export_spline_data`, `run_log.save`, `project_io.save_project` (`os.fdopen`) |
| D2 | Project files are standard JSON: non-finite numbers are the strings `"NaN"`, `"Infinity"`, `"-Infinity"` | Bare `NaN` / `Infinity` tokens (Python's default) | Any other JSON reader (a browser, `jq`, another language) rejected a project as soon as one run had an infinite leading-edge radius | 15.6, 15.9 | `project_io` encoder (`allow_nan=False`, replace values first) and decoders; a round-trip test |
| D3 | A coordinate row needs two finite numbers | `inf` and `nan` were accepted as coordinates, and a first line such as `inf 5` crashed the parser with `OverflowError`, shown to the user as `Failed to load: cannot convert float infinity to integer` | The document specified an uncaught exception as required behaviour. A line with `nan` is not a point | 3.4, 3.5, 21 item 6 | `io.parse_airfoil_text` row test, `is_point_counts` |
| D4 | The installed scripts start through `cli_entry`; the checkout's library folder is used only when no library is installed | `spline-fitter --help` opened the window while `python -m spline_fitter --help` printed help; importing the package put the checkout's library first on `sys.path`, hiding an installed one | Two start-up behaviours for one program; an import with a side effect that silently chooses which library version runs | 1, 1.1 | `pyproject.toml` `[project.scripts]`, `[project.gui-scripts]`; `spline_fitter/__init__.py` |
| D5 | About shows the real version | `Airfoil Spline Fitter v1.0` for version 2.0.0 | A wrong version number, which revision 2 "required as is" | 19.3 | `gui/layout.py` |
| D6 | Dead parts removed: the three retired `OptimizationConfig` fields and their file-name parts; `GNVarProConfig`; `OptimizerType.is_algebraic` / `is_iterative_algebraic`; `compute_polygon_metrics`, `compute_curve_energy`; `get_run_summary`; the aliases `EvaluationRecord` and `reset_evaluation_tracking` | All present. The retired fields did nothing in a fit but still changed batch output names, so two identical fits could get different file names | Code that nothing calls still has to be read, tested, specified and reimplemented; fields that only affect a file name are a trap | 5.3, 5.5, 5.7, 6.2, 6.3, 11.2, 11.3, 11.4, 15.9, 16 | `optimization/models.py`, `gui/batch.py`, `optimizers/varpro_gn.py` (or its present name), `spline/`, `project_io.py`, `optimization/tracking.py`, the package `__init__` exports; tests of the removed functions; `scripts/` that pass the retired fields |
| D7 | One set of defaults: `SplineConfig()` and `OptimizationConfig()` equal the window's start values and the batch reference settings | Three sets: the models defaulted to G1 parametric, free knots, growth; the window to G3 geometric, uniform, no growth; the batch reference overrode the models to match the window | A script using the defaults fitted something else than the window with untouched settings, and the batch module had to carry its own corrected copies | 5.4, 5.5, 16, 19.4, 21 item 8 | `optimization/models.py` defaults; `gui/ui.py` sets the sidebar widgets from the two default objects instead of literals; `gui/batch.py` `DEFAULT_SPLINE`, `DEFAULT_OPTIMIZATION`; tests and scripts that rely on the old defaults. Note: `SplineConfig(degree=1)` or `degree=2` with more than one section must now name a continuity, because the default G3 needs degree 3 |
| D8 | One implementation each of open uniform knots, the knot check, centripetal parameters and the end-derivative coefficients: the library's | The application carried copies: `create_open_uniform_knots` (same numbers, a message without the final period), `validate_knot_vector` (a weaker check), `centripetal_parametrize`, `compute_derivative_constraint_coeffs` (hand-derived closed forms, equal to the library's) | Four pairs of functions that had to be kept equal by hand, with the differences between them specified as required behaviour | 2.1, 2.6, 6.1, 7.5, 10 | `spline/`, `geometry.py`, `optimizers/constrained_lsq.py`; their tests move to the library functions |
| D9 | One callback form, always with `preview=` and `step=`; no signature inspection in the application | The adapters inspected each callback's signature to decide which arguments to pass, and tolerance mode counted evaluations differently depending on whether the callback had a `step` parameter | Behaviour that depends on the spelling of a parameter name in another module; the application owns both ends of the call | 10 step 11, 11.3 | both optimizer adapters; test callbacks need the two keywords |
| D10 | Direct LSQ is one constrained linear solve on fixed data parameters: `nit = 1`, one evaluation, always successful, empty message | One solve followed by up to 100 joint refinement steps per stage (two stages with free junctions), reported as `single-step, no iteration`, `nit = 1` and converged | The refinement solved the problem VarPro LM solves, in a second implementation, and was cut off at 100 steps in five of six test fits; the name, the tooltip and the report all described a single solve. Cost of the change: on the reference fit the RMS goes from `2.94e-7` to `1.90e-5` | 5.3, 10, 21 items 11 and 17 | `optimizers/constrained_lsq.py` (drop the stages and the `solve_joint` call; solve once with the constraints of the junction setting); the optimizer tooltip in `models.py`; `spec-verification/acceptance.py` and the tests that pin Direct LSQ errors |
| D11 | CSV log files are written only when `SPLINE_FITTER_LOG_DIR` is set | Every fit wrote a file into `<checkout>/optimizer_logs` or `~/.spline_fitter/optimizer_logs` | Unbounded files nobody asked for, in a place that depended on whether a `pyproject.toml` was nearby; the same data is in the project and the loss plot | 1.2, 17, 19.12.1 step 9, 21 item 17 | `optimization/run_log.py` |
| D12 | A glyph file is rewritten when its content is not the expected content | Written only when missing | A truncated or outdated file in the temporary folder stayed broken for ever | 19.21 item 12 | `gui/theme.py` |
| D13 | Changing the Sections value does not touch the airfoil, the fit or the plots; the split is applied when a fit starts. Loading an airfoil builds the new airfoil before changing any widget | Every change of the spin box re-split the airfoil, cleared the shown fit, replotted and wrote a status. Loading set the Sections maximum first, which could re-split the previous airfoil and clear its fit before the new file had been accepted | Scrolling a spin box destroyed the fit on screen, although the split only matters to the next fit (sweeps already re-split per fit). A failed load could leave the previous airfoil without its fit | 19.11.1, 19.11.6, 19.12.1 step 4, 19.16.2 | the window's section-change handler, `set_airfoil`, `on_fit`; tests that expect `Re-split:` |
| D14 | Changes the application makes as one action are grouped explicitly into one undo step | They were one step only because they all arrived within the 500 ms merge timer | Correctness that depends on the machine being fast | 19.8, 19.10, 19.13.1 | `gui` settings history (`group()`), `apply_run_settings`, the sweep controller |
| D15 | A global `!=text` filter term matches rows in which no cell equals `text` | It matched as soon as one cell differed, that is, nearly always | The term could not filter anything | 19.17.2, 21 item 21 | the explorer's row filter; `spec-verification/gui_logic.py` and the blind model |
| D16 | Default file names all come from `file_stem(filename or name or fallback)` | `name or filename` for the fitted airfoil and the project, `filename or name` for the spline and the CAD export | Four dialogs, two rules; the same airfoil got `NACA 2412_fitted.dat` next to `naca2412.deg5.spline.dat` | 19.15.1, 19.15.2, 19.16.3 | the file-action and project controllers; `spec-verification/file_flows_check.py` expectations |
| D17 | Facts stored twice in a project file have one authoritative copy; the others are written but not read | `sections`, `num_sections` and `result.degree` were read as given, so an edited or damaged file could hold sections that are not slices of its coordinates | Redundant data with no rule for disagreement | 15.9 | `project_io` decoders |
| D18 | `knot_placement` decides whether the interior knots are unknowns of the one optimization loop of a fit (`solve_free_knots`); a fit with free knots has no stage after it, and its geometric junctions are solved in the same run | Free knots were a second optimization, `polish_knots`, run after the finished uniform-knot fit with a budget of 60 evaluations, and its result was kept only when not worse; with geometric junctions that made three runs | The setting said Free or Uniform but the process was Uniform, then a truncated attempt at Free. One loop does what the setting says and ends on its own test. Cost: seconds where the two-step fit took one to four; the knots of a symmetric airfoil are not symmetric | 8.10 steps 6 and 8, 8.11 | library `fitting.fit` and `_fit_once`, `tolerance.solve_free_knots` (new), the package exports and README (`polish_knots` itself goes with `[D20]`) |
| D19 | A fit with geometric junctions is one optimization started from the problem's initial shape values; `solve_with_continuation` is gone | A geometric fit was two optimizations under one budget: the chain with parametric junctions run to convergence, then the geometric problem started from that result | Both runs satisfied the junctions exactly at every step, so the first only chose a start for the shape values, and the start the problem already has does as well: 60 fits measured, the same result in all 30 with smoothing and fewer evaluations in 29 (8.9). With `[D18]`, every fit at a fixed count is one optimization whatever Knots and Type say. Cost: evaluation counts of geometric fits change (the reference fit 40 -> 34), and without smoothing a fit can end in a different minimum of the same size | 8.9, 8.10 step 6, 9.1, 21 items 11 and 17 | library `fitting._fit_once` (`solve_with_continuation` and `parametric_options` removed), `tolerance._refit`, the library tests and README; the values in `spec-verification/acceptance.py` |
| D20 | Every refit of growth and of the tolerance search is the same single fit as any other: with free knots they are its unknowns (`solve_free_knots`), and the procedure continues from where that fit left them. `polish_knots` and the `optimize_knots` argument are gone, and the history has the stages `insert` and `remove` only | The refits kept their knots fixed; free knots were moved by `polish_knots` afterwards (after growth; in the tolerance search before removal, on each failed removal trial and at the end), each run cut off after 60 evaluations and mostly kept only when not worse; a polish whose solve failed returned the unpolished fit without a word | The same reasons as `[D18]`: the Knots setting did not describe the process, and a result depended on a budget and on comparisons after the fact. Now a search is a sequence of fits that differ only in their knot count. Cost: large. The reference tolerance search with free knots and growth (21 item 11) took 2 minutes before; its fits with seven or more interior knots per section now take about 4000 evaluations and two minutes each. The free knots of such a fit stacked at the minimum gap of 8.11, then 0.001; that gap is a setting since `[D22]` | 9.1, 9.4, 9.5, 9.6, 9.8, 21 item 11 | library `tolerance.py` (`_refit`, `grow_to_counts`, `fit_to_tolerance`; `polish_knots` removed), the package exports, README and tests; `spec-verification/acceptance.py` |
| D21 | There is no subsampling: every fit uses every point. `max_points_per_section` is gone from the library, the model, the window (the Subsample row), the explorer (its column), batch names (`sub{m}`) and project files (the key is ignored when read). The joint refinement that was its second stage is gone too (`refinement`, `joint`), as are the helpers only it used | Sections longer than the limit were fitted on an evenly spaced subsample, the other points projected onto that curve, and all points refined jointly; free knots were silently treated as uniform on that path | Two stages, and a setting (Knots) that did not do what it said. Cost: a fit of thousands of points is slow, since variable projection costs O(n³) per step in the number of points; thin the data before fitting if that matters | 5.5, 8.1, 8.10, 9.2, 9.7, 11.3, 15, 16, 19.4, 19.6, 19.9, 19.10, 19.16.4, 19.17.1, 21 item 8 | library `fitting.py`, `tolerance.py`, `chain.py` (`section_ranges`, `project_between`, `project_to_chain`), `constraints.py` (`theta_from_parametric`, `has_shape_parameters`), `refinement.py` and `joint.py` deleted; application `models.py`, `gn_varpro.py`, `project_io.py`, `gui/layout.py`, `ui.py`, `batch.py`, `explorer.py`, `project.py`; tests |
| D22 | The smallest spacing of free knots is a setting, `min_knot_gap`, default 0.05 of a section's parameter range: in the library (`fit`, `fit_to_tolerance`, `grow_to_counts`, `solve_free_knots`), the model, the window (`Knot spacing`), the explorer, batch names and project files. Free knots are not inserted closer than it either. The gaps are built so that the floor holds in the knots themselves (8.11) | A constant `min_gap = 1e-3` inside `solve_free_knots`, not reachable from the application; insertion used a span of `1e-4`; the floor was applied before the gaps were normalized, so it did not hold | With 0.001 the free knots of a search stack at the floor, which nearly breaks the smoothness there: a NACA 0012 of 81 points at tolerance 1e-6 got a leading-edge radius of 0.0097 against 0.0159 in 207 s; with 0.05 it is 0.0158 in 19 s with `[8, 8]` control points. The value trades how closely knots can follow the data against that, so it is the user's. Cost: with uniform start knots closer than the setting (more than about 20 control points per section at 0.05) free knots can hardly move, since knots that start closer keep their spacing | 5.5, 8.11, 9.1, 9.4, 9.6, 9.8, 11.3, 15, 16, 19.4, 19.6, 19.16.4, 19.17.1 | library `fitting.py`, `tolerance.py`; application `models.py`, `gn_varpro.py`, `project_io.py`, `gui/layout.py`, `ui.py`, `batch.py`, `explorer.py`, `project.py`; tests |
| D23 | Every fit a tolerance search goes through is stored as a run of its own, like the fits of a sweep; runs of one search are told apart by their control point counts | Only the last fit of a search was stored, and a tolerance run replaced any run of the same settings | A tolerance search does what a sweep of the control point count does: a sequence of complete fits. Each is a result worth comparing | 11.3, 19.8, 19.9, 19.16.4 | application `optimizers/base.py`, `gn_varpro.py`, `gui/fitting.py`, `gui/project.py`; tests |
| D24 | The convergence tolerance of every fit (`ftol`, `xtol`, `gtol` of 8.5) is 1e-8: the default of `levenberg_marquardt`, `solve_problem`, `solve_free_knots` and `fit`, and the application's `LM_TOLERANCE` | 1e-10 | [Rust: the junction valley below is gone: the symmetric junction parameters (`ln α`, b, c) have no such valley, and that very fit (four sections of 41 points) ends at the default smoothing 5e-12 in 28 evaluations at 1e-8, 29 at 1e-10 and 31 at 1e-12, with the same RMS deviation 1.106774e-5 and `θ` to four digits (at smoothing 1e-3, under 8.4's meaning a far stronger weight than the source's, in 8, 11 and 14). The tolerance stays 1e-8 for the second reason, the work of the free-knot tolerance search, measured in residual evaluations, which unlike times do not depend on the load of the machine, with the smoothing of 8.4 and the exact knot columns of 8.11 (NACA 2412, 81 points a side rounded to six decimals, two sections, degree 5, G2, the search's default smoothing 5e-16, free knots): to 1e-5, `[7, 8]` control points and the same largest deviation 9.183e-6 in 3429 evaluations at 1e-8, 4505 at 1e-10 and 6634 at 1e-12 (1.3 and 1.9 times as many); to 3e-6, `[9, 9]` and 2.5735e-6 in 4633, 11509 and 29732 (2.5 and 6.4 times). (These were measured at smoothing 1e-7 before 8.4 weighed the bending against the mean squared distance; at that weight the search now ends at `[15, 14]` with the largest deviation 1.9e-4, short of either tolerance.) The reference fit (G3, `[25, 25]`, default smoothing) takes 32, 33 and 34 evaluations to the same RMS deviation 8.88887e-7. Should a valley reappear, the junction parameters are to be bounded or weakly pulled, not the stopping test loosened for every fit.] With the parametric pre-fit gone `[D19]`, a fit can run in a valley without a minimum: four sections of a NACA 2412 (81 points) at six control points each, G2, where a junction's `β` grows without limit for a gain of 0.1% per 10000 evaluations. Each step still gained more than 1e-10, so the fit never ended; three solvers behave alike, and neither another start of the shape parameters nor a bound on `β` changes it. At 1e-8 that fit ends (407 s), the reference free-knot tolerance search takes 7.5 minutes instead of about 20 with the same `[11, 11]` control points, and errors differ by at most 0.4%. 1e-6 is faster still but lets that reference search miss its tolerance | 8.5, 8.6, 8.10, 8.11, 11.3, 21 item 11 | library `fitting.py`, `tolerance.py`; application `gn_varpro.py`; tests |

### 24.1 Design questions left open

These were found in the same review and not changed, because the better behaviour is a decision for the owner of the program or needs measurement first. Each is specified as the source behaves.

1. **Direct LSQ stopped at an arbitrary point (resolved, `[D10]`).** Its refinement ended at 100 steps whatever the state. The refinement is removed; Direct LSQ is the single solve.
2. **`fun`, `final_error` and the `Error` shown mean three things**: the parametric RMS (Direct LSQ), the RMS at the fitted parameters (VarPro, fixed count) and the maximum orthogonal deviation (tolerance goal). The status line prints all three under the word `Error`. The report's `rms_deviation` is the one measure comparable across runs (`comparison_error`, 5.6).
3. **Levenberg-Marquardt status 3** covers both a step below the tolerance and a damping value above `1e20`, and both count as success with the message that the `xtol` condition is satisfied (8.5).
4. **Three ways to state continuity**: `continuity` (an enum named `G0..G3` that is also used for parametric continuity), `geometric_continuity`, and `junction_continuity`, which overrides both. Direct LSQ silently ignores the last two (section 10).
5. **`optimize_le_position`** frees every junction, not the leading edge; the name survives in the model and the project format.
6. **Two airfoil readers** that accept different files (section 3 and 3.9), two `FitResult` classes, two `split_at_leading_edge` and two `default_tolerance` functions remain between the application and the library.
7. **Outlier removal is silent** (3.7): points are dropped on loading and the status line reports only the count that remains.
8. **Process-global counters** (11.4) carry the evaluation count between the adapters, the live preview and the result.
9. **Diagnostics are printed**, not logged (tracebacks, `Fit report failed`, `Log saved`), although the project loader uses `logging`.
10. **Every file dialog starts in the home directory**; no last-used folder is kept, and the batch folders are forgotten at exit (19.23).
11. **Status texts are punctuated two ways** (`Save cancelled.` with a period, `Cancelled: the project stays open` without) and `format_duration` mixes `12.34 s` with `2m 3s`.
12. **The glyph files live in the shared temporary folder** (19.21 item 12); on a multi-user machine another account can own that folder.
13. **`main()` ends with `os._exit`** to avoid a crash at interpreter shutdown (1.1 step 5); the cause in the Qt teardown order is not removed.
14. **Fits in sequence (resolved `[D20]`, `[D21]`).** Growth and the tolerance search are sequences of fits, because the number of control points is a whole number that the optimizer cannot vary. Every fit in such a sequence is the one process of 8.6 or 8.11; nothing runs between or after them, and no fit runs in stages.
15. **Minimum gap of free knots (resolved `[D22]`: a setting, default 0.05).** With `min_gap = 1e-3` the free knots of a tolerance search stack at the floor: a NACA 0012 of 81 points at tolerance 1e-6 ends with a leading-edge radius of 0.0097 against 0.0159 and takes 207 s. Measured with larger floors: `min_gap = 0.02` gives `[8, 8]` control points, radius 0.01535, 35 s; `min_gap = 0.05` gives `[8, 8]`, radius 0.01583, 36 s.

---

## Appendix A. Application stylesheet

The stylesheet is this template with `{TOKEN}` replaced by the current `Palette` value (19.19.1), `{H}` by `24` (`CONTROL_HEIGHT - 2`), `{FIXED}` by `min-height: 24px; max-height: 24px;`, `{MONO}` by `Cascadia Mono, Consolas, Menlo, monospace`, and `{glyph:NAME:TOKEN:PAD}` by the path (forward slashes) of the glyph SVG file of 19.21 item 12 (`TOKEN` defaults to `TEXT_2`, `PAD` to 0). `{SLIDER_GRADIENT}` is `stop:0 #6288BA, stop:0.5 #868686, stop:1 #968645` (`grey(0.62, -4)`, `grey(0.62, 0)`, `grey(0.62, 4)`, independent of the theme; the temperatures `-4` and `4` are deliberately four times beyond the user's range `[-1, 1]` of 19.19.1 so the groove reads as cool to warm, and the formula of 19.19.1 is applied to them unchanged).

```css
QWidget { color: {TEXT}; }
QMainWindow, QDialog { background: {WINDOW}; }
QToolTip { background: {FIELD}; color: {TEXT}; border: 1px solid {RULE_STRONG}; padding: 4px 6px; }
QMenuBar { background: {WINDOW}; border-bottom: 1px solid {RULE}; }
QMenuBar::item { padding: 4px 10px; background: transparent; }
QMenuBar::item:selected { background: {FIELD_HOVER}; }
QMenu { background: {FIELD}; border: 1px solid {RULE_STRONG}; padding: 4px 0; }
QMenu::item { padding: 5px 24px 5px 20px; }
QMenu::item:selected { background: {SELECT}; }
QMenu::item:disabled { color: {TEXT_3}; }
QMenu::separator { height: 1px; background: {RULE}; margin: 4px 0; }
QStatusBar { background: {WINDOW}; color: {TEXT_2}; border-top: 1px solid {RULE}; }
QStatusBar::item { border: none; }
QSplitter::handle { background: {RULE}; }
QSplitter::handle:horizontal { width: 1px; }
QSplitter::handle:vertical { height: 1px; }
QScrollBar:vertical { background: transparent; width: 10px; margin: 0; }
QScrollBar:horizontal { background: transparent; height: 10px; margin: 0; }
QScrollBar::handle { background: {RULE_STRONG}; border-radius: 3px; min-height: 24px; min-width: 24px; margin: 2px; }
QScrollBar::handle:hover { background: {TEXT_3}; }
QScrollBar::add-line, QScrollBar::sub-line { width: 0; height: 0; }
QScrollBar::add-page, QScrollBar::sub-page { background: transparent; }
QPushButton, QToolButton { background: {FIELD}; border: 1px solid {RULE}; border-radius: 3px; padding: 0 10px; {FIXED} }
QPushButton:hover, QToolButton:hover { background: {FIELD_HOVER}; border-color: {RULE_STRONG}; }
QPushButton:pressed, QToolButton:pressed { background: {RULE}; }
QPushButton:checked, QToolButton:checked { background: {SELECT}; border-color: {SELECT_LINE}; }
QPushButton:disabled, QToolButton:disabled { color: {TEXT_3}; background: {PANEL}; border-color: {RULE}; }
QPushButton:focus, QToolButton:focus { outline: none; }
QPushButton:default { border-color: {SELECT_LINE}; }
QToolButton#ArrowButton { padding: 0 5px; border-top-left-radius: 0; border-bottom-left-radius: 0; margin-left: -1px; }
QToolButton#SplitToggle { border-top-right-radius: 0; border-bottom-right-radius: 0; }
QLineEdit QToolButton { background: transparent; border: none; padding: 0; min-height: 0; max-height: 16777215px; }
QPushButton#PrimaryButton { background: {INK}; color: {ON_INK}; border-color: {INK}; font-weight: 600; }
QPushButton#PrimaryButton:hover { background: {INK_HOVER}; border-color: {INK_HOVER}; }
QPushButton#PrimaryButton:pressed { background: {INK_PRESSED}; border-color: {INK_PRESSED}; }
QPushButton#PrimaryButton:disabled { background: {RULE}; border-color: {RULE}; color: {TEXT_3}; }
QPushButton#IconButton { background: transparent; border-color: transparent; padding: 0; min-width: {H}px; max-width: {H}px; }
QPushButton#IconButton:hover { background: {FIELD_HOVER}; }
QLineEdit, QSpinBox, QDoubleSpinBox, QComboBox { background: {FIELD}; border: 1px solid {RULE}; border-radius: 3px; padding: 0 6px; {FIXED} selection-background-color: {SELECT}; }
QLineEdit:hover, QSpinBox:hover, QDoubleSpinBox:hover, QComboBox:hover { border-color: {RULE_STRONG}; }
QLineEdit:focus, QSpinBox:focus, QDoubleSpinBox:focus, QComboBox:focus { border-color: {SELECT_LINE}; }
QLineEdit:disabled, QSpinBox:disabled, QDoubleSpinBox:disabled, QComboBox:disabled { color: {TEXT_3}; background: {PANEL}; }
QSpinBox, QDoubleSpinBox { font-family: {MONO}; }
QSpinBox::up-button, QDoubleSpinBox::up-button, QSpinBox::down-button, QDoubleSpinBox::down-button { width: 16px; border: none; background: transparent; }
QSpinBox::up-button:hover, QDoubleSpinBox::up-button:hover, QSpinBox::down-button:hover, QDoubleSpinBox::down-button:hover { background: {FIELD_HOVER}; }
QSpinBox::up-arrow, QDoubleSpinBox::up-arrow { image: url({glyph:chevron_up}); width: 9px; height: 9px; }
QSpinBox::down-arrow, QDoubleSpinBox::down-arrow { image: url({glyph:chevron_down}); width: 9px; height: 9px; }
QSpinBox::up-arrow:disabled, QDoubleSpinBox::up-arrow:disabled, QSpinBox::down-arrow:disabled, QDoubleSpinBox::down-arrow:disabled { image: none; }
QComboBox::drop-down { border: none; width: 20px; }
QComboBox::down-arrow { image: url({glyph:chevron_down}); width: 10px; height: 10px; }
QComboBox QAbstractItemView { background: {FIELD}; border: 1px solid {RULE_STRONG}; selection-background-color: {SELECT}; outline: none; }
QCheckBox { spacing: 6px; }
QCheckBox:disabled { color: {TEXT_3}; }
QCheckBox::indicator { width: 14px; height: 14px; border: 1px solid {RULE_STRONG}; border-radius: 2px; background: {FIELD}; }
QCheckBox::indicator:hover { border-color: {SELECT_LINE}; }
QCheckBox::indicator:checked { background: {SELECT}; border-color: {SELECT_LINE}; image: url({glyph:check:TEXT}); }
QCheckBox::indicator:indeterminate { background: {SELECT}; border-color: {SELECT_LINE}; image: url({glyph:dash:TEXT}); }
QCheckBox::indicator:disabled { background: {PANEL}; border-color: {RULE}; }
QListView::indicator { width: 14px; height: 14px; border: 1px solid {RULE_STRONG}; border-radius: 2px; background: {FIELD}; }
QListView::indicator:checked { background: {SELECT}; border-color: {SELECT_LINE}; image: url({glyph:check:TEXT}); }
QListView::indicator:disabled { background: {PANEL}; border-color: {RULE}; }
QListView::item { padding: 2px 0; }
QListView::item:disabled { color: {TEXT_3}; }
QListView::item:hover { background: {FIELD_HOVER}; }
QSlider { {FIXED} }
QSlider::groove:horizontal { height: 4px; background: {RULE}; border-radius: 2px; }
QSlider::handle:horizontal { width: 12px; margin: -5px 0; border-radius: 7px; background: {TEXT_2}; border: 1px solid {CANVAS}; }
QSlider::handle:horizontal:hover { background: {TEXT}; }
QSlider#TemperatureSlider::groove:horizontal { background: qlineargradient(x1:0, y1:0, x2:1, y2:0, {SLIDER_GRADIENT}); }
QTreeView, QListView, QTableView, QTextBrowser { background: {PANEL}; border: 1px solid {RULE}; border-radius: 3px; outline: none; }
QTreeView::item { padding: 2px 0; }
QTableView::item { padding: 0 6px; }
QTreeView::item:hover { background: {FIELD}; }
QTreeView::item:selected, QTableView::item:selected { background: {SELECT}; color: {TEXT}; }
QTreeView::branch { background: transparent; }
QTreeView::branch:has-children:closed { image: url({glyph:chevron_right:TEXT_2:6}); }
QTreeView::branch:has-children:open { image: url({glyph:chevron_down:TEXT_2:6}); }
QHeaderView { background: {PANEL}; border: none; border-bottom: 1px solid {RULE}; }
QHeaderView::section { background: {PANEL}; color: {TEXT_3}; border: none; padding: 4px 6px; }
QHeaderView:vertical { border-bottom: none; border-right: 1px solid {RULE}; }
QHeaderView#FilterHeader::section { padding: 4px 36px 4px 6px; }
PlotWidget, QGraphicsView { border: 1px solid {RULE}; border-radius: 3px; }
#Sidebar, #Explorer { background: {PANEL}; }
#ExplorerRail { background: {PANEL}; border-left: 1px solid {RULE}; }
#SidebarSection { border-bottom: 1px solid {RULE}; }
#SectionCaption, #SectionHeader { color: {TEXT_3}; font-size: 10px; font-weight: 600; letter-spacing: 1px; }
QPushButton#SectionHeader { text-align: left; border: none; padding: 0; background: transparent; min-height: 0; max-height: 16777215px; }
QPushButton#SectionHeader:hover { color: {TEXT}; background: transparent; }
#SectionBadge { color: {TEXT_2}; font-size: 10px; }
#FileName { font-weight: 600; }
#Muted { color: {TEXT_3}; font-size: 11px; }
#Readout { font-family: {MONO}; font-size: 15px; color: {TEXT}; }
#ReadoutValue { font-family: {MONO}; color: {TEXT}; }
#RunBar { background: {WINDOW}; border-top: 1px solid {RULE}; }
#DropDownPanel { background: {FIELD}; border: 1px solid {RULE_STRONG}; border-radius: 3px; }
#FormLabel { color: {TEXT_2}; }
QPushButton#Segment { border-radius: 0; margin-left: -1px; padding: 0 6px; }
QPushButton#Segment[position="first"] { border-top-left-radius: 3px; border-bottom-left-radius: 3px; margin-left: 0; }
QPushButton#Segment[position="last"] { border-top-right-radius: 3px; border-bottom-right-radius: 3px; }
QPushButton#Segment:checked { color: {TEXT}; }
QPushButton#SweepToggle { padding: 0; }
```

(`36px` = `2·GLYPH + TIGHT + 2·GAP`.)

Object names used: `Sidebar`, `Explorer`, `ExplorerRail`, `SidebarSection`, `SectionCaption`, `SectionHeader`, `SectionBadge`, `FileName`, `Muted`, `Readout`, `ReadoutValue`, `RunBar`, `DropDownPanel`, `FormLabel`, `Segment`, `SweepToggle`, `PrimaryButton`, `IconButton`, `ArrowButton`, `SplitToggle`, `FilterHeader`, `TemperatureSlider`.
