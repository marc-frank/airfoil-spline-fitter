# Spline Fitter

A Rust workspace: `crates/bspline-varpro` (fitting library), `crates/spline-fitter`
(application core), `crates/spline-fitter-gui` (egui desktop application),
`crates/bspline-varpro-py` (the Python module `bspline_varpro`, PyO3; keep it in
step when the library's or the app's fitting API changes).
The GUI also builds for the browser (`wasm32-unknown-unknown`, Trunk, GitHub
Pages): keep desktop-only code (files by path, threads, clipboard, sound)
behind `cfg(target_arch = "wasm32")`, with the browser side in `parent.rs`
and `web.rs` (with `web/fs.js`), use `web_time::Instant`, and check
`cargo check -p spline-fitter-gui --target wasm32-unknown-unknown`. In the
browser fits run in `crates/spline-fitter-worker` (a web worker); its
messages are `spline_fitter::project::wire`.
Release packaging: `packaging/` and `.github/workflows/`.
[docs/spec.md](docs/spec.md) specifies the behaviour;
[docs/differences-from-python.md](docs/differences-from-python.md) lists where
the Rust version deliberately differs from it (add each new difference there).

## GUI design language

The GUI follows the **Logbook** design language: read
[docs/design-language.md](docs/design-language.md) before adding or changing
anything in `crates/spline-fitter-gui/src/`.

- All colours, sizes, radii and the line grammar live in
  `crates/spline-fitter-gui/src/theme.rs` (`Palette`, `size`, `typeface`,
  `Line`, `Glyph`). Other modules take colours from the `Palette` they are
  given and never write `Color32::from_rgb` or hex colours.
- Sheet for reading surfaces, frame for chrome, ink for text, the fitted
  curve and the one primary button. Sky and earth mean the two sides (plots
  and the settings column's junction chain, a diagram of the sections,
  only); alert red only for what needs the user. Everything else is grey.
- Every input and button is 26 tall (`size::CONTROL_HEIGHT`), every bar row
  30. In the settings column all controls have the same width, a sweep
  toggle takes the trailing slot, and Fit spline is the last control with
  Live preview above it. The convergence chart stays viewable after a fit
  (the report column's Solver group).
- One typeface, B612 (`fonts.rs`), with tabular digits: no monospace face.
- The user chooses light/dark/system and a cool-to-warm temperature (View >
  Theme...), applied live. Greys are OKLCH lightness values in
  `GREY_LIGHTNESS`, never hex; read the palette at draw time.
- Labels: sentence case (captions too), spelled out (no "pts"), no trailing
  colons; no emoji.
- `crates/spline-fitter-gui/tests/design_language.rs` checks this.

## Running

```bash
cargo test --workspace
cargo run --release
```

GUI tests drive the real window headlessly (`src/ui_tests.rs`, egui_kittest);
set `SPLINE_FITTER_SHOTS` to a folder to save screenshots of each step.
