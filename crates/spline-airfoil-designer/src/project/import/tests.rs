//! The import of files of formats 1 and 2: the Python app's project, a file
//! of format 2 with what the import repairs, a corner cut of format 1.2, a
//! cut the file does not tell, reading in steps, and the user's own files
//! (ignored: they are named by SPLINE_AIRFOIL_DESIGNER_LIBRARY and SPLINE_AIRFOIL_DESIGNER_AG25).

use std::time::Instant;

use super::*;
use crate::analysis::{fit_report, Report};
use crate::geometry::tests::saratov;
use crate::geometry::{Place, Seam};
use crate::models::{ContinuityMode, IterationRecord, ToleranceMetric};
use crate::project::v3::{open, project_bytes, Opened, FORMAT_VERSION};
use crate::project::legacy::{format2::project_text, number_runs, parse_project};
use crate::Vec2;

/// The Python app's project: one airfoil, cut at its nose, and two runs.
const PYTHON: &[u8] = include_bytes!("../../../tests/fixtures/python.asfproj");

/// A project of format 2 of two airfoils, one cut at its sharp nose, with
/// what the import repairs: a run number and a search number that appear
/// twice, a run naming a search the file does not hold, a search no run
/// names, a fit of another airfoil than its search's, and a search that
/// ended on a fit that was deleted since. Also a tolerance run of before, a
/// fit with settings of its own, a history counted from 0 and a shape
/// measured as none. Written by hand (as is [`V1_2`]), its reports echo
/// the fit otherwise than the application did: their control points count
/// the ends that sections share twice, and their precision floor is a bit
/// off. The import fills the echoes again, so these files cannot show that
/// a report's echoes come through as the application wrote them; the
/// Python app's project and the user's files show it.
const V2: &[u8] = include_bytes!("../../../tests/fixtures/v2.asfproj");

/// A project of format 1.2 of a build that cut the outline at every corner
/// itself: the Saratov section, its ridge a junction beside the layout's.
const V1_2: &[u8] = include_bytes!("../../../tests/fixtures/v1.2-corners.asfproj");

/// The import of a file, in steps, and how many of its runs took each way
/// to their cut.
fn imported(bytes: &[u8]) -> (LoadedProject, [usize; 3]) {
    let Ok(Opened::Older(mut import)) = open(bytes.to_vec()) else { panic!("not to the import") };
    while import.advance() {}
    let paths = import.paths();
    (import.finish().unwrap(), paths)
}

/// The project of a file of format 3.
fn read(bytes: Vec<u8>) -> ProjectFile {
    let Ok(Opened::Format3(reader)) = open(bytes) else { panic!("not of format 3") };
    let loaded = reader.finish().unwrap();
    assert!(loaded.warnings.is_empty());
    loaded.project
}

/// Saved as format 3 and opened again, a project is the same, read from
/// that format.
fn saved_and_read(p: &ProjectFile) {
    let again = read(project_bytes(p).unwrap());
    assert_same(&again, &ProjectFile { read_version: Some(FORMAT_VERSION.into()), ..p.clone() });
}

/// Two projects are the same, a NaN the same as a NaN.
fn assert_same(a: &ProjectFile, b: &ProjectFile) {
    if a == b {
        return;
    }
    let head = |p: &ProjectFile| {
        (
            p.created.clone(),
            p.saved.clone(),
            p.app.clone(),
            p.platform.clone(),
            p.read_version.clone(),
            p.next_run,
            p.next_search,
            p.next_key,
        )
    };
    assert_eq!(head(a), head(b));
    assert_eq!(a.airfoils, b.airfoils);
    assert_eq!((a.runs.len(), a.searches.len()), (b.runs.len(), b.searches.len()));
    for (x, y) in a.runs.iter().zip(&b.runs) {
        if x != y {
            assert_eq!(format!("{x:?}"), format!("{y:?}"));
        }
    }
    for (x, y) in a.searches.iter().zip(&b.searches) {
        if x != y {
            assert_eq!(format!("{x:?}"), format!("{y:?}"));
        }
    }
}

/// A seam of the layout's junction `k`, on a corner or not.
fn seam(k: usize, corner: bool) -> Seam {
    Seam { corner, layout: Some(k) }
}

/// The run of a number.
fn run(p: &ProjectFile, number: u32) -> &Run {
    p.run(number).unwrap_or_else(|| panic!("no run {number}"))
}

/// The numbers of runs.
fn numbers<'a>(runs: impl Iterator<Item = &'a Run>) -> Vec<u32> {
    runs.map(|r| r.number).collect()
}

