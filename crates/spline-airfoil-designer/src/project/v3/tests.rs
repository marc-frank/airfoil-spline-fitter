//! The project file of format 3: the golden file, random projects, reading
//! in steps, every refusal with its place, the dispatch and the writer.

use serde::ser::SerializeMap;

use super::*;
use crate::analysis::fit_report_for;
use crate::models::open_uniform_sections;
use crate::project::model::tests::{curve, project, run};

/// The example of the design.
const GOLDEN: &[u8] = include_bytes!("../../../tests/fixtures/format3.asfproj");

/// The head of a small file, open for its airfoils.
const HEAD: &str =
    r#"{"format_version":3,"created":"","saved":"","app":"","platform":"","next_run":1,"next_search":1,"#;

/// The project of a file of format 3, read at once.
fn read(bytes: &[u8]) -> Result<ProjectFile> {
    match open(bytes.to_vec())? {
        Opened::Format3(reader) => reader.finish().map(|loaded| {
            assert!(loaded.warnings.is_empty());
            loaded.project
        }),
        Opened::Older(_) => panic!("not of format 3: {}", String::from_utf8_lossy(bytes)),
    }
}

/// Why a file of format 3 is refused.
fn refusal(text: &str) -> String {
    match read(text.as_bytes()) {
        Ok(_) => panic!("read: {text}"),
        Err(e) => e.0,
    }
}

fn golden_text() -> &'static str {
    std::str::from_utf8(GOLDEN).unwrap()
}

/// The golden file with the first `from` at or after `after` replaced by
/// `to`.
fn golden_edit(after: &str, from: &str, to: &str) -> String {
    let text = golden_text();
    let start = text.find(after).unwrap_or_else(|| panic!("no {after}"));
    let at = start + text[start..].find(from).unwrap_or_else(|| panic!("no {from} after {after}"));
    format!("{}{to}{}", &text[..at], &text[at + from.len()..])
}

/// What serde says of a text that is not JSON, read whole, as the reader
/// says it.
fn not_json(text: &str) -> String {
    let e = serde_json::from_str::<Node>(text).err().unwrap_or_else(|| panic!("JSON: {text}"));
    format!("The file is not a project file: {e}.")
}

// ---------------------------------------------------------------------------
// The golden file

fn points(xy: &[f64]) -> Vec<Vec2> {
    xy.chunks(2).map(|p| Vec2::new(p[0], p[1])).collect()
}

/// A loss history counted from 1.
fn history(error: &[f64], seconds: &[f64]) -> Vec<IterationRecord> {
    error.iter().zip(seconds).enumerate().map(|(i, (&error, &elapsed_seconds))| IterationRecord { iteration: i + 1, error, elapsed_seconds }).collect()
}

/// A converged curve, on open uniform knots unless it has its own, of an
/// outcome (error, iterations and as many evaluations, seconds).
fn fitted(sections: Vec<Vec<Vec2>>, knots: Option<Vec<Vec<f64>>>, (error, iterations, seconds): (f64, usize, f64), message: &str) -> FitResult {
    FitResult {
        section_knots: knots.unwrap_or_else(|| open_uniform_sections(3, &sections).unwrap()),
        section_control_points: sections,
        degree: 3,
        final_error: error,
        num_iterations: iterations,
        num_evaluations: iterations,
        elapsed_seconds: seconds,
        converged: true,
        cancelled: false,
        report: None,
        rms_error: error,
        message: message.into(),
    }
}

/// The deviation measured: the largest, its point, the RMS and the
/// largest per section.
type Deviations<'a> = (f64, Option<usize>, f64, &'a [f64]);

/// The fairness measured: curvature extrema, inflections, roughness,
/// largest curvature slope and curvature, the leading edge radius, and per
/// junction its gap, tangent angle, curvature jump and curvature slope jump.
type Fairness = (usize, Option<usize>, f64, f64, f64, Option<f64>, Vec<[f64; 4]>);

/// A report of `result` with these measurements, echoing it as reading
/// does.
fn measured(result: &FitResult, deviations: Deviations, f: Fairness, shape: [f64; 4], precision: i32, options: &OptimizationConfig) -> Report {
    let mut report = Report {
        max_deviation: deviations.0,
        worst_point: deviations.1,
        rms_deviation: deviations.2,
        section_max_deviation: deviations.3.to_vec(),
        control_points: 0,
        section_control_points: vec![],
        section_interior_knots: vec![],
        degree: 0,
        tolerance: None,
        tolerance_metric: ToleranceMetric::MaxDeviation,
        precision_floor: None,
        fairness: Some(FairnessReport {
            curvature_extrema: f.0,
            inflections: f.1,
            roughness: f.2,
            max_curvature_slope: f.3,
            max_curvature: f.4,
            junctions: f
                .6
                .iter()
                .map(|j| JunctionReport { gap: j[0], tangent_angle_deg: j[1], curvature_jump: j[2], curvature_slope_jump: j[3], size: None })
                .collect(),
            leading_edge_radius: f.5,
        }),
        shape: Some(ShapeReport { max_thickness: shape[0], max_thickness_x: shape[1], max_camber: shape[2], max_camber_x: shape[3] }),
        shape_measured: true,
    };
    report.echo(result, Some(precision), 1.0, options.tolerance, options.tolerance_metric);
    report
}

/// Gives the junctions of a run's report their sizes, κ and dκ/ds.
fn sized(run: &mut Run, sizes: &[[f64; 2]]) {
    let fairness = run.result.report.as_mut().unwrap().fairness.as_mut().unwrap();
    for (j, s) in fairness.junctions.iter_mut().zip(sizes) {
        j.size = Some(JunctionSize { curvature: s[0], curvature_slope: s[1] });
    }
}

/// Settings of degree 3 as the example sets them.
fn settings(control_points: usize, sections: usize, continuity: ContinuityMode, optimizer: OptimizerType) -> (SplineConfig, OptimizationConfig) {
    let config = SplineConfig {
        degree: 3,
        num_control_points: control_points,
        num_sections: sections,
        continuity,
        geometric_continuity: true,
        junction_continuity: vec![],
        bezier: false,
        split_at_corners: true,
    };
    let options = OptimizationConfig {
        optimizer,
        optimize_le_position: false,
        smoothing_weight: 0.001,
        parameterization: Parameterization::Centripetal,
        tolerance: None,
        tolerance_metric: ToleranceMetric::MaxDeviation,
        knot_placement: KnotPlacement::Uniform,
        min_knot_gap: 0.2,
    };
    (config, options)
}

/// A cut of now: these junctions, the layout's, some on a corner.
fn cut(junctions: &[usize], corners: &[usize]) -> Cut {
    let seams = junctions.iter().enumerate().map(|(k, j)| Seam { corner: corners.contains(j), layout: Some(k) }).collect();
    Cut::on_points(junctions.to_vec(), seams)
}

/// The project the golden file holds, written out by hand.
fn golden() -> ProjectFile {
    let naca = Arc::new(ProjectAirfoil {
        key: AirfoilKey(1),
        outline: Outline {
            coordinates: points(&[1.0, 0.00126, 0.75, 0.03315, 0.4, 0.05803, 0.1, 0.04683, 0.0, 0.0, 0.1, -0.04683, 0.4, -0.05803, 0.75, -0.03315, 1.0, -0.00126]),
            filename: "naca0012".into(),
            name: "NACA 0012".into(),
            precision: 5,
        },
    });
    let wedge = Arc::new(ProjectAirfoil {
        key: AirfoilKey(2),
        outline: Outline {
            coordinates: points(&[1.0, 0.0, 0.75, 0.025, 0.5, 0.05, 0.25, 0.025, 0.0, 0.0, 0.25, -0.025, 0.5, -0.05, 0.75, -0.025, 1.0, 0.0]),
            filename: "wedge10".into(),
            name: "Wedge 10%".into(),
            precision: 4,
        },
    });
    let plain = |number: u32, airfoil: &ProjectAirfoil, timestamp: &str, (spline_config, optimization_config): (SplineConfig, OptimizationConfig), cut: Cut| Run {
        number,
        airfoil: airfoil.key,
        search: None,
        timestamp: timestamp.into(),
        spline_config,
        optimization_config,
        cut: Some(cut),
        result: curve(),
        loss_history: vec![],
        transform: None,
    };

    let mut run1 = plain(1, &naca, "2026-12-07T10:13:02.114502+01:00", settings(5, 2, ContinuityMode::G2, OptimizerType::VarPro), cut(&[4], &[]));
    run1.result = fitted(
        vec![
            points(&[1.0, 0.00126, 0.62, 0.0702, 0.18, 0.0815, 0.0, 0.0298, 0.0, 0.0]),
            points(&[0.0, 0.0, 0.0, -0.0298, 0.18, -0.0815, 0.62, -0.0702, 1.0, -0.00126]),
        ],
        None,
        (0.00031472918830214, 4, 0.0412),
        "`ftol` termination condition is satisfied.",
    );
    run1.loss_history = history(&[0.0042, 0.00091, 0.00034, 0.00031472918830214], &[0.003, 0.011, 0.024, 0.0412]);
    run1.result.report = Some(measured(
        &run1.result,
        (0.00071834, Some(3), 0.00030911, &[0.00071834, 0.00069915]),
        (2, Some(0), 41.27, 3120.5, 62.81, Some(0.01592), vec![[0.0, 0.0, 0.0, 812.4]]),
        [0.11934, 0.3012, 0.0, 0.0],
        5,
        &run1.optimization_config,
    ));
    sized(&mut run1, &[[62.81, 3120.5]]);

    let (config, mut options) = settings(6, 1, ContinuityMode::G3, OptimizerType::DirectLsq);
    options.parameterization = Parameterization::ArcLength;
    let mut run2 = plain(2, &naca, "2026-12-07T10:20:45.903311+01:00", (config, options), cut(&[], &[]));
    run2.result = fitted(vec![points(&[1.0, 0.00126, 0.58, 0.0768, 0.02, 0.0496, 0.02, -0.0496, 0.58, -0.0768, 1.0, -0.00126])], None, (0.0021173, 1, 0.0009), "");
    run2.loss_history = history(&[0.0021173], &[0.0009]);
    // Normalized and aligned on its curve's chord.
    run2.transform = Some(Chord { leading: Vec2::new(0.05499999999999998, 4.336808689942018e-19), trailing: Vec2::new(1.0, 0.0) });
    run2.result.report = Some(measured(
        &run2.result,
        (0.0048112, None, 0.0019874, &[0.0048112]),
        (3, None, 88.4, 5408.2, 71.3, Some(0.01402), vec![]),
        [0.1187, 0.2911, 0.0, 0.0],
        5,
        &run2.optimization_config,
    ));

    let mut run3 = plain(3, &wedge, "2026-12-07T10:35:51.020871+01:00", settings(5, 2, ContinuityMode::G2, OptimizerType::VarPro), cut(&[4], &[4]));
    run3.result = fitted(
        vec![points(&[1.0, 0.0, 0.74, 0.0262, 0.5, 0.0538, 0.24, 0.0251, 0.0, 0.0]), points(&[0.0, 0.0, 0.24, -0.0251, 0.5, -0.0538, 0.74, -0.0262, 1.0, 0.0])],
        None,
        (0.00052107, 6, 0.0301),
        "",
    );
    run3.loss_history = history(&[0.0093, 0.0027, 0.00098, 0.00061, 0.00053, 0.00052107], &[0.004, 0.009, 0.015, 0.02, 0.025, 0.0301]);
    run3.result.report = Some(measured(
        &run3.result,
        (0.0019, Some(5), 0.00061, &[0.0019, 0.0018]),
        (2, Some(0), 12.9, 210.7, 4.31, None, vec![[0.0, 11.73, 5.12, 64.9]]),
        [0.1036, 0.5, 0.0, 0.0],
        4,
        &run3.optimization_config,
    ));
    sized(&mut run3, &[[4.31, 210.7]]);

    let (spline_config, mut optimization_config) = settings(4, 1, ContinuityMode::G3, OptimizerType::VarPro);
    optimization_config.tolerance = Some(0.0005);
    optimization_config.knot_placement = KnotPlacement::Free;
    optimization_config.min_knot_gap = 0.05;
    let search = Search {
        number: 1,
        airfoil: wedge.key,
        timestamp: "2026-12-07T10:41:19.448170+01:00".into(),
        spline_config,
        optimization_config,
        cut: Some(cut(&[], &[])),
        outcome: SearchOutcomeStored {
            control_points: 5,
            max_deviation: 0.00047,
            deviation: Some(0.00047),
            met: true,
            cancelled: false,
            fits: 2,
            evaluations: 7,
            seconds: 0.0613,
            message: "Within tolerance 0.0005.".into(),
        },
        ended_on: Some(5),
    };
    let fit = |number: u32, result: FitResult, loss_history: Vec<IterationRecord>| {
        let (spline_config, optimization_config) = search.derived_fit_settings(&result);
        Run {
            number,
            airfoil: wedge.key,
            search: Some(1),
            timestamp: search.timestamp.clone(),
            spline_config,
            optimization_config,
            cut: search.cut.clone(),
            result,
            loss_history,
            transform: None,
        }
    };
    let mut result = fitted(vec![points(&[1.0, 0.0, -0.21, 0.0904, -0.21, -0.0904, 1.0, 0.0])], None, (0.0041, 3, 0.0228), "");
    result.report = Some(measured(
        &result,
        (0.0093, Some(2), 0.0042, &[0.0093]),
        (1, Some(2), 7.2, 95.1, 9.8, Some(0.1021), vec![]),
        [0.1356, 0.2133, 0.0, 0.0],
        4,
        &search.optimization_config,
    ));
    let fit4 = fit(4, result, history(&[0.0112, 0.0049, 0.0041], &[0.008, 0.016, 0.0228]));
    let mut result = fitted(
        vec![points(&[1.0, 0.0, 0.31, 0.0705, -0.06, 0.0, 0.31, -0.0705, 1.0, 0.0])],
        Some(vec![vec![0.0, 0.0, 0.0, 0.0, 0.4731, 1.0, 1.0, 1.0, 1.0]]),
        (0.00018, 4, 0.0385),
        "",
    );
    result.report = Some(measured(
        &result,
        (0.00047, Some(6), 0.00019, &[0.00047]),
        (1, Some(0), 31.6, 902.4, 38.2, Some(0.0262), vec![]),
        [0.1012, 0.4874, 0.0, 0.0],
        4,
        &search.optimization_config,
    ));
    let mut fit5 = fit(5, result, history(&[0.0035, 0.00071, 0.00021, 0.00018], &[0.009, 0.019, 0.029, 0.0385]));
    fit5.transform = Some(Chord { leading: Vec2::new(0.12513856594135758, 0.0010105427152976819), trailing: Vec2::new(1.0, 0.0) });

    ProjectFile {
        created: "2026-12-07T10:12:40.118734+01:00".into(),
        saved: "2026-12-07T11:02:13.903215+01:00".into(),
        app: "0.3.0".into(),
        platform: "Windows".into(),
        read_version: Some(FORMAT_VERSION.into()),
        next_run: 6,
        next_search: 2,
        airfoils: vec![naca, wedge],
        runs: [run1, run2, run3, fit4, fit5].into_iter().map(Arc::new).collect(),
        searches: vec![Arc::new(search)],
        next_key: 3,
    }
}

