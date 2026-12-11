//! The project as the application keeps it from format 3 on: flat lists of
//! airfoils, runs and searches, each run and search with the cut it was
//! fitted on and its settings as they were set.
//!
//! The file nests (an airfoil holds its runs and searches, a search its
//! fits); the model stays flat, its runs and searches ordered by number, so
//! that a table, a deletion or the last run is a walk over one list. A
//! number is a run's or search's id: given once from `next_run` or
//! `next_search` and never again. An airfoil is known by a key that lives
//! as long as the session: 1, 2, ... in the order a file lists them, then
//! from `next_key`.
//!
//! The lists hold their items behind an [`Arc`], so that the writer's
//! snapshot of a project is a copy of pointers; an edit replaces an item or
//! changes it through [`Arc::make_mut`].

use std::sync::Arc;

use bspline_varpro::KnotPlacement;

use super::{now_iso, platform};
use crate::geometry::{AirfoilData, Chord, Cut, Outline};
use crate::models::{FitResult, IterationRecord, OptimizationConfig, SplineConfig};
use crate::optimize::fitted_junctions;
use crate::{Error, Result};

/// An airfoil of the project for as long as the session lasts. Nothing in
/// a file names an airfoil: it holds its runs and searches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AirfoilKey(pub u32);

/// An airfoil of a project: its outline, uncut. Each run keeps the cut it
/// was fitted on.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectAirfoil {
    pub key: AirfoilKey,
    pub outline: Outline,
}

/// A fit: a run of its own, or a fit of a tolerance search.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// Its id: unique among the runs and fits of the project, never given
    /// again.
    pub number: u32,
    pub airfoil: AirfoilKey,
    /// The number of the search it is a fit of.
    pub search: Option<u32>,
    /// A fit's is its search's.
    pub timestamp: String,
    /// The settings as they were set, not as fitted: the continuity of
    /// each junction is [`Run::fitted_continuity`].
    pub spline_config: SplineConfig,
    pub optimization_config: OptimizationConfig,
    /// The cut of the outline it was fitted on; None where an older file
    /// does not tell. A fit's is its search's.
    pub cut: Option<Cut>,
    /// The curve as fitted, in the units and place of the airfoil's
    /// points, whatever its transform.
    pub result: FitResult,
    pub loss_history: Vec<IterationRecord>,
    /// Normalize and align to curve, of this run alone: the chord of its own curve
    /// ([`Chord::of_curves`] of `result`), in the units of the airfoil's
    /// points, on which the run is shown and measured
    /// ([`Self::shown_result`], [`ProjectFile::sections_of`]): its curve
    /// and its data mapped by the one similarity that puts that chord's
    /// nose on (0, 0) and its trailing edge on (1, 0) ([`Chord::place`]).
    /// The airfoil's points, the curve as stored and every other run stay
    /// as they are, so clearing it reverts the run exactly. None: shown as
    /// fitted.
    pub transform: Option<Chord>,
}

/// How a tolerance search ended, as it measured it.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchOutcomeStored {
    /// Control points per section of the fit it ended on.
    pub control_points: usize,
    /// That fit's largest orthogonal deviation.
    pub max_deviation: f64,
    /// That fit's value of the tolerance's metric; None in a search of an
    /// older file.
    pub deviation: Option<f64>,
    pub met: bool,
    pub cancelled: bool,
    /// Fits it ran: at least as many as it keeps (the batch conversion of
    /// earlier versions kept one).
    pub fits: usize,
    pub evaluations: usize,
    pub seconds: f64,
    pub message: String,
}

/// A tolerance search. Its fits are runs that name it.
#[derive(Debug, Clone, PartialEq)]
pub struct Search {
    /// Its id among the searches, never given again.
    pub number: u32,
    pub airfoil: AirfoilKey,
    pub timestamp: String,
    /// The settings as they were set: `num_control_points` is the start
    /// count, `degree` the start degree.
    pub spline_config: SplineConfig,
    /// With the tolerance.
    pub optimization_config: OptimizationConfig,
    /// The cut its fits were fitted on; None where an older file does not
    /// tell.
    pub cut: Option<Cut>,
    pub outcome: SearchOutcomeStored,
    /// The number of the fit it ended on; None once that fit is deleted
    /// (the window then shows its last fit).
    pub ended_on: Option<u32>,
}

