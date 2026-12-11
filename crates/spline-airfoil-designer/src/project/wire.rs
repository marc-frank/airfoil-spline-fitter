//! Messages between the browser version's window and its fitting worker
//! (a web worker running the fit on a thread of its own): the fit to run,
//! its updates and its result, as JSON in the encoding of project files of
//! format 2, so every setting and number arrives exactly. The encoders are
//! the wire's own, so that the file format can change without changing the
//! messages; they are read with the decoders of format 2. An airfoil's
//! junctions are the wire's own `junctions`, as format 2 has no inserted
//! junction ([`crate::geometry::Place`]): a point index, or `[after, x, y]`.
//! The result comes with the report of every fit it holds, measured by the
//! worker ([`RawResult::reports`]), so that the window measures nothing:
//! every measure, exactly, in the wire's own encoding ([`encode_report`]).

use super::legacy::{decode_airfoil_with, decode_optimization_config, decode_spline_config, Json, Part};
use crate::analysis::{FairnessReport, JunctionReport, JunctionSize, Report, ShapeReport};
use crate::geometry::{AirfoilData, Place};
use crate::models::{placement_value, OptimizationConfig, SplineConfig, ToleranceMetric};
use crate::optimize::{RawResult, SearchOutcome, Update, UpdateKind};
use crate::{bail, Error, Result, Vec2};

