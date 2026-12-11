//! Fits, parameter sweeps and the fits of several airfoils (Fit all, Fit
//! the selected airfoils), driven by the window: each fit runs on a
//! worker; the window starts the next one when it ends.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;
use web_time::Instant;

use spline_airfoil_designer::bspline_varpro::KnotPlacement;
use spline_airfoil_designer::formatting::{format_count, format_count_with, format_duration, number};
use spline_airfoil_designer::geometry::{AirfoilData, Outline, Seam};
use spline_airfoil_designer::models::{FitResult, IterationRecord, OptimizationConfig, SplineConfig, ToleranceMetric};
use spline_airfoil_designer::optimize::fitted_junctions;
use spline_airfoil_designer::project::{AirfoilKey, Run, Search, SearchOutcomeStored};
use spline_airfoil_designer::BSpline;

use crate::app::App;
use crate::explorer::Row;
use crate::job::{FitJob, Live, Outcome};
use crate::messages::{lower_first, Kind};
use crate::settings::{combination_configs, sweep_axes, sweep_x_axis, Axis, AxisValue, Combination};
use crate::theme::Glyph;

/// A sweep in progress.
pub struct Sweep {
    combos: Vec<Vec<(Axis, AxisValue)>>,
    index: usize,
    x_axis: Axis,
    base: SplineConfig,
    opt: OptimizationConfig,
    results: Vec<(Vec<(Axis, AxisValue)>, FitResult)>,
    /// The combinations fitted so far, those that failed too.
    made: Vec<Combination>,
    left_out: Vec<Combination>,
    failed: usize,
    cancelled: bool,
    started: Instant,
    /// The number of the first message said after it started: its
    /// failures are the errors from it on.
    first_message: u64,
}

/// Fit all airfoils, or the selected ones, in progress (spec 19.18): each
/// airfoil in the log's order fitted with the sidebar's settings as Fit
/// spline fits the airfoil on screen, the whole sweep where one is on.
pub struct Airfoils {
    keys: Vec<AirfoilKey>,
    /// The airfoil being fitted, by its place in `keys`, and its step.
    index: usize,
    step: usize,
    /// One combination a step: a sweep's, or one without values.
    combos: Vec<Combination>,
    base: SplineConfig,
    opt: OptimizationConfig,
    /// Auto is checked: each airfoil gets its own automatic tolerance.
    auto: bool,
    /// The airfoil being fitted, as the project holds it, and its
    /// settings (its own automatic tolerance).
    current: Option<(Outline, OptimizationConfig)>,
    /// A step of it failed.
    failed_here: bool,
    /// The steps finished, those that failed too.
    steps_done: usize,
    /// The airfoils whose every step finished, and those of them a step of
    /// which failed.
    done: usize,
    failed: usize,
    cancelled: bool,
    /// The lowest RMS deviation of the fits of the airfoil on screen, and
    /// the run it shows (a search's, the fit it ended on).
    best_shown: Option<(f64, Option<u32>)>,
    /// The airfoil of the latest fit kept.
    last: Option<AirfoilKey>,
    started: Instant,
    /// The number of the first message said after it started.
    first_message: u64,
}

impl Airfoils {
    /// Whether it sweeps: each airfoil gets several fits.
    fn sweeping(&self) -> bool {
        self.combos.len() > 1 || self.combos.first().is_some_and(|c| !c.is_empty())
    }

    /// Its steps: each airfoil's fits.
    fn steps(&self) -> usize {
        self.keys.len() * self.combos.len()
    }

    /// The airfoils fitted, those a step of which failed left out.
    fn fitted(&self) -> usize {
        self.done - self.failed
    }

    /// The name of the airfoil being fitted.
    fn name(&self) -> &str {
        self.current.as_ref().map_or("", |(o, _)| o.display_name())
    }
}

/// What runs in the background.
pub enum Running {
    Fit(FitJob),
    Sweep(FitJob, Box<Sweep>),
    Airfoils(FitJob, Box<Airfoils>),
}

impl Running {
    fn job(&mut self) -> &mut FitJob {
        match self {
            Running::Fit(j) | Running::Sweep(j, _) | Running::Airfoils(j, _) => j,
        }
    }

    /// The settings of the fit running now (of a sweep's, its step's base).
    pub fn configs(&self) -> (&SplineConfig, &OptimizationConfig) {
        match self {
            Running::Fit(j) | Running::Sweep(j, _) | Running::Airfoils(j, _) => (&j.config, &j.options),
        }
    }

    /// The junctions of the fit running now, in chain order: the
    /// continuity each is fitted with, and whether it is a corner.
    pub fn junctions(&self) -> Vec<(String, bool)> {
        let (Running::Fit(j) | Running::Sweep(j, _) | Running::Airfoils(j, _)) = self;
        let labels = fitted_junctions(&j.config, &j.options, &j.cut.seams);
        labels.into_iter().enumerate().map(|(k, l)| (l, j.cut.seams.get(k).is_some_and(|s| s.corner))).collect()
    }

    pub fn live(&self) -> Arc<Live> {
        match self {
            Running::Fit(j) | Running::Sweep(j, _) | Running::Airfoils(j, _) => j.live.clone(),
        }
    }

    /// How far the job is, for the Fit area: a fit's evaluations, the
    /// fit a search is on, or the finished fits of a sweep or of several
    /// airfoils.
    pub fn progress(&self) -> Progress {
        let live = self.live();
        match self {
            Running::Fit(j) if j.options.tolerance.is_some() => Progress::Search { fit: live.refits().len() + 1 },
            Running::Fit(_) => Progress::Fit { evaluations: live.evaluations() },
            Running::Sweep(_, sweep) => Progress::Steps { done: sweep.index, of: sweep.combos.len() },
            Running::Airfoils(_, all) => Progress::Steps { done: all.steps_done, of: all.steps() },
        }
    }

    /// What a sweep fits now: "degree 5, 12 control points"; of a sweep
    /// of each airfoil too.
    pub fn step_label(&self) -> Option<String> {
        match self {
            Running::Sweep(_, sweep) => sweep.combos.get(sweep.index).map(|c| sweep_words(c)),
            Running::Airfoils(_, all) if all.sweeping() => all.combos.get(all.step).map(|c| sweep_words(c)),
            _ => None,
        }
    }

    /// The airfoil being fitted of several, its place among them (from 1)
    /// and their count.
    pub fn airfoil_label(&self) -> Option<(String, usize, usize)> {
        match self {
            Running::Airfoils(_, all) => Some((all.name().to_string(), all.index + 1, all.keys.len())),
            _ => None,
        }
    }

    /// The lowest RMS deviation of a sweep's fits so far.
    pub fn lowest_so_far(&self) -> Option<f64> {
        match self {
            Running::Sweep(_, sweep) => sweep.best().map(|(_, fit)| fit.rms_deviation()),
            _ => None,
        }
    }