/// Airfoils, their runs and their tolerance searches.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectFile {
    pub created: String,
    /// Stamped by every save, as are `app` and `platform`.
    pub saved: String,
    /// The version of the application that saved it last.
    pub app: String,
    /// The platform it was saved on last: `Windows`, `Darwin`, `Linux` or
    /// `Web`.
    pub platform: String,
    /// The format version of the file it was read from; None for a project
    /// made in the session.
    pub read_version: Option<String>,
    /// The number the next run takes ([`Self::take_run_number`]).
    pub next_run: u32,
    pub next_search: u32,
    /// By key, ascending.
    pub airfoils: Vec<Arc<ProjectAirfoil>>,
    /// Runs and fits, by number, ascending.
    pub runs: Vec<Arc<Run>>,
    /// By number, ascending.
    pub searches: Vec<Arc<Search>>,
    /// The key the next airfoil takes.
    pub next_key: u32,
}

/// A project read from a file, with what was changed on the way.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedProject {
    pub project: ProjectFile,
    pub warnings: Vec<String>,
}

impl Default for ProjectFile {
    /// An empty project of now.
    fn default() -> Self {
        let now = now_iso();
        ProjectFile {
            created: now.clone(),
            saved: now,
            app: crate::VERSION.into(),
            platform: platform(),
            read_version: None,
            next_run: 1,
            next_search: 1,
            airfoils: vec![],
            runs: vec![],
            searches: vec![],
            next_key: 1,
        }
    }
}

impl ProjectFile {
    /// The run or fit of a number.
    pub fn run(&self, number: u32) -> Option<&Run> {
        self.runs.binary_search_by_key(&number, |r| r.number).ok().map(|i| &*self.runs[i])
    }

    /// The search of a number.
    pub fn search(&self, number: u32) -> Option<&Search> {
        self.searches.binary_search_by_key(&number, |s| s.number).ok().map(|i| &*self.searches[i])
    }

    pub fn airfoil(&self, key: AirfoilKey) -> Option<&ProjectAirfoil> {
        self.airfoils.binary_search_by_key(&key, |a| a.key).ok().map(|i| &*self.airfoils[i])
    }

    /// Adds an outline and returns its key; one the project holds already
    /// (the same points and names) keeps its key and is not added again.
    /// The decimals are not compared: they are how the points were read, and
    /// a file read again by a reader that counts them otherwise (trailing
    /// zeros) is the same airfoil, which keeps the decimals it was fitted
    /// with.
    pub fn add_airfoil(&mut self, outline: Outline) -> AirfoilKey {
        let same = |a: &Outline| a.coordinates == outline.coordinates && a.filename == outline.filename && a.name == outline.name;
        if let Some(kept) = self.airfoils.iter().find(|a| same(&a.outline)) {
            return kept.key;
        }
        self.push_airfoil(outline)
    }