fn obj(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn float(v: f64) -> Json {
    Json::Float(v)
}

fn int(v: usize) -> Json {
    Json::Int(v as i64)
}

fn opt_float(v: Option<f64>) -> Json {
    v.map_or(Json::Null, Json::Float)
}

fn string(s: &str) -> Json {
    Json::Str(s.to_string())
}

fn points(p: &[Vec2]) -> Json {
    Json::Array(p.iter().map(|p| Json::Array(vec![float(p.x), float(p.y)])).collect())
}

fn floats(v: &[f64]) -> Json {
    Json::Array(v.iter().map(|&x| float(x)).collect())
}

/// Where the junctions are: a point index each, or `[after, x, y]` for a
/// point inserted after point `after`.
fn places(junctions: &[Place]) -> Json {
    Json::Array(
        junctions
            .iter()
            .map(|p| match *p {
                Place::Point(i) => int(i),
                Place::Inserted { after, point } => Json::Array(vec![int(after), float(point.x), float(point.y)]),
            })
            .collect(),
    )
}

/// The junctions [`places`] wrote.
fn decode_places(part: &Part) -> Result<Vec<Place>> {
    let key = "junctions";
    part.list(key)?
        .iter()
        .map(|v| match v {
            Json::Array(items) => match items.as_slice() {
                [after, x, y] => {
                    Ok(Place::Inserted { after: part.count_of(key, after)?, point: Vec2::new(part.number_of(key, x)?, part.number_of(key, y)?) })
                }
                _ => Err(part.error("an inserted junction is not [after, x, y]")),
            },
            other => part.count_of(key, other).map(Place::Point),
        })
        .collect()
}

// The fit request is written as project files of format 2 write the
// airfoil and the settings, by copies of those encoders.

/// An airfoil: its points and where they are split (the sections follow
/// from the two).
fn encode_airfoil(a: &AirfoilData) -> Json {
    let mut json = obj(vec![
        ("name", string(&a.name)),
        ("filename", string(&a.filename)),
        ("precision", Json::Int(a.precision as i64)),
        ("coordinates", points(&a.coordinates)),
        ("junctions", places(&a.junctions)),
    ]);
    // An airfoil cut at its corners says what each junction is; one cut
    // by the section count alone has only the junction indices.
    if a.split.corners {
        if let Json::Object(fields) = &mut json {
            fields.push(("split_at_corners".into(), Json::Bool(true)));
            fields.push(("layout_sections".into(), int(a.split.sections)));
            fields.push(("section_points".into(), int(a.split.least)));
            fields.push(("corner_junctions".into(), Json::Array(a.seams.iter().map(|s| Json::Bool(s.corner)).collect())));
            fields.push(("layout_junctions".into(), Json::Array(a.seams.iter().map(|s| s.layout.map_or(Json::Null, int)).collect())));
        }
    }
    json
}

fn encode_spline_config(c: &SplineConfig) -> Json {
    let mut json = obj(vec![
        ("degree", int(c.degree)),
        ("num_control_points", int(c.num_control_points)),
        ("num_sections", int(c.num_sections)),
        ("continuity", string(c.continuity.name())),
        ("geometric_continuity", Json::Bool(c.geometric_continuity)),
        ("junction_continuity", Json::Array(c.junction_continuity.iter().map(|s| string(s)).collect())),
    ]);
    // Written only when set: settings without it keep the layout of format
    // 1.0, and are read as they were made, without it.
    if let Json::Object(fields) = &mut json {
        if c.split_at_corners {
            fields.push(("split_at_corners".into(), Json::Bool(true)));
        }
        if c.bezier {
            fields.push(("bezier".into(), Json::Bool(true)));
        }
    }
    json
}

fn encode_optimization_config(c: &OptimizationConfig) -> Json {
    let mut json = obj(vec![
        ("optimizer", string(c.optimizer.value())),
        ("smoothing_weight", float(c.smoothing_weight)),
        ("optimize_le_position", Json::Bool(c.optimize_le_position)),
        ("parameterization", string(c.parameterization.value())),
        ("tolerance", opt_float(c.tolerance)),
        ("knot_placement", string(placement_value(c.knot_placement))),
        ("min_knot_gap", float(c.min_knot_gap)),
        // Kept for older readers: data parameters given by the caller, never set.
        ("custom_parameters", Json::Null),
    ]);
    // Written only when not the default, so other projects keep the layout
    // of format 1.0.
    if c.tolerance_metric != ToleranceMetric::MaxDeviation {
        if let Json::Object(fields) = &mut json {
            fields.push(("tolerance_metric".into(), string(c.tolerance_metric.value())));
        }
    }
    json
}

/// The fit for the worker to run.
pub fn request(config: &SplineConfig, options: &OptimizationConfig, airfoil: &AirfoilData) -> String {
    obj(vec![
        ("spline_config", encode_spline_config(config)),
        ("optimization_config", encode_optimization_config(options)),
        ("airfoil", encode_airfoil(airfoil)),
    ])
    .to_text()
}

pub fn parse_request(text: &str) -> Result<(SplineConfig, OptimizationConfig, AirfoilData)> {
    let json = Json::parse(text).map_err(Error::new)?;
    let part = Part { json: &json, place: "Fit request" };
    let config = decode_spline_config(part.field("spline_config")?, "Fit request")?;
    let (options, _) = decode_optimization_config(part.field("optimization_config")?, "Fit request")?;
    let airfoil = decode_airfoil_with(part.field("airfoil")?, "Airfoil", decode_places)?;
    Ok((config, options, airfoil))
}

/// An [`Update`] that owns its data, as it arrives from the worker.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnedUpdate {
    pub kind: UpdateKind,
    pub control_points: Vec<Vec<Vec2>>,
    pub knots: Vec<Vec<f64>>,
    pub degree: usize,
    pub error: f64,
    pub evaluations: usize,
}

impl OwnedUpdate {
    pub fn as_update(&self) -> Update<'_> {
        Update {
            kind: self.kind,
            control_points: &self.control_points,
            knots: &self.knots,
            degree: self.degree,
            error: self.error,
            evaluations: self.evaluations,
        }
    }

    /// An update that came without curves ([`numbers`]) holds those of
    /// the update before it: its control points and knots with their
    /// degree, which belong together. A Bezier search changes the
    /// degree from fit to fit, so the degree such an update names is
    /// not that of the curves it is drawn with.
    pub fn holding(mut self, last: Option<&OwnedUpdate>) -> Self {
        if let (true, Some(last)) = (self.control_points.is_empty(), last) {
            self.control_points = last.control_points.clone();
            self.knots = last.knots.clone();
            self.degree = last.degree;
        }
        self
    }
}

/// What a window keeps of the updates of a running fit as they arrive.
#[derive(Debug, Default)]
pub struct Arrived {
    /// The latest update, as shown.
    last: Option<OwnedUpdate>,
    /// The latest evaluation that came with its curves.
    step: Option<OwnedUpdate>,
}