    pub fn cancel(&self) {
        self.live().cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// The question before cancelling a job of several fits: its title
    /// (the accept button's label too) and its sentence, how far the job
    /// is and what cancelling keeps. None for a single fit, which Cancel
    /// stops at once.
    pub fn cancel_question(&self) -> Option<(&'static str, String)> {
        match self {
            Running::Fit(j) if j.options.tolerance.is_some() => {
                let made = format_count(self.live().refits().len(), "fit");
                Some(("Cancel search", format!("The tolerance search has made {made}. Cancelling stops the search; the fits made so far are kept.")))
            }
            Running::Fit(_) => None,
            Running::Sweep(_, sweep) => {
                let (done, of) = (grouped(sweep.index), format_count(sweep.combos.len(), "run"));
                Some(("Cancel sweep", format!("{done} of {of} are fitted. Cancelling stops the sweep; the runs fitted so far are kept.")))
            }
            Running::Airfoils(_, all) => {
                // With a sweep the runs are counted, else the airfoils.
                let (done, of, total) = if all.sweeping() {
                    (grouped(all.steps_done), format_count(all.steps(), "run"), all.steps())
                } else {
                    (grouped(all.fitted()), format_count(all.keys.len(), "airfoil"), all.keys.len())
                };
                // "0 of 1 airfoil is fitted" where the selection holds one.
                let verb = if total == 1 { "is" } else { "are" };
                Some((CANCEL_FITTING, format!("{done} of {of} {verb} fitted. Cancelling stops the others; the runs fitted so far are kept.")))
            }
        }
    }
}

impl Sweep {
    /// The fit with the lowest RMS deviation so far (the first of equals).
    fn best(&self) -> Option<&(Combination, FitResult)> {
        self.results.iter().fold(None::<&(Combination, FitResult)>, |b, r| match b {
            Some(b) if b.1.rms_deviation() <= r.1.rms_deviation() => Some(b),
            _ => Some(r),
        })
    }

    /// What the chart shows of it.
    fn chart(&self) -> SweepChart {
        SweepChart {
            base: self.base.clone(),
            opt: self.opt.clone(),
            x_axis: self.x_axis,
            planned: self.combos.clone(),
            left_out: self.left_out.clone(),
            done: self.made.clone(),
            best: self.best().map(|(c, fit)| (c.clone(), fit.rms_deviation())),
        }
    }
}

/// A sweep as the runs chart draws it: its settings, the axis along x,
/// the fits it makes and the combinations it leaves out, the fits made
/// (a fit that failed is made too: the message log says why) and the best
/// so far.
#[derive(Clone)]
pub struct SweepChart {
    base: SplineConfig,
    opt: OptimizationConfig,
    x_axis: Axis,
    planned: Vec<Combination>,
    left_out: Vec<Combination>,
    done: Vec<Combination>,
    best: Option<(Combination, f64)>,
}

/// The title of the question before cancelling the fits of several
/// airfoils.
pub const CANCEL_FITTING: &str = "Cancel fitting";

/// How far a running job is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// A single fit, with the evaluations it took so far.
    Fit { evaluations: usize },
    /// A tolerance search, on its `fit`th fit.
    Search { fit: usize },
    /// A sweep, or the fits of several airfoils: `done` of `of` fits
    /// finished.
    Steps { done: usize, of: usize },
}

/// Curves of a live preview.
/// The curves of a step of a running fit. A step whose control points and
/// knots are not those of curves of its degree has none: nothing is drawn
/// of it, where evaluating such a curve would end the app.
fn preview_curves(preview: &crate::job::Preview) -> Vec<BSpline> {
    let curves: Vec<BSpline> = preview
        .control_points
        .iter()
        .zip(&preview.knots)
        .filter_map(|(c, k)| BSpline::new(preview.degree, k.clone(), c.clone()).ok())
        .collect();
    if curves.len() == preview.control_points.len() && preview.knots.len() == preview.control_points.len() {
        curves
    } else {
        Vec::new()
    }
}

/// How a fit ended, in its own words, and what kind of message that is:
/// "Fitted e387: 2 × 11 control points, max deviation 8.24e-06, missed
/// 2e-06, in 6 ms" (a problem, after the missed lamp); "Cancelled e387
/// after 31 evaluations".
pub(crate) fn fitted_words(name: &str, outcome: &Outcome, options: &OptimizationConfig) -> (String, Kind) {
    let search = outcome.raw.search.as_ref();
    if outcome.cancelled {
        let evaluations = search.map_or(outcome.raw.evaluations, |s| s.evaluations);
        return (format!("Cancelled {name} after {}", format_count(evaluations, "evaluation")), Kind::Ordinary);
    }
    let fit = &outcome.fit;
    let counts = crate::sidebar::count_text(&fit.section_counts());
    let max = fit.report.as_ref().map(|r| r.max_deviation).or(search.map(|s| s.max_deviation));
    let mut parts = vec![format!("{counts} control points")];
    let rms = options.tolerance.is_some() && options.tolerance_metric == ToleranceMetric::RmsDeviation;
    if rms {
        parts.push(format!("RMS deviation {}", number(fit.rms_deviation(), ".2e")));
    } else if let Some(max) = max {
        parts.push(format!("max deviation {}", number(max, ".2e")));
    }
    let mut kind = Kind::Ordinary;
    if let (Some(t), Some(search)) = (options.tolerance, search) {
        let t = number(t, ".3g");
        if search.met {
            parts.push(format!("within {t}"));
        } else {
            parts.push(format!("missed {t}"));
            kind = Kind::Problem(Glyph::LampMissed);
        }
    } else if !outcome.raw.success {
        parts.push("not converged".into());
        kind = Kind::Problem(Glyph::LampNotConverged);
    }
    (format!("Fitted {name}: {}, in {}", parts.join(", "), format_duration(outcome.elapsed)), kind)
}

/// A count with its thousands grouped as the counts of messages are:
/// "1,597".
fn grouped(k: usize) -> String {
    format_count_with(k, "", "").trim_end().to_string()
}

/// Why the settings cannot be fitted, in the settings column's words
/// (the library's own words of a rule the column already keeps are not
/// for the user): "G3 needs degree 3 or more. Raise the degree, or choose
/// G2 or lower."
pub fn settings_words(error: &str) -> String {
    let number_after = |text: &str, from: &str| text.split(from).nth(1).and_then(|t| t.split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse::<usize>().ok());
    if error.starts_with("num_sections must be") {
        return "Sections must be 1 or more".into();
    }
    if error.starts_with("tolerance must be positive") {
        return "The tolerance must be above 0. Type a value such as 1e-5, or check Auto.".into();
    }
    if error.starts_with("min_knot_gap must be") {
        return "Knot spacing must be between 0 and 0.5 of a section".into();
    }
    if let (Some(spec), Some(least)) = (error.split(' ').next(), number_after(error, "requires degree >= ")) {
        // A continuity, or a junction's, above what the degree joins.
        let order = spec.get(1..).and_then(|d| d.parse::<usize>().ok()).unwrap_or(least);
        let lower = spec.chars().next().map(|c| format!("{c}{}", order.saturating_sub(1))).unwrap_or_default();
        return format!("{spec} needs degree {least} or more. Raise the degree, or choose {lower} or lower.");
    }
    if error.starts_with("A Bezier curve of degree") {
        if let (Some(degree), Some(count)) = (number_after(error, "degree "), number_after(error, "got ")) {
            return format!("A Bézier section of degree {degree} has {} control points, not {count}", degree + 1);
        }
    }
    format!("These settings cannot be fitted: {}", lower_first(error))
}

/// Why an airfoil cannot be cut as the settings cut it: "naca2412 has 9
/// points, too few for 10 sections. Lower Sections to 8 or fewer."
fn cut_words(name: &str, error: &str) -> String {
    let numbers: Vec<usize> = error.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
    match (error.starts_with("Need at least"), &numbers[..]) {
        (true, [_, sections, points]) => {
            format!("{name} has {points} points, too few for {sections} sections. Lower Sections to {} or fewer.", points.saturating_sub(1).max(1))
        }
        _ => format!("Cannot cut {name} into its sections: {}", lower_first(error)),
    }
}

/// A sweep's combination in words, as the fit settings name it: "degree
/// 5, 30 control points".
fn sweep_words(combo: &[(Axis, AxisValue)]) -> String {
    let word = |(axis, value): &(Axis, AxisValue)| match axis {
        Axis::Degree => format!("degree {}", value.label()),
        Axis::ControlPoints => format!("{} control points", value.label()),
        Axis::Sections => format!("{} sections", value.label()),
        Axis::Smoothing => format!("smoothing weight {}", value.label()),
    };
    combo.iter().map(word).collect::<Vec<_>>().join(", ")
}