/// The Python app's project: its airfoil, and its runs numbered as they
/// were, on the cut the airfoil kept, with their curves, outcomes,
/// settings, histories and dates bit for bit as the reader of before reads
/// them; the reports' measurements kept and what they tell of the fit
/// filled again.
#[test]
fn the_python_project_is_imported_on_its_cut() {
    let (loaded, paths) = imported(PYTHON);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let p = &loaded.project;
    let old = parse_project(std::str::from_utf8(PYTHON).unwrap()).unwrap().project;
    assert_eq!(p.airfoils.len(), 1);
    let outline = &p.airfoils[0].outline;
    assert_eq!(p.airfoils[0].key, AirfoilKey(1));
    assert_eq!(*outline, old.airfoils[0].data.outline());
    assert_eq!(
        (outline.name.as_str(), outline.filename.as_str(), outline.precision, outline.coordinates.len()),
        ("NACA 2412", "naca2412", 6, 81)
    );
    assert_eq!(numbers(p.runs.iter().map(|r| &**r)), [1, 2]);
    let kept = Cut::on_points(vec![40], vec![seam(0, false)]);
    for r in &p.runs {
        assert_eq!((r.airfoil, r.search, r.cut.as_ref()), (AirfoilKey(1), None, Some(&kept)));
    }
    assert_eq!(paths, [2, 0, 0]);
    let points = |sections: &[Vec<Vec2>]| sections.iter().flatten().map(|p| (p.x.to_bits(), p.y.to_bits())).collect::<Vec<_>>();
    let knots = |sections: &[Vec<f64>]| sections.iter().flatten().map(|k| k.to_bits()).collect::<Vec<_>>();
    for (run, old) in p.runs.iter().zip(&old.runs) {
        let (r, o) = (&run.result, &old.result);
        assert_eq!(points(&r.section_control_points), points(&o.section_control_points));
        assert_eq!(knots(&r.section_knots), knots(&o.section_knots));
        let outcome = |r: &FitResult| {
            (
                r.degree,
                r.final_error.to_bits(),
                r.rms_error.to_bits(),
                r.num_iterations,
                r.num_evaluations,
                r.elapsed_seconds.to_bits(),
                r.converged,
                r.cancelled,
            )
        };
        assert_eq!(outcome(r), outcome(o));
        assert_eq!(r.message, "");
        assert_eq!((&run.spline_config, &run.optimization_config), (&old.spline_config, &old.optimization_config));
        assert_eq!((&run.timestamp, &run.loss_history), (&old.timestamp, &old.loss_history));
        let (report, measured) = (r.report.as_ref().unwrap(), o.report.as_ref().unwrap());
        let mut echoed: Report = measured.clone();
        echoed.echo(r, Some(6), 1.0, run.optimization_config.tolerance, run.optimization_config.tolerance_metric);
        // The curvature measures and the shape the old version took are
        // left out, to be measured as this version measures them.
        assert!(echoed.shape.is_some() && echoed.fairness.is_some());
        (echoed.fairness, echoed.shape, echoed.shape_measured) = (None, None, false);
        assert_eq!(report, &echoed);
        assert!(report.lacks_curvature() && report.lacks_shape());
    }
    // Direct LSQ wrote no knots: open uniform.
    assert_eq!(run(p, 2).result.section_knots[0], bspline_varpro::open_uniform_knots(5, 12).unwrap());
    // The dates of the file and the version read; the next save says
    // which application saved it, and where.
    assert_eq!((p.created.as_str(), p.saved.as_str()), ("2026-11-15T19:25:21.034289", "2026-11-15T20:11:50.647113"));
    assert_eq!((p.app.as_str(), p.platform.as_str(), p.read_version.as_deref()), ("", "", Some("1.0.0")));
    assert_eq!((p.next_run, p.next_search, p.next_key), (3, 1, 2));
    saved_and_read(p);
}

