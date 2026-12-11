//! Frame times of the UI thread on a large project, the real window driven
//! headlessly: what a frame costs idle, while the log is scrolled or the
//! profile zoomed, and while fits add runs (a single fit's end, a sweep, a
//! tolerance search, Fit the selected airfoils), with the named spans of
//! `crate::perf`.
//! Ignored by default; they read the project that SPLINE_AIRFOIL_DESIGNER_LIBRARY
//! names (the 12,407-run library) from a temporary copy:
//!
//! SPLINE_AIRFOIL_DESIGNER_LIBRARY=<project> cargo test -p spline-airfoil-designer-gui --release
//! --bin SplineAirfoilDesigner perf_ -- --ignored --nocapture --test-threads 1
//!
//! `--bin SplineAirfoilDesigner` builds the tests of the window only. Each frame
//! records the harness step (egui's pass with `App::logic` and `App::ui`),
//! `App::ui` alone (the "frame" span) and the tessellation of the frame's
//! shapes, which eframe does on the UI thread after `App::ui`; the GPU's
//! drawing is not measured. Input comes at about 60 frames a second, as a
//! wheel keeps a real window busy. SPLINE_AIRFOIL_DESIGNER_PERF_OUT names a file the
//! summaries are appended to.

use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use spline_airfoil_designer::models::OptimizerType;

use crate::app::App;
use crate::job::LiveMode;

fn harness() -> Harness<'static, App> {
    Harness::builder().with_size([1920.0, 1030.0]).wgpu_setup(crate::ui_tests::wgpu_setup()).build_eframe(|cc| {
        let app = App::new(cc);
        spline_airfoil_designer::formatting::set_decimal_point('.');
        app
    })
}