impl App {
    /// What a job's end says of its `failed` failures, which it logged from
    /// message `first` on: where they are, or how many of them the message
    /// log still keeps (it keeps the session's last 200 messages).
    fn failures_words(&self, failed: usize, first: u64) -> String {
        let kept = self.messages.errors_kept_since(first);
        if kept >= failed {
            "The message log lists them.".into()
        } else if kept == 0 {
            "The message log no longer keeps them.".into()
        } else {
            format!("The message log lists the last {}.", grouped(kept))
        }
    }

    /// One continuity label per junction of a curve fitted with `config`
    /// and `options`, as the fit joins them ([`fitted_junctions`]: Direct
    /// LSQ with C continuity): at the open airfoil's junctions (a corner of
    /// the data is G0, C0) when it is cut as `config` cuts it, else at the
    /// junctions of the layout.
    pub fn junction_labels(&self, config: &SplineConfig, options: &OptimizationConfig) -> Vec<String> {
        match &self.airfoil {
            Some(a) if a.split == config.split() => fitted_junctions(config, options, &a.seams),
            _ => {
                let layout: Vec<Seam> = (0..config.num_sections.saturating_sub(1)).map(|k| Seam { corner: false, layout: Some(k) }).collect();
                fitted_junctions(config, options, &layout)
            }
        }
    }

    /// The sidebar's settings, with an automatic tolerance updated first.
    fn configs(&mut self) -> spline_airfoil_designer::Result<(SplineConfig, OptimizationConfig)> {
        let config = self.settings.spline_config()?;
        if self.settings.tolerance_mode() {
            self.quiet = true;
            self.update_auto_tolerance();
            self.accept_settings_quietly();
        }
        Ok((config, self.settings.optimization_config()?))
    }

    /// The Fit spline button. The split belongs to the fit: the outline is
    /// cut for the section count and the corners setting here, not when
    /// they change, and anew, not where the run on screen was cut. The run
    /// keeps the cut; the project, the outline.
    pub fn on_fit(&mut self) {
        let Some(shown) = &self.airfoil else {
            return self.set_status("Open an airfoil to fit it (Ctrl+O)");
        };
        // The airfoil's points as the project holds them: a transformed
        // run shows them mapped ([`Run::transform`]), and a fit is of the
        // points, not of how one run shows them; so is the automatic
        // tolerance, of their decimals.
        let stored = self.projects.shown().filter(|r| r.transform.is_some()).and_then(|r| self.projects.file.as_ref()?.airfoil(r.airfoil));
        let transformed = stored.is_some();
        let outline = stored.map_or_else(|| shown.outline(), |a| a.outline.clone());
        let name = shown.display_name().to_string();
        if transformed {
            if let Ok(airfoil) = self.cut_by_settings(&outline) {
                self.airfoil = Some(airfoil);
            }
            // The fit's live curve and the run it makes are of these.
            self.main_plot.set_data(&outline.coordinates);
        }
        let (config, opt) = match self.configs() {
            Ok(c) => c,
            Err(e) => return self.fail(settings_words(&e.0)),
        };
        let airfoil = match outline.cut(config.split()) {
            Ok(a) => a,
            Err(e) => return self.fail(cut_words(&name, &e.0)),
        };
        self.airfoil = Some(airfoil.clone());
        if self.settings.sweeping() {
            return self.start_sweep(config, opt);
        }
        // The status line announces the fit in its own words for a frame,
        // then the fit starts; its progress is the Fit area's.
        // The control points each section gets: a section at a corner takes
        // of the count what its points determine ("25, 12").
        let size = match opt.tolerance {
            Some(t) => format!(" to tolerance {}", number(t, ".3g")),
            None => {
                let counts = spline_airfoil_designer::optimize::fitted_counts(&config, &opt, &airfoil).unwrap_or_else(|_| vec![config.num_control_points; config.num_sections.max(1)]);
                format!(": {} control points", crate::sidebar::count_text(&counts))
            }
        };
        // Every junction as it will be joined: a corner of the data with G0
        // (C0), every junction of a Direct LSQ fit with C continuity.
        let specs = fitted_junctions(&config, &opt, &airfoil.seams);
        let mode = if specs.is_empty() { format!("G{}", config.continuity.order()) } else { specs.join(", ") };
        self.set_status(format!("Fitting {}{size}, degree {}, {mode} continuity", airfoil.display_name(), config.degree));
        self.preparing = Some(Box::new((config, opt, airfoil)));
    }

    /// Starts the fit `on_fit` prepared.
    fn start_fit(&mut self, (config, opt, airfoil): (SplineConfig, OptimizationConfig, AirfoilData)) {
        self.main_plot.clear_items();
        self.loss.reset();
        let live = Live::new(airfoil.display_name(), self.live_mode);
        let job = FitJob::start(config, opt, airfoil, live);
        self.running = Some(Running::Fit(job));
    }

    /// The refits of the running tolerance search in the runs plot, against
    /// the tolerance's metric (`y`).
    fn show_live_refits(&mut self, refits: &[crate::job::Refit], tolerance: f64, y: &str) {
        let mut points: Vec<[f64; 2]> = refits.iter().map(crate::job::Refit::point).collect();
        let latest = *points.last().expect("at least one refit");
        points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        let c = &mut self.comparison;
        c.x_label = "Control points".into();
        c.y_label = y.into();
        c.log_x = false;
        c.log_y = points.iter().all(|p| p[1] > 0.0) && tolerance > 0.0;
        c.ticks = None;
        c.y_ticks = None;
        c.tolerance = Some(tolerance);
        c.labels.clear();
        let unique = points.windows(2).all(|w| w[0][0] != w[1][0]);
        c.set(points, unique);
        c.marked = vec![latest];
        self.explorer.forget_points();
    }

    /// Follows the running job: live drawing, and its end.
    pub fn tick_job(&mut self, ctx: &eframe::egui::Context) {
        if let Some(prepared) = self.preparing.take() {
            self.start_fit(*prepared);
            ctx.request_repaint();
            return;
        }
        let mode = self.live_mode;
        let Some(running) = self.running.as_mut() else { return };
        let job = running.job();
        let tolerance = job.options.tolerance;
        let metric = job.options.tolerance_metric;
        let preview = job.tick(mode);
        let history = {
            let _s = crate::perf::span("tick_job.history");
            job.live.history()
        };
        if let Some(p) = preview {
            let _s = crate::perf::span("tick_job.preview");
            self.main_plot.show_live_curves(preview_curves(&p));
            self.loss.set_data(history);
        }
        // A tolerance search draws its refits in the runs plot as they
        // finish, the latest marked, with the tolerance line; at its end the
        // plot goes back to the project's runs.
        if let (Some(Running::Fit(job)), Some(tolerance)) = (self.running.as_mut(), tolerance) {
            let refits = job.live.refits();
            if refits.len() != job.shown_refits {
                job.shown_refits = refits.len();
                self.show_live_refits(&refits, tolerance, metric.name());
            }
        }
        if !self.running.as_mut().unwrap().job().finished() {
            return;
        }
        let _s = crate::perf::span("finish_step");
        match self.running.take().unwrap() {
            Running::Fit(mut job) => self.finish_fit(&mut job),
            Running::Sweep(mut job, sweep) => self.finish_sweep_step(&mut job, sweep),
            Running::Airfoils(mut job, all) => self.finish_airfoil_step(&mut job, all),
        }
    }