/// A file of format 2 is imported with what it holds, and what the import
/// repairs is said in its warnings: a number that appears twice is given
/// anew after the largest, a run naming a search the file does not hold or
/// fitting another airfoil than its search is a run of its own, a search
/// that no run names is left out, and one that ended on a fit it does not
/// hold has none it ended on. Settings stay as they were set, and each run
/// has the cut its airfoil kept, or the one its settings make.
#[test]
fn a_file_of_format_2_is_imported_with_what_it_repairs() {
    let (loaded, paths) = imported(V2);
    assert_eq!(
        loaded.warnings,
        [
            "Run 3 appeared twice; the later one is now run 11.",
            "Run 8 names a search the file does not hold; it is now a run of its own.",
            "Search 2 has no fits; it is left out.",
            "Search 1 appeared twice; the later one is now search 3.",
            "Run 7 was a fit of search 1 on another airfoil; it is now a run of its own, without its search's tolerance.",
            "Search 1 ended on a fit it does not hold; it shows its last fit.",
        ]
    );
    let p = &loaded.project;
    let (naca, wedge) = (AirfoilKey(1), AirfoilKey(2));
    assert_eq!(p.airfoils.iter().map(|a| (a.key, a.outline.display_name())).collect::<Vec<_>>(), [(naca, "naca0012"), (wedge, "wedge10")]);
    assert_eq!(numbers(p.runs.iter().map(|r| &**r)), (1..=11).collect::<Vec<u32>>());
    assert_eq!(p.searches.iter().map(|s| s.number).collect::<Vec<_>>(), [1, 3]);
    assert_eq!((p.next_run, p.next_search, p.next_key), (12, 4, 3));
    let of = |n: u32| (run(p, n).airfoil, run(p, n).search);
    let (n, w) = ((naca, None), (wedge, None));
    assert_eq!(
        (1..=11).map(of).collect::<Vec<_>>(),
        [n, n, w, n, (wedge, Some(1)), (wedge, Some(1)), n, n, (naca, Some(3)), (naca, Some(3)), n]
    );
    // The cut each airfoil kept (the wedge's at its sharp nose, a corner),
    // or the one section its settings make.
    let at_nose = |corner: bool| Some(Cut::on_points(vec![4], vec![seam(0, corner)]));
    let whole = Some(Cut::default());
    let cuts: Vec<Option<Cut>> = (1..=11).map(|n| run(p, n).cut.clone()).collect();
    let expected = [
        at_nose(false),
        whole.clone(),
        at_nose(true),
        at_nose(false),
        whole.clone(),
        whole.clone(),
        whole.clone(),
        at_nose(false),
        at_nose(false),
        at_nose(false),
        at_nose(false),
    ];
    assert_eq!(cuts, expected);
    assert_eq!(paths, [7, 4, 0]);
    // As set: run 3 keeps its G2, fitted G0 at the nose.
    assert_eq!((run(p, 3).spline_config.continuity, run(p, 3).fitted_continuity()), (ContinuityMode::G2, vec!["G0".to_string()]));
    // A tolerance run of before stays a run, with its tolerance.
    assert_eq!((run(p, 4).search, run(p, 4).optimization_config.tolerance), (None, Some(0.0005)));
    // The first search: on the wedge with its fits 5 and 6, on their cut,
    // and without the fit it ended on, which was deleted.
    let first = p.search(1).unwrap();
    assert_eq!((first.airfoil, &first.cut, first.ended_on), (wedge, &whole, None));
    assert_eq!(numbers(p.fits_of(1)), [5, 6]);
    let outcome = SearchOutcomeStored {
        control_points: 6,
        max_deviation: 0.00031,
        deviation: None,
        met: true,
        cancelled: false,
        fits: 3,
        evaluations: 11,
        seconds: 0.0841,
        message: "Within tolerance 0.0005.".into(),
    };
    assert_eq!(first.outcome, outcome);
    // Fit 5 has the settings its search gives it, fit 6 a smoothing of
    // its own; both the date of their search, and reports measured against
    // its tolerance.
    let derived =
        |n: u32| first.derived_fit_settings(&run(p, n).result) == (run(p, n).spline_config.clone(), run(p, n).optimization_config.clone());
    assert!(derived(5) && !derived(6));
    assert_eq!(run(p, 6).optimization_config.smoothing_weight, 0.002);
    assert!(p.fits_of(1).all(|f| f.timestamp == first.timestamp && f.result.report.as_ref().unwrap().tolerance == Some(0.0005)));
    // The third search ended on its fit 10; its metric is the RMS deviation.
    let third = p.search(3).unwrap();
    assert_eq!((third.airfoil, &third.cut, third.ended_on), (naca, &at_nose(false), Some(10)));
    assert_eq!(numbers(p.fits_of(3)), [9, 10]);
    let report = run(p, 10).result.report.as_ref().unwrap();
    assert_eq!((report.tolerance, report.tolerance_metric), (Some(0.001), ToleranceMetric::RmsDeviation));
    // A history counted from 0.
    assert_eq!(run(p, 2).loss_history.iter().map(|h| h.iteration).collect::<Vec<_>>(), [0]);
    // Formats 1 and 2 do not say where the worst point is, and took the
    // curvature measures and the shape otherwise: a shape measured as none
    // (run 2), one never measured (run 11) and one measured (run 1) all
    // read as not measured, and are saved without, to be measured.
    let reports: Vec<_> = p.runs.iter().filter_map(|r| r.result.report.as_ref()).collect();
    assert!(reports.len() > 5);
    assert!(reports.iter().all(|r| r.worst_point.is_none() && r.fairness.is_none() && r.shape.is_none() && !r.shape_measured));
    assert!(reports.iter().all(|r| r.max_deviation.is_finite() && !r.section_max_deviation.is_empty()));
    // Dates as the file has them.
    assert_eq!((run(p, 1).timestamp.as_str(), run(p, 11).timestamp.as_str()), ("2026-11-28T09:15:11.204118", "2026-11-28T09:24:57.019344"));
    assert_eq!(
        (p.created.as_str(), p.saved.as_str(), p.read_version.as_deref()),
        ("2026-11-28T09:14:03.512877", "2026-12-01T17:40:22.093311", Some("2.0.0"))
    );
    // Saved as format 3: a fit's settings only where they are its own, a
    // history's iterations where they are not 1, 2, ..., and no shape.
    let text = String::from_utf8(project_bytes(p).unwrap()).unwrap();
    let line = |start: &str| text.lines().find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("no {start} in {text}"));
    assert!(line("{\"number\":6,").contains("\"settings\":") && !line("{\"number\":5,").contains("\"settings\":"));
    assert!(line("{\"number\":2,").contains("\"iteration\":[0]") && !line("{\"number\":1,\"date\"").contains("\"iteration\""));
    assert!(!text.contains("\"worst_point\"") && !text.contains("\"fairness\"") && !text.contains("\"shape\""));
    saved_and_read(p);
    // The reader of before makes the same file into its project silently,
    // and with the continuity fitted.
    let before = parse_project(std::str::from_utf8(V2).unwrap()).unwrap();
    assert!(before.warnings.is_empty());
    assert_eq!((before.project.searches.len(), before.project.runs[2].spline_config.continuity), (2, ContinuityMode::G0));
}

/// A project of a build that cut the outline at every corner itself keeps
/// the cut its runs and searches were fitted on, with the junction it cut
/// beside the layout's; written as format 3 with its layout.
#[test]
fn a_corner_cut_of_format_1_2_keeps_its_layout() {
    let (loaded, paths) = imported(V1_2);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let p = &loaded.project;
    let corners = Cut::on_points(vec![14, 22], vec![seam(0, false), Seam { corner: true, layout: None }]);
    assert_eq!(run(p, 1).cut.as_ref(), Some(&corners));
    assert_eq!(run(p, 1).fitted_continuity(), ["G3", "G0"]);
    let search = p.search(1).unwrap();
    assert_eq!((search.cut.as_ref(), search.ended_on), (Some(&corners), Some(4)));
    assert_eq!(numbers(p.fits_of(1)), [3, 4]);
    assert!(p.fits_of(1).all(|f| f.cut.as_ref() == Some(&corners)));
    // One section, and three: cut as their settings cut today.
    let outline = &p.airfoils[0].outline;
    assert_eq!(outline.coordinates, saratov());
    for n in [2, 5] {
        let r = run(p, n);
        assert_eq!(r.cut, Some(outline.cut(r.spline_config.split()).unwrap().cut()), "run {n}");
        assert_eq!(r.cut.as_ref().unwrap().seams.len() + 1, r.spline_config.num_sections);
    }
    assert_eq!(paths, [3, 2, 0]);
    assert_eq!(p.read_version.as_deref(), Some("1.2.0"));
    let text = String::from_utf8(project_bytes(p).unwrap()).unwrap();
    assert!(text.contains("\"cut\":{\"junctions\":[14,22],\"corners\":[22],\"layout\":[0,null]}"), "{text}");
    saved_and_read(p);
}