/// The example of the design reads into its project, and the writer
/// writes that project to the same bytes.
#[test]
fn the_golden_file_reads_into_its_project_and_back() {
    let p = read(GOLDEN).unwrap();
    assert_eq!(p, golden());
    assert_eq!(String::from_utf8(project_bytes(&p).unwrap()).unwrap(), golden_text());
    assert_eq!(project_bytes(&golden()).unwrap(), GOLDEN);
    // A report says where its worst point is and counts the inflections;
    // run 2's, written before it did, has neither, and is saved without.
    let report = |n: u32| p.run(n).unwrap().result.report.as_ref().unwrap();
    let measures = |n: u32| (report(n).worst_point, report(n).fairness.as_ref().unwrap().inflections);
    assert_eq!(
        [1, 2, 3, 4, 5].map(measures),
        [(Some(3), Some(0)), (None, None), (Some(5), Some(0)), (Some(2), Some(2)), (Some(6), Some(0))]
    );
    let run2 = golden_text().lines().find(|l| l.starts_with("{\"number\":2,")).unwrap();
    assert!(!run2.contains("worst_point") && !run2.contains("inflections"));
    // Its fits are runs of their search, in the order of their numbers.
    assert_eq!(p.fits_of(1).map(|r| r.number).collect::<Vec<_>>(), [4, 5]);
    assert_eq!(p.runs_of(AirfoilKey(2)).map(|r| r.number).collect::<Vec<_>>(), [3, 4, 5]);
}

/// A save stamps the project as saved now, by this application on this
/// platform, and the file says so.
#[test]
fn a_save_is_stamped_now() {
    let mut p = read(GOLDEN).unwrap();
    let text = String::from_utf8(ProjectWriter::new(&mut p, Vec::new()).finish().unwrap()).unwrap();
    assert_ne!(p.saved, golden().saved);
    assert_eq!((p.app.as_str(), p.platform.clone()), (crate::VERSION, platform()));
    assert!(text.contains(&format!("\n\"saved\":\"{}\",\n\"app\":\"{}\",\n", p.saved, crate::VERSION)));
    assert_eq!(read(text.as_bytes()).unwrap(), p);
}

/// Keys a later minor version adds are skipped, and keys written out at
/// what leaving them out means read as left out: the same project, which
/// saves to the golden bytes.
#[test]
fn unknown_keys_and_written_defaults_read_as_left_out() {
    let mut text = golden_text().to_string();
    let mut edit = |after: &str, from: &str, to: &str| {
        let start = text.find(after).unwrap();
        let at = start + text[start..].find(from).unwrap();
        text.replace_range(at..at + from.len(), to);
    };
    let knots = serde_json::to_string(&bspline_varpro::open_uniform_knots(3, 6).unwrap()).unwrap();
    edit("\"platform\"", "\n", "\n\"view\":{\"zoom\":[1,{\"a\":\"]}\"}]},\n");
    edit("{\"name\":\"NACA", "\"decimals\":5,", "\"decimals\":5,\"source\":null,");
    edit("{\"name\":\"NACA", "],\"searches\":[]", "],\"searches\":[],\"later\":[]");
    edit("{\"number\":1,", "\"min_knot_gap\":0.2}", "\"min_knot_gap\":0.2,\"future\":\"G9\"}");
    edit("{\"number\":1,", "\"corners\":[]}", "\"corners\":[],\"layout\":[0]}");
    edit("{\"number\":1,", "\"seconds\":0.0412,", "\"seconds\":0.0412,\"rms_error\":0.00031472918830214,");
    edit("{\"number\":1,", "\"max_camber_x\":0.0}", "\"max_camber_x\":0.0,\"area\":1}");
    edit("{\"number\":1,", "\"curvature_slope_jump\":[812.4]", "\"curvature_slope_jump\":[812.4],\"note\":\"\"");
    edit("{\"number\":2,", "\"cancelled\":false}", "\"cancelled\":false,\"message\":\"\"}");
    edit("{\"number\":2,", "\"seconds\":[0.0009]}", "\"seconds\":[0.0009],\"iteration\":[1]}");
    edit("{\"number\":2,", "1.0,-0.00126]]}", &format!("1.0,-0.00126]],\"knots\":[{knots}]}}"));
    edit("\"searches\":[\n", "\"seconds\":0.0613,", "\"seconds\":0.0613,\"best\":4,");
    edit("\"searches\":[\n", "\"ended_on\":5,", "\"ended_on\":5,\"note\":[null],");
    edit("{\"number\":4,", "{\"number\":4,", &format!("{{\"number\":4,\"settings\":{FIT_SETTINGS},"));
    edit("{\"number\":5,", "\"converged\":true,", "\"converged\":true,\"why\":{},");
    assert_eq!(read(text.as_bytes()).unwrap(), golden());
    assert_eq!(project_bytes(&read(text.as_bytes()).unwrap()).unwrap(), GOLDEN);
    // Spaced and broken into lines otherwise, or all on one line.
    let node: Node = serde_json::from_slice(GOLDEN).unwrap();
    assert_eq!(read(&serde_json::to_vec_pretty(&node).unwrap()).unwrap(), golden());
    assert_eq!(read(&serde_json::to_vec(&node).unwrap()).unwrap(), golden());
}

// ---------------------------------------------------------------------------
// Random projects

/// Projects that look random, the same on every run, of every kind the
/// format holds.
struct Dice {
    state: u64,
    /// The kinds of thing it has made.
    made: HashSet<&'static str>,
}

impl Dice {
    fn new(seed: u64) -> Self {
        Dice { state: seed, made: HashSet::new() }
    }

    /// Splitmix64.
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// From `low` to `high`, both included.
    fn int(&mut self, low: usize, high: usize) -> usize {
        low + (self.next() % (high - low + 1) as u64) as usize
    }