    /// Stores a tolerance search of an airfoil of the project: its settings
    /// as they were set, the cut it was fitted on, its outcome, and its
    /// fits, each a run of its own count (as that run made alone) with the
    /// loss history of its own fit. That airfoil's search of the same cut
    /// and settings ([`Search::same_fit`]) is replaced, its number kept; a
    /// cancelled search does not replace a finished one (then Ok(false)).
    /// An error, the project unchanged, when the project has no number left
    /// to give.
    fn add_search(
        &mut self,
        airfoil: AirfoilKey,
        job: &FitJob,
        outcome: &Outcome,
        history: &[IterationRecord],
        replot: bool,
    ) -> spline_airfoil_designer::Result<bool> {
        let _s = crate::perf::span("add_search");
        let (Some(found), Some(file)) = (outcome.raw.search.clone(), self.projects.file.as_mut()) else { return Ok(false) };
        let mut search = Search {
            number: 0,
            airfoil,
            timestamp: spline_airfoil_designer::project::now_iso(),
            spline_config: job.config.clone(),
            optimization_config: job.options.clone(),
            cut: Some(job.cut.clone()),
            outcome: SearchOutcomeStored {
                control_points: found.count,
                max_deviation: found.max_deviation,
                deviation: Some(found.deviation),
                met: found.met && !outcome.cancelled,
                cancelled: outcome.cancelled,
                fits: found.fits,
                evaluations: found.evaluations,
                seconds: found.seconds,
                message: found.message,
            },
            ended_on: None,
        };
        let existing = file.searches.iter().position(|s| s.same_fit(&search));
        if outcome.cancelled && existing.is_some_and(|i| !file.searches[i].outcome.cancelled) {
            return Ok(false);
        }
        // The fits in the order they ran, each with the seconds at its end.
        let mut fits: Vec<(f64, FitResult, bool)> = outcome
            .raw
            .earlier
            .iter()
            .zip(&outcome.earlier)
            .map(|(raw, fit)| (raw.seconds.unwrap_or(0.0), fit.clone(), false))
            .collect();
        fits.push((outcome.raw.seconds.unwrap_or(outcome.elapsed), outcome.fit.clone(), true));
        fits.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The numbers first: a project without enough of them to give stays
        // as it was.
        let counters = (file.next_run, file.next_search);
        let numbers = (0..fits.len()).map(|_| file.take_run_number()).collect::<spline_airfoil_designer::Result<Vec<u32>>>().and_then(|numbers| {
            let number = match existing {
                Some(i) => file.searches[i].number,
                None => file.take_search_number()?,
            };
            Ok((numbers, number))
        });
        let (numbers, number) = match numbers {
            Ok(numbers) => numbers,
            Err(e) => {
                (file.next_run, file.next_search) = counters;
                return Err(e);
            }
        };
        search.number = number;
        // The fits of the search it replaces go, and so do those deleted:
        // restored, they would be fits of a search that is no more.
        if existing.is_some() {
            file.runs.retain(|r| r.search != Some(number));
            for deleted in &mut self.projects.deleted {
                deleted.forget_fits_of(number);
            }
            self.projects.deleted.retain(|d| !d.is_empty());
        }
        let mut numbers = numbers.into_iter();
        let mut since = 0.0;
        // One record per evaluation, the fits' in the order they ran.
        let mut records = history.iter().copied();
        for (seconds, mut fit, ended_on) in fits {
            // Counted and timed from its own start, as the run alone.
            let own: Vec<IterationRecord> = records
                .by_ref()
                .take(fit.num_evaluations)
                .enumerate()
                .map(|(i, r)| IterationRecord { iteration: i + 1, elapsed_seconds: (r.elapsed_seconds - since).max(0.0), ..r })
                .collect();
            // As the run of its own count would have taken.
            fit.elapsed_seconds = seconds - since;
            since = seconds;
            let run = numbers.next().expect("a number for every fit kept");
            if ended_on {
                search.ended_on = Some(run);
            }
            // Its count and degree (a Bezier search's fits each have their
            // own); the search's date and cut.
            let (spline_config, optimization_config) = search.derived_fit_settings(&fit);
            // The numbers are the largest yet: the runs stay in their order.
            file.runs.push(Arc::new(Run {
                number: run,
                airfoil,
                search: Some(number),
                timestamp: search.timestamp.clone(),
                spline_config,
                optimization_config,
                cut: search.cut.clone(),
                result: fit,
                loss_history: own,
                transform: None,
            }));
        }
        // The log, following a job of several fits, follows its last fit.
        if let Some(last) = file.runs.last().filter(|r| r.search == Some(number)) {
            self.explorer.follow.added(last.number);
        }
        let ended_on = search.ended_on;
        match existing {
            Some(i) => file.searches[i] = Arc::new(search),
            None => file.searches.push(Arc::new(search)),
        }
        // The fit of the airfoil on screen is the one shown, and its
        // airfoil's folder opens to list the search (closed, standing for
        // that fit).
        if self.projects.of_current(airfoil) {
            self.projects.shown_run = ended_on;
            self.toggle_airfoil(airfoil, true);
        }
        self.projects.modified = true;
        self.projects.touch();
        self.retain_selection();
        if replot {
            self.explorer.forget_points();
            self.refresh_comparison();
        }
        Ok(true)
    }

    fn finish_fit(&mut self, job: &mut FitJob) {
        let log = job.live.log();
        self.loss.set_data(log.history().collect());
        let stopped = job.live.cancelled();
        match job.join() {
            // Cancelled before its first step: nothing to keep, no failure.
            Err(_) if stopped => {
                self.set_status(format!("Cancelled {} before its first step", job.name));
                self.show_current_fit();
                self.explorer.forget_points();
                self.refresh_comparison();
            }
            Err(e) => {
                eprintln!("The fit failed: {e}");
                self.fail(format!("The fit failed: {}", lower_first(&e.to_string())));
                self.show_failure(e.to_string());
                // The runs plot may show the search's refits.
                self.explorer.forget_points();
                self.refresh_comparison();
            }
            Ok(outcome) => {
                let history: Vec<IterationRecord> =
                    log.history().map(|(i, t, e)| IterationRecord { iteration: i, error: e, elapsed_seconds: t }).collect();
                // A fit is of the airfoil on screen, which the project holds.
                let added = match self.projects.current {
                    Some(airfoil) if outcome.raw.search.is_some() => self.add_search(airfoil, job, &outcome, &history, true),
                    Some(airfoil) => {
                        self.add_run(airfoil, &job.config, &job.options, Some(job.cut.clone()), outcome.fit.clone(), history, true)
                    }
                    None => Ok(false),
                };
                if added.as_ref().map_or(true, |added| !added) {
                    // Not added, so not replotted: the runs plot may show the search's refits.
                    self.explorer.forget_points();
                    self.refresh_comparison();
                }
                self.fit = Some(outcome.fit.clone());
                self.show_current_fit();
                let specs = fitted_junctions(&job.config, &job.options, &job.cut.seams);
                let continuity = if specs.is_empty() {
                    "none".to_string()
                } else if specs.iter().all(|s| *s == specs[0]) {
                    specs[0].clone()
                } else {
                    specs.join("/")
                };
                match log.save(job.options.optimizer.value(), &format!("continuity={continuity}, degree={}", job.config.degree)) {
                    Ok(Some(path)) => println!("Log saved: {}", path.display()),
                    Ok(None) => {}
                    Err(e) => println!("Failed to save optimizer log: {e}"),
                }
                let name = job.name.clone();
                let (text, kind) = fitted_words(&name, &outcome, &job.options);
                match added {
                    Ok(true) => self.say_kind(text, kind),
                    Ok(false) => {
                        let what = if outcome.raw.search.is_some() { "search" } else { "run" };
                        self.say_kind(format!("{text}. The project keeps its finished {what} of these settings."), kind);
                    }
                    // Fitted, but not kept.
                    Err(e) => self.fail(format!("{text}, but the project could not keep it: {}", lower_first(&e.0))),
                }
                if !outcome.cancelled {
                    crate::chime::completion();
                }
            }
        }
    }