impl Arrived {
    /// Takes an update as it arrived and gives it as it is shown: one
    /// without curves holding the last ones ([`OwnedUpdate::holding`]).
    pub fn take(&mut self, arrived: OwnedUpdate) -> OwnedUpdate {
        if arrived.kind == UpdateKind::Evaluation && !arrived.control_points.is_empty() {
            self.step = Some(arrived.clone());
        }
        let shown = arrived.holding(self.last.as_ref());
        self.last = Some(shown.clone());
        shown
    }

    /// The last step of the fit that came whole: its curves with the
    /// error and the evaluations of those very curves. What a fit that
    /// is ended mid-way is kept as; an update shown since may hold
    /// these curves with the numbers of a later step, or of the next
    /// fit of a search.
    pub fn last_step(&self) -> Option<&OwnedUpdate> {
        self.step.as_ref()
    }
}

/// An update without its curves, for a window that draws less often
/// than the fit steps: its numbers, and no control points or knots
/// ([`OwnedUpdate::holding`] puts the last ones in their place).
pub fn numbers(u: &Update) -> String {
    update(&Update { control_points: &[], knots: &[], ..*u })
}

/// What the worker reports.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Update(OwnedUpdate),
    /// The finished fit, or why it failed.
    Done(std::result::Result<Finished, String>),
}

/// A finished fit as the worker sends it: the result, and the report of
/// it and of each of its earlier fits ([`RawResult::reports`]), whose
/// measures the window keeps as they are. What a report echoes of the fit
/// and its settings ([`Report::echo`]) the wire leaves out: the window
/// fills it.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    pub raw: RawResult,
    pub reports: Vec<Report>,
}

pub fn update(u: &Update) -> String {
    obj(vec![
        ("type", string("update")),
        ("refit", Json::Bool(u.kind == UpdateKind::Refit)),
        ("control_points", Json::Array(u.control_points.iter().map(|s| points(s)).collect())),
        ("knots", Json::Array(u.knots.iter().map(|k| floats(k)).collect())),
        ("degree", int(u.degree)),
        ("error", float(u.error)),
        ("evaluations", int(u.evaluations)),
    ])
    .to_text()
}

/// The finished fit with its reports, or why it failed.
pub fn done(result: &Result<Finished>) -> String {
    match result {
        Ok(f) => obj(vec![
            ("type", string("result")),
            ("result", encode_raw(&f.raw)),
            ("reports", Json::Array(f.reports.iter().map(encode_report).collect())),
        ]),
        Err(e) => obj(vec![("type", string("error")), ("message", string(&e.0))]),
    }
    .to_text()
}

/// The worker's answer to a fit request: the fit of the settings on the
/// airfoil, with its reports measured there.
pub fn answer(request: &str, monitor: &mut dyn crate::optimize::Monitor) -> Result<Finished> {
    let (config, options, airfoil) = parse_request(request)?;
    let raw = crate::optimize::run_optimization(&config, &options, &airfoil, monitor)?;
    let reports = raw.reports(&options, &airfoil)?;
    Ok(Finished { raw, reports })
}

fn opt_int(v: Option<usize>) -> Json {
    v.map_or(Json::Null, int)
}

/// A report's measures: what it echoes of the fit is left out. A junction
/// is `[gap, tangent angle, Δκ, Δ dκ/ds]`, with `κ, dκ/ds` after them
/// where its size is measured; the shape `[thickness, at, camber, at]`.
fn encode_report(r: &Report) -> Json {
    let fairness = r.fairness.as_ref().map_or(Json::Null, |f| {
        let junction = |j: &JunctionReport| {
            let size = j.size.map_or(vec![], |s| vec![s.curvature, s.curvature_slope]);
            floats(&[[j.gap, j.tangent_angle_deg, j.curvature_jump, j.curvature_slope_jump].as_slice(), &size].concat())
        };
        obj(vec![
            ("curvature_extrema", int(f.curvature_extrema)),
            ("inflections", opt_int(f.inflections)),
            ("roughness", float(f.roughness)),
            ("max_curvature_slope", float(f.max_curvature_slope)),
            ("max_curvature", float(f.max_curvature)),
            ("leading_edge_radius", opt_float(f.leading_edge_radius)),
            ("junctions", Json::Array(f.junctions.iter().map(junction).collect())),
        ])
    });
    let shape = r.shape.map_or(Json::Null, |s| floats(&[s.max_thickness, s.max_thickness_x, s.max_camber, s.max_camber_x]));
    obj(vec![
        ("max_deviation", float(r.max_deviation)),
        ("worst_point", opt_int(r.worst_point)),
        ("rms_deviation", float(r.rms_deviation)),
        ("section_max_deviation", floats(&r.section_max_deviation)),
        ("fairness", fairness),
        ("shape_measured", Json::Bool(r.shape_measured)),
        ("shape", shape),
    ])
}