/// A run keeps the settings it was written with, as they were set: the
/// import does not bring them to the continuity fitted, which each run's
/// cut gives (G0 where its airfoil has a sharp nose), as the reader of
/// before told it. That reader also wrote it into the settings, which
/// format 3 never does: saved and read again, the settings stay.
#[test]
fn imported_runs_keep_the_continuity_that_was_set() {
    use crate::geometry::tests::{cut_at_every_corner, cut_nose, wedge};
    let settings = SplineConfig::default();
    assert!(settings.split_at_corners && settings.continuity == ContinuityMode::G3);
    // (the airfoil as the project kept it, the sections of its run)
    let kept = [
        (AirfoilData::new(wedge(0.005, None), settings.split(), "sharp", "", 5).unwrap(), 2),
        (AirfoilData::new(bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(81), settings.split(), "round", "", 5).unwrap(), 2),
        // Of before: a ridge behind a round nose, a nose cut off straight.
        (cut_at_every_corner(saratov(), settings.split(), "ridge", ""), 3),
        (cut_at_every_corner(cut_nose(), settings.split(), "blunt", ""), 3),
    ];
    let mut old = legacy::ProjectFile::default();
    for (airfoil, sections) in &kept {
        let id = old.add_airfoil(airfoil.clone());
        // A curve of the settings' degree, a Bezier curve a section.
        let mut result = crate::project::model::tests::curve();
        let degree = settings.degree;
        let points: Vec<Vec2> = (0..=degree).map(|i| Vec2::new(1.0 - i as f64 / degree as f64, 0.06)).collect();
        result.section_control_points = vec![points; *sections];
        result.section_knots = crate::models::open_uniform_sections(degree, &result.section_control_points).unwrap();
        (result.degree, result.report) = (degree, None);
        old.runs.push(OptimizationRun::new(&id, settings.clone(), OptimizationConfig::default(), result, vec![]));
    }
    number_runs(&mut old.runs, 0);
    let (loaded, paths) = imported(project_text(&old).as_bytes());
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(paths, [4, 0, 0], "each on the cut its airfoil kept");
    let p = &loaded.project;
    let set = |r: &Run| (r.spline_config.continuity, r.spline_config.junction_continuity.clone(), r.spline_config.split_at_corners);
    assert!(p.runs.iter().all(|r| set(r) == (ContinuityMode::G3, vec![], true)), "{:?}", p.runs.iter().map(|r| set(r)).collect::<Vec<_>>());
    // What the curve has: a corner beside the layout's junction, which the
    // settings have no place for, too.
    let specs = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let fitted: Vec<Vec<String>> = p.runs.iter().map(|r| r.fitted_continuity()).collect();
    assert_eq!(fitted, [specs(&["G0"]), specs(&["G3"]), specs(&["G3", "G0"]), specs(&["G0", "G0"])]);
    assert_eq!(fitted, old.runs.iter().map(|r| old.junction_continuity(r)).collect::<Vec<_>>());
    saved_and_read(p);
}

/// A project of release 0.2 as it kept it: the NACA 0012 of 21 points, cut
/// into two sections, and a run on it of degree 3, four control points a
/// section.
pub(crate) fn older() -> legacy::ProjectFile {
    let points = bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(11);
    let airfoil = AirfoilData::new(points, 2, "naca0012", "NACA 0012", 6).unwrap();
    let (mut p, id) = legacy::ProjectFile::new(airfoil);
    let config = SplineConfig { degree: 3, num_control_points: 4, split_at_corners: false, ..SplineConfig::default() };
    let history = vec![IterationRecord { iteration: 1, error: 0.5, elapsed_seconds: 0.01 }];
    p.runs.push(OptimizationRun::new(&id, config, OptimizationConfig::default(), crate::project::model::tests::curve(), history));
    number_runs(&mut p.runs, 0);
    p
}

/// A run whose cut the file does not tell (fitted on three sections where
/// its settings say two, while corners cut the outline themselves, on an
/// airfoil cut otherwise since) has none: it keeps its settings, curve and
/// report as they were, and is drawn on the cut of its settings. Saved as
/// format 3, it is read again the same: without a cut, a curve has the
/// sections it has.
#[test]
fn a_cut_the_file_does_not_tell_is_left_out() {
    let mut old = older();
    let settings = SplineConfig { split_at_corners: true, ..old.runs[0].spline_config.clone() };
    old.airfoils[0].data = AirfoilData::new(saratov(), settings.split(), "saratov", "Saratov", 5).unwrap();
    assert_eq!(old.airfoils[0].data.junctions, [Place::Point(14)]);
    // Fitted on three sections of the layout, which the file no longer has.
    let fitted_on = AirfoilData::new(saratov(), 3, "saratov", "Saratov", 5).unwrap();
    let result = &mut old.runs[0].result;
    let section = vec![Vec2::new(1.0, 0.0), Vec2::new(0.6, 0.1), Vec2::new(0.2, 0.08), Vec2::new(0.0, 0.0)];
    result.section_control_points = vec![section; 3];
    result.section_knots = crate::models::open_uniform_sections(3, &result.section_control_points).unwrap();
    result.report = Some(fit_report(&fitted_on.sections, result, Some(5), None));
    let measured = result.report.clone().unwrap();
    assert_eq!(measured.section_max_deviation.len(), 3);
    old.runs[0].spline_config = settings.clone();
    let (loaded, paths) = imported(project_text(&old).as_bytes());
    assert_eq!(loaded.warnings, ["Run 1: the file does not tell how its airfoil was cut for it; it is drawn on the cut of its settings."]);
    assert_eq!(paths, [0, 0, 1]);
    let p = &loaded.project;
    let r = run(p, 1);
    assert_eq!(r.cut, None);
    assert_eq!((&r.spline_config, &r.result.section_control_points), (&settings, &old.runs[0].result.section_control_points));
    assert_eq!(r.result.report.as_ref().unwrap().section_max_deviation, measured.section_max_deviation);
    assert_eq!(p.sections_of(r).unwrap().junctions, [Place::Point(14)]);
    saved_and_read(p);
}

