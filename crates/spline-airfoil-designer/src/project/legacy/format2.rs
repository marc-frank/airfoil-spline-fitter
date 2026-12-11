//! The text of a project file of format 2, as release 0.2 wrote it: what
//! the tests of the reader of before and of the import read. The
//! application writes format 3 only.

use super::{Json, OptimizationRun, ProjectAirfoil, ProjectFile, ToleranceSearch};
use crate::analysis::Report;
use crate::geometry::{AirfoilData, Place};
use crate::models::{placement_value, FitResult, OptimizationConfig, OptimizerType, SplineConfig, ToleranceMetric};
use crate::Vec2;

/// The version this writes.
pub(crate) const FORMAT_VERSION: &str = "2.0.0";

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

fn ints(v: &[usize]) -> Json {
    Json::Array(v.iter().map(|&x| int(x)).collect())
}

/// The points an airfoil's junctions are on: format 2 has no inserted
/// junction.
fn point_indices(a: &AirfoilData) -> Vec<usize> {
    a.junctions
        .iter()
        .map(|p| match *p {
            Place::Point(i) => i,
            Place::Inserted { .. } => panic!("format 2 has no inserted junction"),
        })
        .collect()
}

/// An airfoil: its points and where they are split (the sections follow
/// from the two).
fn encode_airfoil(a: &AirfoilData) -> Json {
    let mut json = obj(vec![
        ("name", string(&a.name)),
        ("filename", string(&a.filename)),
        ("precision", Json::Int(a.precision as i64)),
        ("coordinates", points(&a.coordinates)),
        ("junction_indices", ints(&point_indices(a))),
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

fn encode_report(r: &Report) -> Json {
    let mut fields = vec![
        ("max_deviation", float(r.max_deviation)),
        ("rms_deviation", float(r.rms_deviation)),
        ("section_max_deviation", floats(&r.section_max_deviation)),
        ("control_points", int(r.control_points)),
        ("section_control_points", ints(&r.section_control_points)),
        ("section_interior_knots", ints(&r.section_interior_knots)),
        ("degree", int(r.degree)),
        ("tolerance", opt_float(r.tolerance)),
        ("precision_floor", opt_float(r.precision_floor)),
    ];
    if r.tolerance_metric != ToleranceMetric::MaxDeviation {
        fields.push(("tolerance_metric", string(r.tolerance_metric.value())));
    }
    if let Some(f) = &r.fairness {
        fields.extend([
            ("curvature_extrema", int(f.curvature_extrema)),
            ("roughness", float(f.roughness)),
            ("max_curvature_slope", float(f.max_curvature_slope)),
            ("max_curvature", float(f.max_curvature)),
            (
                "junctions",
                Json::Array(
                    f.junctions
                        .iter()
                        .map(|j| {
                            obj(vec![
                                ("gap", float(j.gap)),
                                ("tangent_angle_deg", float(j.tangent_angle_deg)),
                                ("curvature_jump", float(j.curvature_jump)),
                                ("curvature_slope_jump", float(j.curvature_slope_jump)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("leading_edge_radius", opt_float(f.leading_edge_radius)),
        ]);
    }
    let shape = r.shape.as_ref();
    if r.shape_measured {
        fields.extend([
            ("max_thickness", opt_float(shape.map(|s| s.max_thickness))),
            ("max_thickness_x", opt_float(shape.map(|s| s.max_thickness_x))),
            ("max_camber", opt_float(shape.map(|s| s.max_camber))),
            ("max_camber_x", opt_float(shape.map(|s| s.max_camber_x))),
        ]);
    }
    obj(fields)
}

/// Whether every section's knots are, bit for bit, the open uniform ones
/// its control points would be given.
fn open_uniform(r: &FitResult) -> bool {
    let same = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits());
    crate::models::open_uniform_sections(r.degree, &r.section_control_points)
        .is_ok_and(|uniform| uniform.len() == r.section_knots.len() && uniform.iter().zip(&r.section_knots).all(|(u, k)| same(u, k)))
}

/// A run's result. Direct LSQ gives no knots of its own, and this format
/// writes none for it (null: open uniform), as it always has.
fn encode_fit_result(r: &FitResult, optimizer: OptimizerType) -> Json {
    let knots = if optimizer == OptimizerType::DirectLsq && open_uniform(r) {
        Json::Null
    } else {
        Json::Array(r.section_knots.iter().map(|v| floats(v)).collect())
    };
    obj(vec![
        ("final_error", float(r.final_error)),
        ("num_iterations", int(r.num_iterations)),
        ("num_evaluations", int(r.num_evaluations)),
        ("elapsed_seconds", float(r.elapsed_seconds)),
        ("converged", Json::Bool(r.converged)),
        ("cancelled", Json::Bool(r.cancelled)),
        ("section_knots", knots),
        ("report", r.report.as_ref().map_or(Json::Null, encode_report)),
        ("rms_error", float(r.rms_error)),
    ])
}

fn encode_run(run: &OptimizationRun) -> Json {
    let mut fields = vec![
        ("run_id", string(&run.run_id)),
        ("number", int(run.number)),
        ("airfoil", string(&run.airfoil)),
        ("timestamp", string(&run.timestamp)),
        ("spline_config", encode_spline_config(&run.spline_config)),
        ("optimization_config", encode_optimization_config(&run.optimization_config)),
        ("result", encode_fit_result(&run.result, run.optimization_config.optimizer)),
        (
            "loss_history",
            obj(vec![
                ("iter", Json::Array(run.loss_history.iter().map(|r| int(r.iteration)).collect())),
                ("error", Json::Array(run.loss_history.iter().map(|r| float(r.error)).collect())),
                ("time", Json::Array(run.loss_history.iter().map(|r| float(r.elapsed_seconds)).collect())),
            ]),
        ),
        ("section_control_points", Json::Array(run.result.section_control_points.iter().map(|s| points(s)).collect())),
    ];
    if let Some(search) = &run.search {
        fields.push(("search", string(search)));
    }
    obj(fields)
}

fn encode_search(s: &ToleranceSearch) -> Json {
    obj(vec![
        ("search_id", string(&s.search_id)),
        ("number", int(s.number)),
        ("airfoil", string(&s.airfoil)),
        ("timestamp", string(&s.timestamp)),
        ("spline_config", encode_spline_config(&s.spline_config)),
        ("optimization_config", encode_optimization_config(&s.optimization_config)),
        ("result_run", string(&s.result_run)),
        ("control_points", int(s.control_points)),
        ("max_deviation", float(s.max_deviation)),
        ("met", Json::Bool(s.met)),
        ("message", string(&s.message)),
        ("fits", int(s.fits)),
        ("evaluations", int(s.evaluations)),
        ("elapsed_seconds", float(s.elapsed_seconds)),
        ("cancelled", Json::Bool(s.cancelled)),
    ])
}

/// An airfoil of a project as its file has it.
fn encode_project_airfoil(a: &ProjectAirfoil) -> Json {
    let mut json = encode_airfoil(&a.data);
    if let Json::Object(fields) = &mut json {
        fields.insert(0, ("airfoil_id".into(), string(&a.id)));
    }
    json
}

/// The text of a project file of format 2, whatever format the project was
/// read from, written by this application on this platform.
pub(crate) fn project_text(p: &ProjectFile) -> String {
    let m = &p.metadata;
    obj(vec![
        ("format_version", string(FORMAT_VERSION)),
        (
            "metadata",
            obj(vec![
                ("created", string(&m.created)),
                ("modified", string(&m.modified)),
                ("app_version", string(crate::VERSION)),
                ("platform", string(&crate::project::platform())),
            ]),
        ),
        ("airfoils", Json::Array(p.airfoils.iter().map(encode_project_airfoil).collect())),
        ("optimization_runs", Json::Array(p.runs.iter().map(encode_run).collect())),
        ("tolerance_searches", Json::Array(p.searches.iter().map(encode_search).collect())),
    ])
    .to_text()
}
