//! Outputs of the Python implementation (frozen in `fixtures/`) reproduced:
//! the airfoil reader on fuzzed files, and the CAD, spline and airfoil
//! files byte for byte (timestamps aside).

use serde_json::Value;
use spline_fitter::bspline_varpro::export::{merge_curves, to_dxf, to_iges, to_step, Units};
use spline_fitter::geometry::Chord;
use spline_fitter::io::{export_airfoil_data, export_spline_data, parse_airfoil_text, LoadFrame, SplineFile};
use spline_fitter::{BSpline, Vec2};

fn points(v: &Value) -> Vec<Vec2> {
    v.as_array().unwrap().iter().map(|p| Vec2::new(p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect()
}

fn curve(v: &Value) -> BSpline {
    BSpline {
        degree: v["degree"].as_u64().unwrap() as usize,
        knots: v["knots"].as_array().unwrap().iter().map(|k| k.as_f64().unwrap()).collect(),
        control_points: points(&v["control_points"]),
    }
}

/// Python always normalized what it read, and never turned it; Rust keeps
/// the file's frame unless asked.
const NORMALIZE: LoadFrame = LoadFrame { normalize: true, align: false };

#[test]
fn airfoil_reader_matches_python() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixtures/airfoil_texts.json")).unwrap();
    let mut placed_otherwise = 0;
    for (i, case) in cases.iter().enumerate() {
        let text = case["text"].as_str().unwrap();
        let parsed = parse_airfoil_text(text, Some("file"));
        match (&case["coords"], parsed) {
            (Value::Null, None) => {}
            (Value::Null, Some(p)) => panic!("case {i}: Python found no coordinates, Rust {} points\n{text}", p.coords.len()),
            (_, None) => panic!("case {i}: Rust found no coordinates\n{text}"),
            (expected, Some(p)) => {
                assert_eq!(p.name.as_deref(), case["name"].as_str(), "case {i}\n{text}");
                // Rust drops repeated and stray points, which Python keeps:
                // the points as read are Python's.
                let (coords, precision) = p.as_read(NORMALIZE);
                if !p.cleanup.any() {
                    assert_eq!((coords.clone(), precision), p.corrected(NORMALIZE), "case {i}\n{text}");
                }
                // Python took the fewest decimals of plain and e-notation
                // numbers, so an integer row ("999 999") among numbers in
                // e-notation gave the file none; Rust counts the decimals the
                // values use, which an integer fills none of
                // (docs/differences-from-python.md).
                let python = case["precision"].as_i64().unwrap();
                // The ends of these points are the farthest from their
                // midpoint: no leading edge apart from the trailing edge, so
                // no chord, and Normalize leaves the points as they are
                // (Python measured its chord along x).
                if i == 3 {
                    assert_eq!((coords, precision), p.as_read(LoadFrame::default()), "case {i}
{text}");
                    continue;
                }
                let decimals = match i {
                    2 => 3,
                    36 => 4,
                    81 => 2,
                    188 => 5,
                    399 => 3,
                    452 => 6,
                    581 => 5,
                    _ => python,
                };
                assert_eq!(precision as i64, decimals, "case {i} (Python {python})\n{text}");
                let expected = points(expected);
                assert_eq!(coords.len(), expected.len(), "case {i}\n{text}");
                if close(&coords, &expected) {
                    continue;
                }
                // Python's leading edge was the smallest x, its chord
                // measured along x, and the trailing-edge midpoint moved to
                // y = 0; Rust's leading edge is the point farthest from the
                // trailing-edge midpoint, moved to (0, 0), and the chord is
                // its distance from there
                // (docs/differences-from-python.md). Where Python left that
                // point off (0, 0) (the leading edge not level with the
                // trailing edge, or another point farthest from it), the two
                // differ by a move and a scale: Python's points placed by
                // Rust's rule are Rust's.
                let chord = Chord::of(&expected).unwrap();
                assert!(chord.leading != Vec2::zeros() || chord.length() != 1.0, "case {i}\n{text}");
                let placed: Vec<Vec2> = expected.iter().map(|q| (q - chord.leading) / chord.length()).collect();
                assert!(close(&coords, &placed), "case {i}: {coords:?} != {placed:?}\n{text}");
                placed_otherwise += 1;
            }
        }
    }
    // Normalize places every file exactly by the farthest-point rule, one
    // within 5e-3 of a unit chord too (Python kept those as written).
    assert_eq!(placed_otherwise, 81);
}

/// The same points to within rounding.
fn close(a: &[Vec2], b: &[Vec2]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).norm() <= 1e-12 * (1.0 + b.norm()))
}

