//! The import of project files of formats 1 and 2 into the project of
//! format 3 ([`super::ProjectFile`]).
//!
//! The reader of release 0.2 (`legacy`) reads such a file as it always has,
//! with all its migrations, except that it leaves each run's settings as
//! they were set and leaves alone what the import repairs. The import then
//! builds the project of format 3 of what was read, an airfoil at a time
//! with its runs and searches, and says in its warnings what it changed on
//! the way: a number that appeared twice, a run naming a search the file
//! does not hold, a search no run names, a fit of another airfoil or cut
//! than its search's, a search that ended on a fit it does not hold, and a
//! cut the file does not tell. (A continuity of no known name, read as G1,
//! is said by the reader of before, which knows the name.)
//!
//! A run gets the cut it was fitted on by format 2's own rule, applied
//! once: the cut its airfoil kept, where that was cut for the run's
//! settings into the junctions of its curve; else the cut its settings
//! make, where that has those junctions; else none, as the file does not
//! tell, and the run is drawn on the cut of its settings. Nothing else is
//! derived anew: settings, curves, outcomes and histories are kept as they
//! were read, and of the reports the deviations. Formats 1 and 2 took the
//! curvature measures and the shape otherwise than this version does (the
//! curvature extrema of each section on its own, the leading-edge radius of
//! one side, the shape from the horizontal through the trailing edge), so
//! the import leaves them out: they are measured anew, as any measure a
//! report lacks ([`crate::analysis::Report::complete`]), and never taken
//! for this version's.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::legacy::{self, OptimizationRun, ToleranceSearch};
use super::model::{AirfoilKey, LoadedProject, ProjectAirfoil, ProjectFile, Run, Search, SearchOutcomeStored};
use crate::geometry::{cut_into_sections_by, AirfoilData, Cut, Outline, Ties};
use crate::models::{FitResult, OptimizationConfig, SplineConfig};
use crate::{bail, Error, Result};

/// The share of the progress that reading the file takes; converting what
/// was read takes the rest.
const READING: f32 = 0.85;

/// The largest number of a run or search of a project: the counter that
/// gives the next one holds the number after it.
const LARGEST: u32 = u32::MAX - 1;

/// Reads a project file of format 1 or 2 in steps and imports it into the
/// project of format 3, so that a window can show how far it is and can
/// give it up (by dropping it). The first steps read the file, as
/// [`legacy::ProjectReader`] does; then each step converts an airfoil with
/// its runs and searches. The progress is 0.85 times the share of the file
/// read, then 0.85 and 0.15 times the share of the airfoils converted.
pub struct Import {
    reader: Option<legacy::ProjectReader>,
    conversion: Option<Conversion>,
    outcome: Option<Result<LoadedProject>>,
    /// How many runs took each way to their cut ([`Path`]): read by the
    /// tests, which hold the user's files to the ways expected of them.
    #[cfg_attr(not(test), allow(dead_code))]
    paths: [usize; 3],
}

impl Import {
    /// The import of the text of a file that the dispatch of format 3
    /// ([`super::v3::open`]) found not of that format.
    pub(super) fn new(text: String) -> Self {
        Import { reader: Some(legacy::ProjectReader::new(text).dispatched().importing()), conversion: None, outcome: None, paths: [0; 3] }
    }

    /// The share of the import that is done, 0 to 1.
    pub fn progress(&self) -> f32 {
        match (&self.reader, &self.conversion) {
            (Some(reader), _) => READING * reader.progress(),
            (None, Some(conversion)) => READING + (1.0 - READING) * conversion.progress(),
            (None, None) => 1.0,
        }
    }

    /// Reads or converts on by one step; false when the project is
    /// imported, or an error was found.
    pub fn advance(&mut self) -> bool {
        if let Some(reader) = &mut self.reader {
            if reader.advance() {
                return true;
            }
            let read = self.reader.take().expect("reading").finish();
            match read.and_then(Conversion::new) {
                Ok(conversion) => self.conversion = Some(conversion),
                Err(e) => {
                    self.outcome = Some(Err(e));
                    return false;
                }
            }
            return true;
        }
        let Some(conversion) = &mut self.conversion else { return false };
        match conversion.step() {
            Ok(true) => true,
            Ok(false) => {
                let conversion = self.conversion.take().expect("converting");
                self.paths = conversion.paths;
                self.outcome = Some(Ok(conversion.finish()));
                false
            }
            Err(e) => {
                self.conversion = None;
                self.outcome = Some(Err(e));
                false
            }
        }
    }