    /// The fit failed: the sheet shows the failure (the data without a
    /// curve, the verdict, the trace's one line) until another run is shown
    /// or a fit starts. No run is shown meanwhile, so nothing acts on the
    /// one shown before (Export, Save, the state line, the log's mark).
    pub fn show_failure(&mut self, error: String) {
        self.fit = None;
        self.projects.shown_run = None;
        self.main_plot.clear_items();
        self.failed = Some((error, self.main_plot.generation()));
    }

    /// The failure the sheet shows, where it still does.
    pub fn fit_failed(&self) -> Option<&str> {
        let (e, generation) = self.failed.as_ref()?;
        (!self.fitting() && *generation == self.main_plot.generation()).then_some(e.as_str())
    }

    /// Draws the current fit (or nothing) on the airfoil.
    pub fn show_current_fit(&mut self) {
        match &self.fit {
            // A cancelled run's curve is the step it ended on: long-dashed.
            Some(fit) => self.main_plot.show_curves(fit.curves(), fit.cancelled),
            None => self.main_plot.clear_items(),
        }
    }

    // -----------------------------------------------------------------
    // Sweeps

    fn start_sweep(&mut self, base: SplineConfig, opt: OptimizationConfig) {
        let axes = sweep_axes(&self.settings);
        let names: Vec<Axis> = axes.iter().map(|(a, _)| *a).collect();
        let x_axis = sweep_x_axis(&axes).unwrap();
        let (combos, left_out) = crate::settings::sweep_fits(&base, &opt, &axes);
        self.main_plot.clear_items();
        let names_text: Vec<String> = names.iter().map(|a| a.name().to_lowercase()).collect();
        let name = self.airfoil.as_ref().map(|a| a.display_name()).unwrap_or_default();
        self.set_status(format!("Fitting {} of {name} over {}", format_count(combos.len(), "run"), names_text.join(" and ")));
        let first_message = self.messages.next_number();
        let sweep = Sweep {
            combos,
            index: 0,
            x_axis,
            base,
            opt,
            results: vec![],
            made: vec![],
            left_out,
            failed: 0,
            cancelled: false,
            started: Instant::now(),
            first_message,
        };
        // The chart shows the sweep's plan whole; the log and the chart
        // follow the runs it adds.
        self.draw_sweep_chart(sweep.chart());
        self.explorer.follow.start();
        self.next_sweep_step(Box::new(sweep));
    }

    /// The airfoil on screen cut as a fit shown was: its junctions' places
    /// and corners are those of the run's own cut ([`spline_airfoil_designer::project::Run::cut`]),
    /// not of the settings.
    fn cut_as(&mut self, cut: &spline_airfoil_designer::geometry::Cut, split: spline_airfoil_designer::geometry::Split) {
        let Some(a) = self.airfoil.as_ref().filter(|a| a.cut() != *cut || a.split != split) else { return };
        if let Ok(recut) = a.outline().with_cut(cut, split) {
            self.airfoil = Some(recut);
        }
    }

    fn next_sweep_step(&mut self, sweep: Box<Sweep>) {
        if sweep.cancelled || sweep.index >= sweep.combos.len() {
            return self.finish_sweep(*sweep);
        }
        let combo = &sweep.combos[sweep.index];
        let (config, opt) = combination_configs(&sweep.base, &sweep.opt, combo);
        let airfoil: AirfoilData = match &self.airfoil {
            Some(a) if a.split == config.split() => a.clone(),
            Some(a) => match a.resplit(config.split()) {
                Ok(a) => a,
                Err(e) => {
                    let mut sweep = sweep;
                    sweep.failed += 1;
                    sweep.index += 1;
                    let combo = sweep.combos[sweep.index - 1].clone();
                    self.log_error(format!("{}: {}", sweep_words(&combo), lower_first(&e.0)));
                    sweep.made.push(combo);
                    self.draw_sweep_chart(sweep.chart());
                    return self.next_sweep_step(sweep);
                }
            },
            None => return self.finish_sweep(*sweep),
        };
        self.main_plot.clear_items();
        self.loss.reset();
        let live = Live::new(airfoil.display_name(), self.live_mode);
        let job = FitJob::start(config, opt, airfoil, live);
        self.running = Some(Running::Sweep(job, sweep));
    }

    fn finish_sweep_step(&mut self, job: &mut FitJob, mut sweep: Box<Sweep>) {
        let log = job.live.log();
        self.loss.set_data(log.history().collect());
        let combo = sweep.combos[sweep.index].clone();
        sweep.index += 1;
        // Cancel ends the sweep with the fit that runs, whenever in that
        // fit it came: also when the fit had just ended, or had not made
        // its first step (the fit itself then does not say it was cancelled).
        let stopped = job.live.cancelled();
        match job.join() {
            Err(_) if stopped => {}
            Err(e) => {
                eprintln!("Sweep fit failed: {e}");
                sweep.failed += 1;
                self.log_error(format!("{}: {}", sweep_words(&combo), lower_first(&e.to_string())));
                sweep.made.push(combo);
                self.draw_sweep_chart(sweep.chart());
            }
            Ok(outcome) => {
                let history: Vec<IterationRecord> =
                    log.history().map(|(i, t, e)| IterationRecord { iteration: i, error: e, elapsed_seconds: t }).collect();
                let added = match self.projects.current {
                    Some(airfoil) if outcome.raw.search.is_some() => self.add_search(airfoil, job, &outcome, &history, false),
                    Some(airfoil) => {
                        self.add_run(airfoil, &job.config, &job.options, Some(job.cut.clone()), outcome.fit.clone(), history, false)
                    }
                    None => Ok(false),
                };
                if let Err(e) = added {
                    // Fitted, but not kept.
                    sweep.failed += 1;
                    self.log_error(format!("{}: {}", sweep_words(&combo), lower_first(&e.0)));
                    sweep.made.push(combo);
                    self.draw_sweep_chart(sweep.chart());
                } else if outcome.cancelled {
                    sweep.cancelled = true;
                } else {
                    sweep.made.push(combo.clone());
                    sweep.results.push((combo, outcome.fit.clone()));
                    self.fit = Some(outcome.fit);
                    self.cut_as(&job.cut, job.config.split());
                    self.show_current_fit();
                    self.draw_sweep_chart(sweep.chart());
                }
            }
        }
        sweep.cancelled |= stopped;
        self.next_sweep_step(sweep);
    }

    /// The sweep the runs chart follows: the one running, else the one
    /// switched on in the settings (its plan, before Fit). None while
    /// another fit runs, or with no sweep or nothing to fit.
    pub(crate) fn sweep_chart(&self) -> Option<SweepChart> {
        if let Some(Running::Sweep(_, sweep)) = &self.running {
            return Some(sweep.chart());
        }
        if self.fitting() {
            return None;
        }
        // A sweep that ended still on (cancelled, or none of its fits
        // succeeded) keeps what it made until its settings change.
        let settings = self.sweep_settings()?;
        if let Some((_, chart)) = self.kept_sweep.as_ref().filter(|(k, _)| *k == settings) {
            return Some(chart.clone());
        }
        let (base, opt) = (self.settings.spline_config().ok()?, self.settings.optimization_config().ok()?);
        let axes = sweep_axes(&self.settings);
        let x_axis = sweep_x_axis(&axes)?;
        let (planned, left_out) = crate::settings::sweep_fits(&base, &opt, &axes);
        Some(SweepChart { base, opt, x_axis, planned, left_out, done: vec![], best: None })
    }

    /// What the sweep chart is drawn from, to redraw it when it changes:
    /// None when the chart shows the runs' columns.
    pub(crate) fn sweep_chart_key(&self) -> Option<String> {
        if let Some(Running::Sweep(..)) = &self.running {
            return Some("running".into());
        }
        if self.fitting() {
            return None;
        }
        Some(format!("{} {}", self.sweep_settings()?, self.projects.stamp))
    }