/// A run cut anew on import is cut as formats 1 and 2 cut, as it was
/// fitted: where two points tie for the nose (a symmetric outline without a
/// nose point), at the first listed, not at a point between them as the
/// application cuts now.
#[test]
fn a_run_cut_on_import_is_cut_as_it_was_fitted() {
    let mut old = older();
    let points = crate::geometry::tests::naca0012_without_nose();
    old.airfoils[0].data = AirfoilData::new(points.clone(), 1, "naca0012", "NACA 0012", 6).unwrap();
    let result = &mut old.runs[0].result;
    let section = vec![Vec2::new(1.0, 0.0), Vec2::new(0.6, 0.1), Vec2::new(0.2, 0.08), Vec2::new(0.0, 0.0)];
    result.section_control_points = vec![section; 2];
    result.section_knots = crate::models::open_uniform_sections(3, &result.section_control_points).unwrap();
    assert_eq!(old.runs[0].spline_config.num_sections, 2);
    let (loaded, paths) = imported(project_text(&old).as_bytes());
    assert_eq!(paths, [0, 1, 0]);
    let r = run(&loaded.project, 1);
    assert_eq!(r.cut.as_ref().unwrap().junctions, [Place::Point(79)]);
    assert!(matches!(crate::geometry::Outline { coordinates: points, filename: "".into(), name: "".into(), precision: 6 }.cut(2).unwrap().junctions[0], Place::Inserted { after: 79, .. }));
    saved_and_read(&loaded.project);
}

/// A project as release 0.2 kept it is imported on the cut its airfoil
/// kept, and saved as format 3 is the same project.
#[test]
fn a_project_of_release_0_2_is_imported() {
    let old = older();
    let (loaded, paths) = imported(project_text(&old).as_bytes());
    assert!(loaded.warnings.is_empty());
    let p = &loaded.project;
    assert_eq!(paths, [1, 0, 0]);
    assert_eq!(run(p, 1).cut, Some(Cut::on_points(vec![10], vec![seam(0, false)])));
    assert_eq!((&run(p, 1).result, &run(p, 1).spline_config), (&old.runs[0].result, &old.runs[0].spline_config));
    assert_eq!(p.airfoils[0].outline, old.airfoils[0].data.outline());
    assert_eq!((p.read_version.as_deref(), p.created.as_str()), (Some("2.0.0"), old.metadata.created.as_str()));
    saved_and_read(p);
}

/// A curve that is none of its degree is an error at its place, a run's or
/// a fit's, as it is in a file of format 3.
#[test]
fn a_curve_that_is_none_is_an_error_at_its_place() {
    let broken = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut json: serde_json::Value = serde_json::from_slice(V2).unwrap();
        change(&mut json);
        match open(json.to_string().into_bytes()) {
            Ok(Opened::Older(import)) => import.finish().unwrap_err().0,
            _ => panic!("not to the import"),
        }
    };
    let run = broken(&|j| j["optimization_runs"][0]["result"]["section_knots"][1] = serde_json::json!([0.0, 1.0]));
    assert!(run.starts_with("Airfoil 1 (naca0012), run 1 curve: section 2 is no curve of degree 3 ("), "{run}");
    let fit = broken(&|j| j["optimization_runs"][6]["result"]["section_knots"][0] = serde_json::json!([0.0, 1.0]));
    assert!(fit.starts_with("Airfoil 2 (wedge10), search 1, fit 6 curve: section 1 is no curve of degree 3 ("), "{fit}");
    // A NaN among the knots, which the reader of before reads, is in no
    // order: the curve is none (and its report is never echoed).
    let mut json: serde_json::Value = serde_json::from_slice(V2).unwrap();
    json["optimization_runs"][0]["result"]["section_knots"][0][4] = "a NaN".into();
    let text = json.to_string().replacen("\"a NaN\"", "NaN", 1);
    let Ok(Opened::Older(import)) = open(text.into_bytes()) else { panic!("not to the import") };
    assert_eq!(
        import.finish().unwrap_err().0,
        "Airfoil 1 (naca0012), run 1 curve: section 1 is no curve of degree 3 (Knot vector must be nondecreasing.)."
    );
}

/// A continuity that is none of G0 to G3, which the reader of before reads
/// as G1 without a word, is G1 still, with a warning that names the run or
/// the search.
#[test]
fn an_unknown_continuity_is_g1_with_a_warning() {
    let mut json: serde_json::Value = serde_json::from_slice(V2).unwrap();
    json["optimization_runs"][1]["spline_config"]["continuity"] = "smooth".into();
    json["tolerance_searches"][0]["spline_config"]["continuity"] = "G7".into();
    let (loaded, _) = imported(json.to_string().as_bytes());
    assert_eq!(
        loaded.warnings[..2],
        ["Run 2: continuity 'smooth' is unknown; it is now G1.", "Search 1: continuity 'G7' is unknown; it is now G1."]
    );
    let p = &loaded.project;
    assert_eq!((run(p, 2).spline_config.continuity, p.search(1).unwrap().spline_config.continuity), (ContinuityMode::G1, ContinuityMode::G1));
    // A name in other letters is that continuity, and no warning.
    json["optimization_runs"][1]["spline_config"]["continuity"] = "g2".into();
    let (loaded, _) = imported(json.to_string().as_bytes());
    assert!(!loaded.warnings.iter().any(|w| w.starts_with("Run 2:")), "{:?}", loaded.warnings);
    assert_eq!(run(&loaded.project, 2).spline_config.continuity, ContinuityMode::G2);
    // The reader of before, reading for itself, says nothing, as it did.
    assert!(parse_project(&json.to_string()).unwrap().warnings.is_empty());
}