    /// The project imported, with what was changed on the way. Errors name
    /// the place that is wrong.
    pub fn finish(mut self) -> Result<LoadedProject> {
        while self.advance() {}
        self.outcome.take().expect("an import that is done has its outcome")
    }

    #[cfg(test)]
    fn paths(&self) -> [usize; 3] {
        self.paths
    }
}

/// The ways a run gets its cut, in the order they are tried.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Path {
    /// (a) The cut its airfoil kept: the airfoil was cut for the run's
    /// settings, into as many junctions as its curve has.
    Kept,
    /// (b) The cut its settings make, which has as many junctions as its
    /// curve.
    Made,
    /// (c) Neither: the file does not tell.
    Unknown,
}

/// The cuts of the runs of one airfoil: the one it kept, and those that the
/// settings of its runs make, each made once.
struct Cuts<'a> {
    airfoil: &'a AirfoilData,
    /// By section count and whether corners were looked for.
    made: HashMap<(usize, bool), Option<Cut>>,
}

impl Cuts<'_> {
    /// The cut a run of `config` with curve `result` was fitted on, by
    /// format 2's own rule (the airfoil kept the cut it was last fitted on,
    /// and a run of other settings was cut anew when it was shown), and the
    /// way it was found.
    fn of(&mut self, config: &SplineConfig, result: &FitResult) -> (Option<Cut>, Path) {
        let junctions = result.section_control_points.len().saturating_sub(1);
        let kept = self.airfoil;
        if kept.split.sections == config.num_sections && kept.split.corners == config.split_at_corners && kept.seams.len() == junctions {
            return (Some(kept.cut()), Path::Kept);
        }
        let points = &kept.coordinates;
        // As formats 1 and 2 cut: of points that tie for a junction, the
        // first listed.
        let made = self.made.entry((config.num_sections, config.split_at_corners)).or_insert_with(|| {
            cut_into_sections_by(points, config.split(), Ties::First, None).ok().map(|(_, junctions, seams)| Cut { junctions, seams })
        });
        match made {
            Some(cut) if cut.seams.len() == junctions => (Some(cut.clone()), Path::Made),
            _ => (None, Path::Unknown),
        }
    }
}

/// Gives the runs, or the searches, of a file their numbers in the project,
/// in the order of the file: each the number it has, unless one before it
/// has that number or it is larger than a project holds; that one takes
/// the next number after the largest of the file. (The reader has numbered
/// those the file gives none.)
struct Numbering {
    given: HashSet<u32>,
    next: u64,
}

impl Numbering {
    /// For these numbers of the file, of runs or of searches.
    fn new(numbers: impl Iterator<Item = usize>) -> Self {
        let largest = numbers.filter(|&n| n <= LARGEST as usize).max().unwrap_or(0);
        Numbering { given: HashSet::new(), next: largest as u64 + 1 }
    }

    /// The number in the project of the next run (`noun` "Run") or search,
    /// which the file numbers `number`, with a warning when it is another.
    fn give(&mut self, number: usize, noun: &str, warnings: &mut Vec<String>) -> Result<u32> {
        if let Ok(n) = u32::try_from(number) {
            if (1..=LARGEST).contains(&n) && self.given.insert(n) {
                return Ok(n);
            }
        }
        if self.next > u64::from(LARGEST) {
            bail!("{noun} {number}: the project has no number left to give it.");
        }
        let given = self.next as u32;
        self.next += 1;
        self.given.insert(given);
        let lower = noun.to_lowercase();
        warnings.push(match number > LARGEST as usize {
            true => format!("{noun} {number} has a number too large for a project; it is now {lower} {given}."),
            false => format!("{noun} {number} appeared twice; the later one is now {lower} {given}."),
        });
        Ok(given)
    }
}