    /// Adds outlines as [`Self::add_airfoil`] adds each, in their order,
    /// and returns their keys: one the project holds already, or one given
    /// before it among them, is not added again. Each is looked up by its
    /// points and names at once, not compared with every airfoil.
    pub fn add_airfoils(&mut self, outlines: impl IntoIterator<Item = Outline>) -> Vec<AirfoilKey> {
        use std::collections::HashMap;
        // Equal points have equal bits, but for the sign of a zero.
        let hash = |o: &Outline| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (&o.filename, &o.name, o.coordinates.len()).hash(&mut h);
            for p in &o.coordinates {
                ((p.x + 0.0).to_bits(), (p.y + 0.0).to_bits()).hash(&mut h);
            }
            h.finish()
        };
        let mut held: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, a) in self.airfoils.iter().enumerate() {
            held.entry(hash(&a.outline)).or_default().push(i);
        }
        let same = |a: &Outline, b: &Outline| a.coordinates == b.coordinates && a.filename == b.filename && a.name == b.name;
        outlines
            .into_iter()
            .map(|outline| {
                let h = hash(&outline);
                let found = held.get(&h).and_then(|at| at.iter().find(|&&i| same(&self.airfoils[i].outline, &outline)));
                if let Some(&i) = found {
                    return self.airfoils[i].key;
                }
                held.entry(h).or_default().push(self.airfoils.len());
                self.push_airfoil(outline)
            })
            .collect()
    }

    /// Adds an outline under a new key.
    fn push_airfoil(&mut self, outline: Outline) -> AirfoilKey {
        let key = AirfoilKey(self.next_key);
        self.next_key += 1;
        self.airfoils.push(Arc::new(ProjectAirfoil { key, outline }));
        key
    }

    /// The number of a new run or fit. It is not given again, even when the
    /// run is deleted, as the file keeps the counter. A file may hold the
    /// largest counter there is, which gives no number after it: then there
    /// is none to give.
    pub fn take_run_number(&mut self) -> Result<u32> {
        let number = self.next_run;
        self.next_run = number.checked_add(1).ok_or_else(|| Error::new("The project has no number left to give a new run."))?;
        Ok(number)
    }

    /// The number of a new search, not given again; as for a run, there may
    /// be none left.
    pub fn take_search_number(&mut self) -> Result<u32> {
        let number = self.next_search;
        self.next_search = number.checked_add(1).ok_or_else(|| Error::new("The project has no number left to give a new search."))?;
        Ok(number)
    }

    /// Normalizes and aligns run `number` on the chord of its own curve
    /// ([`Run::curve_chord`]): its transform is set to it, so its curve's
    /// nose is shown on (0, 0) and its trailing edge on (1, 0), its data
    /// with it. Nothing else changes: the airfoil's points, the curve as
    /// stored and the other runs stay. The chord is the stored curve's,
    /// which the transform maps to the shown curve's, so a run transformed
    /// already gets the same transform again. The run is a new item (its
    /// number kept). `None` where the project does not hold the run or its
    /// curve has no chord.
    pub fn transform_run(&mut self, number: u32) -> Option<Chord> {
        let at = self.runs.binary_search_by_key(&number, |r| r.number).ok()?;
        let chord = self.runs[at].curve_chord()?;
        self.runs[at] = Arc::new(Run { transform: Some(chord), ..Run::clone(&self.runs[at]) });
        Some(chord)
    }

    /// Clears the transform of run `number`: it is shown as fitted again,
    /// exactly as before it was transformed (nothing else was changed).
    /// The transform it had; `None` where it had none or the project does
    /// not hold the run.
    pub fn revert_transform(&mut self, number: u32) -> Option<Chord> {
        let at = self.runs.binary_search_by_key(&number, |r| r.number).ok()?;
        let chord = self.runs[at].transform?;
        self.runs[at] = Arc::new(Run { transform: None, ..Run::clone(&self.runs[at]) });
        Some(chord)
    }

    /// The runs of an airfoil, the fits of its searches among them, by
    /// number.
    pub fn runs_of(&self, key: AirfoilKey) -> impl Iterator<Item = &Run> + '_ {
        self.runs.iter().map(|r| &**r).filter(move |r| r.airfoil == key)
    }

    /// The fits of a search, by number.
    pub fn fits_of(&self, search: u32) -> impl Iterator<Item = &Run> + '_ {
        self.runs.iter().map(|r| &**r).filter(move |r| r.search == Some(search))
    }

    /// The airfoil a run fitted, cut as it was for the fit: at the run's
    /// own cut, which is never placed again; for a run of an older file
    /// whose cut is not known, as its settings cut it. Of a transformed run
    /// ([`Run::transform`]), mapped by its transform, as its curve is shown
    /// ([`Run::shown_result`]).
    pub fn sections_of(&self, run: &Run) -> Result<AirfoilData> {
        let airfoil =
            self.airfoil(run.airfoil).ok_or_else(|| Error::new(format!("Run {}: its airfoil is not in the project.", run.number)))?;
        let cut = match &run.cut {
            Some(cut) => airfoil.outline.with_cut(cut, run.spline_config.split()),
            None => airfoil.outline.cut(run.spline_config.split()),
        }?;
        Ok(match &run.transform {
            Some(chord) => cut.transformed(chord),
            None => cut,
        })
    }
}

impl Run {
    /// Its curve as it is shown, measured and exported: mapped by its
    /// transform ([`Self::transform`]) where it has one (its control
    /// points; knots, errors and report stay, a similarity keeping every
    /// measure in chords), else as fitted.
    pub fn shown_result(&self) -> std::borrow::Cow<'_, FitResult> {
        match &self.transform {
            None => std::borrow::Cow::Borrowed(&self.result),
            Some(chord) => {
                let mut shown = self.result.clone();
                shown.place(|p| chord.place(p));
                std::borrow::Cow::Owned(shown)
            }
        }
    }

    /// The chord of its curve as fitted ([`Chord::of_curves`]): what
    /// Normalize and align to curve sets its transform to. None for a curve without
    /// one.
    pub fn curve_chord(&self) -> Option<Chord> {
        Chord::of_curves(&self.result.curves())
    }

    /// The continuity of each junction of its curve, from the start of the
    /// outline on: what the fit gave it on its cut
    /// ([`fitted_junctions`]), G0 (C0) at a corner. Of a run whose cut is
    /// not known, what its settings give the junctions they place.
    pub fn fitted_continuity(&self) -> Vec<String> {
        match &self.cut {
            Some(cut) => fitted_junctions(&self.spline_config, &self.optimization_config, &cut.seams),
            None => self.spline_config.junction_specs(),
        }
    }

    /// [`Self::fitted_continuity`] where it has a label for each junction
    /// of the curve, which is what the run table, the info box and a spline
    /// file show; None for a run whose cut is not known and whose settings
    /// place another number of junctions than its curve has, which says
    /// nothing rather than something wrong.
    pub fn curve_continuity(&self) -> Option<Vec<String>> {
        let labels = self.fitted_continuity();
        (labels.len() + 1 == self.result.section_control_points.len()).then_some(labels)
    }

    /// Control points per section as one number, as the sidebar sets them:
    /// where the sections differ, the most of any
    /// ([`FitResult::control_points_per_section`]).
    pub fn control_points_per_section(&self) -> usize {
        self.result.control_points_per_section()
    }

    /// Whether `fit`, a new run of its own, is this run fitted again, and
    /// takes its place and number (19.16.4): both runs of their own, of the
    /// same airfoil, cut and settings ([`Fitted`]); with a tolerance, also
    /// with as many control points per section.
    pub fn same_fit(&self, fit: &Run) -> bool {
        self.search.is_none()
            && fit.search.is_none()
            && same_fit(self.fitted(), fit.fitted())
            && (self.optimization_config.tolerance.is_none() || self.result.section_counts() == fit.result.section_counts())
    }

    fn fitted(&self) -> Fitted<'_> {
        Fitted { airfoil: self.airfoil, cut: self.cut.as_ref(), config: &self.spline_config, options: &self.optimization_config }
    }
}