/// The import reads the file in steps, then converts an airfoil a step: the
/// progress grows to 1, 0.85 of it for the reading. A file cut off anywhere
/// fails as the reader of before, reading it for itself, says.
#[test]
fn an_import_reads_and_converts_in_steps() {
    for (bytes, airfoils) in [(PYTHON, 1), (V2, 2), (V1_2, 1)] {
        let Ok(Opened::Older(mut import)) = open(bytes.to_vec()) else { panic!("not to the import") };
        let mut progress = vec![import.progress()];
        while import.advance() {
            progress.push(import.progress());
        }
        assert!(progress.windows(2).all(|w| w[0] <= w[1]), "{progress:?}");
        assert_eq!((progress[0], import.progress()), (0.0, 1.0));
        assert_eq!(progress.iter().filter(|&&f| f > READING).count(), airfoils, "{progress:?}");
        assert!(progress.iter().any(|&f| f > 0.0 && f < READING), "{progress:?}");
        assert!(import.finish().is_ok());
        // Cut off anywhere.
        for end in (0..bytes.len()).step_by(499) {
            let cut_off = &bytes[..end];
            let mut steps = match open(cut_off.to_vec()) {
                Ok(Opened::Older(import)) => import,
                _ => continue,
            };
            while steps.advance() {}
            let said = parse_project(std::str::from_utf8(cut_off).unwrap()).unwrap_err().0;
            assert_eq!(steps.finish().unwrap_err().0, said, "cut off at {end}");
        }
    }
}

/// A number taken before, or too large for a project, is given anew after
/// the largest of the file, with a warning.
#[test]
fn numbers_taken_or_too_large_are_given_anew() {
    let mut warnings = vec![];
    let file = [5, 12, 5, usize::MAX, 12, u32::MAX as usize, 7];
    let mut numbering = Numbering::new(file.iter().copied());
    let given: Vec<u32> = file.iter().map(|&n| numbering.give(n, "Run", &mut warnings).unwrap()).collect();
    assert_eq!(given, [5, 12, 13, 14, 15, 16, 7]);
    assert_eq!(
        warnings,
        [
            "Run 5 appeared twice; the later one is now run 13.".to_string(),
            format!("Run {} has a number too large for a project; it is now run 14.", usize::MAX),
            "Run 12 appeared twice; the later one is now run 15.".to_string(),
            "Run 4294967295 has a number too large for a project; it is now run 16.".to_string(),
        ]
    );
    // The largest a project holds, taken: there is none left to give.
    let mut full = Numbering::new([LARGEST as usize].into_iter());
    assert_eq!(full.give(LARGEST as usize, "Search", &mut warnings).unwrap(), LARGEST);
    assert_eq!(
        full.give(LARGEST as usize, "Search", &mut warnings).unwrap_err().0,
        "Search 4294967294: the project has no number left to give it."
    );
}

/// The user's airfoil library, the file SPLINE_AIRFOIL_DESIGNER_LIBRARY names (or
/// its tolerance companion), is imported whole ([`imported_whole`]),
/// without a warning, every run on the cut its airfoil kept.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_LIBRARY names"]
fn a_real_project_is_imported_whole() {
    imported_whole("SPLINE_AIRFOIL_DESIGNER_LIBRARY", false, |runs| [runs, 0, 0]);
}

/// The user's AG 25 project, the file SPLINE_AIRFOIL_DESIGNER_AG25 names, is imported
/// whole ([`imported_whole`]); its runs of retired optimizers are said so by
/// the reader of before, as they always were, and nothing else is. Its
/// runs of two sections are on the cut the airfoil kept, its 195 runs of
/// one section on the cut their settings make.
#[test]
#[ignore = "reads the project file that SPLINE_AIRFOIL_DESIGNER_AG25 names"]
fn the_ag_25_project_is_imported_whole() {
    imported_whole("SPLINE_AIRFOIL_DESIGNER_AG25", true, |_| [976, 195, 0]);
}

/// The one warning of the reader of before that an import of the user's
/// files may pass on: a run of an optimizer that was retired. The reader
/// says so of every such run, as it always did; an optimizer it does not
/// know, and every repair of the import's own, would mean the file was not
/// read as it was written.
fn retired_optimizer(warning: &str) -> bool {
    warning.starts_with("Optimizer '") && warning.contains("' was retired;")
}