/// What an airfoil holds in the project: its runs of their own, and its
/// searches, each with its fits; indices into the lists of the file.
#[derive(Default)]
struct Plan {
    runs: Vec<usize>,
    searches: Vec<(usize, Vec<usize>)>,
}

/// The project read, being converted an airfoil at a time.
struct Conversion {
    /// The lists of the project read; each item is taken when it is
    /// converted.
    airfoils: Vec<Option<AirfoilData>>,
    runs: Vec<Option<OptimizationRun>>,
    searches: Vec<Option<ToleranceSearch>>,
    /// The number of each run, and of each search kept, in the project.
    run_numbers: Vec<u32>,
    search_numbers: Vec<u32>,
    /// Of each airfoil.
    plans: Vec<Plan>,
    /// The airfoil converted next.
    next: usize,
    project: ProjectFile,
    warnings: Vec<String>,
    paths: [usize; 3],
}

impl Conversion {
    /// The conversion of the project read. The links between runs,
    /// searches and airfoils are settled here, for the whole file: each
    /// run's and search's number, which search each run is a fit of, and
    /// which airfoil holds each run and search.
    fn new(loaded: legacy::LoadedProject) -> Result<Self> {
        let legacy::LoadedProject { project, mut warnings } = loaded;
        let legacy::ProjectFile { metadata, airfoils, runs, searches } = project;

        // The airfoil of each run, by its id. (The reader made sure there
        // is one, and that ids are unique.)
        let index: HashMap<&str, usize> = airfoils.iter().enumerate().map(|(i, a)| (a.id.as_str(), i)).collect();
        let mut run_airfoil = Vec::with_capacity(runs.len());
        for (i, run) in runs.iter().enumerate() {
            match index.get(run.airfoil.as_str()) {
                Some(&a) => run_airfoil.push(a),
                None => bail!("Run {}: its airfoil is not in the project.", i + 1),
            }
        }

        let mut numbering = Numbering::new(runs.iter().map(|r| r.number));
        let mut run_numbers = Vec::with_capacity(runs.len());
        for run in &runs {
            run_numbers.push(numbering.give(run.number, "Run", &mut warnings)?);
        }

        // A run is a fit of the first search of the id it names.
        let mut by_id: HashMap<&str, usize> = HashMap::new();
        for (k, s) in searches.iter().enumerate() {
            by_id.entry(s.search_id.as_str()).or_insert(k);
        }
        let mut search_of: Vec<Option<usize>> = Vec::with_capacity(runs.len());
        for (i, run) in runs.iter().enumerate() {
            let found = run.search.as_deref().map(|id| by_id.get(id).copied());
            if found == Some(None) {
                warnings.push(format!("Run {} names a search the file does not hold; it is now a run of its own.", run_numbers[i]));
            }
            search_of.push(found.flatten());
        }

        // A search fitted the airfoil of its first run; one that no run
        // names is left out.
        let mut search_airfoil: Vec<Option<usize>> = vec![None; searches.len()];
        for (i, k) in search_of.iter().enumerate() {
            if let Some(k) = *k {
                search_airfoil[k].get_or_insert(run_airfoil[i]);
            }
        }
        for (k, s) in searches.iter().enumerate() {
            if search_airfoil[k].is_none() {
                warnings.push(format!("Search {} has no fits; it is left out.", s.number));
            }
        }
        let mut numbering = Numbering::new(searches.iter().map(|s| s.number));
        let mut search_numbers = vec![0; searches.len()];
        for (k, s) in searches.iter().enumerate() {
            if search_airfoil[k].is_some() {
                search_numbers[k] = numbering.give(s.number, "Search", &mut warnings)?;
            }
        }

        // The file holds a fit with its search, and so on its search's
        // airfoil: a fit of another airfoil is a run of its own. Its report
        // then tells the tolerance of its own settings, which have none, as
        // a run's report does; the warning says that it lost its search's.
        for (i, k) in search_of.iter_mut().enumerate() {
            if let Some(s) = *k {
                if search_airfoil[s] != Some(run_airfoil[i]) {
                    let (run, search) = (run_numbers[i], search_numbers[s]);
                    warnings.push(format!("Run {run} was a fit of search {search} on another airfoil; it is now a run of its own, without its search's tolerance."));
                    *k = None;
                }
            }
        }

        let mut plans: Vec<Plan> = (0..airfoils.len()).map(|_| Plan::default()).collect();
        let mut fits: Vec<Vec<usize>> = vec![vec![]; searches.len()];
        for (i, k) in search_of.iter().enumerate() {
            match *k {
                None => plans[run_airfoil[i]].runs.push(i),
                Some(k) => fits[k].push(i),
            }
        }
        for (k, fits) in fits.into_iter().enumerate() {
            if let Some(a) = search_airfoil[k] {
                plans[a].searches.push((k, fits));
            }
        }

        let project = ProjectFile {
            created: metadata.created,
            saved: metadata.modified,
            // The next save says which application saved it, and where.
            app: String::new(),
            platform: String::new(),
            read_version: Some(metadata.format_version),
            next_run: 1,
            next_search: 1,
            airfoils: Vec::with_capacity(airfoils.len()),
            runs: Vec::with_capacity(runs.len()),
            searches: Vec::with_capacity(searches.len()),
            next_key: airfoils.len() as u32 + 1,
        };
        Ok(Conversion {
            airfoils: airfoils.into_iter().map(|a| Some(a.data)).collect(),
            runs: runs.into_iter().map(Some).collect(),
            searches: searches.into_iter().map(Some).collect(),
            run_numbers,
            search_numbers,
            plans,
            next: 0,
            project,
            warnings,
            paths: [0; 3],
        })
    }

