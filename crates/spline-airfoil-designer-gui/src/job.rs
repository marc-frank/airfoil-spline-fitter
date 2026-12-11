//! Fits on a worker thread with a live preview the window polls.
//!
//! The worker never touches the window. It records the error history,
//! publishes the latest curves, and, in the Detailed live
//! mode, waits until the window has drawn each step.
//!
//! In the browser the worker is a web worker (crates/spline-airfoil-designer-worker):
//! the fit goes to it as a message and its updates and result come back as
//! messages, which the window feeds through the same monitor each frame.
//! One worker is kept between fits (starting one takes 30 to 300 ms, as
//! long as a fit), started with the page. A web worker cannot be asked to
//! stop, so Cancel ends it, keeps the last step it reported and starts the
//! next one. The Detailed mode cannot hold the worker at each
//! step there and draws as often as it can.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::JoinHandle;
use std::time::Duration;
use web_time::Instant;

use spline_airfoil_designer::analysis::{fit_report_for, Report};
use spline_airfoil_designer::geometry::{AirfoilData, Cut};
use spline_airfoil_designer::models::{FitResult, OptimizationConfig, SplineConfig};
#[cfg(not(target_arch = "wasm32"))]
use spline_airfoil_designer::optimize::run_optimization;
use spline_airfoil_designer::optimize::{Monitor, RawResult, Update, UpdateKind};
use spline_airfoil_designer::run_log::ErrorLog;
use spline_airfoil_designer::{Result, Vec2};

/// How often the plots follow a running fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiveMode {
    /// Only at the end.
    Minimal,
    /// Once a second.
    #[default]
    Moderate,
    /// Every iteration (slower).
    Detailed,
}

impl LiveMode {
    pub const ALL: [LiveMode; 3] = [Self::Minimal, Self::Moderate, Self::Detailed];
    pub const LABELS: [&'static str; 3] = ["Minimal", "Moderate", "Detailed"];
}

const MODERATE_INTERVAL: Duration = Duration::from_secs(1);

/// The curves of the latest step.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub control_points: Vec<Vec<Vec2>>,
    pub knots: Vec<Vec<f64>>,
    pub degree: usize,
}

/// A finished fit of a tolerance search: its control points per section
/// and its value of the tolerance's metric.
#[derive(Debug, Clone, PartialEq)]
pub struct Refit {
    pub counts: Vec<usize>,
    pub error: f64,
}

impl Refit {
    /// Its point in the runs plot, `[control points, error]`: the control
    /// points as the table's column plots them, the most of any section.
    pub fn point(&self) -> [f64; 2] {
        [self.counts.iter().copied().max().unwrap_or(0) as f64, self.error]
    }
}

/// What the worker shares with the window.
#[derive(Default)]
struct Published {
    preview: Option<Preview>,
    fresh: bool,
    drawn: bool,
}

/// State shared between the window and a running fit.
pub struct Live {
    pub cancel: AtomicBool,
    mode: AtomicUsize,
    log: Mutex<ErrorLog>,
    published: Mutex<Published>,
    drawn: Condvar,
    /// The finished fits of a tolerance search.
    refits: Mutex<Vec<Refit>>,
    /// Evaluations of the fit running (of a search's, the one it is on).
    evaluations: AtomicUsize,
}

impl Live {
    pub fn new(run_name: &str, mode: LiveMode) -> Arc<Self> {
        Arc::new(Live {
            cancel: AtomicBool::new(false),
            mode: AtomicUsize::new(mode as usize),
            log: Mutex::new(ErrorLog::new(run_name)),
            published: Mutex::new(Published::default()),
            drawn: Condvar::new(),
            refits: Mutex::new(Vec::new()),
            evaluations: AtomicUsize::new(0),
        })
    }

    pub fn set_mode(&self, mode: LiveMode) {
        self.mode.store(mode as usize, Ordering::Relaxed);
    }