    /// The sweep switched on in the settings, for the airfoil on screen:
    /// None with no sweep or nothing to fit.
    fn sweep_settings(&self) -> Option<String> {
        if !self.settings.sweeping() || self.airfoil.is_none() {
            return None;
        }
        let (c, o) = (self.settings.spline_config().ok(), self.settings.optimization_config().ok());
        Some(format!("{:?} {c:?} {o:?} {:?}", sweep_axes(&self.settings), self.projects.current))
    }

    /// The sweep in the runs chart, on its own axes: RMS deviation (on a
    /// log axis) against the swept setting with the most values. Every
    /// project run of the sweep's settings is a point, so earlier sweeps
    /// over other ranges show beside it; along the bottom its plan, the
    /// best of its fits so far ringed in ink.
    pub(crate) fn draw_sweep_chart(&mut self, chart: SweepChart) {
        let _s = crate::perf::span("draw_sweep_chart");
        let swept: Vec<Axis> = chart.planned.iter().chain(&chart.left_out).next().map(|c| c.iter().map(|(a, _)| *a).collect()).unwrap_or_default();
        let points = self.sweep_series(&chart.base, &chart.opt, &swept, chart.x_axis);
        let unique = points.windows(2).all(|w| w[0][0] != w[1][0]);
        let x_of = |combo: &[(Axis, AxisValue)]| combo.iter().find(|(a, _)| *a == chart.x_axis).map_or(0.0, |(_, v)| v.as_f64());
        // A value along x is done when every fit there is.
        let mut planned: Vec<(f64, bool)> = Vec::new();
        for combo in &chart.planned {
            let (x, done) = (x_of(combo), chart.done.contains(combo));
            match planned.iter_mut().find(|q| q.0 == x) {
                Some(q) => q.1 &= done,
                None => planned.push((x, done)),
            }
        }
        let mut left_out: Vec<f64> = chart.left_out.iter().map(|c| x_of(c)).filter(|x| !planned.iter().any(|q| q.0 == *x)).collect();
        left_out.sort_by(f64::total_cmp);
        left_out.dedup();
        let plan = crate::plots::SweepPlan { planned, left_out, best: chart.best.as_ref().map(|(c, rms)| [x_of(c), *rms]),
            x_column: chart.x_axis.column(),
        };
        let c = &mut self.comparison;
        c.x_label = chart.x_axis.name().into();
        c.y_label = "RMS deviation".into();
        c.log_x = false;
        c.log_y = points.iter().all(|p| p[1] > 0.0);
        c.ticks = None;
        c.y_ticks = None;
        c.tolerance = None;
        c.labels.clear();
        c.hold_moved = self.explorer.follow.active();
        c.set_planned(points, unique, Some(plan));
        c.marked.clear();
        self.explorer.forget_points();
    }

    /// `(axis value, comparison error)` of the runs of the airfoil on screen
    /// that match the configuration in everything but the swept settings,
    /// sorted; of runs at the same swept values the latest counts.
    fn sweep_series(&self, base: &SplineConfig, opt: &OptimizationConfig, swept: &[Axis], axis: Axis) -> Vec<[f64; 2]> {
        let fixed = |c: &SplineConfig, o: &OptimizationConfig, a: Axis| match a {
            Axis::ControlPoints => c.num_control_points as f64,
            Axis::Degree => c.degree as f64,
            Axis::Sections => c.num_sections as f64,
            Axis::Smoothing => o.smoothing_weight,
        };
        let value_of = |run: &Run, a: Axis| match a {
            // A search's: per section, of the fit it ended on, as the runs
            // plot has it.
            Axis::ControlPoints if run.optimization_config.tolerance.is_some() => run.control_points_per_section() as f64,
            _ => fixed(&run.spline_config, &run.optimization_config, a),
        };
        let mut by_values: Vec<(Vec<f64>, [f64; 2])> = Vec::new();
        // A tolerance sweep compares searches (each as its settings and the
        // fit it ended on); a fixed-count sweep, runs.
        let searches: Vec<Run>;
        let candidates: Vec<&Run> = if opt.tolerance.is_some() {
            searches = self.projects.searches().iter().filter_map(|s| self.projects.search_as_run(s, false)).collect();
            searches.iter().collect()
        } else {
            self.projects.runs().iter().map(|r| &**r).collect()
        };
        for run in candidates.into_iter().filter(|r| self.projects.of_current(r.airfoil)) {
            let (c, o) = (&run.spline_config, &run.optimization_config);
            // The continuity as fitted on the run's own cut, as a refit
            // compares it ([`Run::same_fit`]): a run whose settings say G2 at
            // a sharp nose of two sections is G0 there, as a fit of the
            // sweep's G3 is, and a run of an older file kept the G0 it was
            // fitted with. The sweep's settings at the run's section count
            // (a list per junction is of one section count); without a cut,
            // both as they are.
            let at = SplineConfig {
                num_sections: c.num_sections,
                junction_continuity: if c.num_sections == base.num_sections { base.junction_continuity.clone() } else { Vec::new() },
                ..base.clone()
            };
            let as_fitted = |config: &SplineConfig| run.cut.as_ref().map_or_else(|| config.clone(), |cut| config.as_fitted(&cut.seams));
            let (fitted, wanted) = (as_fitted(c), as_fitted(&at));
            // Along the sections axis the junction count changes: compare the
            // continuity setting instead of the junctions themselves.
            let same_junctions = c.split_at_corners == base.split_at_corners
                && if swept.contains(&Axis::Sections) {
                    fitted.continuity == wanted.continuity && fitted.geometric_continuity == wanted.geometric_continuity
                } else {
                    fitted.junction_specs() == wanted.junction_specs()
                };
            let others_equal = [Axis::ControlPoints, Axis::Degree, Axis::Sections, Axis::Smoothing]
                .into_iter()
                .filter(|a| !swept.contains(a))
                .all(|a| fixed(c, o, a) == fixed(base, opt, a));
            let belongs = o.optimizer == opt.optimizer
                && same_junctions
                && o.tolerance.is_some() == opt.tolerance.is_some()
                && o.knot_placement == opt.knot_placement
                && (o.knot_placement != KnotPlacement::Free || o.min_knot_gap == opt.min_knot_gap)
                && o.parameterization == opt.parameterization
                && others_equal;
            if !belongs {
                continue;
            }
            let key: Vec<f64> = swept.iter().map(|a| value_of(run, *a)).collect();
            let point = [value_of(run, axis), run.result.rms_deviation()];
            match by_values.iter_mut().find(|(k, _)| *k == key) {
                Some(entry) => entry.1 = point,
                None => by_values.push((key, point)),
            }
        }
        let mut points: Vec<[f64; 2]> = by_values.into_iter().map(|(_, p)| p).collect();
        points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        points
    }