    /// The share of the airfoils converted, 0 to 1.
    fn progress(&self) -> f32 {
        match self.plans.len() {
            0 => 1.0,
            n => (self.next as f64 / n as f64) as f32,
        }
    }

    /// Converts the next airfoil with its runs and searches; false when
    /// all are.
    fn step(&mut self) -> Result<bool> {
        let a = self.next;
        if a == self.plans.len() {
            return Ok(false);
        }
        self.next += 1;
        let data = self.airfoils[a].take().expect("an airfoil is converted once");
        let key = AirfoilKey(a as u32 + 1);
        let place = format!("Airfoil {} ({})", a + 1, data.display_name());
        let plan = std::mem::take(&mut self.plans[a]);
        let mut cuts = Cuts { airfoil: &data, made: HashMap::new() };

        for i in plan.runs {
            let old = self.runs[i].take().expect("a run is converted once");
            let number = self.run_numbers[i];
            check_curve(&old.result, &format!("{place}, run {number}"))?;
            let (cut, path) = cuts.of(&old.spline_config, &old.result);
            self.found(number, &cut, path);
            self.project.runs.push(Arc::new(own_run(old, number, key, cut, &data)));
        }

        for (k, fits) in plan.searches {
            let s = self.searches[k].take().expect("a search is converted once");
            let number = self.search_numbers[k];
            // Its fits by number, each with the cut it was fitted on.
            let mut fits: Vec<(u32, OptimizationRun)> =
                fits.into_iter().map(|i| (self.run_numbers[i], self.runs[i].take().expect("a run is converted once"))).collect();
            fits.sort_by_key(|(n, _)| *n);
            let mut found = Vec::with_capacity(fits.len());
            for (n, fit) in &fits {
                check_curve(&fit.result, &format!("{place}, search {number}, fit {n}"))?;
                found.push(cuts.of(&fit.spline_config, &fit.result));
            }
            // A fit of the search that is gone (deleted) leaves it without
            // the fit it ended on; the window then shows its last fit.
            let ended_on = fits.iter().position(|(_, fit)| fit.run_id == s.result_run);
            if ended_on.is_none() {
                self.warnings.push(format!("Search {number} ended on a fit it does not hold; it shows its last fit."));
            }
            let search = Search {
                number,
                airfoil: key,
                timestamp: s.timestamp,
                spline_config: s.spline_config,
                optimization_config: s.optimization_config,
                cut: found[ended_on.unwrap_or(0)].0.clone(),
                outcome: SearchOutcomeStored {
                    control_points: s.control_points,
                    max_deviation: s.max_deviation,
                    // Not kept by the older formats.
                    deviation: None,
                    met: s.met,
                    cancelled: s.cancelled,
                    fits: s.fits,
                    evaluations: s.evaluations,
                    seconds: s.elapsed_seconds,
                    message: s.message,
                },
                ended_on: ended_on.map(|i| fits[i].0),
            };
            for ((n, fit), (cut, path)) in fits.into_iter().zip(found) {
                self.found(n, &cut, path);
                // The file holds a fit with its search, and so on its
                // search's cut: a fit of another cut is a run of its own,
                // as one of another airfoil is.
                if cut != search.cut {
                    self.warnings.push(format!("Run {n} was a fit of search {number} on another cut; it is now a run of its own, without its search's tolerance."));
                    self.project.runs.push(Arc::new(own_run(fit, n, key, cut, &data)));
                    continue;
                }
                self.project.runs.push(Arc::new(fit_run(fit, n, &search, &data)));
            }
            self.project.searches.push(Arc::new(search));
        }

        drop(cuts);
        let AirfoilData { coordinates, filename, name, precision, .. } = data;
        self.project.airfoils.push(Arc::new(ProjectAirfoil { key, outline: Outline { coordinates, filename, name, precision } }));
        Ok(true)
    }

