//! Measuring in the background what the runs of a project lack.
//!
//! A run's report keeps every measure it was fitted with, and a project file
//! keeps them all, so a project of this version opens with nothing to
//! measure. One of an older file may lack some (the inflections, the
//! junctions' sizes, the worst point), and the import of formats 1 and 2,
//! and the reading of format 3.0, leave out the curvature measures and the
//! shape, which they took otherwise ([`spline_airfoil_designer::project`]'s import and
//! format 3's reader). The log sorts and filters by them, so they are
//! measured once the project is open (from its third frame, so its first
//! are drawn as fast as without), without holding the window: first the
//! curvature measures of every run that lacks them (a few milliseconds a
//! run), then the shapes (some 15). Each pass's measures go into the
//! project when the pass ends, and every few seconds during the long one,
//! so the log is rebuilt a few times at most. They do not make the project
//! unsaved: a save keeps them, else the next opening measures them again.
//! The report of a run shown meanwhile measures what it lacks itself
//! (crate::report).
//!
//! The measuring works on copies of what it measures (each run's curve and
//! report), not on the project's runs: those stay the project's alone, so
//! the window gives each its measures in place, without copying it (a run
//! with its loss history is large, and a library has thousands). A run
//! deleted before its measures came gets them where it waits to be
//! restored (Edit > Restore deleted runs).
//!
//! On the desktop the measuring runs on threads of its own, as many as the
//! processor has cores less one (not its hardware threads), so that the
//! window keeps a core of its own: with a measuring thread on every hardware
//! thread but one, the window shared a core with one. A priority below the
//! window's was tried and left out: beside another busy program it made the
//! library's measuring three times as long (267 s against 86 s) and spared
//! only the one long frame, 0.5 s against 0.9 s. In the browser, which has
//! no threads here, the window measures a few runs each frame, as long as
//! the frame's share allows.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use web_time::Instant;

use spline_airfoil_designer::analysis::{Adopted, Report};
use spline_airfoil_designer::project::{AirfoilKey, ProjectAirfoil, ProjectFile, Run};
use spline_airfoil_designer::BSpline;

/// How often the long pass gives what it measured so far to the project.
const DELIVER_EVERY: Duration = Duration::from_secs(5);

/// How many frames the window draws before the measuring begins: the
/// opened project's first frames (its log made, its first run shown) are
/// not slowed by it.
const FRAMES_BEFORE: u8 = 3;

/// In the browser, how long a frame measures at most (it measures one run
/// at least).
#[cfg(target_arch = "wasm32")]
const FRAME_SHARE: Duration = Duration::from_millis(6);

/// A run to measure, as it was when the measuring began: its number, its
/// airfoil and its curve, which tell it from a run fitted again since, its
/// report, and its airfoil's points. Copied from the run, not shared with
/// it (see the module's description).
struct Item {
    number: u32,
    airfoil: AirfoilKey,
    points: Arc<ProjectAirfoil>,
    degree: usize,
    curves: Vec<BSpline>,
    report: Report,
}

impl Item {
    fn of(run: &Run, airfoil: Arc<ProjectAirfoil>) -> Option<Self> {
        Some(Item {
            number: run.number,
            airfoil: run.airfoil,
            points: airfoil,
            degree: run.result.degree,
            curves: run.result.curves(),
            report: run.result.report.clone()?,
        })
    }

    /// Whether `run` is the run it was copied from, its curve as it was:
    /// one fitted again since is not.
    fn is(&self, run: &Run) -> bool {
        let r = &run.result;
        run.number == self.number
            && run.airfoil == self.airfoil
            && r.degree == self.degree
            && r.section_control_points.len() == self.curves.len()
            && r.section_knots.len() == self.curves.len()
            && self.curves.iter().zip(&r.section_control_points).zip(&r.section_knots).all(|((c, p), k)| c.control_points == *p && c.knots == *k)
    }
}

/// What the measuring shares between its threads and the window.
struct Work {
    items: Vec<Item>,
    /// The next task: below `items.len()` the curvature measures of that
    /// item, from there on the shape of the item that many after it.
    next: AtomicUsize,
    /// The tasks done of each pass.
    finished: [AtomicUsize; 2],
    /// Measured, not yet given to the project: each item's report with what
    /// a pass measured in it.
    measured: Mutex<Vec<(usize, Report)>>,
    stop: AtomicBool,
}