impl Search {
    pub fn tolerance(&self) -> f64 {
        self.optimization_config.tolerance.unwrap_or(f64::NAN)
    }

    /// The settings of a fit of the search that has curve `fit`: the
    /// search's, with the control points per section and the degree of
    /// the curve and without the tolerance. A fit whose settings are these
    /// is written without them.
    pub fn derived_fit_settings(&self, fit: &FitResult) -> (SplineConfig, OptimizationConfig) {
        let config = SplineConfig {
            num_control_points: fit.section_control_points.iter().map(Vec::len).max().unwrap_or(0),
            degree: fit.degree,
            ..self.spline_config.clone()
        };
        (config, OptimizationConfig { tolerance: None, ..self.optimization_config.clone() })
    }

    /// Whether `search`, a new search, is this one run again and takes its
    /// place and number: of the same airfoil, cut and settings
    /// ([`Fitted`]).
    pub fn same_fit(&self, search: &Search) -> bool {
        same_fit(self.fitted(), search.fitted())
    }

    fn fitted(&self) -> Fitted<'_> {
        Fitted { airfoil: self.airfoil, cut: self.cut.as_ref(), config: &self.spline_config, options: &self.optimization_config }
    }
}

/// What a fit was made of: the airfoil, its cut and the settings.
struct Fitted<'a> {
    airfoil: AirfoilKey,
    cut: Option<&'a Cut>,
    config: &'a SplineConfig,
    options: &'a OptimizationConfig,
}