    /// Counts the way run `number` got its cut, and warns where the file
    /// does not tell it.
    fn found(&mut self, number: u32, cut: &Option<Cut>, path: Path) {
        self.paths[path as usize] += 1;
        if cut.is_none() {
            self.warnings.push(format!(
                "Run {number}: the file does not tell how its airfoil was cut for it; it is drawn on the cut of its settings."
            ));
        }
    }

    /// The project converted, its runs and searches by number.
    fn finish(self) -> LoadedProject {
        let Conversion { mut project, warnings, .. } = self;
        project.runs.sort_by_key(|r| r.number);
        project.searches.sort_by_key(|s| s.number);
        project.next_run = project.runs.last().map_or(1, |r| r.number + 1);
        project.next_search = project.searches.last().map_or(1, |s| s.number + 1);
        LoadedProject { project, warnings }
    }
}

/// A curve that cannot be drawn or measured is an error at `place`, as it
/// is in a file of format 3.
fn check_curve(result: &FitResult, place: &str) -> Result<()> {
    result.check().map_err(|e| Error::new(format!("{place} curve: {}.", e.0)))
}

/// A report keeps its deviations, and what it tells of the fit and its
/// settings is filled again, as reading a file of format 3 fills it: the
/// tolerance and its metric those of `options`, the rounding of the data
/// that of `airfoil`'s decimals, in its chords. Its curvature measures and
/// its shape, which formats 1 and 2 took otherwise, are left out, to be
/// measured.
fn echo(result: &mut FitResult, airfoil: &AirfoilData, options: &OptimizationConfig) {
    if let Some(mut report) = result.report.take() {
        report.echo(result, Some(airfoil.precision), airfoil.chord_frame().length, options.tolerance, options.tolerance_metric);
        report.fairness = None;
        report.shape = None;
        report.shape_measured = false;
        result.report = Some(report);
    }
}

/// A run of its own, as it was read, with its number and cut.
fn own_run(old: OptimizationRun, number: u32, airfoil: AirfoilKey, cut: Option<Cut>, data: &AirfoilData) -> Run {
    let mut result = old.result;
    echo(&mut result, data, &old.optimization_config);
    Run {
        number,
        airfoil,
        search: None,
        timestamp: old.timestamp,
        spline_config: old.spline_config,
        optimization_config: old.optimization_config,
        cut,
        result,
        loss_history: old.loss_history,
        transform: None,
    }
}

/// A fit of `search`, as it was read, with its number: of its search's
/// airfoil, date and cut, and with its report measured against its search's
/// tolerance, as a search measures its fits.
fn fit_run(old: OptimizationRun, number: u32, search: &Search, data: &AirfoilData) -> Run {
    let mut result = old.result;
    echo(&mut result, data, &search.optimization_config);
    Run {
        number,
        airfoil: search.airfoil,
        search: Some(search.number),
        timestamp: search.timestamp.clone(),
        spline_config: old.spline_config,
        optimization_config: old.optimization_config,
        cut: search.cut.clone(),
        result,
        loss_history: old.loss_history,
        transform: None,
    }
}

#[cfg(test)]
pub(crate) mod tests;