impl Work {
    /// Does the next task; false when none is left.
    fn step(&self) -> bool {
        let n = self.items.len();
        let task = self.next.fetch_add(1, Ordering::Relaxed);
        if task >= 2 * n || self.stop.load(Ordering::Relaxed) {
            return false;
        }
        let (pass, i) = (task / n, task % n);
        let item = &self.items[i];
        let lacks = if pass == 0 { item.report.lacks_curvature() } else { item.report.lacks_shape() };
        if lacks {
            let mut report = item.report.clone();
            if pass == 0 {
                report.complete(&item.points.outline.coordinates, &item.curves, item.degree, false);
            } else {
                report.measure_shape(&item.curves);
            }
            self.measured.lock().unwrap().push((i, report));
        }
        self.finished[pass].fetch_add(1, Ordering::Release);
        true
    }

    fn done(&self, pass: usize) -> bool {
        self.finished[pass].load(Ordering::Acquire) >= self.items.len()
    }
}

/// What a poll of the measuring gives: the reports it measured, to give to
/// the project's runs ([`Measuring::adopt`]).
#[must_use]
pub struct Delivery(Vec<(usize, Report)>);

impl Delivery {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The measuring of the runs of a project that lack measures.
pub struct Measuring {
    work: Arc<Work>,
    /// Frames to wait before it begins ([`FRAMES_BEFORE`]); 0 once begun.
    waiting: u8,
    /// The passes whose end was given to the project.
    delivered: [bool; 2],
    last_delivery: Instant,
}

impl Measuring {
    /// The measuring of the runs of `project` that lack measures, to begin
    /// after the window's next few frames ([`Self::poll`]); `None` when
    /// none lacks any.
    pub fn start(project: &ProjectFile) -> Option<Self> {
        let items: Vec<Item> = project
            .runs
            .iter()
            .filter(|r| r.result.report.as_ref().is_some_and(|report| report.lacks_curvature() || report.lacks_shape()))
            .filter_map(|r| Item::of(r, project.airfoils[project.airfoils.binary_search_by_key(&r.airfoil, |a| a.key).ok()?].clone()))
            .collect();
        if items.is_empty() {
            return None;
        }
        let work = Arc::new(Work {
            items,
            next: AtomicUsize::new(0),
            finished: [AtomicUsize::new(0), AtomicUsize::new(0)],
            measured: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false),
        });
        Some(Measuring { work, waiting: FRAMES_BEFORE, delivered: [false; 2], last_delivery: Instant::now() })
    }