    pub(crate) fn mode(&self) -> LiveMode {
        LiveMode::ALL[self.mode.load(Ordering::Relaxed)]
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// The finished refits so far.
    pub fn refits(&self) -> Vec<Refit> {
        self.refits.lock().unwrap().clone()
    }

    /// How many evaluations the fit running has taken so far.
    pub fn evaluations(&self) -> usize {
        self.evaluations.load(Ordering::Relaxed)
    }

    /// The error history: `(iteration, seconds, error)`.
    pub fn history(&self) -> Vec<(usize, f64, f64)> {
        self.log.lock().unwrap().history().collect()
    }

    pub fn log(&self) -> ErrorLog {
        self.log.lock().unwrap().clone()
    }

    /// The latest step if it is new, marking it taken.
    fn take(&self) -> Option<Option<Preview>> {
        let mut p = self.published.lock().unwrap();
        if !p.fresh {
            return None;
        }
        p.fresh = false;
        Some(p.preview.clone())
    }

    /// Releases a worker waiting for the drawing of its step.
    fn mark_drawn(&self) {
        self.published.lock().unwrap().drawn = true;
        self.drawn.notify_all();
    }
}

/// The monitor a worker hands to the optimizer.
struct Progress {
    live: Arc<Live>,
    start: Instant,
    iteration: usize,
}

impl Monitor for Progress {
    fn update(&mut self, u: &Update) -> bool {
        if self.live.cancelled() {
            return true;
        }
        if u.kind == UpdateKind::Refit {
            let counts = u.control_points.iter().map(Vec::len).collect();
            self.live.refits.lock().unwrap().push(Refit { counts, error: u.error });
            return false;
        }
        self.iteration += 1;
        self.live.evaluations.store(u.evaluations, Ordering::Relaxed);
        let elapsed = self.start.elapsed().as_secs_f64();
        self.live.log.lock().unwrap().log(self.iteration, u.evaluations, u.error, elapsed);
        let preview = Preview { control_points: u.control_points.to_vec(), knots: u.knots.to_vec(), degree: u.degree };
        let mut p = self.live.published.lock().unwrap();
        *p = Published { preview: Some(preview), fresh: true, drawn: false };
        if self.live.mode() == LiveMode::Detailed && !cfg!(target_arch = "wasm32") {
            while !p.drawn {
                let (guard, _) = self.live.drawn.wait_timeout(p, Duration::from_millis(50)).unwrap();
                p = guard;
                if self.live.cancelled() {
                    return true;
                }
            }
        }
        false
    }
}

/// What a finished fit hands back.
pub struct Outcome {
    pub raw: RawResult,
    pub fit: FitResult,
    /// The earlier fits of a tolerance search, each with its report.
    pub earlier: Vec<FitResult>,
    pub cancelled: bool,
    pub elapsed: f64,
}

/// The browser: starts the fitting worker, so the first fit finds it ready.
#[cfg(target_arch = "wasm32")]
pub fn warm() {
    browser::warm();
}

/// A fit running on a worker thread.
pub struct FitJob {
    pub live: Arc<Live>,
    pub config: SplineConfig,
    pub options: OptimizationConfig,
    /// Where the outline was cut for the fit: the run keeps it.
    pub cut: Cut,
    /// The airfoil's name, as its messages say it.
    pub name: String,
    /// The control points each section gets, of a fixed-count fit (a
    /// section at a corner takes of the count what its points determine).
    pub counts: Option<Vec<usize>>,
    #[cfg(not(target_arch = "wasm32"))]
    handle: Option<JoinHandle<Result<Outcome>>>,
    #[cfg(target_arch = "wasm32")]
    handle: Option<browser::WorkerFit>,
    last_draw: Option<Instant>,
    /// Refits of a tolerance search already in the runs plot.
    pub shown_refits: usize,
}

impl FitJob {
    /// Starts fitting `airfoil`. How far it is shows in the Fit area
    /// (`Running::progress`), not on the status line.
    pub fn start(config: SplineConfig, options: OptimizationConfig, airfoil: AirfoilData, live: Arc<Live>) -> Self {
        let monitor = Progress { live: live.clone(), start: Instant::now(), iteration: 0 };
        let cut = airfoil.cut();
        let name = airfoil.display_name().to_string();
        let counts = options.tolerance.is_none().then(|| spline_airfoil_designer::optimize::fitted_counts(&config, &options, &airfoil).ok()).flatten();
        let (c, o, a) = (config.clone(), options.clone(), airfoil);
        #[cfg(not(target_arch = "wasm32"))]
        let handle = std::thread::Builder::new()
            .name("spline-airfoil-designer-work".into())
            .spawn(move || work(c, o, a, monitor))
            .expect("the worker thread starts");
        #[cfg(target_arch = "wasm32")]
        let handle = browser::WorkerFit::start(c, o, a, monitor);
        FitJob { live, config, options, cut, name, counts, handle: Some(handle), last_draw: None, shown_refits: 0 }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn finished(&self) -> bool {
        self.handle.as_ref().is_none_or(|h| h.is_finished())
    }

    /// The browser: takes what the worker sent; true once it has finished
    /// (or was ended by Cancel).
    #[cfg(target_arch = "wasm32")]
    pub fn finished(&self) -> bool {
        self.handle.as_ref().is_none_or(|h| h.poll())
    }

    #[cfg(target_arch = "wasm32")]
    pub fn join(&mut self) -> Result<Outcome> {
        let handle = self.handle.take().expect("joined once");
        handle.poll();
        handle.take().unwrap_or_else(|| Err(spline_airfoil_designer::Error::new("the fit stopped unexpectedly")))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn join(&mut self) -> Result<Outcome> {
        let handle = self.handle.take().expect("joined once");
        self.live.mark_drawn();
        match handle.join() {
            Ok(result) => result,
            Err(panic) => {
                let message = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
                Err(spline_airfoil_designer::Error::new(message.unwrap_or_else(|| "the fit stopped unexpectedly".into())))
            }
        }
    }

    /// The window's tick: a preview to draw, if due.
    pub fn tick(&mut self, mode: LiveMode) -> Option<Preview> {
        let preview = self.live.take()?;
        let now = Instant::now();
        let due = match mode {
            LiveMode::Detailed => true,
            LiveMode::Moderate => self.last_draw.is_none_or(|t| now - t >= MODERATE_INTERVAL),
            LiveMode::Minimal => false,
        };
        self.live.mark_drawn();
        if due {
            self.last_draw = Some(now);
            return preview;
        }
        None
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn work(config: SplineConfig, options: OptimizationConfig, airfoil: AirfoilData, mut monitor: Progress) -> Result<Outcome> {
    let start = Instant::now();
    let raw = run_optimization(&config, &options, &airfoil, &mut monitor)?;
    let cancelled = monitor.live.cancelled();
    outcome(&options, &airfoil, raw, None, start.elapsed().as_secs_f64(), cancelled)
}

/// A finished fit with its report (and its earlier fits' reports): those
/// measured where it ran (`measured`, the browser's worker's, one for the
/// fit and each earlier fit), else measured here, on its thread. What a
/// report echoes of the fit and its settings is filled here
/// ([`spline_airfoil_designer::analysis::Report::echo`]).
fn outcome(options: &OptimizationConfig, airfoil: &AirfoilData, raw: RawResult, measured: Option<Vec<Report>>, elapsed: f64, cancelled: bool) -> Result<Outcome> {
    let mut measured = measured.filter(|m| m.len() == 1 + raw.earlier.len()).map(Vec::into_iter);
    let mut fit_of = |r: &RawResult, elapsed: f64, cancelled: bool| -> Result<FitResult> {
        let mut fit = r.fit_result(elapsed, cancelled)?;
        let report = match measured.as_mut().and_then(Iterator::next) {
            Some(mut report) => {
                report.echo(&fit, Some(airfoil.precision), airfoil.chord_frame().length, options.tolerance, options.tolerance_metric);
                report
            }
            None => fit_report_for(&airfoil.sections, &fit, Some(airfoil.precision), options.tolerance, options.tolerance_metric),
        };
        fit.report = Some(report);
        Ok(fit)
    };
    let fit = fit_of(&raw, elapsed, cancelled)?;
    let earlier = raw.earlier.iter().map(|r| fit_of(r, r.seconds.unwrap_or(0.0), false)).collect::<Result<_>>()?;
    Ok(Outcome { raw, fit, earlier, cancelled, elapsed })
}

/// The browser's fit: a web worker and what it sent so far.
#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use std::rc::Rc;

    use spline_airfoil_designer::project::wire::{self, Message};
    use wasm_bindgen::prelude::*;

    use super::*;

    /// A fitting worker (crates/spline-airfoil-designer-worker, built by Trunk next to
    /// the page) and what it sent. It answers one fit after another.
    struct Line {
        worker: web_sys::Worker,
        channel: Rc<RefCell<Channel>>,
        _listeners: [Closure<dyn FnMut(web_sys::MessageEvent)>; 2],
    }

    #[derive(Default)]
    struct Channel {
        /// It said `ready`: it listens.
        ready: bool,
        /// A fit to give it once it listens.
        request: Option<String>,
        inbox: Vec<String>,
        /// It ended with an error: not to be used again.
        failed: bool,
    }

    thread_local! {
        /// The worker waiting for the next fit.
        static IDLE: RefCell<Option<Line>> = const { RefCell::new(None) };
    }

    /// Starts the worker that the next fit takes, unless one waits already.
    pub fn warm() {
        if IDLE.with(|idle| idle.borrow().is_none()) {
            if let Ok(line) = Line::open() {
                IDLE.with(|idle| *idle.borrow_mut() = Some(line));
            }
        }
    }

    impl Line {
        fn open() -> std::result::Result<Line, JsValue> {
            let worker = web_sys::Worker::new("./fit-worker_loader.js")?;
            let channel: Rc<RefCell<Channel>> = Rc::default();
            let (sender, c) = (worker.clone(), channel.clone());
            let onmessage = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |event: web_sys::MessageEvent| {
                let text = event.data().as_string().unwrap_or_default();
                let mut c = c.borrow_mut();
                if text == "ready" {
                    c.ready = true;
                    if let Some(request) = c.request.take() {
                        let _ = sender.post_message(&JsValue::from_str(&request));
                    }
                } else {
                    c.inbox.push(text);
                    drop(c);
                    crate::web::repaint();
                    crate::web::follow_job_while_hidden();
                }
            });
            let c = channel.clone();
            let onerror = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_| {
                let error: Result<wire::Finished> = Err(spline_airfoil_designer::Error::new("the fit stopped unexpectedly"));
                let mut c = c.borrow_mut();
                c.failed = true;
                c.inbox.push(wire::done(&error));
                crate::web::repaint();
            });
            worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
            worker.set_onerror(Some(onerror.as_ref().unchecked_ref()));
            Ok(Line { worker, channel, _listeners: [onmessage, onerror] })
        }

        /// Gives it a fit: now, or once it listens.
        fn fit(&self, request: String) {
            let mut c = self.channel.borrow_mut();
            c.inbox.clear();
            if c.ready {
                let _ = self.worker.post_message(&JsValue::from_str(&request));
            } else {
                c.request = Some(request);
            }
        }
    }

    pub struct WorkerFit {
        /// The worker while it fits; `None` once it has answered (it then
        /// waits for the next fit) or was ended.
        line: RefCell<Option<Line>>,
        state: RefCell<State>,
    }

    struct State {
        monitor: Progress,
        options: OptimizationConfig,
        airfoil: AirfoilData,
        arrived: wire::Arrived,
        done: Option<Result<Outcome>>,
    }

    impl WorkerFit {
        /// Gives the fit to the waiting worker, or to a new one.
        pub fn start(config: SplineConfig, options: OptimizationConfig, airfoil: AirfoilData, monitor: Progress) -> Self {
            let request = wire::request(&config, &options, &airfoil);
            let mut state = State { monitor, options, airfoil, arrived: wire::Arrived::default(), done: None };
            let waiting = IDLE.with(|idle| idle.borrow_mut().take()).filter(|line| !line.channel.borrow().failed);
            let line = match waiting.map_or_else(Line::open, Ok) {
                Ok(line) => {
                    line.fit(request);
                    Some(line)
                }
                Err(e) => {
                    state.done = Some(Err(spline_airfoil_designer::Error::new(format!("the fitting worker did not start: {e:?}"))));
                    None
                }
            };
            WorkerFit { line: RefCell::new(line), state: RefCell::new(state) }
        }

        /// The worker has answered: it waits for the next fit.
        fn release(&self) {
            if let Some(line) = self.line.borrow_mut().take() {
                if line.channel.borrow().failed {
                    line.worker.terminate();
                    warm();
                } else {
                    IDLE.with(|idle| {
                        if let Some(other) = idle.borrow_mut().replace(line) {
                            other.worker.terminate();
                        }
                    });
                }
            }
        }

        /// Ends the worker mid-fit and starts the next one.
        fn end(&self) {
            if let Some(line) = self.line.borrow_mut().take() {
                line.worker.terminate();
                warm();
            }
        }

        /// Feeds what arrived through the monitor; true once finished.
        pub fn poll(&self) -> bool {
            let mut s = self.state.borrow_mut();
            let messages: Vec<String> = self.line.borrow().as_ref().map(|line| std::mem::take(&mut line.channel.borrow_mut().inbox)).unwrap_or_default();
            let mut answered = false;
            for text in messages {
                if s.done.is_some() {
                    break;
                }
                match wire::parse(&text) {
                    Ok(Message::Update(u)) => {
                        // Updates between two drawings carry no curves: the
                        // last ones hold, with their degree.
                        let u = s.arrived.take(u);
                        s.monitor.update(&u.as_update());
                    }
                    Ok(Message::Done(result)) => {
                        let elapsed = s.monitor.start.elapsed().as_secs_f64();
                        let done = result
                            .map_err(spline_airfoil_designer::Error::new)
                            .and_then(|f| outcome(&s.options, &s.airfoil, f.raw, Some(f.reports), elapsed, false));
                        s.done = Some(done);
                        answered = true;
                    }
                    Err(e) => s.done = Some(Err(e)),
                }
            }
            if answered {
                self.release();
            } else if s.done.is_some() {
                // An answer that could not be read: not a worker to keep.
                self.end();
            }
            if s.done.is_none() && s.monitor.live.cancelled() {
                // Cancel: end the worker and keep its last step, the last
                // that came whole: its curves with their own numbers.
                self.end();
                let elapsed = s.monitor.start.elapsed().as_secs_f64();
                let done = match s.arrived.last_step() {
                    None => Err(spline_airfoil_designer::Error::new("cancelled before the first step")),
                    Some(u) => {
                        let raw = RawResult {
                            section_control_points: u.control_points.clone(),
                            degree: u.degree,
                            section_knots: Some(u.knots.clone()),
                            error: u.error,
                            rms_error: u.error,
                            iterations: s.monitor.iteration,
                            evaluations: u.evaluations,
                            success: false,
                            // What the library says of a fit stopped on
                            // the desktop, so a cancelled run holds the same
                            // on either.
                            message: spline_airfoil_designer::bspline_varpro::STOPPED.into(),
                            seconds: None,
                            earlier: vec![],
                            search: None,
                        };
                        outcome(&s.options, &s.airfoil, raw, None, elapsed, true)
                    }
                };
                s.done = Some(done);
            }
            s.done.is_some()
        }

        pub fn take(&self) -> Option<Result<Outcome>> {
            self.state.borrow_mut().done.take()
        }
    }

    impl Drop for WorkerFit {
        fn drop(&mut self) {
            // Still fitting: nobody waits for the answer.
            self.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A search's step is published with the control points of each
    /// section, which the live curve draws; its refits are counted for the
    /// runs plot. How far it is shows in the Fit area, not as text.
    #[test]
    fn a_tolerance_search_publishes_its_control_points() {
        let live = Live::new("test", LiveMode::Moderate);
        let mut progress = Progress { live: live.clone(), start: Instant::now(), iteration: 0 };
        let points = |n| vec![Vec2::new(0.0, 0.0); n];
        let mut update = |sections: Vec<Vec<Vec2>>, kind| {
            let u = Update { kind, control_points: &sections, knots: &[], degree: 5, error: 1e-4, evaluations: 3 };
            assert!(!progress.update(&u));
            live.take().flatten().map(|p| p.control_points.iter().map(Vec::len).collect::<Vec<_>>())
        };
        assert_eq!(update(vec![points(23)], UpdateKind::Evaluation), Some(vec![23]));
        assert_eq!(update(vec![points(10), points(12)], UpdateKind::Evaluation), Some(vec![10, 12]));
        assert_eq!(update(vec![points(11), points(11)], UpdateKind::Refit), None, "a refit is no step to draw");
        // Each section's control points: in the runs plot the most of any.
        assert_eq!(update(vec![points(13), points(12)], UpdateKind::Refit), None);
        let refits = live.refits();
        assert_eq!(refits.iter().map(|r| r.counts.clone()).collect::<Vec<_>>(), [vec![11, 11], vec![13, 12]]);
        assert_eq!(refits.iter().map(Refit::point).collect::<Vec<_>>(), [[11.0, 1e-4], [13.0, 1e-4]]);
        assert_eq!(live.evaluations(), 3);
    }
}