    /// The sweep's end, in its own words: "Fitted 23 runs in 3.80 s.
    /// Lowest RMS deviation 5.49e-07 at degree 5, 30 control points, now in
    /// the fit settings." The fits that failed are in the message log.
    fn finish_sweep(&mut self, sweep: Sweep) {
        let duration = format_duration(sweep.started.elapsed().as_secs_f64());
        let best = sweep
            .results
            .iter()
            .fold(None::<&(Vec<(Axis, AxisValue)>, FitResult)>, |b, r| match b {
                Some(b) if b.1.rms_deviation() <= r.1.rms_deviation() => Some(b),
                _ => Some(r),
            })
            .cloned();
        let runs = format_count(sweep.results.len(), "run");
        let mut status = match &best {
            Some((combo, fit)) => {
                if !sweep.cancelled {
                    self.apply_best(combo);
                }
                self.fit = Some(fit.clone());
                // The run on screen is the best fit's, not the last step's:
                // what is saved or exported of it takes its settings.
                if let Some(run) = self.projects.runs().iter().rev().find(|r| &r.result == fit).cloned() {
                    self.projects.shown_run = Some(run.number);
                    // On the cut it was fitted on.
                    if let Some(cut) = &run.cut {
                        self.cut_as(cut, run.spline_config.split());
                    }
                }
                self.show_current_fit();
                let lowest = format!("Lowest RMS deviation {} at {}", number(fit.rms_deviation(), ".2e"), sweep_words(combo));
                if sweep.cancelled {
                    format!("Cancelled the sweep after {runs} in {duration}. {lowest}.")
                } else {
                    format!("Fitted {runs} in {duration}. {lowest}, now in the fit settings.")
                }
            }
            None => {
                self.show_current_fit();
                if sweep.cancelled {
                    "Cancelled the sweep before a fit finished.".into()
                } else {
                    "No fit of the sweep succeeded.".into()
                }
            }
        };
        if !sweep.left_out.is_empty() {
            status += &format!(
                " Left out {} with too few control points for their degree and junctions.",
                format_count(sweep.left_out.len(), "combination")
            );
        }
        if sweep.failed > 0 {
            status += &format!(" {} failed. {}", grouped(sweep.failed), self.failures_words(sweep.failed, sweep.first_message));
            self.fail_after_logged(status);
        } else {
            self.set_status(status);
            if !sweep.cancelled && best.is_some() {
                crate::chime::completion();
            }
        }
        // Still on (cancelled, or no fit succeeded): the chart keeps what
        // the sweep made while its settings stay.
        self.kept_sweep = self.sweep_settings().map(|k| (k, sweep.chart()));
        self.explorer.follow.end();
    }

    /// Sets the swept settings to the best values; sweeps stop. One undo
    /// step returns to the sweep.
    fn apply_best(&mut self, combo: &[(Axis, AxisValue)]) {
        self.as_one_step(|app| app.set_best(combo));
    }