    /// True once in `n` times.
    fn one_in(&mut self, n: u64) -> bool {
        self.next() % n == 0
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn note(&mut self, kind: &'static str) {
        self.made.insert(kind);
    }

    /// A float of any kind the file holds: NaN (the one NaN the file
    /// writes), infinities, signed zeros, subnormals, random bits, whole
    /// numbers, large and plain ones.
    fn float(&mut self) -> f64 {
        match self.next() % 16 {
            0 => {
                self.note("NaN");
                f64::NAN
            }
            1 => {
                self.note("Infinity");
                f64::INFINITY
            }
            2 => {
                self.note("-Infinity");
                f64::NEG_INFINITY
            }
            3 => -0.0,
            4 => 0.0,
            5 => f64::from_bits(self.next() & 0x000f_ffff_ffff_ffff),
            6 => Some(f64::from_bits(self.next())).filter(|x| !x.is_nan()).unwrap_or(f64::NAN),
            7 => (self.next() >> 20) as f64,
            8 => 1e16 * self.unit(),
            _ => self.unit() * 2.0 - 1.0,
        }
    }

    fn finite(&mut self) -> f64 {
        loop {
            let x = self.float();
            if x.is_finite() {
                return x;
            }
        }
    }

    /// A text with what JSON escapes, and more.
    fn text(&mut self) -> String {
        const TEXTS: [&str; 8] =
            ["", "NACA 0012", "Wedge \"10%\"", "back\\slash/", "tab\tnew\nline\r", "unicode \u{e9}\u{df} \u{4e2d}\u{6587} \u{1f389}", "\u{0}\u{1f}\u{7f}", "\u{2028}</script>"];
        TEXTS[self.int(0, TEXTS.len() - 1)].to_string()
    }

    /// A count: small, or as large as the file holds.
    fn count(&mut self) -> usize {
        match self.next() % 4 {
            0 => u32::MAX as usize,
            1 => self.next() as u32 as usize,
            _ => self.int(0, 20),
        }
    }

    /// Numbers in no order, with gaps where items were deleted.
    fn numbers(&mut self, count: usize) -> Vec<u32> {
        let mut numbers = Vec::with_capacity(count);
        let mut n = 0;
        for _ in 0..count {
            n += self.int(1, 3) as u32;
            numbers.push(n);
        }
        for i in (1..numbers.len()).rev() {
            let j = self.int(0, i);
            numbers.swap(i, j);
        }
        numbers
    }

    fn outline(&mut self) -> Outline {
        let n = self.int(6, 14);
        let coordinates = (0..n).map(|_| Vec2::new(self.float(), self.float())).collect();
        let precision = match self.next() % 5 {
            0 => i32::MIN,
            1 => i32::MAX,
            2 => self.next() as i32,
            _ => self.int(0, 18) as i32,
        };
        Outline { coordinates, filename: self.text(), name: self.text(), precision }
    }

    /// Valid settings, with a tolerance or without.
    fn settings(&mut self, tolerance: bool) -> (SplineConfig, OptimizationConfig) {
        let degree = self.int(1, 5);
        let sections = self.int(1, 4);
        let bezier = self.one_in(5);
        let carried = degree.min(3);
        let junction_continuity: Vec<String> = if sections > 1 && self.one_in(3) {
            self.note("per junction");
            (1..sections).map(|_| format!("{}{}", if self.one_in(2) { 'G' } else { 'C' }, self.int(0, carried))).collect()
        } else {
            vec![]
        };
        let config = SplineConfig {
            degree,
            num_control_points: if bezier { degree + 1 } else { self.int(1, 9) },
            num_sections: sections,
            continuity: ContinuityMode::from_order(self.int(0, carried)),
            geometric_continuity: self.one_in(2),
            junction_continuity,
            bezier,
            split_at_corners: self.one_in(2),
        };
        let options = OptimizationConfig {
            optimizer: if self.one_in(2) { OptimizerType::VarPro } else { OptimizerType::DirectLsq },
            optimize_le_position: self.one_in(2),
            smoothing_weight: self.float(),
            parameterization: if self.one_in(2) { Parameterization::Centripetal } else { Parameterization::ArcLength },
            tolerance: tolerance.then(|| if self.one_in(8) { f64::INFINITY } else { self.unit() * 1e-3 + f64::MIN_POSITIVE }),
            tolerance_metric: if self.one_in(2) { ToleranceMetric::MaxDeviation } else { ToleranceMetric::RmsDeviation },
            knot_placement: if self.one_in(2) { KnotPlacement::Uniform } else { KnotPlacement::Free },
            min_knot_gap: match self.next() % 4 {
                0 => 0.0,
                1 => 0.5,
                _ => self.unit() * 0.5,
            },
        };
        check_settings(&config, &options).unwrap();
        (config, options)
    }

    /// `count` indices of points inside an outline of `points`, increasing.
    fn inside(&mut self, count: usize, points: usize) -> Vec<usize> {
        let mut inside: Vec<usize> = (1..points - 1).collect();
        for i in 0..count {
            let j = self.int(i, inside.len() - 1);
            inside.swap(i, j);
        }
        let mut picked = inside[..count].to_vec();
        picked.sort_unstable();
        picked
    }

    /// A cut of an outline of these points for `config`: of now (the
    /// layout's junctions, some on a corner), of a project whose corners
    /// cut the outline themselves (some of the layout's junctions and
    /// corners beside them), or none.
    fn cut(&mut self, coordinates: &[Vec2], config: &SplineConfig) -> Option<Cut> {
        let points = coordinates.len();
        let layout = config.num_sections - 1;
        match self.next() % 4 {
            0 => {
                self.note("no cut");
                None
            }
            1 => {
                self.note("layout");
                let mut entries: Vec<Option<usize>> = (0..layout).filter(|_| self.one_in(2)).map(Some).collect();
                let room = points - 2 - entries.len();
                let beside = if config.split_at_corners { self.int(0, 2).min(room) } else { 0 };
                for _ in 0..beside {
                    let at = self.int(0, entries.len());
                    entries.insert(at, None);
                }
                let junction_indices = self.inside(entries.len(), points);
                let seams = entries
                    .into_iter()
                    .map(|layout| Seam { corner: layout.is_none() || (config.split_at_corners && self.one_in(3)), layout })
                    .collect();
                Some(Cut::on_points(junction_indices, seams))
            }
            _ => {
                let junction_indices = self.inside(layout, points);
                let seams: Vec<Seam> = (0..layout).map(|k| Seam { corner: config.split_at_corners && self.one_in(3), layout: Some(k) }).collect();
                let mut cut = Cut::on_points(junction_indices, seams);
                // Now and then a junction between two points (where two tie
                // for it), at a finite point; never a corner, nor between
                // two points that are one.
                if let Some(k) = (0..layout).find(|&k| !cut.seams[k].corner && self.one_in(3)) {
                    let Place::Point(after) = cut.junctions[k] else { unreachable!() };
                    let point = Vec2::new(self.finite(), self.finite());
                    cut.junctions[k] = Place::Inserted { after, point };
                    if cut.check(coordinates, config).is_ok() {
                        self.note("inserted junction");
                    } else {
                        cut.junctions[k] = Place::Point(after);
                    }
                }
                Some(cut)
            }
        }
    }

    /// The sections of a curve on `cut`: as many as the cut makes; without
    /// one, mostly as many as its settings say, now and then another count,
    /// as an import keeps a curve whose cut the file does not tell.
    fn sections(&mut self, cut: Option<&Cut>, config: &SplineConfig) -> usize {
        match sections_of(cut) {
            Some(sections) => sections,
            None if self.one_in(3) => {
                self.note("sections other than the settings'");
                self.int(1, 4)
            }
            None => config.num_sections,
        }
    }

    /// A curve of `sections` sections, on open uniform knots or knots of
    /// its own, and its outcome.
    fn curve(&mut self, degree: usize, sections: usize) -> FitResult {
        let section_control_points: Vec<Vec<Vec2>> = (0..sections)
            .map(|_| {
                let n = self.int(degree + 1, degree + 4);
                (0..n).map(|_| Vec2::new(self.float(), self.float())).collect()
            })
            .collect();
        let free = self.one_in(3);
        if free {
            self.note("free knots");
        }
        let section_knots = section_control_points
            .iter()
            .map(|points| match free {
                true => {
                    let mut knots: Vec<f64> = (0..points.len() + degree + 1).map(|_| self.finite()).collect();
                    knots.sort_by(f64::total_cmp);
                    knots
                }
                false => bspline_varpro::open_uniform_knots(degree, points.len()).unwrap(),
            })
            .collect();
        let final_error = self.float();
        let rms_error = match self.one_in(4) {
            true => {
                self.note("rms_error");
                self.float()
            }
            false => final_error,
        };
        FitResult {
            section_control_points,
            degree,
            final_error,
            num_iterations: self.count(),
            num_evaluations: self.count(),
            elapsed_seconds: self.float(),
            converged: self.one_in(2),
            cancelled: self.one_in(2),
            section_knots,
            report: None,
            rms_error,
            message: if self.one_in(2) { self.text() } else { String::new() },
        }
    }

    fn history(&mut self) -> Vec<IterationRecord> {
        let from = match self.next() % 4 {
            0 => {
                self.note("iteration from 0");
                0
            }
            1 => self.int(2, 9),
            _ => 1,
        };
        (0..self.int(0, 5)).map(|i| IterationRecord { iteration: from + i, error: self.float(), elapsed_seconds: self.float() }).collect()
    }

    /// A report of `result`, a curve of an outline of `points` points,
    /// echoing it as reading does, or none.
    fn report(&mut self, result: &FitResult, outline: &Outline, options: &OptimizationConfig) -> Option<Report> {
        let (points, precision) = (outline.coordinates.len(), outline.precision);
        if self.one_in(4) {
            return None;
        }
        let sections = result.section_control_points.len();
        let fairness = (!self.one_in(4)).then(|| FairnessReport {
            curvature_extrema: self.count(),
            inflections: match self.one_in(4) {
                true => {
                    self.note("inflections absent");
                    None
                }
                false => Some(self.count()),
            },
            roughness: self.float(),
            max_curvature_slope: self.float(),
            max_curvature: self.float(),
            junctions: {
                let sized = match self.one_in(3) {
                    true => {
                        self.note("junction sizes absent");
                        false
                    }
                    false => true,
                };
                (1..sections)
                    .map(|_| JunctionReport {
                        gap: self.float(),
                        tangent_angle_deg: self.float(),
                        curvature_jump: self.float(),
                        curvature_slope_jump: self.float(),
                        size: sized.then(|| JunctionSize { curvature: self.float(), curvature_slope: self.float() }),
                    })
                    .collect()
            },
            leading_edge_radius: match self.one_in(3) {
                true => {
                    self.note("leading edge radius null");
                    None
                }
                false => Some(self.float()),
            },
        });
        let (shape, shape_measured) = match self.next() % 3 {
            0 => {
                self.note("shape absent");
                (None, false)
            }
            1 => {
                self.note("shape null");
                (None, true)
            }
            _ => (Some(ShapeReport { max_thickness: self.float(), max_thickness_x: self.float(), max_camber: self.float(), max_camber_x: self.float() }), true),
        };
        let mut report = Report {
            max_deviation: self.float(),
            worst_point: match self.one_in(4) {
                true => {
                    self.note("worst point absent");
                    None
                }
                false => Some(self.int(0, points - 1)),
            },
            rms_deviation: self.float(),
            section_max_deviation: (0..sections).map(|_| self.float()).collect(),
            control_points: 0,
            section_control_points: vec![],
            section_interior_knots: vec![],
            degree: 0,
            tolerance: None,
            tolerance_metric: ToleranceMetric::MaxDeviation,
            precision_floor: None,
            fairness,
            shape,
            shape_measured,
        };
        report.echo(result, Some(precision), outline.chord_frame().length, options.tolerance, options.tolerance_metric);
        Some(report)
    }

    /// A run of its own; now and then one of the tolerance fits of before
    /// 1.2.
    fn plain_run(&mut self, number: u32, airfoil: &ProjectAirfoil) -> Run {
        let tolerance = self.one_in(6);
        if tolerance {
            self.note("tolerance run");
        }
        let (spline_config, optimization_config) = self.settings(tolerance);
        let cut = self.cut(&airfoil.outline.coordinates, &spline_config);
        let sections = self.sections(cut.as_ref(), &spline_config);
        let mut result = self.curve(spline_config.degree, sections);
        result.report = self.report(&result, &airfoil.outline, &optimization_config);
        Run {
            number,
            airfoil: airfoil.key,
            search: None,
            timestamp: self.text(),
            spline_config,
            optimization_config,
            cut,
            result,
            loss_history: self.history(),
            transform: None,
        }
    }

    /// A search with its fits, numbered from `run_numbers`: most with the
    /// settings it gives them, some with their own.
    fn search(&mut self, number: u32, airfoil: &ProjectAirfoil, run_numbers: &mut Vec<u32>) -> (Search, Vec<Run>) {
        let (spline_config, optimization_config) = self.settings(true);
        let cut = self.cut(&airfoil.outline.coordinates, &spline_config);
        let sections = self.sections(cut.as_ref(), &spline_config);
        let mut search = Search {
            number,
            airfoil: airfoil.key,
            timestamp: self.text(),
            spline_config,
            optimization_config,
            cut,
            outcome: SearchOutcomeStored {
                control_points: self.count(),
                max_deviation: self.float(),
                deviation: (!self.one_in(4)).then(|| self.float()),
                met: self.one_in(2),
                cancelled: self.one_in(2),
                fits: self.count(),
                evaluations: self.count(),
                seconds: self.float(),
                message: if self.one_in(2) { self.text() } else { String::new() },
            },
            ended_on: None,
        };
        let mut fits = Vec::new();
        for _ in 0..self.int(1, 3) {
            let own = self.one_in(3);
            let degree = if own { search.spline_config.degree } else { self.int(1, 5) };
            let mut result = self.curve(degree, sections);
            result.report = self.report(&result, &airfoil.outline, &search.optimization_config);
            let derived = search.derived_fit_settings(&result);
            let other = (derived.0.clone(), OptimizationConfig { smoothing_weight: self.float(), ..derived.1.clone() });
            let settings = match own && check_settings(&other.0, &other.1).is_ok() && !same_settings((&other.0, &other.1), (&derived.0, &derived.1)) {
                true => {
                    self.note("fit settings of its own");
                    other
                }
                false => {
                    self.note("fit settings of its search");
                    derived
                }
            };
            fits.push(Run {
                number: run_numbers.pop().unwrap(),
                airfoil: airfoil.key,
                search: Some(number),
                timestamp: search.timestamp.clone(),
                spline_config: settings.0,
                optimization_config: settings.1,
                cut: search.cut.clone(),
                result,
                loss_history: self.history(),
                transform: None,
            });
        }
        match self.one_in(4) {
            true => self.note("ended on a deleted fit"),
            false => search.ended_on = Some(fits[self.int(0, fits.len() - 1)].number),
        }
        (search, fits)
    }

    /// A project as one read from a file: airfoils keyed in their order,
    /// runs and searches by number, counters past them.
    fn project(&mut self) -> ProjectFile {
        let mut run_numbers = self.numbers(40);
        let mut search_numbers = self.numbers(8);
        let mut p = ProjectFile {
            created: self.text(),
            saved: self.text(),
            app: self.text(),
            platform: self.text(),
            read_version: Some(FORMAT_VERSION.into()),
            next_run: 0,
            next_search: 0,
            airfoils: vec![],
            runs: vec![],
            searches: vec![],
            next_key: 1,
        };
        for _ in 0..self.int(1, 3) {
            let airfoil = Arc::new(ProjectAirfoil { key: AirfoilKey(p.next_key), outline: self.outline() });
            p.next_key += 1;
            p.airfoils.push(airfoil.clone());
            for _ in 0..self.int(0, 3) {
                let run = self.plain_run(run_numbers.pop().unwrap(), &airfoil);
                p.runs.push(Arc::new(run));
            }
            for _ in 0..self.int(0, 2) {
                let (search, fits) = self.search(search_numbers.pop().unwrap(), &airfoil, &mut run_numbers);
                p.runs.extend(fits.into_iter().map(Arc::new));
                p.searches.push(Arc::new(search));
            }
        }
        p.next_run = p.runs.iter().map(|r| r.number).max().unwrap_or(0) + self.int(1, 3) as u32;
        p.next_search = p.searches.iter().map(|s| s.number).max().unwrap_or(0) + self.int(1, 3) as u32;
        p.runs.sort_by_key(|r| r.number);
        p.searches.sort_by_key(|s| s.number);
        p
    }
}

/// Every float of a project, as bits, in a fixed order.
#[derive(Default)]
struct Bits(Vec<u64>);

impl Bits {
    fn of(p: &ProjectFile) -> Vec<u64> {
        let mut b = Bits::default();
        for a in &p.airfoils {
            b.points(&a.outline.coordinates);
        }
        for r in &p.runs {
            b.options(&r.optimization_config);
            b.result(&r.result);
            for h in &r.loss_history {
                b.f(h.error);
                b.f(h.elapsed_seconds);
            }
        }
        for s in &p.searches {
            b.options(&s.optimization_config);
            b.f(s.outcome.max_deviation);
            b.maybe(s.outcome.deviation);
            b.f(s.outcome.seconds);
        }
        b.0
    }

    fn f(&mut self, x: f64) {
        self.0.push(x.to_bits());
    }

    fn maybe(&mut self, x: Option<f64>) {
        self.0.push(u64::from(x.is_some()));
        if let Some(x) = x {
            self.f(x);
        }
    }

    fn points(&mut self, points: &[Vec2]) {
        for p in points {
            self.f(p.x);
            self.f(p.y);
        }
    }

    fn options(&mut self, o: &OptimizationConfig) {
        self.f(o.smoothing_weight);
        self.maybe(o.tolerance);
        self.f(o.min_knot_gap);
    }