    /// Begins: on the desktop its threads start (see the module's
    /// description).
    fn begin(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            for _ in 0..threads().min(self.work.items.len()) {
                let work = self.work.clone();
                let started = std::thread::Builder::new().name("measuring".into()).spawn(move || while work.step() {});
                if started.is_err() {
                    break;
                }
            }
        }
        self.last_delivery = Instant::now();
    }

    /// How many runs it measures.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.work.items.len()
    }

    /// Whether it has begun: until then the window should draw its frames
    /// without waiting.
    pub fn begun(&self) -> bool {
        self.waiting == 0
    }

    /// Whether every pass has ended and been given to the project.
    pub fn finished(&self) -> bool {
        self.delivered == [true; 2]
    }

    /// Called once a frame: counts the frames it waits for, then begins.
    /// Measures on this thread where there are no others (the browser),
    /// within the frame's share; then, at the end of a pass or every few
    /// seconds of the long one, what was measured since the last time.
    pub fn poll(&mut self) -> Delivery {
        if self.waiting > 0 {
            self.waiting -= 1;
            if self.waiting == 0 {
                self.begin();
            }
            return Delivery(Vec::new());
        }
        #[cfg(target_arch = "wasm32")]
        {
            let start = Instant::now();
            while self.work.step() && start.elapsed() < FRAME_SHARE {}
        }
        let ended = [0, 1].map(|pass| self.work.done(pass) && !self.delivered[pass]);
        let due = self.delivered[0] && self.last_delivery.elapsed() >= DELIVER_EVERY;
        if !(ended[0] || ended[1] || due) {
            return Delivery(Vec::new());
        }
        for pass in 0..2 {
            self.delivered[pass] |= ended[pass];
        }
        self.last_delivery = Instant::now();
        Delivery(std::mem::take(&mut *self.work.measured.lock().unwrap()))
    }

    /// Gives the runs the measures `delivery` holds for them, each to the
    /// run it was measured of, its curve as it was (one fitted again since
    /// takes none): of `runs`, the project's (by number), else of `aside`,
    /// the deleted runs that may be restored. Says what they took: the log
    /// of runs shows the curvature measures and the worst point, not the
    /// shape. A run that took nothing the log shows and was moved to another
    /// allocation (as the log's cells, made of it, hold it weakly) goes into
    /// `moved`, with where it was: its cells stay as they are.
    pub fn adopt<'a>(
        &self,
        delivery: Delivery,
        runs: &mut [Arc<Run>],
        aside: impl Iterator<Item = &'a mut Arc<Run>>,
        moved: &mut Vec<(*const Run, Arc<Run>)>,
    ) -> Adopted {
        let mut took = Adopted::default();
        let mut aside: Option<HashMap<u32, &mut Arc<Run>>> = Some(aside.map(|r| (r.number, r)).collect());
        for (i, report) in delivery.0 {
            let item = &self.work.items[i];
            let run = match runs.binary_search_by_key(&item.number, |r| r.number) {
                Ok(k) => Some(&mut runs[k]),
                Err(_) => aside.as_mut().and_then(|a| a.get_mut(&item.number)).map(|r| &mut **r),
            };
            let Some(run) = run.filter(|r| item.is(r) && r.result.report.is_some()) else { continue };
            // The project's run is its own: this changes it in place (or,
            // where the log holds it weakly, moves it, uncopied).
            let was = Arc::as_ptr(run);
            let these = Arc::make_mut(run).result.report.as_mut().expect("has a report").adopt(&report);
            if !these.curvature && Arc::as_ptr(run) != was {
                moved.push((was, run.clone()));
            }
            took.curvature |= these.curvature;
            took.shape |= these.shape;
        }
        took
    }

    /// Waits until every run is measured (the tests), begun at once.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn wait(&mut self) {
        if self.waiting > 0 {
            self.waiting = 0;
            self.begin();
        }
        while !(self.work.done(0) && self.work.done(1)) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Measuring {
    /// Another project is open, or none: the threads stop after the run
    /// they are measuring.
    fn drop(&mut self) {
        self.work.stop.store(true, Ordering::Relaxed);
    }
}

/// How many threads measure: as many as the processor has cores less one
/// (a core is two hardware threads where it has two), one at least.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn threads() -> usize {
    let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
    (physical_cores().unwrap_or(logical).min(logical)).saturating_sub(1).max(1)
}