/// A project of the user's, the file the variable `var` names (read, never
/// written), is imported whole: without a warning (but, where `retired` is
/// allowed, that an optimizer was retired), each airfoil, run and search
/// the file holds under its number, with its link, settings and curve bit
/// for bit as the reader of before reads them, the runs taking the ways to
/// their cut that `paths` gives for the count of runs (each the cut its
/// settings make by format 2's rule, a tie at the first listed point);
/// saved as format 3 in steps to a temporary folder,
/// as File > Save project saves it, and opened again in steps, it is the
/// same project. What it finds, its sizes and its times are printed before
/// it fails on any of it.
fn imported_whole(var: &str, retired: bool, paths_of: fn(usize) -> [usize; 3]) {
    use crate::project::v3::ProjectWriter;
    use crate::project::FileSink;
    let path = std::env::var_os(var).unwrap_or_else(|| panic!("{var} names a project file of format 1 or 2"));
    let started = Instant::now();
    let bytes = std::fs::read(&path).unwrap();
    let size = bytes.len();
    let loaded_at = started.elapsed();
    // The file as the reader of before reads it for the import, the
    // settings as they were set: what the import has to hold, read apart
    // from it.
    let started = Instant::now();
    let text = String::from_utf8(bytes.clone()).unwrap();
    let old = legacy::ProjectReader::new(text).dispatched().importing().read().unwrap().project;
    let old_read_at = started.elapsed();
    let started = Instant::now();
    let Ok(Opened::Older(mut import)) = open(bytes) else { panic!("not a file of format 1 or 2") };
    let (mut steps, mut last, mut read_at) = (0usize, 0.0f32, None);
    while import.advance() {
        steps += 1;
        let now = import.progress();
        assert!(last <= now, "progress {last}, then {now}");
        if now >= READING && read_at.is_none() {
            read_at = Some(started.elapsed());
        }
        last = now;
    }
    let paths = import.paths();
    let LoadedProject { project: p, warnings } = import.finish().unwrap();
    let imported_at = started.elapsed();
    let mb = |bytes: usize| bytes as f64 / 1e6;
    println!("{}", std::path::Path::new(&path).display());
    println!(
        "  format {}: {:.1} MB, {} airfoils, {} runs, {} searches",
        p.read_version.as_deref().unwrap_or("?"),
        mb(size),
        p.airfoils.len(),
        p.runs.len(),
        p.searches.len()
    );
    println!("  file read from disk in {loaded_at:.2?}, by the reader of before in {old_read_at:.2?}");
    println!(
        "  imported in {imported_at:.2?} ({steps} steps; reading {:.2?}, converting {:.2?})",
        read_at.unwrap_or_default(),
        imported_at - read_at.unwrap_or_default()
    );
    // Each warning once, with how often it was given.
    let mut said: Vec<(&str, usize)> = vec![];
    for w in &warnings {
        match said.iter_mut().find(|(text, _)| text == w) {
            Some((_, n)) => *n += 1,
            None => said.push((w, 1)),
        }
    }
    println!("  warnings: {} ({} of a retired optimizer)", warnings.len(), warnings.iter().filter(|w| retired_optimizer(w)).count());
    for (text, n) in said.iter().take(20) {
        println!("    {n} x {text}");
    }
    println!("  cuts: (a) kept {}, (b) made by the settings {}, (c) not known {}", paths[0], paths[1], paths[2]);
    // Nothing the reader of before read is left out, renumbered or changed
    // on the way: a run dropped or altered would otherwise pass, as every
    // later check compares the import with itself.
    let started = Instant::now();
    let changed = unlike_the_file(&p, &old);
    println!(
        "  against the reader of before: {} airfoils, {} runs, {} searches; {} differ {:?} (checked in {:.2?})",
        old.airfoils.len(),
        old.runs.len(),
        old.searches.len(),
        changed.len(),
        &changed[..changed.len().min(10)],
        started.elapsed()
    );
    let started = Instant::now();
    let mut made: HashMap<(AirfoilKey, usize, bool), Option<Cut>> = HashMap::new();
    let mut unlike = vec![];
    for r in &p.runs {
        let split = r.spline_config.split();
        let outline = &p.airfoil(r.airfoil).unwrap().outline;
        // As formats 1 and 2 cut, a tie at the first listed point, which
        // the import keeps (spec 15.9).
        let recut = made.entry((r.airfoil, split.sections, split.corners)).or_insert_with(|| {
            crate::geometry::cut_into_sections_by(&outline.coordinates, split, crate::geometry::Ties::First, None).ok().map(|(_, junctions, seams)| Cut { junctions, seams })
        });
        if r.cut.is_none() || r.cut != *recut {
            unlike.push(r.number);
        }
    }
    let recut_at = started.elapsed();
    println!(
        "  runs on a cut other than the one their settings make by format 2's rule: {} {:?} (checked in {recut_at:.2?})",
        unlike.len(),
        &unlike[..unlike.len().min(10)]
    );
    // Saved in steps to a temporary folder, never beside the user's file,
    // through the sink File > Save project uses.
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("imported.asfproj");
    let started = Instant::now();
    let mut writer = ProjectWriter::unstamped(&p, FileSink::create(&copy).unwrap());
    let mut units = 0usize;
    while writer.advance() {
        units += 1;
    }
    writer.finish().unwrap().commit().unwrap();
    let written_at = started.elapsed();
    let saved = std::fs::read(&copy).unwrap();
    assert!(saved == project_bytes(&p).unwrap(), "the file saved in steps is the file of the project");
    let started = Instant::now();
    let Ok(Opened::Format3(mut reader)) = open(saved.clone()) else { panic!("not of format 3") };
    let mut read_steps = 0usize;
    while reader.advance() {
        read_steps += 1;
    }
    let again = reader.finish().unwrap();
    let reread_at = started.elapsed();
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    println!(
        "  format 3: {:.1} MB ({:+.0}%), saved in {written_at:.2?} ({units} units), opened again in {reread_at:.2?} ({read_steps} units)",
        mb(saved.len()),
        100.0 * (saved.len() as f64 / size as f64 - 1.0)
    );
    assert_same(&again.project, &ProjectFile { read_version: Some(FORMAT_VERSION.into()), ..p.clone() });
    println!("  opened again, the same project");
    // Every measure the import leaves out taken, on every core, as the
    // window measures them in the background: the project saved with them
    // all, and opened again.
    let started = Instant::now();
    let mut full = p.clone();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let chunk = full.runs.len().div_ceil(threads).max(1);
    let airfoils = &full.airfoils;
    let cpu = std::sync::Mutex::new(std::time::Duration::ZERO);
    std::thread::scope(|scope| {
        for runs in full.runs.chunks_mut(chunk) {
            let cpu = &cpu;
            scope.spawn(move || {
                let started = Instant::now();
                for run in runs {
                    let run = Arc::make_mut(run);
                    let outline = &airfoils[airfoils.binary_search_by_key(&run.airfoil, |a| a.key).unwrap()].outline;
                    let (curves, degree) = (run.result.curves(), run.result.degree);
                    if let Some(report) = &mut run.result.report {
                        report.complete(&outline.coordinates, &curves, degree, true);
                    }
                }
                *cpu.lock().unwrap() += started.elapsed();
            });
        }
    });
    let measured_at = started.elapsed();
    let lacking = full.runs.iter().filter_map(|r| r.result.report.as_ref()).filter(|r| r.lacks_curvature() || r.lacks_shape()).count();
    let started = Instant::now();
    let measured = project_bytes(&full).unwrap();
    let measured_written_at = started.elapsed();
    let started = Instant::now();
    let Ok(Opened::Format3(reader)) = open(measured.clone()) else { panic!("not of format 3") };
    let back = reader.finish().unwrap();
    let measured_read_at = started.elapsed();
    println!(
        "  measured on {threads} threads in {measured_at:.2?} ({:.2?} of work), {lacking} runs lacking after; saved with every measure: {:.1} MB ({:+.0}% of the file), written in {measured_written_at:.2?}, opened again in {measured_read_at:.2?}",
        *cpu.lock().unwrap(),
        mb(measured.len()),
        100.0 * (measured.len() as f64 / size as f64 - 1.0)
    );
    assert_same(&back.project, &ProjectFile { read_version: Some(FORMAT_VERSION.into()), ..full.clone() });
    assert_eq!(lacking, 0);
    let unexpected: Vec<&String> = warnings.iter().filter(|w| !(retired && retired_optimizer(w))).collect();
    assert!(unexpected.is_empty(), "{} warnings: {:?}", unexpected.len(), &unexpected[..unexpected.len().min(10)]);
    assert!(changed.is_empty(), "unlike the file: {changed:?}");
    assert_eq!(paths, paths_of(old.runs.len()), "runs on (a) the cut kept, (b) the cut of their settings, (c) none");
    assert!(unlike.is_empty(), "runs on a cut other than the one their settings make by format 2's rule: {unlike:?}");
}