    fn result(&mut self, r: &FitResult) {
        for points in &r.section_control_points {
            self.points(points);
        }
        for &k in r.section_knots.iter().flatten() {
            self.f(k);
        }
        self.f(r.final_error);
        self.f(r.elapsed_seconds);
        self.f(r.rms_error);
        let Some(report) = &r.report else { return };
        self.f(report.max_deviation);
        self.f(report.rms_deviation);
        for &d in &report.section_max_deviation {
            self.f(d);
        }
        self.maybe(report.tolerance);
        self.maybe(report.precision_floor);
        if let Some(f) = &report.fairness {
            self.f(f.roughness);
            self.f(f.max_curvature_slope);
            self.f(f.max_curvature);
            self.maybe(f.leading_edge_radius);
            for j in &f.junctions {
                self.f(j.gap);
                self.f(j.tangent_angle_deg);
                self.f(j.curvature_jump);
                self.f(j.curvature_slope_jump);
                self.maybe(j.size.map(|s| s.curvature));
                self.maybe(j.size.map(|s| s.curvature_slope));
            }
        }
        if let Some(s) = &report.shape {
            self.f(s.max_thickness);
            self.f(s.max_thickness_x);
            self.f(s.max_camber);
            self.f(s.max_camber_x);
        }
    }
}

/// A junction between two points (where two tie for it) is read as an
/// object of the point it follows and where it is, and written back so.
#[test]
fn a_junction_between_points_reads_and_writes_back() {
    let entry = "\"junctions\":[{\"after\":3,\"point\":[0.0007,0.0]}]";
    let text = golden_edit("{\"number\":1,\"date\"", "\"junctions\":[4]", entry);
    let p = read(text.as_bytes()).unwrap();
    let cut = p.runs[0].cut.as_ref().unwrap();
    assert_eq!(cut.junctions, [Place::Inserted { after: 3, point: Vec2::new(0.0007, 0.0) }]);
    assert_eq!(cut.seams, [Seam { corner: false, layout: Some(0) }]);
    let bytes = project_bytes(&p).unwrap();
    assert_eq!(String::from_utf8(bytes).unwrap().matches(entry).count(), 1);
}

/// Random projects of every kind the format holds are saved and read
/// back equal, every float bit for bit, and save again to the same bytes.
#[test]
fn random_projects_read_back_bit_for_bit() {
    let mut made = HashSet::new();
    for seed in 0..300 {
        let mut dice = Dice::new(seed);
        let p = dice.project();
        made.extend(dice.made);
        let bytes = project_bytes(&p).unwrap_or_else(|e| panic!("seed {seed}: {}", e.0));
        let back = read(&bytes).unwrap_or_else(|e| panic!("seed {seed}: {}\n{}", e.0, String::from_utf8_lossy(&bytes)));
        assert_eq!(format!("{back:?}"), format!("{p:?}"), "seed {seed}");
        assert_eq!(Bits::of(&back), Bits::of(&p), "seed {seed}");
        assert_eq!(project_bytes(&back).unwrap(), bytes, "seed {seed}");
    }
    let mut kinds: Vec<_> = made.into_iter().collect();
    kinds.sort_unstable();
    assert_eq!(
        kinds,
        [
            "-Infinity",
            "Infinity",
            "NaN",
            "ended on a deleted fit",
            "fit settings of its own",
            "fit settings of its search",
            "free knots",
            "inflections absent",
            "inserted junction",
            "iteration from 0",
            "junction sizes absent",
            "layout",
            "leading edge radius null",
            "no cut",
            "per junction",
            "rms_error",
            "sections other than the settings'",
            "shape absent",
            "shape null",
            "tolerance run",
            "worst point absent",
        ]
    );
}

/// Every NaN is written "NaN" and read as `f64::NAN`: its sign and payload
/// are not kept. A value that goes without saying where it equals another
/// is left out alike whichever NaN either is, so that a project read again
/// saves to the same bytes.
#[test]
fn a_nan_is_any_nan() {
    let negative = f64::from_bits(0xfff8_0000_0000_0000);
    let mut p = project();
    let run = Arc::make_mut(&mut p.runs[0]);
    run.result.final_error = negative;
    run.result.rms_error = f64::NAN;
    let report = measured(&run.result, (negative, None, f64::from_bits(0x7ff0_0000_0000_0001), &[0.0, 0.0]), (0, None, 0.0, 0.0, 0.0, None, vec![[0.0; 4]]), [0.0; 4], 6, &run.optimization_config);
    run.result.report = Some(report);
    Arc::make_mut(&mut p.runs[1]).optimization_config.smoothing_weight = negative;
    Arc::make_mut(&mut p.searches[0]).optimization_config.smoothing_weight = f64::NAN;
    let bytes = project_bytes(&p).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.contains("\"outcome\":{\"error\":\"NaN\",") && !text.contains("rms_error"), "{text}");
    assert!(!text.contains("{\"number\":2,\"settings\""), "the fit's settings are its search's: {text}");
    let back = read(&bytes).unwrap();
    let run = &back.runs[0];
    let bits = [run.result.final_error, run.result.rms_error, run.result.report.as_ref().unwrap().max_deviation, run.result.report.as_ref().unwrap().rms_deviation];
    assert_eq!(bits.map(f64::to_bits), [f64::NAN.to_bits(); 4]);
    assert_eq!(project_bytes(&back).unwrap(), bytes);
}

/// The largest counter a file may hold reads, and gives no number: the
/// next would not be below it.
#[test]
fn the_largest_counter_gives_no_number() {
    let text = golden_edit("\"next_run\"", "6", "4294967295").replacen("\"next_search\":2", "\"next_search\":4294967295", 1);
    let mut p = read(text.as_bytes()).unwrap();
    assert_eq!(p.take_run_number().unwrap_err().0, "The project has no number left to give a new run.");
    assert_eq!(p.take_search_number().unwrap_err().0, "The project has no number left to give a new search.");
    assert_eq!(project_bytes(&p).unwrap(), text.as_bytes());
}