    fn set_best(&mut self, combo: &[(Axis, AxisValue)]) {
        self.settings.stop_sweeps();
        for axis in [Axis::Sections, Axis::Degree, Axis::ControlPoints, Axis::Smoothing] {
            if let Some((_, v)) = combo.iter().find(|(a, _)| *a == axis) {
                match (axis, v) {
                    (Axis::Sections, AxisValue::Int(i)) => self.settings.sections.value.set(*i),
                    (Axis::Degree, AxisValue::Int(i)) => self.settings.degree.value.set(*i),
                    (Axis::ControlPoints, AxisValue::Int(i)) => self.settings.control_points.value.set(*i),
                    (Axis::Smoothing, AxisValue::Float(f)) => self.settings.smoothing.value = *f,
                    _ => {}
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // Fit all airfoils, Fit the selected airfoils (spec 19.18)

    /// The airfoils of the project in the order the log lists their
    /// folders (as the Rows and the Columns views sort them, also while
    /// the Chart shows runs); those the filters hide after them, in the
    /// project's order.
    pub(crate) fn airfoils_in_log_order(&mut self) -> Vec<AirfoilKey> {
        let chart = std::mem::replace(&mut self.explorer.chart, false);
        let mut order: Vec<AirfoilKey> = self.build_rows().rows.iter().filter_map(|(row, _)| row.airfoil()).collect();
        self.explorer.chart = chart;
        let listed: HashSet<AirfoilKey> = order.iter().copied().collect();
        order.extend(self.projects.airfoils().iter().map(|a| a.key).filter(|k| !listed.contains(k)));
        order
    }

    /// The airfoils of the selected rows, each once: a run's and a
    /// search's airfoil, an airfoil's row itself.
    pub(crate) fn selected_airfoils(&self) -> BTreeSet<AirfoilKey> {
        let p = &self.projects;
        p.selected
            .iter()
            .filter_map(|row| match *row {
                Row::Run(n) => p.run(n).map(|r| r.airfoil),
                Row::Search(s) => p.search(s).map(|s| s.airfoil),
                Row::Airfoil(key) => Some(key),
            })
            .collect()
    }

    /// Why Fit all cannot start now: a fit runs, there is no project, or
    /// it holds one airfoil (Fit spline fits that).
    pub(crate) fn fit_all_why_not(&self) -> Option<&'static str> {
        if self.fitting() {
            return Some(crate::app::BUSY);
        }
        match self.projects.airfoils().len() {
            0 => Some(crate::app::NO_PROJECT),
            1 => Some("The project holds one airfoil"),
            _ => None,
        }
    }

    /// Why Fit the selected airfoils cannot start now: as Fit all, or
    /// nothing is selected.
    pub(crate) fn fit_selected_why_not(&self) -> Option<&'static str> {
        self.fit_all_why_not().or_else(|| self.projects.selected.is_empty().then_some("Select runs or airfoils in the log first"))
    }

    /// Fit all's menu item: "Fit all 3 airfoils" (the access key marked).
    pub(crate) fn fit_all_label(&self) -> String {
        match self.projects.airfoils().len() {
            n @ 2.. => format!("Fit &all {} airfoils", grouped(n)),
            _ => "Fit &all airfoils".into(),
        }
    }

    /// Fit the selected airfoils' menu item: "Fit the 2 selected airfoils".
    pub(crate) fn fit_selected_label(&self) -> String {
        match self.selected_airfoils().len() {
            0 => "Fit the &selected airfoils".into(),
            1 => "Fit the 1 &selected airfoil".into(),
            k => format!("Fit the {} &selected airfoils", grouped(k)),
        }
    }

    /// Fit all (`selected` false) or Fit the selected airfoils: one job
    /// over the airfoils in the log's order, each fitted with the sidebar's
    /// settings as Fit spline would fit it on screen (cut by the Sections
    /// value, its automatic tolerance from its own points where Auto is
    /// checked), each result added as Fit spline adds it; with a sweep on,
    /// each airfoil gets the whole sweep. The airfoil being fitted shows in
    /// the plots with the live preview; the log follows the runs.
    pub fn fit_airfoils(&mut self, selected: bool) {
        let why_not = if selected { self.fit_selected_why_not() } else { self.fit_all_why_not() };
        if let Some(why) = why_not {
            return self.set_status(why);
        }
        let (base, opt) = match (self.settings.spline_config(), self.settings.optimization_config()) {
            (Ok(c), Ok(o)) => (c, o),
            (Err(e), _) | (_, Err(e)) => return self.fail(settings_words(&e.0)),
        };
        let mut keys = self.airfoils_in_log_order();
        if selected {
            let chosen = self.selected_airfoils();
            keys.retain(|k| chosen.contains(k));
        }
        let combos = if self.settings.sweeping() {
            let (combos, _) = crate::settings::sweep_fits(&base, &opt, &sweep_axes(&self.settings));
            if combos.is_empty() {
                return self.fail("Every combination of the sweep has too few control points for its degree and junctions");
            }
            combos
        } else {
            vec![Vec::new()]
        };
        let auto = opt.tolerance.is_some() && self.settings.auto_tolerance;
        let all = Airfoils {
            keys,
            index: 0,
            step: 0,
            combos,
            base,
            opt,
            auto,
            current: None,
            failed_here: false,
            steps_done: 0,
            done: 0,
            failed: 0,
            cancelled: false,
            best_shown: None,
            last: None,
            started: Instant::now(),
            first_message: self.messages.next_number(),
        };
        // The log follows the runs it adds, and so does the chart.
        self.explorer.follow.start();
        self.comparison.view.autoscale();
        self.next_airfoil_step(Box::new(all));
    }

    /// Starts the next fit of the job: the next step of the airfoil being
    /// fitted, else the first of the next airfoil; its end where none is
    /// left or it was cancelled. A step whose airfoil cannot be cut as its
    /// settings cut it fails, said in the message log.
    fn next_airfoil_step(&mut self, mut all: Box<Airfoils>) {
        loop {
            if all.cancelled || all.index >= all.keys.len() {
                return self.finish_airfoils(*all);
            }
            if all.current.is_none() {
                let key = all.keys[all.index];
                let Some(outline) = self.projects.file.as_ref().and_then(|f| f.airfoil(key)).map(|a| a.outline.clone()) else {
                    // Not in the project any more: nothing to fit.
                    all.steps_done += all.combos.len();
                    all.index += 1;
                    continue;
                };
                self.show_progress(format!("[{}/{}] Fitting {}...", all.index + 1, all.keys.len(), outline.display_name()));
                let mut opt = all.opt.clone();
                if all.auto {
                    let (tolerance, _) = spline_airfoil_designer::analysis::default_tolerance_and_source(&outline.coordinates, outline.precision);
                    opt.tolerance = Some(tolerance.max(1e-9));
                }
                self.main_plot.set_data(&outline.coordinates);
                (all.current, all.step, all.failed_here) = (Some((outline, opt)), 0, false);
            }
            if all.step >= all.combos.len() {
                all.done += 1;
                all.failed += usize::from(all.failed_here);
                all.current = None;
                all.index += 1;
                continue;
            }
            let (outline, opt) = all.current.as_ref().expect("an airfoil being fitted");
            let combo = &all.combos[all.step];
            let (config, opt) = combination_configs(&all.base, opt, combo);
            match outline.cut(config.split()) {
                Ok(airfoil) => {
                    self.main_plot.clear_items();
                    self.loss.reset();
                    let live = Live::new(airfoil.display_name(), self.live_mode);
                    let job = FitJob::start(config, opt, airfoil, live);
                    self.running = Some(Running::Airfoils(job, all));
                    return;
                }
                Err(e) => {
                    let words = cut_words(outline.display_name(), &e.0);
                    let words = if all.sweeping() { format!("{}: {words}", sweep_words(combo)) } else { words };
                    self.log_error(words);
                    all.failed_here = true;
                    all.step += 1;
                    all.steps_done += 1;
                }
            }
        }
    }

    /// A fit of the job ended: its run (or search) is added to its airfoil
    /// as Fit spline adds one, and the next starts. A cancelled fit is kept
    /// as Fit spline keeps one, and ends the job.
    fn finish_airfoil_step(&mut self, job: &mut FitJob, mut all: Box<Airfoils>) {
        let log = job.live.log();
        self.loss.set_data(log.history().collect());
        let key = all.keys[all.index];
        let name = all.name().to_string();
        let combo = all.combos[all.step].clone();
        all.step += 1;
        all.steps_done += 1;
        let what = if all.sweeping() { format!("{name}, {}", sweep_words(&combo)) } else { name };
        // Cancel ends the job with the fit that runs, whenever in that fit
        // it came.
        let stopped = job.live.cancelled();
        match job.join() {
            Err(_) if stopped => {}
            Err(e) => {
                eprintln!("The fit of {what} failed: {e}");
                all.failed_here = true;
                self.log_error(format!("{what}: {}", lower_first(&e.to_string())));
            }
            Ok(outcome) => {
                let history: Vec<IterationRecord> =
                    log.history().map(|(i, t, e)| IterationRecord { iteration: i, error: e, elapsed_seconds: t }).collect();
                let added = if outcome.raw.search.is_some() {
                    self.add_search(key, job, &outcome, &history, false)
                } else {
                    self.add_run(key, &job.config, &job.options, Some(job.cut.clone()), outcome.fit.clone(), history, false)
                };
                match added {
                    // Fitted, but not kept.
                    Err(e) => {
                        all.failed_here = true;
                        self.log_error(format!("{what}: {}", lower_first(&e.0)));
                    }
                    Ok(_) if outcome.cancelled => {}
                    Ok(_) => {
                        all.last = Some(key);
                        self.main_plot.show_curves(outcome.fit.curves(), false);
                        // The airfoil on screen shows its best fit at the end.
                        let rms = outcome.fit.rms_deviation();
                        if self.projects.of_current(key) && all.best_shown.is_none_or(|(best, _)| rms < best) {
                            all.best_shown = Some((rms, self.projects.shown_run));
                        }
                    }
                }
                all.cancelled |= outcome.cancelled;
                // The chart, where the log shows it, takes in each run as it
                // comes (its range following unless the user moved it); else
                // the runs are plotted once, at the end.
                if self.explorer.chart {
                    self.explorer.forget_points();
                    self.refresh_comparison();
                }
            }
        }
        all.cancelled |= stopped;
        self.next_airfoil_step(all);
    }

    /// The job's end, in its own words: "Fitted 3 airfoils in 1.20 s",
    /// "Fitted 2 airfoils in 1.20 s (1 failed). The message log lists
    /// them.", "Cancelled after 0.80 s: 1 of 3 airfoils fitted". The
    /// airfoil that was on screen shows again, with its new run (with a
    /// sweep, its best).
    fn finish_airfoils(&mut self, all: Airfoils) {
        let duration = format_duration(all.started.elapsed().as_secs_f64());
        let mut status = if all.cancelled {
            format!("Cancelled after {duration}: {} of {} fitted", grouped(all.fitted()), format_count(all.keys.len(), "airfoil"))
        } else {
            format!("Fitted {} in {duration}", format_count(all.fitted(), "airfoil"))
        };
        if all.failed > 0 {
            status += &format!(" ({} failed)", grouped(all.failed));
            let words = self.failures_words(all.failed, all.first_message);
            self.fail_after_logged(format!("{status}. {words}"));
        } else {
            self.set_status(status);
            if !all.cancelled {
                crate::chime::completion();
            }
        }
        // The runs it added show in the runs plot.
        self.explorer.forget_points();
        self.refresh_comparison();
        match &self.airfoil {
            Some(a) => {
                if let Some((_, Some(run))) = all.best_shown {
                    self.projects.shown_run = Some(run);
                }
                let coords = a.coordinates.clone();
                self.main_plot.set_data(&coords);
                match self.projects.shown().cloned() {
                    Some(run) => self.show_run(&run),
                    None => self.show_current_fit(),
                }
            }
            // None was: the last one fitted shows.
            None => match all.last.and_then(|key| self.projects.last_run_of(key).cloned()) {
                Some(run) => self.show_run(&run),
                None => self.main_plot.set_data(&[]),
            },
        }
        self.explorer.follow.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library's words of a rule the settings column keeps reach the
    /// user as the column says them.
    #[test]
    fn settings_errors_are_said_in_the_columns_words() {
        assert_eq!(settings_words("G3 continuity requires degree >= 3, got 2"), "G3 needs degree 3 or more. Raise the degree, or choose G2 or lower.");
        assert_eq!(settings_words("C2 continuity requires degree >= 2"), "C2 needs degree 2 or more. Raise the degree, or choose C1 or lower.");
        assert_eq!(settings_words("num_sections must be >= 1, got 0"), "Sections must be 1 or more");
        assert_eq!(settings_words("tolerance must be positive, got 0"), "The tolerance must be above 0. Type a value such as 1e-5, or check Auto.");
        assert_eq!(settings_words("min_knot_gap must be between 0 and 0.5, got 0.7"), "Knot spacing must be between 0 and 0.5 of a section");
        assert_eq!(settings_words("A Bezier curve of degree 5 has 6 control points, got 8"), "A Bézier section of degree 5 has 6 control points, not 8");
        assert_eq!(settings_words("Something else"), "These settings cannot be fitted: something else");
        assert_eq!(
            cut_words("naca2412", "Need at least 11 points for 10 sections, got 9"),
            "naca2412 has 9 points, too few for 10 sections. Lower Sections to 8 or fewer."
        );
    }
}