/// One frame's times, in milliseconds.
#[derive(Clone)]
struct FrameRec {
    step: f64,
    ui: f64,
    tess: f64,
    spans: Vec<(&'static str, f64)>,
}

impl FrameRec {
    fn total(&self) -> f64 {
        self.step + self.tess
    }
}

fn frame(h: &mut Harness<'static, App>) -> FrameRec {
    let start = Instant::now();
    h.step();
    let step = start.elapsed().as_secs_f64() * 1000.0;
    let spans = crate::perf::take();
    let shapes = h.output().shapes.clone();
    let ppp = h.ctx.pixels_per_point();
    let start = Instant::now();
    let primitives = h.ctx.tessellate(shapes, ppp);
    let tess = start.elapsed().as_secs_f64() * 1000.0;
    std::hint::black_box(primitives);
    let ui = spans.iter().find(|(n, _)| *n == "frame").map_or(0.0, |s| s.1);
    FrameRec { step, ui, tess, spans }
}

fn percentile(values: &mut [f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    values[((values.len() - 1) as f64 * p).round() as usize]
}

fn stats(mut v: Vec<f64>) -> String {
    let mean = v.iter().sum::<f64>() / v.len().max(1) as f64;
    format!("mean {:7.2}  p50 {:7.2}  p95 {:7.2}  max {:8.2}", mean, percentile(&mut v, 0.5), percentile(&mut v, 0.95), percentile(&mut v, 1.0))
}

/// The frames' times, their spans' means and the slowest frames.
fn summary(name: &str, frames: &[FrameRec]) -> String {
    let mut out = String::new();
    let total: Vec<f64> = frames.iter().map(FrameRec::total).collect();
    let slow = total.iter().filter(|&&t| t > 33.0).count();
    out += &format!("\n=== {name}: {} frames, {} over 33 ms\n", frames.len(), slow);
    out += &format!("  App::ui      {}\n", stats(frames.iter().map(|f| f.ui).collect()));
    out += &format!("  step+tess    {}\n", stats(total.clone()));
    let mut names: Vec<&'static str> = Vec::new();
    for f in frames {
        for (n, _) in &f.spans {
            if !names.contains(n) {
                names.push(n);
            }
        }
    }
    let mut means: Vec<(&str, f64, f64, usize)> = names
        .iter()
        .map(|n| {
            let v: Vec<f64> = frames.iter().filter_map(|f| f.spans.iter().find(|(m, _)| m == n).map(|s| s.1)).collect();
            (*n, v.iter().sum::<f64>() / frames.len().max(1) as f64, v.iter().copied().fold(0.0, f64::max), v.len())
        })
        .collect();
    means.sort_by(|a, b| b.1.total_cmp(&a.1));
    out += "  spans (mean per frame, max, frames with it):\n";
    for (n, mean, max, k) in means {
        out += &format!("    {n:24} {mean:8.3} {max:9.2} {k:5}\n");
    }
    let mut order: Vec<usize> = (0..frames.len()).collect();
    order.sort_by(|&a, &b| total[b].total_cmp(&total[a]));
    out += "  slowest frames:\n";
    for &i in order.iter().take(3) {
        let f = &frames[i];
        let mut spans = f.spans.clone();
        spans.sort_by(|a, b| b.1.total_cmp(&a.1));
        let parts: Vec<String> = spans.iter().take(8).map(|(n, ms)| format!("{n} {ms:.1}")).collect();
        out += &format!("    #{i}: step {:.1} tess {:.1} | {}\n", f.step, f.tess, parts.join(", "));
    }
    println!("{out}");
    out
}

fn wheel(h: &mut Harness<'static, App>, at: egui::Pos2, notches: f32) {
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, notches),
        modifiers: Default::default(),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
}

/// Frames paced at about 60 a second, `act` before each, for `frames`
/// frames or until `until` holds.
fn paced(
    h: &mut Harness<'static, App>,
    frames: usize,
    mut act: impl FnMut(&mut Harness<'static, App>, usize),
    until: impl Fn(&Harness<'static, App>) -> bool,
) -> Vec<FrameRec> {
    let mut out = Vec::new();
    for i in 0..frames {
        let start = Instant::now();
        act(h, i);
        out.push(frame(h));
        if until(h) {
            break;
        }
        let spent = start.elapsed();
        if spent < Duration::from_millis(16) {
            std::thread::sleep(Duration::from_millis(16) - spent);
        }
    }
    out
}

/// Scrolls the log's rows a notch a frame: 30 down, 30 up.
fn scroll_log(h: &mut Harness<'static, App>, i: usize) {
    let at = h.state().explorer.table_rect.center();
    wheel(h, at, if (i / 30) % 2 == 0 { -1.0 } else { 1.0 });
}

/// Zooms the profile a notch every third frame: 8 in, 8 out.
fn zoom_profile(h: &mut Harness<'static, App>, i: usize) {
    if i % 3 != 0 {
        return;
    }
    let at = h.state().regions.profile.center();
    wheel(h, at, if (i / 24) % 2 == 0 { 1.0 } else { -1.0 });
}

fn no_input(_: &mut Harness<'static, App>, _: usize) {}

/// Frames until nothing is left to settle, the spans dropped.
fn settle(h: &mut Harness<'static, App>, frames: usize) {
    h.run_steps(frames);
    crate::perf::take();
}

/// The library opened from a temporary copy: what opening it costs, and
/// the measuring of what its runs lack, waited for.
fn open_library(h: &mut Harness<'static, App>, dir: &tempfile::TempDir) -> String {
    use crate::dialogs::Dialog;
    let source = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_LIBRARY").expect("SPLINE_AIRFOIL_DESIGNER_LIBRARY names the library project");
    let path = dir.path().join(std::path::Path::new(&source).file_name().unwrap());
    std::fs::copy(&source, &path).unwrap();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    settle(h, 2);
    let start = Instant::now();
    assert!(h.state_mut().open_project(&path));
    let mut reading = Vec::new();
    while matches!(h.state().dialog, Some(Dialog::Opening(_))) {
        reading.push(frame(h));
        assert!(reading.len() < 100_000, "the reading ends");
    }
    let read = start.elapsed();
    let mut measuring = Vec::new();
    while h.state().measuring.is_some() && measuring.len() < 20_000 {
        measuring.push(frame(h));
        std::thread::sleep(Duration::from_millis(5));
    }
    let measured = start.elapsed();
    settle(h, 4);
    if let Some((row, _)) = h.state_mut().first_row() {
        h.state_mut().select_run(row);
    }
    settle(h, 6);
    let f = h.state().projects.file.as_ref().unwrap();
    let mut out = format!(
        "project: {} airfoils, {} runs, {} searches; read in {:.2} s ({} frames), measured by {:.2} s\n",
        f.airfoils.len(),
        f.runs.len(),
        f.searches.len(),
        read.as_secs_f64(),
        reading.len(),
        measured.as_secs_f64()
    );
    out += &summary("opening: the frames while it is read", &reading);
    if !measuring.is_empty() {
        out += &summary("opening: the frames while its runs are measured", &measuring);
    }
    out
}

fn report(text: &str) {
    if let Some(path) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_PERF_OUT") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }
}

/// Idle, scrolling the log and zooming the profile with no fit running;
/// a run added as a single fit's end adds it, five times; the log's own
/// actions (a filter character typed and cleared, a sort, a run selected).
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn perf_no_fit() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness();
    let mut out = open_library(&mut h, &dir);
    out += &summary("idle", &paced(&mut h, 60, no_input, |_| false));
    out += &summary("scroll the log", &paced(&mut h, 120, scroll_log, |_| false));
    settle(&mut h, 30);
    out += &summary("zoom the profile", &paced(&mut h, 96, zoom_profile, |_| false));
    settle(&mut h, 30);
    // A new row each: settings no run has.
    let mut text = String::from("\n=== a new run (a single fit's end): add_run, then the next frame\n");
    let mut totals = Vec::new();
    for k in 0..5 {
        let (airfoil, mut config, opt, cut, fit, history) = {
            let app = h.state();
            let run = app.projects.shown().or_else(|| app.projects.runs().last().map(|r| &**r)).unwrap();
            (run.airfoil, run.spline_config.clone(), run.optimization_config.clone(), run.cut.clone(), run.result.clone(), run.loss_history.clone())
        };
        config.num_control_points += 1000 + k;
        let start = Instant::now();
        h.state_mut().add_run(airfoil, &config, &opt, cut, fit, history, true).unwrap();
        let added = start.elapsed().as_secs_f64() * 1000.0;
        let spans = crate::perf::take();
        let next = frame(&mut h);
        let mut parts = next.spans.clone();
        parts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let parts: Vec<String> = parts.iter().take(7).map(|(n, ms)| format!("{n} {ms:.1}")).collect();
        let spans: Vec<String> = spans.iter().map(|(n, ms)| format!("{n} {ms:.1}")).collect();
        text += &format!("  add_run {added:.1} ms [{}]; next frame {:.1} | {}\n", spans.join(", "), next.total(), parts.join(", "));
        totals.push(added + next.total());
        settle(&mut h, 3);
    }
    text += &format!("  per new run: {}\n", stats(totals));
    println!("{text}");
    out += &text;
    let mut text = String::from("\n=== the log's actions: the action, then the next frame\n");
    let mut act = |h: &mut Harness<'static, App>, name: &str, f: &dyn Fn(&mut App)| {
        let start = Instant::now();
        f(h.state_mut());
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        crate::perf::take();
        let next = frame(h);
        let mut parts = next.spans.clone();
        parts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let parts: Vec<String> = parts.iter().take(6).map(|(n, ms)| format!("{n} {ms:.1}")).collect();
        text += &format!("  {name}: {:.1} ms (action {ms:.1}, next frame {:.1}) | {}\n", ms + next.total(), next.total(), parts.join(", "));
        settle(h, 3);
    };
    // As the filter field does for a changed text.
    let typed = |app: &mut App, text: &str| {
        app.explorer.filters.text = text.to_string();
        app.explorer.forget_points();
        app.refresh_comparison();
    };
    act(&mut h, "type a filter character", &|app| typed(app, "5"));
    act(&mut h, "type another", &|app| typed(app, "52"));
    act(&mut h, "clear the filter", &|app| typed(app, ""));
    act(&mut h, "sort by RMS deviation", &|app| app.explorer.sort = (crate::runs::RMS_DEVIATION_COLUMN, true));
    act(&mut h, "sort by run", &|app| app.explorer.sort = (0, true));
    let rows: Vec<u32> = h.state().projects.runs().iter().rev().take(3).map(|r| r.number).collect();
    for n in rows {
        act(&mut h, "select a run", &|app| app.select_run(crate::explorer::Row::Run(n)));
    }
    act(&mut h, "show the chart", &|app| app.set_log_view(2));
    act(&mut h, "show the rows", &|app| app.set_log_view(0));
    println!("{text}");
    out += &text;
    report(&out);
}

/// Sets the sidebar to a sweep of the control points 10 to 40 (VarPro,
/// fixed count) at `mode`.
fn sweep_settings(app: &mut App, mode: LiveMode) {
    app.live_mode = mode;
    app.settings.optimizer = OptimizerType::VarPro;
    app.settings.tolerance_goal = false;
    app.settings.control_points.value.set(10);
    app.settings.control_points.toggle(true);
    app.settings.control_points.end.set(40);
}

/// Runs the fit (or the job of several fits) started, `act` before each
/// frame, to its end or a minute; cancelled there.
fn run_to_end(h: &mut Harness<'static, App>, act: fn(&mut Harness<'static, App>, usize)) -> (Vec<FrameRec>, f64) {
    let started = Instant::now();
    let frames = paced(h, 100_000, act, |h| !h.state().fitting() || started.elapsed() > Duration::from_secs(60));
    let seconds = started.elapsed().as_secs_f64();
    if h.state().fitting() {
        h.state_mut().cancel_now();
        for _ in 0..1000 {
            h.step();
            if !h.state().fitting() {
                break;
            }
        }
    }
    (frames, seconds)
}

/// A sweep of the control points 10 to 40 on the airfoil on screen at
/// each live preview setting, the log scrolled all the while (and at
/// Moderate, the profile zoomed instead).
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn perf_sweep() {
    let mut out = String::new();
    let cases: [(LiveMode, &str, fn(&mut Harness<'static, App>, usize)); 4] = [
        (LiveMode::Minimal, "scroll the log", scroll_log),
        (LiveMode::Moderate, "scroll the log", scroll_log),
        (LiveMode::Detailed, "scroll the log", scroll_log),
        (LiveMode::Moderate, "zoom the profile", zoom_profile),
    ];
    for (mode, action, act) in cases {
        let dir = tempfile::tempdir().unwrap();
        let mut h = harness();
        out += &open_library(&mut h, &dir);
        sweep_settings(h.state_mut(), mode);
        settle(&mut h, 3);
        h.state_mut().on_fit();
        let (frames, seconds) = run_to_end(&mut h, act);
        out += &summary(&format!("sweep 10..40, live preview {mode:?}, {action} ({seconds:.1} s)"), &frames);
    }
    report(&out);
}

/// A tolerance search (2e-5 from 8 control points) at Minimal and
/// Detailed, the log scrolled all the while; its end adds every fit.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn perf_tolerance_search() {
    let mut out = String::new();
    for mode in [LiveMode::Minimal, LiveMode::Detailed] {
        let dir = tempfile::tempdir().unwrap();
        let mut h = harness();
        out += &open_library(&mut h, &dir);
        {
            let app = h.state_mut();
            app.live_mode = mode;
            app.settings.optimizer = OptimizerType::VarPro;
            app.settings.tolerance_goal = true;
            app.settings.auto_tolerance = false;
            app.settings.tolerance = 2e-5;
            app.settings.control_points.toggle(false);
            app.settings.control_points.value.set(8);
        }
        settle(&mut h, 3);
        h.state_mut().on_fit();
        let (frames, seconds) = run_to_end(&mut h, scroll_log);
        out += &summary(&format!("tolerance search, live preview {mode:?}, scroll the log ({seconds:.1} s)"), &frames);
    }
    report(&out);
}

/// Fit the selected airfoils over twelve of the library at Minimal, the
/// log's rows scrolled all the while; then in its Chart view.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn perf_fit_selected_airfoils() {
    let mut out = String::new();
    for (view, name) in [(0, "rows, scroll the log"), (2, "chart")] {
        let dir = tempfile::tempdir().unwrap();
        let mut h = harness();
        out += &open_library(&mut h, &dir);
        {
            let app = h.state_mut();
            app.live_mode = LiveMode::Minimal;
            app.settings.optimizer = OptimizerType::VarPro;
            app.settings.tolerance_goal = false;
            app.settings.control_points.value.set(14);
            let twelve: Vec<_> = app.projects.airfoils().iter().step_by(97).take(12).map(|a| crate::explorer::Row::Airfoil(a.key)).collect();
            app.projects.selected = twelve.into_iter().collect();
            app.set_log_view(view);
        }
        settle(&mut h, 3);
        h.state_mut().fit_airfoils(true);
        let act: fn(&mut Harness<'static, App>, usize) = if view == 0 { scroll_log } else { no_input };
        let (frames, seconds) = run_to_end(&mut h, act);
        out += &summary(&format!("Fit the 12 selected airfoils, live preview Minimal, {name} ({seconds:.1} s)"), &frames);
    }
    report(&out);
}

/// A folder of airfoil files opened (File > Open folder of airfoils), as
/// SPLINE_AIRFOIL_DESIGNER_AIRFOILS names it (the library's 12,407 files):
/// how long the window is held by the call that opens it, the frames until
/// the load window shows, the load window's own frames, how long Load
/// holds it, and the frame after; into an empty window, then once more
/// into the window that holds them all, then read on the window's thread
/// a slice of time a frame, as the browser reads them.
#[test]
#[ignore = "reads the folder of airfoil files that SPLINE_AIRFOIL_DESIGNER_AIRFOILS names"]
fn perf_open_a_folder_of_airfoils() {
    use crate::dialogs::Dialog;
    let folder = std::path::PathBuf::from(std::env::var_os("SPLINE_AIRFOIL_DESIGNER_AIRFOILS").expect("SPLINE_AIRFOIL_DESIGNER_AIRFOILS names a folder of airfoil files"));
    let mut h = harness();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    settle(&mut h, 3);
    let mut out = String::new();
    for pass in ["into an empty window", "again, every airfoil held already", "on the window's thread, as the browser reads them"] {
        if pass.starts_with("on the window's thread") {
            h.state_mut().work_threads = 0;
        }
        let start = Instant::now();
        h.state_mut().open_airfoil_paths(std::slice::from_ref(&folder));
        let held = start.elapsed();
        let mut reading = Vec::new();
        while !matches!(h.state().dialog, Some(Dialog::LoadMany(_))) {
            reading.push(frame(&mut h));
            assert!(reading.len() < 100_000, "the reading ends");
        }
        let read = start.elapsed();
        let window = paced(&mut h, 20, no_input, |_| false);
        let Some(Dialog::LoadMany(mut many)) = h.state_mut().dialog.take() else { unreachable!() };
        let files = std::mem::take(&mut many.files);
        let start = Instant::now();
        h.state_mut().load_many(files, many.frame);
        let load = start.elapsed();
        let after = paced(&mut h, 6, no_input, |_| false);
        out += &format!(
            "\n### {pass}: the call held the window {:.3} s; the load window after {:.3} s ({} frames between, slowest {:.1} ms); Load held it {:.3} s, the frame after {:.1} ms; {}\n",
            held.as_secs_f64(),
            read.as_secs_f64(),
            reading.len(),
            reading.iter().map(FrameRec::total).fold(0.0, f64::max),
            load.as_secs_f64(),
            after.first().map_or(0.0, FrameRec::total),
            h.state().status
        );
        if !reading.is_empty() {
            out += &summary(&format!("{pass}: the frames while the files are read"), &reading);
        }
        out += &summary(&format!("{pass}: the load window's frames"), &window);
    }
    println!("{out}");
    report(&out);
}

/// File > Save splines of the selected runs with every run of the library
/// selected, into an empty folder: how long the call holds the window, the
/// frames until the files are written, and how long that takes.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn perf_save_the_splines_of_every_run() {
    use crate::dialogs::Dialog;
    let dir = tempfile::tempdir().unwrap();
    let mut h = harness();
    let mut out = open_library(&mut h, &dir);
    let rows: std::collections::BTreeSet<crate::explorer::Row> = h.state().projects.runs().iter().map(|r| crate::explorer::Row::Run(r.number)).collect();
    h.state_mut().projects.selected = rows;
    settle(&mut h, 3);
    let folder = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let plan = h.state_mut().spline_plan();
    let planned = start.elapsed();
    let files = plan.files.len();
    h.state_mut().save_splines_to(plan, folder.path().to_path_buf());
    let held = start.elapsed();
    let mut writing = Vec::new();
    while matches!(h.state().dialog, Some(Dialog::SavingSplines(_))) {
        writing.push(frame(&mut h));
        assert!(writing.len() < 100_000, "the writing ends");
    }
    let written = start.elapsed();
    out += &format!(
        "\n### {files} spline files: planned in {:.3} s, the call held the window {:.3} s, written after {:.3} s ({} frames between, slowest {:.1} ms); {}\n",
        planned.as_secs_f64(),
        held.as_secs_f64(),
        written.as_secs_f64(),
        writing.len(),
        writing.iter().map(FrameRec::total).fold(0.0, f64::max),
        h.state().status
    );
    if !writing.is_empty() {
        out += &summary("the frames while the splines are written", &writing);
    }
    println!("{out}");
    report(&out);
}