/// The report [`encode_report`] wrote, with nothing echoed yet.
fn decode_report(json: &Json) -> Result<Report> {
    let part = Part { json, place: "Fit report" };
    let fairness = match part.optional("fairness") {
        None => None,
        Some(f) => {
            let f = Part { json: f, place: "Fit report" };
            let junctions = f
                .list("junctions")?
                .iter()
                .map(|j| match f.floats_of("junctions", j)?.as_slice() {
                    &[gap, tangent_angle_deg, curvature_jump, curvature_slope_jump, ref size @ ..] => Ok(JunctionReport {
                        gap,
                        tangent_angle_deg,
                        curvature_jump,
                        curvature_slope_jump,
                        size: match *size {
                            [] => None,
                            [curvature, curvature_slope] => Some(JunctionSize { curvature, curvature_slope }),
                            _ => return Err(f.error("a junction is not [gap, angle, jump, jump] with its size or without")),
                        },
                    }),
                    _ => Err(f.error("a junction is not [gap, angle, jump, jump] with its size or without")),
                })
                .collect::<Result<_>>()?;
            Some(FairnessReport {
                curvature_extrema: f.count("curvature_extrema")?,
                inflections: f.optional("inflections").map(|v| f.count_of("inflections", v)).transpose()?,
                roughness: f.float("roughness")?,
                max_curvature_slope: f.float("max_curvature_slope")?,
                max_curvature: f.float("max_curvature")?,
                leading_edge_radius: f.opt_float("leading_edge_radius")?,
                junctions,
            })
        }
    };
    let shape = match part.optional("shape") {
        None => None,
        Some(v) => match part.floats_of("shape", v)?.as_slice() {
            &[max_thickness, max_thickness_x, max_camber, max_camber_x] => Some(ShapeReport { max_thickness, max_thickness_x, max_camber, max_camber_x }),
            _ => bail!("Fit report: the shape is not [thickness, at, camber, at]."),
        },
    };
    Ok(Report {
        max_deviation: part.float("max_deviation")?,
        worst_point: part.optional("worst_point").map(|v| part.count_of("worst_point", v)).transpose()?,
        rms_deviation: part.float("rms_deviation")?,
        section_max_deviation: part.floats_of("section_max_deviation", part.field("section_max_deviation")?)?,
        control_points: 0,
        section_control_points: vec![],
        section_interior_knots: vec![],
        degree: 0,
        tolerance: None,
        tolerance_metric: ToleranceMetric::default(),
        precision_floor: None,
        fairness,
        shape,
        shape_measured: part.bool_or("shape_measured", false)?,
    })
}

pub fn parse(text: &str) -> Result<Message> {
    let json = Json::parse(text).map_err(Error::new)?;
    let part = Part { json: &json, place: "Worker message" };
    Ok(match part.text("type")? {
        "update" => Message::Update(OwnedUpdate {
            kind: if part.bool_or("refit", false)? { UpdateKind::Refit } else { UpdateKind::Evaluation },
            control_points: part.sections("control_points")?,
            knots: knot_lists(&part, "knots")?,
            degree: part.count("degree")?,
            error: part.float("error")?,
            evaluations: part.count("evaluations")?,
        }),
        "result" => Message::Done(Ok(Finished {
            raw: decode_raw(part.field("result")?)?,
            reports: part.list("reports")?.iter().map(decode_report).collect::<Result<_>>()?,
        })),
        "error" => Message::Done(Err(part.text("message")?.to_string())),
        other => bail!("Worker message: unknown type '{other}'."),
    })
}