fn exports() -> Value {
    serde_json::from_str(include_str!("fixtures/exports.json")).unwrap()
}

fn without_stamps(text: &str) -> String {
    let re = regex::Regex::new(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d|\d{8}\.\d{6}").unwrap();
    re.replace_all(text, "STAMP").into_owned()
}

#[test]
fn cad_files_match_python() {
    let data = exports();
    let curves: Vec<BSpline> = data["curves"].as_array().unwrap().iter().map(curve).collect();
    for (name, units) in [("mm", Units::Millimetre), ("m", Units::Metre), ("inch", Units::Inch)] {
        let step = without_stamps(&to_step(&curves, "NACA 2412 é", 1.5, units).unwrap());
        assert_eq!(step, data[format!("step_{name}")].as_str().unwrap(), "STEP {name}");
        let iges = without_stamps(&to_iges(&curves, "NACA 2412 é", 1.5, units).unwrap());
        assert_eq!(iges, data[format!("iges_{name}")].as_str().unwrap(), "IGES {name}");
        let dxf = to_dxf(&curves, 1.5, "Profil Ä", units).unwrap();
        assert_eq!(dxf, data[format!("dxf_{name}")].as_str().unwrap(), "DXF {name}");
    }
    let merged = merge_curves(&curves).unwrap();
    let expected = curve(&data["merged"]);
    assert_eq!(merged.knots.len(), expected.knots.len());
    for (a, b) in merged.knots.iter().zip(&expected.knots) {
        assert!((a - b).abs() < 1e-12);
    }
    for (a, b) in merged.control_points.iter().zip(&expected.control_points) {
        assert!((a - b).norm() < 1e-9);
    }
}

#[test]
fn spline_and_airfoil_files_match_python() {
    let data = exports();
    let curves: Vec<BSpline> = data["curves"].as_array().unwrap().iter().map(curve).collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.spline.dat");
    let spline = SplineFile {
        name: "#NACA 2412".into(),
        degree: Some(5),
        control_points: curves.iter().map(|c| c.control_points.clone()).collect(),
        knots: Some(curves.iter().map(|c| c.knots.clone()).collect()),
        continuity: Some(vec!["G3".into()]),
    };
    export_spline_data(&path, &spline, Some(12)).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), data["spline_file"].as_str().unwrap());
    let dat = dir.path().join("a.dat");
    let pts: Vec<Vec2> = spline_fitter::bspline_varpro::airfoil::Naca4::new("2412", true)
        .unwrap()
        .points(41)
        .iter()
        .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
        .collect();
    export_airfoil_data(&dat, &pts, Some("NACA 2412"), Some(6)).unwrap();
    assert_eq!(std::fs::read_to_string(&dat).unwrap(), data["dat_file"].as_str().unwrap());
}

#[test]
fn projects_round_trip_with_python() {
    use spline_fitter::project::v3::{open, project_bytes, Opened, FORMAT_VERSION};
    use spline_fitter::project::ProjectFile;
    let bytes = include_bytes!("fixtures/python.asfproj").to_vec();
    let Ok(Opened::Older(import)) = open(bytes) else { panic!("Python's project is not imported") };
    let loaded = import.finish().unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let project = &loaded.project;
    assert_eq!(project.read_version.as_deref(), Some("1.0.0"));
    assert_eq!(project.runs.iter().map(|r| r.number).collect::<Vec<_>>(), vec![1, 2]);
    let report = project.runs[0].result.report.as_ref().unwrap();
    // It keeps its deviations; the curvature measures and the shape Python
    // took otherwise are left out, to be measured as this version measures.
    assert!(report.max_deviation.is_finite() && report.rms_deviation.is_finite());
    assert!(report.lacks_curvature() && report.lacks_shape());
    // Python's project has one airfoil, which its runs fitted.
    assert_eq!(project.airfoils.len(), 1);
    assert!(project.runs.iter().all(|r| r.airfoil == project.airfoils[0].key));
    // Rust writes what it read, field for field, in its own format.
    let bytes = project_bytes(project).unwrap();
    let Ok(Opened::Format3(reader)) = open(bytes.clone()) else { panic!("not written in format 3") };
    let again = reader.finish().unwrap();
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.project, ProjectFile { read_version: Some(FORMAT_VERSION.into()), ..project.clone() });
    if let Some(path) = std::env::var_os("SPLINE_FITTER_PROJECT_OUT") {
        std::fs::write(path, bytes).unwrap();
    }
}