/// The layout of what the golden file does not have: a project without
/// airfoils, an airfoil with a search and no runs, and one with neither.
/// Empty lists stay on their line.
#[test]
fn empty_lists_stay_on_their_line() {
    let head = "{\"format_version\":3,
\"created\":\"c\",
\"saved\":\"s\",
\"app\":\"0.3.0\",
\"platform\":\"Windows\",
\"next_run\":2,
\"next_search\":2,
";
    let empty = format!("{head}\"airfoils\":[]}}
");
    let settings = r#"{"optimizer":"gn-varpro","degree":1,"control_points":2,"sections":1,"continuity":"G1","corners":false,"bezier":false,"smoothing":0.001,"optimize_junctions":false,"parameterization":"centripetal","tolerance":0.001,"tolerance_metric":"max_deviation","knots":"uniform","min_knot_gap":0.2}"#;
    let outcome = r#"{"met":true,"cancelled":false,"control_points":2,"max_deviation":0.0,"fits":1,"evaluations":1,"seconds":0.0}"#;
    let fit = r#"{"number":1,"curve":{"degree":1,"points":[[1.0,0.0,0.0,0.0]]},"outcome":{"error":0.0,"iterations":1,"evaluations":1,"seconds":0.0,"converged":true,"cancelled":false}}"#;
    let airfoil = |name: &str| format!("{{\"name\":\"{name}\",\"file\":\"\",\"decimals\":4,\"points\":[1.0,0.0,0.0,0.0],\"runs\":[],\"searches\":[");
    let full = format!(
        "{head}\"airfoils\":[
{}
{{\"number\":1,\"date\":\"d\",\"settings\":{settings},\"outcome\":{outcome},\"ended_on\":1,\"fits\":[
{fit}
]}}
]}},
{}]}}
]}}
",
        airfoil("a"),
        airfoil("b"),
    );
    for text in [empty, full] {
        let p = read(text.as_bytes()).unwrap_or_else(|e| panic!("{}
{text}", e.0));
        assert_eq!(String::from_utf8(project_bytes(&p).unwrap()).unwrap(), text);
    }
}

// ---------------------------------------------------------------------------
// Reading in steps

/// A JSON value as its text has it: members in their order, a member named
/// twice kept twice.
enum Node {
    Null,
    Bool(bool),
    Number(serde_json::Number),
    Text(String),
    List(Vec<Node>),
    Object(Vec<(String, Node)>),
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Any;
        impl<'de> Visitor<'de> for Any {
            type Value = Node;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a JSON value")
            }

            fn visit_unit<E>(self) -> std::result::Result<Node, E> {
                Ok(Node::Null)
            }

            fn visit_bool<E>(self, v: bool) -> std::result::Result<Node, E> {
                Ok(Node::Bool(v))
            }

            fn visit_u64<E>(self, v: u64) -> std::result::Result<Node, E> {
                Ok(Node::Number(v.into()))
            }

            fn visit_i64<E>(self, v: i64) -> std::result::Result<Node, E> {
                Ok(Node::Number(v.into()))
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Node, E> {
                serde_json::Number::from_f64(v).map(Node::Number).ok_or_else(|| E::custom("a number JSON has no text for"))
            }

            fn visit_str<E>(self, v: &str) -> std::result::Result<Node, E> {
                Ok(Node::Text(v.into()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Node, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element()? {
                    items.push(item);
                }
                Ok(Node::List(items))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Node, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }
                Ok(Node::Object(members))
            }
        }
        deserializer.deserialize_any(Any)
    }
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Node::Null => serializer.serialize_unit(),
            Node::Bool(v) => serializer.serialize_bool(*v),
            Node::Number(v) => v.serialize(serializer),
            Node::Text(v) => serializer.serialize_str(v),
            Node::List(items) => items.serialize(serializer),
            Node::Object(members) => {
                let mut map = serializer.serialize_map(Some(members.len()))?;
                for (key, value) in members {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

/// What reading a file in steps gives: the project (as text: a NaN read is
/// not equal to itself), or why it is refused; and how many steps read a
/// unit. Each of those moves the reader on, and the progress grows to 1.
fn outcome(bytes: &[u8]) -> (std::result::Result<String, String>, usize) {
    let said = |e: Error| e.0;
    match open(bytes.to_vec()) {
        Err(e) => (Err(e.0), 0),
        Ok(Opened::Format3(mut reader)) => {
            let (mut last, mut pos, mut units) = (reader.progress(), reader.pos, 0);
            while reader.advance() {
                let now = reader.progress();
                assert!(last <= now && now <= 1.0, "progress {last}, then {now}");
                assert!(reader.pos > pos, "a unit read at {pos}, and the reader still there");
                (last, pos, units) = (now, reader.pos, units + 1);
            }
            assert_eq!(reader.progress(), 1.0);
            (reader.finish().map(|p| format!("{p:?}")).map_err(said), units)
        }
        Ok(Opened::Older(reader)) => (reader.finish().map(|p| format!("{p:?}")).map_err(said), 0),
    }
}

/// The units of a file of format 3 that is JSON, as its value tells them:
/// the members of its head but its version and its airfoils, and of each
/// airfoil each member of its head, each run and each search.
fn units_of(file: &Node) -> usize {
    let Node::Object(head) = file else { return 0 };
    let airfoils = head.iter().filter_map(|(key, value)| match (key.as_str(), value) {
        ("airfoils", Node::List(airfoils)) => Some(airfoils),
        _ => None,
    });
    let members = |airfoil: &Node| match airfoil {
        Node::Object(members) => members
            .iter()
            .map(|(key, value)| match (key.as_str(), value) {
                ("runs" | "searches", Node::List(items)) => items.len(),
                _ => 1,
            })
            .sum(),
        _ => 0,
    };
    head.len() - 2 + airfoils.flatten().map(members).sum::<usize>()
}

/// The start of an outcome, for a message.
fn short(outcome: &std::result::Result<String, String>) -> String {
    format!("{outcome:?}").chars().take(400).collect()
}

/// Reading `text` in steps holds to what serde and the text's other
/// layouts say. Of a file of format 3: what is not JSON is never a
/// project, and a syntax error is serde's for the whole text; a file that
/// is JSON is read a unit a step, as many units as its value has, and
/// reads the same however it is spaced and broken into lines.
fn same(text: &[u8]) {
    let (read, units) = outcome(text);
    let shown = || String::from_utf8_lossy(text).into_owned();
    if !matches!(open(text.to_vec()), Ok(Opened::Format3(_))) {
        return;
    }
    let syntax = "The file is not a project file: ";
    match serde_json::from_slice::<Node>(text) {
        Err(e) => match &read {
            Ok(_) => panic!("read what is not JSON: {}", shown()),
            Err(said) if said.starts_with(syntax) => assert_eq!(said, &format!("{syntax}{e}."), "of: {}", shown()),
            Err(_) => {}
        },
        Ok(node) => {
            match &read {
                Err(said) => assert!(!said.starts_with(syntax), "{said}\nof: {}", shown()),
                Ok(_) => assert_eq!(units, units_of(&node), "of: {}", shown()),
            }
            for other in [serde_json::to_vec(&node).unwrap(), serde_json::to_vec_pretty(&node).unwrap()] {
                let (again, steps) = outcome(&other);
                assert!(again == read && steps == units, "laid out otherwise: {}\n{}", short(&again), String::from_utf8_lossy(&other));
            }
        }
    }
}

/// Whatever is wrong with a text, cut off anywhere, a byte left out or
/// another in its place, reading it in steps says what serde says of the
/// whole text where that is not JSON, and the same in any layout where it
/// is; the steps read a unit each.
#[test]
fn reading_in_steps_holds_to_serde_and_every_layout() {
    let random = project_bytes(&Dice::new(7).project()).unwrap();
    for (text, every) in [(GOLDEN.to_vec(), 1), (random, 11)] {
        same(&text);
        assert!(outcome(&text).0.is_ok());
        for i in (0..text.len()).step_by(every) {
            same(&text[..i]);
            same(&[&text[..i], &text[i + 1..]].concat());
        }
        for (k, i) in (0..text.len()).step_by(every).enumerate() {
            let mut other = text.clone();
            other[i] = b"\",][{}: N\\1x-"[k % 13];
            same(&other);
        }
    }
}

/// A step reads one unit: a member of the head, a member of an airfoil's
/// head, a run, or a search with its fits. The progress is the share of
/// the bytes read.
#[test]
fn a_step_reads_a_unit() {
    let Opened::Format3(mut reader) = open(GOLDEN.to_vec()).unwrap() else { panic!("not of format 3") };
    let mut progress = vec![reader.progress()];
    while reader.advance() {
        progress.push(reader.progress());
    }
    // Six members of the head after its version, four of each airfoil's
    // head, three runs and a search.
    assert_eq!(progress.len() - 1, 6 + 2 * 4 + 3 + 1);
    assert!(progress.windows(2).all(|w| w[0] < w[1]), "{progress:?}");
    assert!(progress[1] < 0.02);
    assert_eq!(reader.progress(), 1.0);
    assert!(!reader.advance());
    assert_eq!(reader.finish().unwrap().project, golden());
}

// ---------------------------------------------------------------------------
// Refusals

/// Each thing wrong in a file is refused with its exact message, at its
/// place: the head, an airfoil (by name once its head is read), a run, a
/// search or a fit, and the part of it.
#[test]
fn every_refusal_names_its_place() {
    let first_run = "{\"number\":1,\"date\"";
    let search = "\"searches\":[\n{";
    let cases: Vec<(String, &str)> = vec![
        // Integers are whole numbers, without a fraction or an exponent.
        (golden_edit("\"next_run\"", "6", "6.0"), "Head next_run: invalid type: floating point `6.0`, expected a whole number."),
        (
            golden_edit(first_run, "\"iterations\":4", "\"iterations\":4.0"),
            "Airfoil 1 (naca0012), run 1 outcome.iterations: invalid type: floating point `4.0`, expected a whole number.",
        ),
        (
            golden_edit("{\"number\":2,", "\"degree\":3", "\"degree\":3e0"),
            "Airfoil 1 (naca0012), run 2 settings.degree: invalid type: floating point `3.0`, expected a whole number.",
        ),
        (
            golden_edit("{\"number\":4,", "{\"number\":4,", "{\"number\":-4,"),
            "Airfoil 2 (wedge10), search 1, 1st fit number: invalid value: integer `-4`, expected a whole number from 0 to 4294967295.",
        ),
        (golden_edit("{\"number\":2,", "{\"number\":2,", "{\"number\":0,"), "Airfoil 1 (naca0012), run 0: 'number' must be at least 1, got 0."),
        // Names that are not among the format's.
        (
            golden_edit(first_run, "\"gn-varpro\"", "\"lbfgs\""),
            "Airfoil 1 (naca0012), run 1 settings.optimizer: unknown variant `lbfgs`, expected `gn-varpro` or `direct-lsq`.",
        ),
        (
            golden_edit(first_run, "\"G2\"", "\"G4\""),
            "Airfoil 1 (naca0012), run 1 settings.continuity: invalid value: string \"G4\", expected a continuity such as G2 or C1.",
        ),
        (
            golden_edit(first_run, "\"continuity\":\"G2\",", "\"continuity\":\"G2\",\"per_junction\":[\"g2\"],"),
            "Airfoil 1 (naca0012), run 1 settings.per_junction: invalid value: string \"g2\", expected a continuity such as G2 or C1.",
        ),
        // Keys named twice, known or not, at every level.
        (golden_edit("\"app\"", "\"app\":\"0.3.0\",", "\"app\":\"0.3.0\",\"app\":\"0.3.0\","), "Head: duplicate field `app`."),
        (golden_edit("{\"name\":\"Wedge", "\"decimals\":4,", "\"decimals\":4,\"decimals\":4,"), "Airfoil 2: duplicate field `decimals`."),
        (golden_edit("{\"number\":2,", "{\"number\":2,", "{\"number\":2,\"number\":2,"), "Airfoil 1 (naca0012), run 2: duplicate field `number`."),
        (golden_edit("{\"number\":2,", "{\"number\":2,", "{\"number\":2,\"x\":1,\"x\":[],"), "Airfoil 1 (naca0012), run 2: duplicate field `x`."),
        (
            golden_edit(first_run, "\"bezier\":false,", "\"bezier\":false,\"bezier\":false,"),
            "Airfoil 1 (naca0012), run 1 settings: duplicate field `bezier`.",
        ),
        // Null where the format has none.
        (
            golden_edit(first_run, "\"smoothing\":0.001", "\"smoothing\":null"),
            "Airfoil 1 (naca0012), run 1 settings.smoothing: invalid type: null, expected a number or 'NaN', 'Infinity' or '-Infinity'.",
        ),
        (golden_edit(search, "\"ended_on\":5", "\"ended_on\":null"), "Airfoil 2 (wedge10), search 1 ended_on: invalid type: null, expected a whole number."),
        (golden_edit(first_run, "\"cut\":{\"junctions\":[4],\"corners\":[]}", "\"cut\":null"), "Airfoil 1 (naca0012), run 1 cut: invalid type: null, expected an object."),
        (golden_edit("{\"name\"", "\"NACA 0012\"", "null"), "Airfoil 1 name: invalid type: null, expected a string."),
        // Numbers: unique, below their counter.
        (golden_edit("{\"number\":2,", "{\"number\":2,", "{\"number\":1,"), "Airfoil 1 (naca0012), run 1: another run has number 1."),
        (golden_edit("{\"number\":4,", "{\"number\":4,", "{\"number\":3,"), "Airfoil 2 (wedge10), search 1, fit 3: another run has number 3."),
        (golden_edit("\"next_run\"", "6", "5"), "Airfoil 2 (wedge10), search 1, fit 5: number 5 is not below next_run."),
        (golden_edit("\"next_search\"", "2", "1"), "Airfoil 2 (wedge10), search 1: number 1 is not below next_search."),
        // A search ends on one of its own fits, has fits, and a tolerance.
        (golden_edit(search, "\"ended_on\":5", "\"ended_on\":3"), "Airfoil 2 (wedge10), search 1: it did not end on one of its fits."),
        (second_search_ending_on_the_first_ones_fit(), "Airfoil 2 (wedge10), search 2: it did not end on one of its fits."),
        (without_fits(), "Airfoil 2 (wedge10), search 1: it has no fits."),
        (golden_edit(search, "\"tolerance\":0.0005,", ""), "Airfoil 2 (wedge10), search 1 settings: it has no tolerance."),
        // Settings the settings' own checks refuse.
        (
            golden_edit(search, "\"continuity\":\"G3\",", "\"continuity\":\"G3\",\"per_junction\":[\"G2\"],"),
            "Airfoil 2 (wedge10), search 1 settings: 1 sections have 0 junction(s), but 1 continuity entries were given.",
        ),
        (
            golden_edit(first_run, "\"continuity\":\"G2\",", "\"continuity\":\"G2\",\"per_junction\":[],"),
            "Airfoil 1 (naca0012), run 1 settings: 2 sections have 1 junction(s), but 0 continuity entries were given.",
        ),
        (
            golden_edit(first_run, "\"tolerance_metric\"", "\"tolerance\":-1,\"tolerance_metric\""),
            "Airfoil 1 (naca0012), run 1 settings: tolerance must be positive, got -1.0.",
        ),
        (golden_edit(first_run, "\"min_knot_gap\":0.2", "\"min_knot_gap\":0.7"), "Airfoil 1 (naca0012), run 1 settings: min_knot_gap must be between 0 and 0.5, got 0.7."),
        (golden_edit(first_run, "\"degree\":3", "\"degree\":0"), "Airfoil 1 (naca0012), run 1 settings: 'degree' must be at least 1, got 0."),
        // Cuts: junctions inside the outline and increasing, corners among them.
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[8]"),
            "Airfoil 1 (naca0012), run 1 cut: junction 1 is at point 8, not inside an outline of 9 points.",
        ),
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[0]"),
            "Airfoil 1 (naca0012), run 1 cut: junction 1 is at point 0, not inside an outline of 9 points.",
        ),
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[4294967295]"),
            "Airfoil 1 (naca0012), run 1 cut: junction 1 is at point 4294967295, not inside an outline of 9 points.",
        ),
        (
            golden_edit(first_run, "\"sections\":2", "\"sections\":3").replacen("\"junctions\":[4]", "\"junctions\":[4,2]", 1),
            "Airfoil 1 (naca0012), run 1 cut: its junctions are not increasing.",
        ),
        (golden_edit("{\"number\":3,", "\"corners\":[4]", "\"corners\":[5]"), "Airfoil 2 (wedge10), run 3 cut: corner 5 is not one of its junctions."),
        // A junction between two points: after one of them, at a point.
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[{\"after\":8,\"point\":[0.0,0.0]}]"),
            "Airfoil 1 (naca0012), run 1 cut: junction 1 is inserted after point 8, not inside an outline of 9 points.",
        ),
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[{\"after\":3,\"point\":[0.0,\"NaN\"]}]"),
            "Airfoil 1 (naca0012), run 1 cut: junction 1 is inserted at a point that is not finite.",
        ),
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[{\"after\":3,\"point\":[\"-Infinity\",0.0]}]"),
            "Airfoil 1 (naca0012), run 1 cut: junction 1 is inserted at a point that is not finite.",
        ),
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[{\"after\":3,\"point\":[0.0,0.0]}]")
                .replacen("0.1,0.04683,0.0,0.0,0.1,-0.04683", "0.1,0.04683,0.1,0.04683,0.1,-0.04683", 1),
            "Airfoil 1 (naca0012), run 1 cut: junction 1 is inserted between points 3 and 4, which are one point.",
        ),
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[{\"after\":3,\"point\":[0.0]}]"),
            "Airfoil 1 (naca0012), run 1 cut.junctions.point: invalid length 1, expected two coordinates.",
        ),
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[{\"after\":3}]"),
            "Airfoil 1 (naca0012), run 1 cut.junctions: missing field `point`.",
        ),
        (
            golden_edit(first_run, "\"junctions\":[4]", "\"junctions\":[\"4\"]"),
            "Airfoil 1 (naca0012), run 1 cut.junctions: invalid type: string \"4\", expected a point index or an inserted junction.",
        ),
        // A corner is one of the points, which an inserted junction is not.
        (
            golden_edit("{\"number\":3,", "\"junctions\":[4]", "\"junctions\":[{\"after\":4,\"point\":[0.0,0.0]}]"),
            "Airfoil 2 (wedge10), run 3 cut: corner 4 is not one of its junctions.",
        ),
        (
            golden_edit("{\"number\":3,", "\"corners\":true", "\"corners\":false"),
            "Airfoil 2 (wedge10), run 3 cut: junction 1 is a corner, but the settings do not look for corners.",
        ),
        (
            golden_edit(first_run, "\"corners\":[]}", "\"corners\":[],\"layout\":[0,1]}"),
            "Airfoil 1 (naca0012), run 1 cut: it has 1 junction(s) but 2 layout entries.",
        ),
        (
            golden_edit(first_run, "\"corners\":[]}", "\"corners\":[],\"layout\":[null]}"),
            "Airfoil 1 (naca0012), run 1 cut: junction 1 is neither a junction of the layout nor a corner.",
        ),
        // Section counts: of the cut, of the settings, of the search.
        (golden_edit(first_run, "\"sections\":2", "\"sections\":3"), "Airfoil 1 (naca0012), run 1 cut: it has 1 junction(s) and no layout, but 3 sections have 2."),
        (
            golden_edit(first_run, ",[0.0,0.0,0.0,-0.0298,0.18,-0.0815,0.62,-0.0702,1.0,-0.00126]]", "]"),
            "Airfoil 1 (naca0012), run 1 curve: it has 1 section(s), but its cut makes 2.",
        ),
        // A fit's settings of its own suit its search's cut as a run's do.
        (
            golden_edit("{\"number\":4,", "{\"number\":4,", &format!("{{\"number\":4,\"settings\":{},", FIT_SETTINGS.replace("\"sections\":1", "\"sections\":3"))),
            "Airfoil 2 (wedge10), search 1, fit 4 cut: it has 0 junction(s) and no layout, but 3 sections have 2.",
        ),
        (
            golden_edit("{\"number\":4,", "1.0,0.0]]", "1.0,0.0],[1.0,0.0,-0.21,0.0904,-0.21,-0.0904,1.0,0.0]]"),
            "Airfoil 2 (wedge10), search 1, fit 4 curve: it has 2 section(s), but its cut makes 1.",
        ),
        // Curves: of their settings' degree, each section a B-spline.
        (golden_edit("{\"number\":2,", "\"curve\":{\"degree\":3", "\"curve\":{\"degree\":2"), "Airfoil 1 (naca0012), run 2 curve: it is of degree 2, but its settings are of degree 3."),
        // A transform: two finite points that are not one.
        (
            golden_edit("{\"number\":2,", "\"trailing_edge\":[1.0,0.0]", "\"trailing_edge\":[0.05499999999999998,4.336808689942018e-19]"),
            "Airfoil 1 (naca0012), run 2 transform: its nose and trailing edge are one point.",
        ),
        (
            golden_edit("{\"number\":5,", "\"trailing_edge\":[1.0,0.0]", "\"trailing_edge\":[\"Infinity\",0.0]"),
            "Airfoil 2 (wedge10), search 1, fit 5 transform: its nose and trailing edge must be finite points.",
        ),
        (
            golden_edit("{\"number\":2,", "\"trailing_edge\":[1.0,0.0]", "\"trailing_edge\":null"),
            "Airfoil 1 (naca0012), run 2 transform.trailing_edge: invalid type: null, expected a list.",
        ),
        (
            golden_edit("{\"number\":5,", "1.0,1.0,1.0,1.0]]", "1.0,1.0,1.0,0.9]]"),
            "Airfoil 2 (wedge10), search 1, fit 5 curve: section 1 is no curve of degree 3 (Knot vector must be nondecreasing.).",
        ),
        // A NaN among the knots is in no order.
        (
            golden_edit("{\"number\":5,", "0.4731", "\"NaN\""),
            "Airfoil 2 (wedge10), search 1, fit 5 curve: section 1 is no curve of degree 3 (Knot vector must be nondecreasing.).",
        ),
        (
            golden_edit("{\"number\":5,", "1.0,1.0,1.0,1.0]]", "1.0,1.0,1.0]]"),
            "Airfoil 2 (wedge10), search 1, fit 5 curve: section 1 is no curve of degree 3 (Knot vector length must be control points + degree + 1.).",
        ),
        (
            golden_edit("{\"number\":4,", "\"curve\":{\"degree\":3", "\"curve\":{\"degree\":4"),
            "Airfoil 2 (wedge10), search 1, fit 4 curve: section 1 is no curve of degree 4 (Knot vector length must be control points + degree + 1.).",
        ),
        (
            golden_edit(first_run, "\"points\":[[", "\"points\":[[1.0,"),
            "Airfoil 1 (naca0012), run 1 curve.points: invalid length 11, expected an even number of coordinates.",
        ),
        // Lists of a history or a report as long as they must be.
        (golden_edit("{\"number\":2,", "\"seconds\":[0.0009]", "\"seconds\":[]"), "Airfoil 1 (naca0012), run 2 history: 'seconds' has 0 value(s), but 'error' has 1."),
        (
            golden_edit("{\"number\":2,", "\"seconds\":[0.0009]", "\"seconds\":[0.0009],\"iteration\":[1,2]"),
            "Airfoil 1 (naca0012), run 2 history: 'iteration' has 2 value(s), but 'error' has 1.",
        ),
        (
            golden_edit(first_run, "[0.00071834,0.00069915]", "[0.00071834]"),
            "Airfoil 1 (naca0012), run 1 report: 'section_max_deviation' has 1 value(s), but the curve has 2 section(s).",
        ),
        (
            golden_edit(first_run, "\"gap\":[0.0]", "\"gap\":[]"),
            "Airfoil 1 (naca0012), run 1 report: 'fairness.junctions.gap' has 0 value(s), but the curve has 1 junction(s).",
        ),
        // A junction's size is its curvature and the slope of it, both or
        // neither.
        (
            golden_edit(first_run, ",\"curvature_slope\":[3120.5]", ""),
            "Airfoil 1 (naca0012), run 1 report: 'fairness.junctions.curvature' comes without 'curvature_slope'.",
        ),
        (
            golden_edit(first_run, "\"curvature\":[62.81],", ""),
            "Airfoil 1 (naca0012), run 1 report: 'fairness.junctions.curvature_slope' comes without 'curvature'.",
        ),
        (
            golden_edit(first_run, "\"curvature\":[62.81]", "\"curvature\":[62.81,1.0]"),
            "Airfoil 1 (naca0012), run 1 report: 'fairness.junctions.curvature' has 2 value(s), but the curve has 1 junction(s).",
        ),
        // The worst point is one of the outline's, after the lists are
        // checked; counts are whole numbers.
        (
            golden_edit(first_run, "\"worst_point\":3", "\"worst_point\":9"),
            "Airfoil 1 (naca0012), run 1 report: 'worst_point' is point 9, not one of an outline of 9 points.",
        ),
        (
            golden_edit("{\"number\":4,", "\"worst_point\":2", "\"worst_point\":4294967295"),
            "Airfoil 2 (wedge10), search 1, fit 4 report: 'worst_point' is point 4294967295, not one of an outline of 9 points.",
        ),
        (
            golden_edit(first_run, "\"worst_point\":3", "\"worst_point\":9").replacen("[0.00071834,0.00069915]", "[0.00071834]", 1),
            "Airfoil 1 (naca0012), run 1 report: 'section_max_deviation' has 1 value(s), but the curve has 2 section(s).",
        ),
        (
            golden_edit(first_run, "\"worst_point\":3", "\"worst_point\":3.0"),
            "Airfoil 1 (naca0012), run 1 report.worst_point: invalid type: floating point `3.0`, expected a whole number.",
        ),
        (
            golden_edit("{\"number\":5,", "\"worst_point\":6", "\"worst_point\":-6"),
            "Airfoil 2 (wedge10), search 1, fit 5 report.worst_point: invalid value: integer `-6`, expected a whole number from 0 to 4294967295.",
        ),
        (
            golden_edit(first_run, "\"worst_point\":3", "\"worst_point\":null"),
            "Airfoil 1 (naca0012), run 1 report.worst_point: invalid type: null, expected a whole number.",
        ),
        (
            golden_edit(first_run, "\"worst_point\":3", "\"worst_point\":3,\"worst_point\":3"),
            "Airfoil 1 (naca0012), run 1 report: duplicate field `worst_point`.",
        ),
        (
            golden_edit(first_run, "\"inflections\":0", "\"inflections\":-1"),
            "Airfoil 1 (naca0012), run 1 report.fairness.inflections: invalid value: integer `-1`, expected a whole number from 0 to 4294967295.",
        ),
        (
            golden_edit("{\"number\":3,", "\"inflections\":0", "\"inflections\":null"),
            "Airfoil 2 (wedge10), run 3 report.fairness.inflections: invalid type: null, expected a whole number.",
        ),
        (
            golden_edit("{\"number\":4,", "\"inflections\":2", "\"inflections\":\"2\""),
            "Airfoil 2 (wedge10), search 1, fit 4 report.fairness.inflections: invalid type: string \"2\", expected a whole number.",
        ),
        // Records with what they must have.
        (golden_edit(first_run, "\"converged\":true,", ""), "Airfoil 1 (naca0012), run 1 outcome: missing field `converged`."),
        (golden_edit(first_run, "\"leading_edge_radius\":0.01592,", ""), "Airfoil 1 (naca0012), run 1 report.fairness: missing field `leading_edge_radius`."),
        (golden_edit("\"next_search\"", "\"next_search\":2,\n", ""), "Head: missing field `next_search`."),
        (golden_edit("\"next_run\"", "6", "0"), "Head: 'next_run' must be at least 1, got 0."),
        (golden_edit("{\"name\"", "],\"searches\":[]}", "]}"), "Airfoil 1 (naca0012): missing field `searches`."),
        // Fits: a value that is wrong in one is that fit's; one with
        // settings of its own is of their degree.
        (
            golden_edit("{\"number\":5,", "\"error\":0.00018", "\"error\":true"),
            "Airfoil 2 (wedge10), search 1, fit 5 outcome.error: invalid type: boolean `true`, expected a number or 'NaN', 'Infinity' or '-Infinity'.",
        ),
        (
            golden_edit("{\"number\":4,", "{\"number\":4,", &format!("{{\"number\":4,\"settings\":{},", FIT_SETTINGS.replace("\"degree\":3", "\"degree\":2"))),
            "Airfoil 2 (wedge10), search 1, fit 4 curve: it is of degree 3, but its settings are of degree 2.",
        ),
        (golden_edit("{\"number\":2,", "{\"number\":2,", "{\"number\":\"2\","), "Airfoil 1 (naca0012), 2nd run number: invalid type: string \"2\", expected a whole number."),
        // Airfoils: their head first, points that are points.
        (format!("{HEAD}\"airfoils\":[{{\"name\":\"\",\"file\":\"\",\"decimals\":4,\"runs\":[],\"points\":[0,0,1,1],\"searches\":[]}}]}}"), "Airfoil 1: 'points' must come before 'runs'."),
        (golden_edit("{\"name\":\"Wedge", "\"points\":[1.0,0.0,", "\"points\":[1.0,0.0],\"x\":["), "Airfoil 2: 'points' holds fewer than two points."),
        (golden_edit("{\"name\":\"Wedge", "\"points\":[1.0,0.0,", "\"points\":[1.0,"), "Airfoil 2 points: invalid length 17, expected an even number of coordinates."),
        (golden_edit("\"airfoils\"", "[\n", "[\n7,"), "Airfoil 1: invalid type: integer `7`, expected an object."),
        (format!("{HEAD}\"airfoils\":7}}"), "Head airfoils: invalid type: integer `7`, expected a list."),
        (format!("{HEAD}\"airfoils\":[{{\"name\":\"\",\"file\":\"x\",\"decimals\":4,\"points\":[0,0,1,1],\"runs\":{{}}}}]}}"), "Airfoil 1 (x) runs: invalid type: map, expected a list."),
        (format!("{HEAD}\"next\":1}}"), "Head: missing field `airfoils`."),
        (golden_edit("{\"format_version\"", "3", "3.0"), "Head format_version: invalid type: floating point `3.0`, expected the integer 3 or a version text."),
    ];
    for (text, expected) in &cases {
        assert_eq!(refusal(text), *expected);
    }
    // Without a cut, which only an import makes, a curve has the sections
    // it has, whatever its settings would cut now; its report follows it.
    let without = golden_edit("{\"number\":2,", "\"cut\":{\"junctions\":[],\"corners\":[]},", "").replacen("\"sections\":1,", "\"sections\":2,", 1);
    let p = read(without.as_bytes()).unwrap();
    let run = p.run(2).unwrap();
    assert_eq!((run.cut.as_ref(), run.spline_config.num_sections, run.result.section_control_points.len()), (None, 2, 1));
    assert_eq!(project_bytes(&p).unwrap(), without.as_bytes());
}

/// The settings fits 4 and 5 of the golden file have from their search.
const FIT_SETTINGS: &str = r#"{"optimizer":"gn-varpro","degree":3,"control_points":4,"sections":1,"continuity":"G3","corners":true,"bezier":false,"smoothing":0.001,"optimize_junctions":false,"parameterization":"centripetal","tolerance_metric":"max_deviation","knots":"free","min_knot_gap":0.05}"#;

/// The golden file with its search's fits left out.
fn without_fits() -> String {
    let text = golden_text();
    let start = text.find("\"fits\":[").unwrap() + "\"fits\":[".len();
    let end = text.rfind("\n]}\n]}\n]}").unwrap();
    format!("{}{}", &text[..start], &text[end + 1..])
}

/// The golden file with a second search, which names a fit of the first
/// as the one it ended on.
fn second_search_ending_on_the_first_ones_fit() -> String {
    let text = golden_text();
    let start = text.find("\"searches\":[\n").unwrap() + "\"searches\":[\n".len();
    let end = text.rfind("\n]}\n]}").unwrap();
    let second = text[start..end].replacen("{\"number\":1,", "{\"number\":2,", 1).replacen("{\"number\":4,", "{\"number\":6,", 1).replacen("{\"number\":5,", "{\"number\":7,", 1);
    let text = format!("{},\n{second}{}", &text[..end], &text[end..]);
    text.replacen("\"next_run\":6", "\"next_run\":8", 1).replacen("\"next_search\":2", "\"next_search\":3", 1)
}

/// What is not JSON is refused with serde's message for the whole text,
/// its line and column there, wherever in the file it is.
#[test]
fn what_is_not_json_is_refused_where_serde_finds_it() {
    let text = golden_text();
    let cases = [
        // Text cut off; after the file.
        text[..text.len() - 4].to_string(),
        format!("{text}x"),
        // Between members and items, and inside them.
        golden_edit("{\"number\":1,", "},\n{\"number\":2", "}\n{\"number\":2"),
        golden_edit("\"next_run\"", "6,", "6x,"),
        golden_edit("\"next_run\"", "6,", "6 ,,"),
        golden_edit("{\"number\":1,", "\"converged\":true", "\"converged\":tru"),
        golden_edit("{\"number\":1,", "\"error\":0.00031472918830214", "\"error\":NaN"),
        golden_edit("{\"number\":5,", "\"knots\":[[0.0,", "\"knots\":[[0.0,,"),
        golden_edit("{\"name\":\"Wedge", "\"decimals\":4", "\"decimals\":4 // the file's"),
        golden_edit("\"airfoils\"", "\n]}\n", "\n],}\n"),
        // A number too large for a float, alone and in a record.
        golden_edit("\"next_run\"", "6", "1e400"),
        golden_edit("{\"number\":1,", "\"smoothing\":0.001", "\"smoothing\":1e400"),
        // An escape that reads past the quote the scan took for the end.
        golden_edit("{\"name\":\"Wedge", "\"runs\"", "\"\\u12\""),
    ];
    for case in &cases {
        assert_eq!(refusal(case), not_json(case));
    }
    assert_eq!(refusal(&cases[0]), "The file is not a project file: EOF while parsing a list at line 20 column 2.");
    assert_eq!(refusal(&cases[2]), "The file is not a project file: expected `,` or `]` at line 11 column 1.");
    // Inside a run, at the comma after the word that is not one.
    let word = "\"converged\":tru,";
    let column = cases[5].lines().nth(9).unwrap().find(word).unwrap() + word.len();
    assert_eq!(refusal(&cases[5]), format!("The file is not a project file: expected ident at line 10 column {column}."));
    assert!(refusal(&cases[10]).starts_with("The file is not a project file: number out of range at line 6 column "));
    assert!(refusal(&cases[11]).starts_with("The file is not a project file: number out of range at line 10 column "));
    assert!(refusal(&cases[12]).starts_with("The file is not a project file: invalid escape at line 13 column "));
}

/// The golden file with a member `"future"` of `value` in its head, or in
/// its first run.
fn with_future(value: &str, in_run: bool) -> String {
    match in_run {
        false => golden_edit("\"platform\"", "
", &format!("
\"future\":{value},
")),
        true => golden_edit("{\"number\":1,", "{\"number\":1,", &format!("{{\"number\":1,\"future\":{value},")),
    }
}

/// A list that opens `n` lists at once.
fn nested(n: usize) -> String {
    format!("{}{}", "[".repeat(n), "]".repeat(n))
}

/// A value of a key the reader does not know is read as closely as the
/// whole text is: what serde refuses in it is refused, where it is, and
/// it opens no more lists at once than the whole text may. So an error
/// after it is the same error with it as without it.
#[test]
fn what_the_reader_skips_is_json_as_the_whole_text_is() {
    // The comma between the first two runs left out.
    let comma = |text: &str| text.replacen("},
{\"number\":2,", "}
{\"number\":2,", 1);
    let missing = refusal(&comma(golden_text()));
    assert_eq!(missing, "The file is not a project file: expected `,` or `]` at line 11 column 1.");
    // A run sits in four lists and objects of the file and is one itself:
    // a value in it may open 122 more.
    let deepest = 127 - 5;
    for deep in [with_future(&nested(deepest), true), with_future(&nested(127 - 1), false)] {
        assert!(serde_json::from_str::<Node>(&deep).is_ok());
        assert_eq!(read(deep.as_bytes()).unwrap(), golden());
    }
    for (value, in_run) in [("1e400", false), (r#""\ud800""#, false), ("1e400", true), (r#"["\udc00"]"#, true), (&nested(deepest + 1), true), (&nested(127), false)] {
        let alone = with_future(value, in_run);
        assert_eq!(refusal(&alone), not_json(&alone), "{value} alone");
        assert!(refusal(&alone).contains(if in_run { "at line 10 column " } else { "at line 6 column " }), "{}", refusal(&alone));
        let both = comma(&alone);
        assert_eq!(refusal(&both), not_json(&both), "{value} and the comma");
    }
    for value in [r#"{"a":[1,2.5e-3,"\u00e9"]}"#, "null", &nested(deepest)] {
        let both = comma(&with_future(value, true));
        assert_eq!(refusal(&both), not_json(&both), "{value} and the comma");
        assert!(refusal(&both).starts_with("The file is not a project file: expected `,` or `]` at line 11 column 1."), "{value}");
    }
}

// ---------------------------------------------------------------------------
// Dispatch

/// A file whose first member is a format_version of major 3 is read as
/// format 3; one of major 1 or 2, or without a version first, by the
/// reader of before; a later major or a version that does not parse is
/// refused. A byte order mark is skipped, and what is not UTF-8 refused.
#[test]
fn files_go_to_the_reader_of_their_format() {
    let message = |bytes: &[u8]| match open(bytes.to_vec()) {
        Err(e) => e.0,
        Ok(Opened::Format3(reader)) => reader.finish().unwrap_err().0,
        Ok(Opened::Older(reader)) => reader.finish().unwrap_err().0,
    };
    assert_eq!(message(b"{\"format_version\":\"4.0.0\",\"x\":1}"), "Project file version 4.0.0 is not supported. Please update the application.");
    assert_eq!(message(b" \n{ \"format_version\" : \"x.y\" }"), "Project file version 'x.y' is not valid.");
    assert_eq!(message(b"{\"format_version\":4.5}"), "Project file version 4.5 is not supported. Please update the application.");
    assert_eq!(message(b"{\"created\":\"\",\"format_version\":\"3.0.0\"}"), "A project of format 3 must begin with its format_version.");
    // The version is the integer 3, which the writer writes. A file of
    // the texts it was written with before ("3.0.0") is read as format 3,
    // also of a later minor version (its keys skipped), and written with
    // the integer.
    assert!(golden_text().starts_with("{\"format_version\":3,\n"));
    for version in ["\"3.0.0\"", "\"3.7.2\""] {
        let before = golden_edit("{\"format_version\"", "3", version);
        let p = read(before.as_bytes()).unwrap();
        assert_eq!(p, ProjectFile { read_version: Some(version.trim_matches('"').into()), ..golden() });
        assert_eq!(project_bytes(&p).unwrap(), GOLDEN);
    }
    assert_eq!(message(b"{\"format_version\":4,\"x\":1}"), "Project file version 4 is not supported. Please update the application.");
    // A file of release 0.2, and one of the first, which had no version:
    // both imported.
    let older = crate::project::import::tests::older();
    let Ok(Opened::Older(import)) = open(crate::project::legacy::format2::project_text(&older).into_bytes()) else { panic!("not to the import") };
    let imported = import.finish().unwrap();
    assert!(imported.warnings.is_empty());
    assert_eq!((imported.project.read_version.as_deref(), imported.project.runs.len()), (Some("2.0.0"), 1));
    assert_eq!(imported.project.runs[0].result, older.runs[0].result);
    let Ok(Opened::Older(import)) = open(first_format().into_bytes()) else { panic!("not to the import") };
    assert_eq!(import.finish().unwrap().project.read_version.as_deref(), Some("1.0.0"));
    // A byte order mark; bytes that are not UTF-8.
    assert_eq!(read(&[BOM, GOLDEN].concat()).unwrap(), golden());
    let mut broken = GOLDEN.to_vec();
    broken[40] = 0xff;
    assert_eq!(message(&broken), "The file is not a project file: invalid utf-8 sequence of 1 bytes from index 40.");
}

/// A file of the Python app's first format, which had no version: the
/// project of release 0.2 of the import's tests as format 1 held it (one
/// airfoil, which the runs do not name), as the tests of `legacy` make it.
fn first_format() -> String {
    let p = crate::project::import::tests::older();
    let mut json: serde_json::Value = serde_json::from_str(&crate::project::legacy::format2::project_text(&p)).unwrap();
    let mut airfoil = json["airfoils"][0].take();
    let map = json.as_object_mut().unwrap();
    map.remove("format_version");
    map["metadata"].as_object_mut().unwrap().remove("format_version");
    map.remove("airfoils");
    if map["tolerance_searches"].as_array().unwrap().is_empty() {
        map.remove("tolerance_searches");
    }
    airfoil.as_object_mut().unwrap().remove("airfoil_id");
    airfoil["num_sections"] = 7.into();
    airfoil["sections"] = serde_json::json!([]);
    json["airfoil"] = airfoil;
    for list in ["optimization_runs", "tolerance_searches"] {
        for item in json[list].as_array_mut().into_iter().flatten() {
            item.as_object_mut().unwrap().remove("airfoil");
        }
    }
    for run in json["optimization_runs"].as_array_mut().unwrap() {
        run["result"]["degree"] = 9.into();
        let h = run["loss_history"].take();
        let records: Vec<_> = (0..h["iter"].as_array().unwrap().len())
            .map(|i| serde_json::json!({"iter": h["iter"][i], "error": h["error"][i], "time": h["time"][i]}))
            .collect();
        run["loss_history"] = records.into();
    }
    let text = json.to_string();
    assert!(!text.contains("format_version"));
    text
}

/// Release 0.2's reader, kept as the reader of formats 1 and 2, refuses a
/// file of format 3 as one of a later version.
#[test]
fn release_0_2_refuses_format_3() {
    assert_eq!(
        crate::project::legacy::parse_project(golden_text()).unwrap_err().0,
        "Project file version 3 is not supported. Please update the application."
    );
    let before = golden_edit("{\"format_version\"", "3", "\"3.0.0\"");
    assert_eq!(
        crate::project::legacy::parse_project(&before).unwrap_err().0,
        "Project file version 3.0.0 is not supported. Please update the application."
    );
}

// ---------------------------------------------------------------------------
// What goes without saying

/// What the file does not hold is filled on reading exactly as fitting
/// fills it: the report's echoes of the fit (of a fit, with its search's
/// tolerance), open uniform knots, and the settings a search gives a fit.
#[test]
fn what_goes_without_saying_is_filled_as_fitting_fills_it() {
    let p = read(GOLDEN).unwrap();
    for run in &p.runs {
        let airfoil = p.airfoil(run.airfoil).unwrap();
        let options = match run.search {
            Some(search) => &p.search(search).unwrap().optimization_config,
            None => &run.optimization_config,
        };
        // As it was fitted, whatever its transform.
        let sections = p.sections_of(&Run { transform: None, ..(**run).clone() }).unwrap().sections;
        let fresh = fit_report_for(&sections, &run.result, Some(airfoil.outline.precision), options.tolerance, options.tolerance_metric);
        let read = run.result.report.as_ref().unwrap();
        let echoes = |r: &Report| {
            (r.control_points, r.section_control_points.clone(), r.section_interior_knots.clone(), r.degree, r.tolerance, r.tolerance_metric, r.precision_floor.map(f64::to_bits))
        };
        assert_eq!(echoes(read), echoes(&fresh), "run {}", run.number);
    }
    assert_eq!(p.run(4).unwrap().result.report.as_ref().unwrap().tolerance, Some(0.0005));
    // Knots left out are open uniform, bit for bit; one bit off and they
    // are written.
    let fit = p.run(4).unwrap();
    assert!(same_bits(&fit.result.section_knots[0], &bspline_varpro::open_uniform_knots(3, 4).unwrap()));
    let mut q = p.clone();
    let knot = &mut Arc::make_mut(&mut q.runs[3]).result.section_knots[0][4];
    *knot = f64::from_bits(knot.to_bits() - 1);
    let text = String::from_utf8(project_bytes(&q).unwrap()).unwrap();
    assert!(text.contains("{\"number\":4,\"curve\":{\"degree\":3,\"points\":[[1.0,0.0,-0.21,0.0904,-0.21,-0.0904,1.0,0.0]],\"knots\":[[0.0,0.0,0.0,0.0,0.9999999999999999,1.0,1.0,1.0]]},"));
    assert_eq!(read(text.as_bytes()).unwrap(), q);
    // A fit's settings are its search's, with the count and degree of its
    // curve and no tolerance, as a search gives them to each fit it keeps.
    let search = p.search(1).unwrap();
    for number in [4, 5] {
        let fit = p.run(number).unwrap();
        let mut config = search.spline_config.clone();
        config.num_control_points = fit.result.section_control_points.iter().map(Vec::len).max().unwrap_or(0);
        config.degree = fit.result.degree;
        assert_eq!((&fit.spline_config, &fit.optimization_config), (&config, &OptimizationConfig { tolerance: None, ..search.optimization_config.clone() }));
    }
    // Settings of its own are written, whole.
    let mut q = p.clone();
    Arc::make_mut(&mut q.runs[3]).optimization_config.smoothing_weight = 0.002;
    let text = String::from_utf8(project_bytes(&q).unwrap()).unwrap();
    assert!(text.contains(&format!("{{\"number\":4,\"settings\":{},\"curve\"", FIT_SETTINGS.replace("0.001", "0.002"))));
    assert_eq!(read(text.as_bytes()).unwrap(), q);
}

// ---------------------------------------------------------------------------
// Writing

/// A sink that keeps what it is given, or refuses it.
#[derive(Default)]
struct Kept {
    bytes: Vec<u8>,
    writes: usize,
    refuse: bool,
}

impl Sink for Kept {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        if self.refuse {
            bail!("The disk is full.");
        }
        self.writes += 1;
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }
}

/// The writer checks each unit with the reader's checks before it writes
/// it: a project the reader would refuse is not saved, and nothing of it
/// reaches the sink.
#[test]
fn the_writer_refuses_what_the_reader_would() {
    let refused = |change: &dyn Fn(&mut ProjectFile)| {
        let mut p = project();
        change(&mut p);
        let mut kept = Kept::default();
        let said = ProjectWriter::unstamped(&p, &mut kept).finish().err().map(|e| e.0);
        if said.is_some() {
            assert_eq!((kept.writes, kept.bytes.len()), (0, 0), "{said:?}");
        }
        said
    };
    assert_eq!(refused(&|_| {}), None);
    type Change = Box<dyn Fn(&mut ProjectFile)>;
    let cases: Vec<(Change, &str)> = vec![
        (
            Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.searches[0]).ended_on = Some(9)),
            "Save failed: Airfoil 1 (naca0012), search 1: it did not end on one of its fits.",
        ),
        (
            Box::new(|p: &mut ProjectFile| p.runs.insert(1, Arc::new(run(1, AirfoilKey(1))))),
            "Save failed: Airfoil 1 (naca0012), run 1: another run has number 1.",
        ),
        (Box::new(|p: &mut ProjectFile| p.next_run = 2), "Save failed: Airfoil 1 (naca0012), search 1, fit 2: number 2 is not below next_run."),
        (Box::new(|p: &mut ProjectFile| p.next_search = 0), "Save failed: Head: 'next_search' must be at least 1, got 0."),
        (Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.runs[0]).airfoil = AirfoilKey(4)), "Save failed: Run 1: its airfoil is not in the project."),
        (Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.runs[1]).search = Some(9)), "Save failed: Run 2: its search 9 is not in the project."),
        (
            Box::new(|p: &mut ProjectFile| {
                let again = p.searches[0].clone();
                p.searches.push(again);
            }),
            "Save failed: Airfoil 1 (naca0012), search 1: another search has number 1.",
        ),
        (
            Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.searches[0]).optimization_config.tolerance = None),
            "Save failed: Airfoil 1 (naca0012), search 1 settings: it has no tolerance.",
        ),
        (
            Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.runs[0]).result.section_knots[0].reverse()),
            "Save failed: Airfoil 1 (naca0012), run 1 curve: section 1 is no curve of degree 3 (Knot vector must be nondecreasing.).",
        ),
        (
            Box::new(|p: &mut ProjectFile| {
                let at = Vec2::new(0.5, 0.0);
                Arc::make_mut(&mut p.runs[1]).transform = Some(crate::geometry::Chord { leading: at, trailing: at });
            }),
            "Save failed: Airfoil 1 (naca0012), search 1, fit 2 transform: its nose and trailing edge are one point.",
        ),
        (
            Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.runs[0]).spline_config.junction_continuity = vec!["X9".into()]),
            "Save failed: Airfoil 1 (naca0012), run 1 settings: Invalid junction continuity 'X9'; use e.g. G2 or C1.",
        ),
        (
            Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.runs[0]).cut.as_mut().unwrap().junctions = vec![Place::Point(20)]),
            "Save failed: Airfoil 1 (naca0012), run 1 cut: junction 1 is at point 20, not inside an outline of 21 points.",
        ),
        (
            Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.runs[1]).cut = None),
            "Save failed: Airfoil 1 (naca0012), search 1, fit 2: its cut is not its search's.",
        ),
        // The file gives a fit its search's date, as it does its airfoil.
        (
            Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.runs[1]).timestamp = "2030-01-01T00:00:00.000000+00:00".into()),
            "Save failed: Airfoil 1 (naca0012), search 1, fit 2: its date is not its search's.",
        ),
        // A fit's settings of its own suit its search's cut.
        (
            Box::new(|p: &mut ProjectFile| Arc::make_mut(&mut p.runs[1]).spline_config.num_sections = 1),
            "Save failed: Airfoil 1 (naca0012), search 1, fit 2 cut: it has 1 junction(s) and no layout, but 1 sections have 0.",
        ),
        (
            Box::new(|p: &mut ProjectFile| {
                on_a_corner(p);
                Arc::make_mut(&mut p.runs[1]).spline_config.split_at_corners = false;
            }),
            "Save failed: Airfoil 1 (naca0012), search 1, fit 2 cut: junction 1 is a corner, but the settings do not look for corners.",
        ),
        (
            Box::new(|p: &mut ProjectFile| {
                Arc::make_mut(&mut p.runs[1]).loss_history = vec![IterationRecord { iteration: usize::MAX, error: 0.0, elapsed_seconds: 0.0 }]
            }),
            "Save failed: Airfoil 1 (naca0012), search 1, fit 2 history: 'iteration' is 18446744073709551615, more than a file holds.",
        ),
        (
            Box::new(|p: &mut ProjectFile| {
                let run = Arc::make_mut(&mut p.runs[0]);
                let report = measured(&run.result, (0.0, None, 0.0, &[0.0]), (0, None, 0.0, 0.0, 0.0, None, vec![]), [0.0; 4], 6, &run.optimization_config);
                run.result.report = Some(report);
            }),
            "Save failed: Airfoil 1 (naca0012), run 1 report: 'section_max_deviation' has 1 value(s), but the curve has 2 section(s).",
        ),
        (
            Box::new(|p: &mut ProjectFile| set_report(p, 1, &|r| r.worst_point = Some(21))),
            "Save failed: Airfoil 1 (naca0012), search 1, fit 2 report: 'worst_point' is point 21, not one of an outline of 21 points.",
        ),
        (
            Box::new(|p: &mut ProjectFile| set_report(p, 0, &|r| r.fairness.as_mut().unwrap().inflections = Some(usize::MAX))),
            "Save failed: Airfoil 1 (naca0012), run 1 report: 'inflections' is 18446744073709551615, more than a file holds.",
        ),
    ];
    for (change, expected) in &cases {
        assert_eq!(refused(change.as_ref()).as_deref(), Some(*expected));
    }
    // The reader refuses the last as the writer does.
    let mut p = project();
    on_a_corner(&mut p);
    let text = String::from_utf8(project_bytes(&p).unwrap()).unwrap();
    let fit = &p.runs[1];
    let config = SplineConfig { split_at_corners: false, ..fit.spline_config.clone() };
    let settings = serde_json::to_string(&settings_view(&config, &fit.optimization_config).unwrap()).unwrap();
    let text = text.replacen("{\"number\":2,", &format!("{{\"number\":2,\"settings\":{settings},"), 1);
    assert_eq!(refusal(&text), "Airfoil 1 (naca0012), search 1, fit 2 cut: junction 1 is a corner, but the settings do not look for corners.");
}