fn knot_lists(part: &Part, key: &str) -> Result<Vec<Vec<f64>>> {
    part.list(key)?.iter().map(|k| part.floats_of(key, k)).collect()
}

fn encode_raw(r: &RawResult) -> Json {
    let search = r.search.as_ref().map_or(Json::Null, |s| {
        obj(vec![
            ("count", int(s.count)),
            ("deviation", float(s.deviation)),
            ("max_deviation", float(s.max_deviation)),
            ("met", Json::Bool(s.met)),
            ("message", string(&s.message)),
            ("fits", int(s.fits)),
            ("evaluations", int(s.evaluations)),
            ("seconds", float(s.seconds)),
        ])
    });
    obj(vec![
        ("control_points", Json::Array(r.section_control_points.iter().map(|s| points(s)).collect())),
        ("degree", int(r.degree)),
        ("knots", r.section_knots.as_ref().map_or(Json::Null, |k| Json::Array(k.iter().map(|k| floats(k)).collect()))),
        ("error", float(r.error)),
        ("rms_error", float(r.rms_error)),
        ("iterations", int(r.iterations)),
        ("evaluations", int(r.evaluations)),
        ("success", Json::Bool(r.success)),
        ("message", string(&r.message)),
        ("seconds", opt_float(r.seconds)),
        ("earlier", Json::Array(r.earlier.iter().map(encode_raw).collect())),
        ("search", search),
    ])
}