/// What of the file, as the reader of before read it (`old`), the import
/// `p` does not hold as it was: the counts, each airfoil's outline in file
/// order, and each run and search under its number, a run with its
/// airfoil, search, settings, curve, outcome, history and (of a run of its
/// own) date, floats bit for bit.
fn unlike_the_file(p: &ProjectFile, old: &legacy::ProjectFile) -> Vec<String> {
    let mut changed = vec![];
    let counts = |airfoils: usize, runs: usize, searches: usize| format!("{airfoils} airfoils, {runs} runs, {searches} searches");
    let (now, then) = (
        counts(p.airfoils.len(), p.runs.len(), p.searches.len()),
        counts(old.airfoils.len(), old.runs.len(), old.searches.len()),
    );
    if now != then {
        changed.push(format!("{now}, not {then}"));
    }
    for (i, (a, o)) in p.airfoils.iter().zip(&old.airfoils).enumerate() {
        if a.key != AirfoilKey(i as u32 + 1) || a.outline != o.data.outline() {
            changed.push(format!("airfoil {}", i + 1));
        }
    }
    let key: HashMap<&str, AirfoilKey> = old.airfoils.iter().enumerate().map(|(i, a)| (a.id.as_str(), AirfoilKey(i as u32 + 1))).collect();
    // A run is a fit of the first search of the id it names.
    let mut search_number: HashMap<&str, usize> = HashMap::new();
    for s in &old.searches {
        search_number.entry(s.search_id.as_str()).or_insert(s.number);
    }
    let curve = |r: &FitResult| {
        let points: Vec<Vec<(u64, u64)>> = r.section_control_points.iter().map(|s| s.iter().map(|p| (p.x.to_bits(), p.y.to_bits())).collect()).collect();
        let knots: Vec<Vec<u64>> = r.section_knots.iter().map(|s| s.iter().map(|k| k.to_bits()).collect()).collect();
        let outcome = (r.final_error.to_bits(), r.num_iterations, r.num_evaluations, r.elapsed_seconds.to_bits(), r.converged, r.cancelled);
        (r.degree, points, knots, outcome)
    };
    let history = |h: &[IterationRecord]| h.iter().map(|h| (h.iteration, h.error.to_bits(), h.elapsed_seconds.to_bits())).collect::<Vec<_>>();
    for o in &old.runs {
        let Some(r) = u32::try_from(o.number).ok().and_then(|n| p.run(n)) else {
            changed.push(format!("run {} is not held", o.number));
            continue;
        };
        let search = o.search.as_deref().and_then(|id| search_number.get(id)).map(|&n| n as u32);
        let same = r.airfoil == key[o.airfoil.as_str()]
            && r.search == search
            && (&r.spline_config, &r.optimization_config) == (&o.spline_config, &o.optimization_config)
            && curve(&r.result) == curve(&o.result)
            && history(&r.loss_history) == history(&o.loss_history)
            && (r.search.is_some() || r.timestamp == o.timestamp);
        if !same {
            changed.push(format!("run {}", o.number));
        }
    }
    for o in &old.searches {
        let same = u32::try_from(o.number)
            .ok()
            .and_then(|n| p.search(n))
            .is_some_and(|s| (&s.spline_config, &s.optimization_config, &s.timestamp) == (&o.spline_config, &o.optimization_config, &o.timestamp));
        if !same {
            changed.push(format!("search {}", o.number));
        }
    }
    changed
}