/// Changes the report of run `i` of `p`, made a report of the curve
/// first (of [`project`], its runs have none).
fn set_report(p: &mut ProjectFile, i: usize, change: &dyn Fn(&mut Report)) {
    let run = Arc::make_mut(&mut p.runs[i]);
    let sections = vec![0.0; run.result.section_control_points.len()];
    let fairness = (0, Some(0), 0.0, 0.0, 0.0, None, vec![[0.0; 4]; sections.len() - 1]);
    let mut report = measured(&run.result, (0.0, Some(0), 0.0, &sections), fairness, [0.0; 4], 6, &run.optimization_config);
    change(&mut report);
    run.result.report = Some(report);
}

/// The search of [`project`] and its fit on a cut whose junction is a
/// corner.
fn on_a_corner(p: &mut ProjectFile) {
    let corner = |cut: &mut Option<Cut>| cut.as_mut().unwrap().seams[0].corner = true;
    corner(&mut Arc::make_mut(&mut p.searches[0]).cut);
    corner(&mut Arc::make_mut(&mut p.runs[1]).cut);
}

/// A save writes a unit a step, from the project as it was when it began:
/// the window may change the project meanwhile. The bytes reach the sink
/// in chunks, and a sink that fails fails the save.
#[test]
fn a_save_writes_a_unit_a_step_from_a_snapshot() {
    let mut p = read(GOLDEN).unwrap();
    let mut writer = ProjectWriter::unstamped(&p, Vec::new());
    // The project changes after the save began.
    p.runs.remove(0);
    Arc::make_mut(&mut p.airfoils[1]).outline.name = "Wedge".into();
    p.searches.clear();
    let mut progress = vec![writer.progress()];
    while writer.advance() {
        progress.push(writer.progress());
    }
    // Before the first step, then the head, each airfoil's head, three
    // runs and a search; the step that closes the file is the last.
    assert_eq!(progress.len(), 1 + 1 + 2 + 3 + 1);
    assert_eq!(progress[0], 0.0);
    assert!(progress.windows(2).all(|w| w[0] < w[1]), "{progress:?}");
    assert_eq!(writer.progress(), 1.0);
    assert_eq!(writer.finish().unwrap(), GOLDEN);
    let large = large_project();
    let mut kept = Kept::default();
    ProjectWriter::unstamped(&large, &mut kept).finish().unwrap();
    assert!(kept.writes > 1);
    assert_eq!(kept.bytes, project_bytes(&large).unwrap());
    assert_eq!(read(&kept.bytes).unwrap(), large);
    // Written a step at a time into memory, it is the file written at once.
    let mut stepped = ProjectWriter::unstamped(&large, Vec::new());
    while stepped.advance() {}
    assert_eq!(stepped.finish().unwrap(), kept.bytes);
    let mut full = Kept { refuse: true, ..Kept::default() };
    assert_eq!(
        ProjectWriter::unstamped(&large, &mut full).finish().err().map(|e| e.0).as_deref(),
        Some("Save failed: The disk is full.")
    );
}