fn decode_raw(json: &Json) -> Result<RawResult> {
    let part = Part { json, place: "Fit result" };
    let search = match part.optional("search") {
        None => None,
        Some(s) => {
            let s = Part { json: s, place: "Fit result" };
            Some(SearchOutcome {
                count: s.count("count")?,
                deviation: s.float("deviation")?,
                max_deviation: s.float("max_deviation")?,
                met: s.bool_or("met", false)?,
                message: s.text("message")?.to_string(),
                fits: s.count("fits")?,
                evaluations: s.count("evaluations")?,
                seconds: s.float("seconds")?,
            })
        }
    };
    Ok(RawResult {
        section_control_points: part.sections("control_points")?,
        degree: part.count("degree")?,
        section_knots: match part.optional("knots") {
            None => None,
            Some(_) => Some(knot_lists(&part, "knots")?),
        },
        error: part.float("error")?,
        rms_error: part.float("rms_error")?,
        iterations: part.count("iterations")?,
        evaluations: part.count("evaluations")?,
        success: part.bool_or("success", false)?,
        message: part.text("message")?.to_string(),
        seconds: part.opt_float("seconds")?,
        earlier: part.list("earlier")?.iter().map(decode_raw).collect::<Result<_>>()?,
        search,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimize::{run_optimization, Monitor};

    /// Records the updates as the worker would send them.
    struct Sent(Vec<String>);

    impl Monitor for Sent {
        fn update(&mut self, u: &Update) -> bool {
            self.0.push(update(u));
            false
        }
    }

    /// Sends the curves only with the first update and with every
    /// finished fit, the numbers alone otherwise: the least a worker
    /// sends that draws at most every 30 ms.
    struct Thinned(Vec<String>);

    impl Monitor for Thinned {
        fn update(&mut self, u: &Update) -> bool {
            let curves = self.0.is_empty() || u.kind == UpdateKind::Refit;
            self.0.push(if curves { update(u) } else { numbers(u) });
            false
        }
    }

    /// What the window draws of a fit is a curve at every update, also
    /// where the updates came without curves and the degree changed
    /// meanwhile, as in a Bezier search.
    #[test]
    fn updates_without_curves_hold_the_last_curves_with_their_degree() {
        let coords = bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(40);
        let airfoil = AirfoilData::new(coords, 1, "naca2412", "NACA 2412", 6).unwrap();
        let config = SplineConfig { degree: 3, num_control_points: 4, num_sections: 1, bezier: true, ..SplineConfig::default() };
        let options = OptimizationConfig { tolerance: Some(5e-4), ..Default::default() };
        let mut sent = Thinned(vec![]);
        run_optimization(&config, &options, &airfoil, &mut sent).unwrap();
        // The step kept for a fit that is ended mid-way is one that was
        // sent: its error belongs to its curves.
        let mut whole = Thinned(vec![]);
        let mut every = Sent(vec![]);
        struct Both<'a>(&'a mut Thinned, &'a mut Sent);
        impl Monitor for Both<'_> {
            fn update(&mut self, u: &Update) -> bool {
                self.0.update(u);
                self.1.update(u)
            }
        }
        run_optimization(&config, &options, &airfoil, &mut Both(&mut whole, &mut every)).unwrap();
        let mut arrived = Arrived::default();
        assert!(arrived.last_step().is_none());
        let mut steps = std::collections::BTreeSet::new();
        for (thin, full) in whole.0.iter().zip(&every.0) {
            let (Message::Update(thin), Message::Update(full)) = (parse(thin).unwrap(), parse(full).unwrap()) else { panic!("updates") };
            let shown = arrived.take(thin);
            assert_eq!((shown.error, shown.evaluations), (full.error, full.evaluations), "shown with the numbers that arrived");
            let step = arrived.last_step().expect("the first update comes whole");
            assert_eq!(step.kind, UpdateKind::Evaluation);
            let sent_whole = every.0.iter().filter_map(|t| match parse(t).unwrap() {
                Message::Update(u) => Some(u),
                Message::Done(_) => None,
            });
            assert!(sent_whole.into_iter().any(|u| &u == step), "a step as the fit made it");
            steps.insert(step.evaluations);
        }
        // The thinned run sends its curves with the first update alone.
        assert_eq!(steps.len(), 1);

        let (mut last, mut degrees, mut held) = (None::<OwnedUpdate>, std::collections::BTreeSet::new(), 0);
        for text in &sent.0 {
            let Message::Update(arrived) = parse(text).unwrap() else { panic!("an update") };
            let (named, without) = (arrived.degree, arrived.control_points.is_empty());
            let u = arrived.holding(last.as_ref());
            held += usize::from(without && named != u.degree);
            assert!(!u.control_points.is_empty());
            for (points, knots) in u.control_points.iter().zip(&u.knots) {
                bspline_varpro::BSpline::new(u.degree, knots.clone(), points.clone()).expect("curves of their degree");
            }
            degrees.insert(u.degree);
            last = Some(u);
        }
        assert!(degrees.len() > 2, "a search through several degrees: {degrees:?}");
        assert!(held > 0, "updates of the next degree arrived while the curves were of the last");
        // With curves, an update is as it arrived.
        let whole = last.clone().unwrap();
        assert_eq!(whole.clone().holding(None), whole);
        assert_eq!(whole.clone().holding(Some(&OwnedUpdate { degree: 99, ..whole.clone() })), whole);
    }

    fn config4() -> SplineConfig {
        SplineConfig { num_sections: 4, junction_continuity: vec!["G2".into(); 3], ..SplineConfig::default() }
    }

    #[test]
    fn a_fit_crosses_to_the_worker_and_back_exactly() {
        let coords = bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(40);
        let airfoil = AirfoilData::new(coords, 2, "naca2412", "NACA 2412", 6).unwrap();
        let config = SplineConfig { junction_continuity: vec!["G2".into()], ..SplineConfig::default() };
        let options = OptimizationConfig { tolerance: Some(1e-4), smoothing_weight: 0.1 + 0.2, ..Default::default() };
        let (c, o, a) = parse_request(&request(&config, &options, &airfoil)).unwrap();
        assert_eq!((&c, &o, &a), (&config, &options, &airfoil));
        // Cut at a corner: the worker fits the same sections and junctions.
        let ridged = crate::geometry::tests::cut_at_every_corner(crate::geometry::tests::saratov(), SplineConfig::default().split(), "saratov", "Saratov");
        let (c, _, a) = parse_request(&request(&SplineConfig::default(), &options, &ridged)).unwrap();
        assert_eq!((a.num_sections(), &a, c.split_at_corners), (3, &ridged, true));
        // Cut between two points that tie for the nose: the inserted point
        // crosses bit for bit.
        let tied = AirfoilData::new(crate::geometry::tests::naca0012_without_nose(), 4, "", "", 6).unwrap();
        assert!(tied.junctions.iter().any(|p| matches!(p, Place::Inserted { .. })));
        let (_, _, a) = parse_request(&request(&config4(), &options, &tied)).unwrap();
        assert_eq!(a, tied);
        let (c, o, a) = parse_request(&request(&config, &options, &airfoil)).unwrap();

        let mut sent = Sent(vec![]);
        let result = answer(&request(&config, &options, &airfoil), &mut sent);
        assert!(!sent.0.is_empty());
        for text in &sent.0 {
            assert!(matches!(parse(text).unwrap(), Message::Update(_)));
        }
        let finished = result.clone().unwrap();
        let raw = &finished.raw;
        // The fit of the request, but for the time it took.
        let timeless = |r: &RawResult| {
            let mut r = r.clone();
            r.seconds = None;
            for e in &mut r.earlier {
                e.seconds = None;
            }
            if let Some(s) = &mut r.search {
                s.seconds = 0.0;
            }
            r
        };
        let alone = run_optimization(&c, &o, &a, &mut Sent(vec![])).unwrap();
        assert_eq!(timeless(raw), timeless(&alone), "the fit of the request");
        assert!(!raw.earlier.is_empty() && raw.search.is_some(), "a tolerance search, with earlier fits");
        // Its reports, of the fit and each earlier one, as fitting measures
        // them; every measure crosses exactly.
        assert_eq!(finished.reports.len(), 1 + raw.earlier.len());
        assert_eq!(finished.reports, raw.reports(&o, &a).unwrap());
        let Message::Done(Ok(back)) = parse(&done(&result)).unwrap() else { panic!("a result") };
        assert_eq!(back.raw, finished.raw);
        for (b, r) in back.reports.iter().zip(&finished.reports) {
            let mut echoed = b.clone();
            echoed.echo(&r_fit(r, &finished), Some(a.precision), a.chord_frame().length, o.tolerance, o.tolerance_metric);
            assert!(echoed.same(r), "{echoed:?}
{r:?}");
            assert!(r.fairness.as_ref().unwrap().junctions.iter().all(|j| j.size.is_some()) && r.shape_measured && r.worst_point.is_some());
        }
        // A report of no numbers (a diverged fit's), one without its
        // curvature measures, sizes or shape, and one without a worst point
        // cross as they are.
        let mut odd = finished.reports[0].clone();
        odd.max_deviation = f64::INFINITY;
        odd.worst_point = None;
        odd.section_max_deviation = vec![f64::NAN, f64::INFINITY];
        let f = odd.fairness.as_mut().unwrap();
        (f.roughness, f.leading_edge_radius, f.inflections) = (f64::NAN, None, None);
        f.junctions[0].size = None;
        odd.shape = None;
        let bare = Report { fairness: None, shape_measured: false, ..odd.clone() };
        for report in [odd, bare] {
            let sent = Finished { raw: raw.clone(), reports: vec![report.clone()] };
            let Message::Done(Ok(back)) = parse(&done(&Ok(sent))).unwrap() else { panic!("a result") };
            let mut echoed = back.reports[0].clone();
            echoed.echo(&r_fit(&report, &finished), Some(a.precision), a.chord_frame().length, o.tolerance, o.tolerance_metric);
            assert!(echoed.same(&report), "{echoed:?}
{report:?}");
        }
        let failed: Result<Finished> = Err(Error::new("no"));
        assert_eq!(parse(&done(&failed)).unwrap(), Message::Done(Err("no".into())));
    }

    /// The fit a report of `finished` is of: the one of as many control
    /// points.
    fn r_fit(report: &Report, finished: &Finished) -> crate::models::FitResult {
        std::iter::once(&finished.raw)
            .chain(&finished.raw.earlier)
            .map(|r| r.fit_result(0.0, false).unwrap())
            .find(|f| f.num_control_points() == report.control_points)
            .unwrap()
    }
}