/// The processor's cores (not its hardware threads), where the system says.
#[cfg(not(target_arch = "wasm32"))]
fn physical_cores() -> Option<usize> {
    #[cfg(windows)]
    {
        windows_cores()
    }
    #[cfg(target_os = "linux")]
    {
        // Each core once: its package and core ids.
        let info = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        let mut cores = std::collections::HashSet::new();
        let (mut package, mut core) = (None, None);
        for line in info.lines().chain([""]) {
            let value = || line.split(':').nth(1).map(|v| v.trim().to_string());
            if line.starts_with("physical id") {
                package = value();
            } else if line.starts_with("core id") {
                core = value();
            } else if line.trim().is_empty() {
                if let (Some(p), Some(c)) = (package.take(), core.take()) {
                    cores.insert((p, c));
                }
            }
        }
        (!cores.is_empty()).then_some(cores.len())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// The cores Windows counts: one record of each, of the processor
/// relationship.
#[cfg(windows)]
fn windows_cores() -> Option<usize> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalProcessorInformationEx(relationship: i32, buffer: *mut u8, length: *mut u32) -> i32;
    }
    // RelationProcessorCore.
    const CORE: i32 = 0;
    let mut length = 0u32;
    // SAFETY: a null buffer asks for the length it needs.
    unsafe { GetLogicalProcessorInformationEx(CORE, std::ptr::null_mut(), &mut length) };
    if length == 0 {
        return None;
    }
    let mut buffer = vec![0u8; length as usize];
    // SAFETY: the buffer is as long as the call said.
    if unsafe { GetLogicalProcessorInformationEx(CORE, buffer.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    // Records of varying size: each starts with its relationship (u32) and
    // its size (u32).
    let (mut at, mut cores) = (0usize, 0usize);
    while at + 8 <= length as usize {
        let size = u32::from_ne_bytes(buffer[at + 4..at + 8].try_into().ok()?) as usize;
        if size == 0 {
            break;
        }
        cores += 1;
        at += size;
    }
    (cores > 0).then_some(cores)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// A project whose runs lack measures (as the import of formats 1 and
    /// 2 leaves them, and the reading of format 3.0) gets them all, as the
    /// fits' own reports have them, in place: no run is copied; a run
    /// fitted again meanwhile keeps its own; a run deleted meanwhile gets
    /// them where it waits to be restored; a project that lacks nothing
    /// starts no measuring.
    #[test]
    fn the_runs_get_what_they_lack() {
        let mut h = crate::ui_tests::harness();
        for points in [8, 10, 12] {
            h.state_mut().new_naca_airfoil("2412", 41, true);
            h.run_steps(2);
            h.state_mut().settings.control_points.value.set(points);
            h.run_steps(2);
            h.state_mut().on_fit();
            crate::ui_tests::finish(&mut h);
        }
        let mut project = h.state().projects.file.clone().unwrap();
        drop(h);
        let full: Vec<Report> = project.runs.iter().map(|r| r.result.report.clone().unwrap()).collect();
        assert!(Measuring::start(&project).is_none(), "nothing to measure");
        for run in project.runs.iter_mut() {
            let report = Arc::make_mut(run).result.report.as_mut().unwrap();
            report.fairness = None;
            report.shape = None;
            report.shape_measured = false;
            report.worst_point = None;
        }
        let mut m = Measuring::start(&project).unwrap();
        assert_eq!(m.len(), 3);
        m.wait();
        let measured = m.poll();
        assert!(m.finished());
        // Of the second run fitted again since: its own report stays.
        let mut refit = project.runs[1].as_ref().clone();
        refit.result.section_control_points[0][1].y += 1e-3;
        refit.result.report = Some(Report { fairness: None, ..full[1].clone() });
        project.runs[1] = Arc::new(refit);
        // The third deleted.
        let mut deleted = vec![project.runs.pop().unwrap()];
        let before: Vec<*const Run> = project.runs.iter().chain(&deleted).map(Arc::as_ptr).collect();
        let mut moved = Vec::new();
        assert_eq!(m.adopt(measured, &mut project.runs, deleted.iter_mut(), &mut moved), Adopted { curvature: true, shape: true });
        assert!(moved.is_empty());
        assert_eq!(project.runs[0].result.report.as_ref(), Some(&full[0]));
        assert_eq!(project.runs[1].result.report.as_ref().unwrap().fairness, None);
        assert_eq!(deleted[0].result.report.as_ref(), Some(&full[2]));
        let after: Vec<*const Run> = project.runs.iter().chain(&deleted).map(Arc::as_ptr).collect();
        assert_eq!(before, after, "each run took its measures in place");
    }

    /// The measuring leaves the window a core of its own: fewer threads
    /// than the processor has cores, where it has more than one.
    #[test]
    fn the_measuring_leaves_a_core_to_the_window() {
        let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
        let cores = physical_cores();
        #[cfg(windows)]
        assert!(cores.is_some_and(|c| c >= 1 && c <= logical), "{cores:?} of {logical}");
        let threads = threads();
        assert!(threads >= 1);
        if let Some(c) = cores.filter(|c| *c > 1) {
            assert_eq!(threads, c - 1);
        }
        println!("{threads} measuring threads, {cores:?} cores, {logical} hardware threads");
    }
}