/// The rule by which a new run or search replaces an earlier one: the same
/// airfoil and cut, and the same settings as far as they can change the
/// fit. The continuity is compared as fitted on the cut (a G3 and a G2 set
/// for two sections at a sharp nose are both G0 there); the smallest knot
/// gap only with free knots; the tolerance's metric and Bezier only with a
/// tolerance, since a fixed count uses neither.
fn same_fit(a: Fitted, b: Fitted) -> bool {
    let (c, d) = (a.config, b.config);
    let (o, p) = (a.options, b.options);
    let as_fitted = |f: &Fitted| f.cut.map_or_else(|| f.config.clone(), |cut| f.config.as_fitted(&cut.seams));
    let (fc, fd) = (as_fitted(&a), as_fitted(&b));
    a.airfoil == b.airfoil
        && a.cut == b.cut
        && c.degree == d.degree
        && c.num_control_points == d.num_control_points
        && c.num_sections == d.num_sections
        && c.split_at_corners == d.split_at_corners
        && fc.continuity == fd.continuity
        && fc.geometric_continuity == fd.geometric_continuity
        && fc.junction_continuity == fd.junction_continuity
        && o.optimizer == p.optimizer
        && o.optimize_le_position == p.optimize_le_position
        && o.smoothing_weight == p.smoothing_weight
        && o.parameterization == p.parameterization
        && o.tolerance == p.tolerance
        && o.knot_placement == p.knot_placement
        && (o.knot_placement != KnotPlacement::Free || o.min_knot_gap == p.min_knot_gap)
        && (o.tolerance.is_none() || (c.bezier == d.bezier && o.tolerance_metric == p.tolerance_metric))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::geometry::{Place, Seam};
    use crate::models::{ContinuityMode, OptimizerType, ToleranceMetric};
    use crate::Vec2;

    /// A NACA 0012 of 21 points, 11 a side.
    pub(crate) fn naca0012() -> Outline {
        let points = bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(11);
        Outline { coordinates: points, filename: "naca0012".into(), name: "NACA 0012".into(), precision: 6 }
    }

    /// A curve of two sections of degree 3, four control points each, on
    /// open uniform knots.
    pub(crate) fn curve() -> FitResult {
        let points = vec![
            vec![Vec2::new(1.0, 0.0), Vec2::new(0.6, 0.07), Vec2::new(0.1, 0.06), Vec2::new(0.0, 0.0)],
            vec![Vec2::new(0.0, 0.0), Vec2::new(0.1, -0.06), Vec2::new(0.6, -0.07), Vec2::new(1.0, 0.0)],
        ];
        FitResult {
            section_knots: crate::models::open_uniform_sections(3, &points).unwrap(),
            section_control_points: points,
            degree: 3,
            final_error: 1.5e-7,
            num_iterations: 3,
            num_evaluations: 4,
            elapsed_seconds: 0.25,
            converged: true,
            cancelled: false,
            report: None,
            rms_error: 1.5e-7,
            message: String::new(),
        }
    }

    /// A run of its own on the NACA 0012 cut at point 5.
    pub(crate) fn run(number: u32, airfoil: AirfoilKey) -> Run {
        Run {
            number,
            airfoil,
            search: None,
            timestamp: "2026-12-07T10:13:02.114502+01:00".into(),
            spline_config: SplineConfig { degree: 3, num_control_points: 4, ..SplineConfig::default() },
            optimization_config: OptimizationConfig::default(),
            cut: Some(Cut::on_points(vec![5], vec![Seam { corner: false, layout: Some(0) }])),
            result: curve(),
            loss_history: vec![IterationRecord { iteration: 1, error: 0.5, elapsed_seconds: 0.01 }],
            transform: None,
        }
    }

    /// A search of a tolerance on the same cut.
    pub(crate) fn search(number: u32, airfoil: AirfoilKey) -> Search {
        let template = run(0, airfoil);
        Search {
            number,
            airfoil,
            timestamp: "2026-12-07T10:41:19.448170+01:00".into(),
            spline_config: template.spline_config,
            optimization_config: OptimizationConfig {
                tolerance: Some(1e-4),
                knot_placement: KnotPlacement::Free,
                ..OptimizationConfig::default()
            },
            cut: template.cut,
            outcome: SearchOutcomeStored {
                control_points: 4,
                max_deviation: 9e-5,
                deviation: Some(9e-5),
                met: true,
                cancelled: false,
                fits: 1,
                evaluations: 4,
                seconds: 0.25,
                message: "Within tolerance 0.0001.".into(),
            },
            ended_on: None,
        }
    }

    /// A search's fit: of its airfoil, date and cut, with the settings it
    /// gives the curve.
    pub(crate) fn fit_of(s: &Search, number: u32, result: FitResult) -> Run {
        let (spline_config, optimization_config) = s.derived_fit_settings(&result);
        Run {
            number,
            airfoil: s.airfoil,
            search: Some(s.number),
            timestamp: s.timestamp.clone(),
            spline_config,
            optimization_config,
            cut: s.cut.clone(),
            result,
            loss_history: vec![],
            transform: None,
        }
    }

    /// The project of the outline, a run of its own and a search of one
    /// fit, which it ended on.
    pub(crate) fn project() -> ProjectFile {
        let mut p = ProjectFile::default();
        let key = p.add_airfoil(naca0012());
        let number = p.take_run_number().unwrap();
        p.runs.push(Arc::new(run(number, key)));
        let mut s = search(p.take_search_number().unwrap(), key);
        let fit = fit_of(&s, p.take_run_number().unwrap(), curve());
        s.ended_on = Some(fit.number);
        p.runs.push(Arc::new(fit));
        p.searches.push(Arc::new(s));
        p
    }

    /// Airfoils are added once; numbers are taken once; runs and searches
    /// are found by number, and the runs of an airfoil and the fits of a
    /// search by theirs.
    #[test]
    fn numbers_and_keys_are_given_once() {
        let mut p = project();
        assert_eq!((p.next_run, p.next_search, p.next_key), (3, 2, 2));
        let first = p.airfoils[0].key;
        assert_eq!(p.add_airfoil(naca0012()), first, "the same outline");
        // Read again with other decimals: the same airfoil, which keeps its own.
        let recounted = Outline { precision: naca0012().precision - 2, ..naca0012() };
        assert_eq!(p.add_airfoil(recounted.clone()), first, "the same points and names");
        assert_eq!(p.airfoil(first).unwrap().outline, naca0012());
        let other = Outline { name: "NACA 0012 again".into(), ..naca0012() };
        let second = p.add_airfoil(other.clone());
        assert_eq!(second, AirfoilKey(2));
        assert_eq!(p.airfoil(second).unwrap().outline, other);
        assert!(p.airfoil(AirfoilKey(3)).is_none());
        // Several at once: each as alone, one given twice among them once.
        // The nose at (-0, 0): the same points.
        let mut zero = naca0012();
        let nose = zero.coordinates.iter().position(|q| q.x == 0.0 && q.y == 0.0).expect("the nose is (0, 0)");
        zero.coordinates[nose].x = -0.0;
        let third = Outline { filename: "third".into(), ..naca0012() };
        let keys = p.add_airfoils([naca0012(), third.clone(), other.clone(), third.clone(), recounted.clone(), zero]);
        assert_eq!(keys, [first, AirfoilKey(3), second, AirfoilKey(3), first, first]);
        assert_eq!(p.airfoils.len(), 3);
        assert_eq!(p.airfoil(AirfoilKey(3)).unwrap().outline, third);
        // A deleted run's number is not given again.
        p.runs.pop();
        assert_eq!(p.take_run_number().unwrap(), 3);
        // The largest counter gives no number: the next would not be below
        // it. The counter stays as it was.
        let mut full = ProjectFile { next_run: u32::MAX, next_search: u32::MAX, ..project() };
        assert_eq!(full.take_run_number().unwrap_err().0, "The project has no number left to give a new run.");
        assert_eq!(full.take_search_number().unwrap_err().0, "The project has no number left to give a new search.");
        assert_eq!((full.next_run, full.next_search), (u32::MAX, u32::MAX));
        full.next_run = u32::MAX - 1;
        assert_eq!(full.take_run_number().unwrap(), u32::MAX - 1);
        assert!(full.take_run_number().is_err());
        assert_eq!(p.run(1).unwrap().number, 1);
        assert!(p.run(2).is_none());
        assert_eq!(p.search(1).unwrap().ended_on, Some(2));
        let mut p = project();
        p.runs.push(Arc::new(run(p.next_run, AirfoilKey(9))));
        p.next_run += 1;
        let numbers = |runs: Vec<&Run>| runs.iter().map(|r| r.number).collect::<Vec<_>>();
        assert_eq!(numbers(p.runs_of(first).collect()), [1, 2]);
        assert_eq!(numbers(p.fits_of(1).collect()), [2]);
        assert!(p.fits_of(2).next().is_none());
    }

    /// A run is cut where its cut says, whatever its settings would cut
    /// now; a run whose cut is not known is cut as its settings say.
    #[test]
    fn a_run_is_drawn_on_its_own_sections() {
        let p = project();
        let mut r = p.runs[0].as_ref().clone();
        assert_eq!(p.sections_of(&r).unwrap().junctions, [Place::Point(5)]);
        r.cut = Some(Cut::on_points(vec![3], vec![Seam { corner: false, layout: Some(0) }]));
        let cut = p.sections_of(&r).unwrap();
        assert_eq!((cut.junctions.clone(), cut.sections[0].len()), (vec![Place::Point(3)], 4));
        r.cut = None;
        assert_eq!(p.sections_of(&r).unwrap(), naca0012().cut(r.spline_config.split()).unwrap());
        r.airfoil = AirfoilKey(7);
        assert_eq!(p.sections_of(&r).unwrap_err().0, "Run 1: its airfoil is not in the project.");
    }

    /// The continuity of each junction is the one fitted on the run's cut:
    /// G0 at a corner for VarPro, C{order} (C0 at a corner) for Direct LSQ;
    /// the settings' without a cut.
    #[test]
    fn a_run_has_the_continuity_it_was_fitted_with() {
        let mut r = run(1, AirfoilKey(1));
        assert_eq!(r.fitted_continuity(), ["G3"]);
        r.cut.as_mut().unwrap().seams[0].corner = true;
        assert_eq!(r.fitted_continuity(), ["G0"]);
        r.optimization_config.optimizer = OptimizerType::DirectLsq;
        assert_eq!(r.fitted_continuity(), ["C0"]);
        r.cut.as_mut().unwrap().seams[0].corner = false;
        r.spline_config.continuity = ContinuityMode::G2;
        assert_eq!(r.fitted_continuity(), ["C2"]);
        r.cut = None;
        assert_eq!(r.fitted_continuity(), ["G2"]);
        // What is shown of the curve: a label a junction of it. Settings of
        // three sections, of a run whose cut is not known, do not count the
        // one junction of its curve of two.
        assert_eq!(r.curve_continuity(), Some(vec!["G2".to_string()]));
        r.spline_config.num_sections = 3;
        assert_eq!((r.fitted_continuity().len(), r.curve_continuity()), (2, None));
    }

    /// A fit's settings are its search's with the count and degree of its
    /// curve and no tolerance, as a search gives them to its fits.
    #[test]
    fn a_fit_has_the_settings_its_search_gives_it() {
        let s = search(1, AirfoilKey(1));
        let mut fit = curve();
        fit.section_control_points[1].push(Vec2::new(1.0, 0.01));
        fit.degree = 2;
        let (config, options) = s.derived_fit_settings(&fit);
        // As fitting.rs builds them for every fit it keeps.
        let mut built = s.spline_config.clone();
        built.num_control_points = fit.section_control_points.iter().map(Vec::len).max().unwrap_or(0);
        built.degree = fit.degree;
        assert_eq!(config, built);
        assert_eq!(options, OptimizationConfig { tolerance: None, ..s.optimization_config.clone() });
        assert_eq!((config.num_control_points, config.degree, options.tolerance), (5, 2, None));
    }

    /// A new fit replaces an earlier one of the same airfoil, cut and
    /// settings; settings that cannot change the fit do not keep them apart.
    #[test]
    fn a_fit_again_replaces_the_earlier_one() {
        let a = run(1, AirfoilKey(1));
        let same = |change: &dyn Fn(&mut Run)| {
            let mut b = run(2, AirfoilKey(1));
            change(&mut b);
            a.same_fit(&b)
        };
        assert!(same(&|_| {}));
        assert!(!same(&|b| b.airfoil = AirfoilKey(2)));
        assert!(!same(&|b| b.cut = None));
        assert!(!same(&|b| b.cut.as_mut().unwrap().junctions = vec![Place::Point(4)]));
        assert!(!same(&|b| b.spline_config.num_control_points = 5));
        assert!(!same(&|b| b.optimization_config.smoothing_weight = 0.0));
        assert!(!same(&|b| b.search = Some(1)), "a fit of a search is replaced with its search");
        // Without free knots their gap, without a tolerance its metric and
        // Bezier, change nothing.
        assert!(same(&|b| b.optimization_config.min_knot_gap = 0.3));
        assert!(same(&|b| b.optimization_config.tolerance_metric = ToleranceMetric::RmsDeviation));
        assert!(same(&|b| b.spline_config.bezier = true));
        // At a corner, G3 and G2 are both G0.
        let mut corner = a.clone();
        corner.cut.as_mut().unwrap().seams[0].corner = true;
        let mut g2 = corner.clone();
        g2.spline_config.continuity = ContinuityMode::G2;
        assert!(corner.same_fit(&g2));
        assert!(!same(&|b| b.spline_config.continuity = ContinuityMode::G2));
        // With a tolerance: the metric counts, and so do the counts found.
        let mut t = a.clone();
        t.optimization_config.tolerance = Some(1e-4);
        let mut u = t.clone();
        assert!(t.same_fit(&u));
        u.optimization_config.tolerance_metric = ToleranceMetric::RmsDeviation;
        assert!(!t.same_fit(&u));
        let mut more = t.clone();
        more.result.section_control_points[0].push(Vec2::new(0.0, 0.0));
        assert!(!t.same_fit(&more));
        // Searches by the same rule.
        let s = search(1, AirfoilKey(1));
        let mut again = search(2, AirfoilKey(1));
        again.outcome.met = false;
        assert!(s.same_fit(&again));
        again.optimization_config.min_knot_gap = 0.3;
        assert!(!s.same_fit(&again), "free knots");
    }

    /// A run normalized and aligned on the chord of its own curve: shown,
    /// its curve's nose is on (0, 0) and its trailing edge on (1, 0) to
    /// 1e-12, and every point of the curve is mapped as the plane is; its
    /// data go with it (an inserted junction too), so the deviations in
    /// chords hold to 1e-12 and the decimals scale (3 in millimetres at a
    /// chord of 250 are 5). The airfoil's points, the stored curve and the
    /// other runs (another of the same airfoil, a fit of its search) stay
    /// as they were; transforming again sets the same transform, and
    /// reverting gives the run back exactly.
    #[test]
    fn a_run_is_normalized_and_aligned_on_its_own_curve() {
        use crate::analysis::fit_report;
        use crate::geometry::{Chord, Place};
        use crate::optimize::{run_optimization, Unmonitored};
        let round = |v: f64, d: i32| (v * 10f64.powi(d)).round_ties_even() / 10f64.powi(d);
        let (sin, cos) = 0.2f64.sin_cos();
        let unit = bspline_varpro::airfoil::Naca4::new("4415", true).unwrap().points(41);
        let mm: Vec<Vec2> = unit
            .iter()
            .map(|q| Vec2::new(40.0, -12.0) + 250.0 * Vec2::new(cos * q.x - sin * q.y, sin * q.x + cos * q.y))
            .map(|p| p.map(|v| round(v, 3)))
            .collect();
        let outline = Outline { coordinates: mm.clone(), filename: "naca4415_mm".into(), name: "NACA 4415".into(), precision: 3 };
        let mut project = ProjectFile::default();
        let key = project.add_airfoil(outline.clone());
        // Cut between two points: the junction is inserted.
        let inserted = Vec2::new(0.5 * (mm[20].x + mm[21].x), 0.5 * (mm[20].y + mm[21].y));
        let cut = Cut { junctions: vec![Place::Inserted { after: 20, point: inserted }], seams: vec![Seam { corner: false, layout: Some(0) }] };
        let config = SplineConfig { num_control_points: 12, ..SplineConfig::default() };
        let airfoil = outline.with_cut(&cut, config.split()).unwrap();
        let options = OptimizationConfig::default();
        let raw = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        let mut fit = raw.fit_result(0.0, false).unwrap();
        fit.report = Some(fit_report(&airfoil.sections, &fit, Some(3), None));
        let fitted = Run { cut: Some(cut.clone()), spline_config: config.clone(), result: fit.clone(), ..run(1, key) };
        project.runs.push(Arc::new(fitted.clone()));
        project.runs.push(Arc::new(Run { cut: Some(cut), spline_config: config, result: fit.clone(), ..run(2, key) }));
        let mut s = search(1, key);
        s.cut = fitted.cut.clone();
        project.runs.push(Arc::new(fit_of(&s, 3, fit.clone())));
        project.searches.push(Arc::new(s));
        let before = project.clone();
        let chord = project.transform_run(1).unwrap();
        assert_eq!(Some(chord), Chord::of_curves(&fit.curves()));
        let run1 = project.run(1).unwrap().clone();
        assert_eq!(run1.transform, Some(chord));
        // Nothing else changed: the stored curve, the airfoil's points,
        // the other runs.
        assert_eq!(run1.result, fit);
        assert_eq!(project.airfoils, before.airfoils);
        assert_eq!(project.runs[1..], before.runs[1..]);
        assert_eq!(project.searches, before.searches);
        // The curve shown: its chord from (0, 0) to (1, 0).
        let shown = run1.shown_result().into_owned();
        let on = Chord::of_curves(&shown.curves()).unwrap();
        assert!(on.leading.norm() < 1e-12 && (on.trailing - Vec2::new(1.0, 0.0)).norm() < 1e-12, "{on:?}");
        // Every point of the curve mapped as the plane is.
        for (old, new) in fit.curves().iter().zip(&shown.curves()) {
            assert_eq!(old.knots, new.knots);
            for k in 0..=40 {
                let u = f64::from(k) / 40.0;
                assert!((new.point(u) - chord.place(old.point(u))).norm() < 1e-12, "{u}");
            }
        }
        // The data with it, the inserted junction too; the decimals scale.
        let sections = project.sections_of(&run1).unwrap();
        assert!(sections.coordinates.iter().zip(&mm).all(|(p, q)| *p == chord.place(*q)));
        assert_eq!(sections.junctions, [Place::Inserted { after: 20, point: chord.place(inserted) }]);
        assert_eq!(sections.precision, 5);
        assert_eq!(project.sections_of(project.run(2).unwrap()).unwrap().coordinates, mm, "another run of the airfoil stays");
        // The deviations in chords hold, measured on the run's own frame.
        let again = fit_report(&sections.sections, &shown, Some(sections.precision), None);
        let measured = fit.report.as_ref().unwrap();
        assert!((again.max_deviation - measured.max_deviation).abs() < 1e-12, "{} {}", again.max_deviation, measured.max_deviation);
        assert!((again.rms_deviation - measured.rms_deviation).abs() < 1e-12);
        assert_eq!(again.worst_point, measured.worst_point);
        // Again: the same transform, the shown curve's chord found on it.
        assert_eq!(project.transform_run(1), Some(chord));
        assert_eq!(project.run(1).unwrap(), &run1);
        // Reverted: the run as it was, exactly.
        assert_eq!(project.revert_transform(1), Some(chord));
        assert_eq!(project, before);
        assert_eq!(project.revert_transform(1), None);
        assert_eq!(project.transform_run(9), None);
    }
}