/// A project larger than a chunk of the writer.
fn large_project() -> ProjectFile {
    let mut large = read(GOLDEN).unwrap();
    let outline = &mut Arc::make_mut(&mut large.airfoils[0]).outline;
    outline.coordinates = (0..100_000).map(|i| Vec2::new(i as f64 / 7.0, -(i as f64) / 3.0)).collect();
    large.runs.retain(|r| r.airfoil != AirfoilKey(1));
    large
}

/// A save to a file goes, chunk by chunk, to a temporary file beside it,
/// which takes the file's place at the end: until then the file is as it
/// was, and a save given up leaves nothing behind.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_file_is_saved_in_chunks_and_replaced_at_the_end() {
    use crate::project::FileSink;
    let large = large_project();
    let whole = project_bytes(&large).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("large.asfproj");
    let entries = || {
        let mut names: Vec<String> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    };
    // A new file is not there until the end.
    let mut writer = ProjectWriter::unstamped(&large, FileSink::create(&path).unwrap());
    let mut steps = 0;
    while writer.advance() {
        steps += 1;
        assert!(!path.exists(), "step {steps}");
    }
    let temp = entries();
    assert_eq!(temp.len(), 1);
    assert!(temp[0].starts_with(".large.asfproj.") && temp[0].ends_with(".tmp"), "{temp:?}");
    writer.finish().unwrap().commit().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), whole);
    assert_eq!(entries(), ["large.asfproj"]);
    // A file that is there stays as it was until the end, and a save given
    // up part way leaves it so, without the temporary file.
    std::fs::write(&path, "as it was").unwrap();
    let mut writer = ProjectWriter::unstamped(&large, FileSink::create(&path).unwrap());
    for _ in 0..2 {
        writer.advance();
    }
    assert_eq!(entries().len(), 2);
    assert!(std::fs::metadata(dir.path().join(&entries()[0])).unwrap().len() > 0, "a chunk is written");
    drop(writer);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "as it was");
    assert_eq!(entries(), ["large.asfproj"]);
    let mut writer = ProjectWriter::unstamped(&large, FileSink::create(&path).unwrap());
    while writer.advance() {
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "as it was");
    }
    writer.finish().unwrap().commit().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), whole);
    assert_eq!(read(&std::fs::read(&path).unwrap()).unwrap(), large);
    // A read-only file is refused before anything is written.
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions.clone()).unwrap();
    assert_eq!(FileSink::create(&path).err().map(|e| e.0), Some(format!("{} is read-only.", path.display())));
    assert_eq!(entries(), ["large.asfproj"]);
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&path, permissions).unwrap();
}

/// The temporary file of a target with a long name takes the start of the
/// name only (64 bytes, cut between characters), so a target whose name
/// the file system takes can be saved; the target is not written to until
/// the end, which a long path need not reach here.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_long_name_gets_a_short_temporary_file() {
    use crate::project::FileSink;
    let dir = tempfile::tempdir().unwrap();
    // 63 ASCII bytes, then two-byte characters: the 64th byte is inside one.
    let name = format!("{}{}.asfproj", "a".repeat(63), "é".repeat(90));
    assert!(name.len() > 243 && name.len() <= 255, "{}", name.len());
    let sink = FileSink::create(&dir.path().join(&name)).unwrap();
    let temp: Vec<String> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(temp.len(), 1);
    let start = format!(".{}.", "a".repeat(63));
    assert!(temp[0].starts_with(&start) && temp[0].ends_with(".tmp") && temp[0].len() == start.len() + 6 + 4, "{temp:?}");
    drop(sink);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
