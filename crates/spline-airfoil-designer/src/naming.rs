//! The names of fitted spline files (spec 16) and the airfoil files of a
//! folder.
//!
//! A spline written of a run is named after its airfoil's file and all of
//! the run's active settings uniformly—default values are written just like
//! any other value, so names stay self-describing even if defaults change.
//! The tolerance is in chords, so one tolerance means the same for files of
//! any size or units.

use std::path::Path;

use bspline_varpro::numfmt::{exponent, general};
use bspline_varpro::KnotPlacement;

use crate::io::LoadFrame;
use crate::models::{OptimizationConfig, OptimizerType, SplineConfig, ToleranceMetric};
use crate::{Error, Result};

/// A number for a file name, the same in every locale: small ones as
/// `1e-4` or `2.5e-5`, others with three significant digits.
pub fn num(v: f64) -> String {
    if v != 0.0 && v.abs() < 1e-2 {
        let text = exponent(v, 2);
        let (mantissa, exp) = text.split_once('e').unwrap();
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        format!("{mantissa}e{}", exp.parse::<i32>().unwrap())
    } else {
        general(v, 3)
    }
}

/// The spline file of `stem` fitted with these settings, read in `frame`:
/// every active setting is named uniformly, default or not, so two
/// different settings never write the same file and names never depend on
/// default values
/// (`naca0012.deg5.n10.s2.G3.corners.varpro.knots-uniform.smooth5e-12.spline.dat`,
/// `naca0012.deg5.n30.s3.G2-C1.corners.varpro.tol1e-4.max.knots-uniform.smooth5e-12.spline.dat`).
/// The tolerance is in chords.
pub fn output_name(stem: &str, config: &SplineConfig, opt: &OptimizationConfig, auto_tolerance: bool, frame: LoadFrame) -> String {
    let mut parts = vec![
        stem.to_string(),
        format!("deg{}", config.degree),
        format!("n{}", config.num_control_points),
        format!("s{}", config.num_sections),
    ];
    let specs = config.junction_specs();
    if !specs.is_empty() {
        let all_equal = specs.iter().all(|s| *s == specs[0]);
        parts.push(if all_equal { specs[0].clone() } else { specs.join("-") });
    }
    // A search for Bezier sections is another search; a fixed-count fit is
    // already defined by its degree and count (n = deg + 1).
    if config.bezier && opt.tolerance.is_some() {
        parts.push("bezier".into());
    }
    parts.push(if config.split_at_corners { "corners" } else { "no-corners" }.into());
    parts.push(match opt.optimizer {
        OptimizerType::VarPro => "varpro".into(),
        OptimizerType::DirectLsq => "lsq".into(),
    });
    if opt.optimizer == OptimizerType::DirectLsq {
        parts.push(opt.parameterization.value().replace('_', "-"));
    }
    if let Some(t) = opt.tolerance {
        parts.push(if auto_tolerance { "tol-auto".into() } else { format!("tol{}", num(t)) });
        parts.push(match opt.tolerance_metric {
            ToleranceMetric::MaxDeviation => "max".into(),
            ToleranceMetric::RmsDeviation => "rms".into(),
        });
    }
    parts.push(format!("knots-{}", crate::models::placement_value(opt.knot_placement)));
    if opt.knot_placement == KnotPlacement::Free {
        parts.push(format!("gap{}", num(opt.min_knot_gap)));
    }
    if opt.optimizer == OptimizerType::VarPro {
        parts.push(format!("smooth{}", num(opt.smoothing_weight)));
    }
    if opt.optimize_le_position {
        parts.push("free-le".into());
    }
    if frame.normalize {
        parts.push("normalized".into());
    }
    if frame.align {
        parts.push("aligned".into());
    }
    parts.join(".") + ".spline.dat"
}

/// The names of files saved together into one folder, each once: the
/// second of a name gets ` (2)` before its `.spline.dat` (or its
/// extension), the third ` (3)`, and so on, skipping a number another file
/// takes already. Names are told apart as a folder of Windows or macOS
/// tells them, whatever their case, so no file takes another's place there.
pub fn numbered(names: &[String]) -> Vec<String> {
    let key = |n: &str| n.to_lowercase();
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<String> = Vec::with_capacity(names.len());
    // The plain names first, so that a name made with a number never takes
    // the place of a file that has that name of its own.
    let plain: std::collections::HashSet<String> = names.iter().map(|n| key(n)).collect();
    for name in names {
        if taken.insert(key(name)) {
            out.push(name.clone());
            continue;
        }
        const SPLINE: &str = ".spline.dat";
        let spline_at = name.len().checked_sub(SPLINE.len()).filter(|&at| name.get(at..).is_some_and(|e| e.eq_ignore_ascii_case(SPLINE)));
        let (stem, ext) = match spline_at.or_else(|| name.rfind('.').filter(|&at| at > 0)) {
            Some(at) => name.split_at(at),
            None => (name.as_str(), ""),
        };
        let mut k = 2;
        loop {
            let candidate = format!("{stem} ({k}){ext}");
            if !plain.contains(&key(&candidate)) && taken.insert(key(&candidate)) {
                out.push(candidate);
                break;
            }
            k += 1;
        }
    }
    out
}

/// The airfoil files of a folder (not recursive), sorted by name: names
/// ending in `.dat` that are not spline files.
pub fn airfoil_files(folder: &Path) -> Result<Vec<String>> {
    let entries = std::fs::read_dir(folder).map_err(|e| Error::new(e.to_string()))?;
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_airfoil_file(n))
        .collect();
    names.sort();
    Ok(names)
}

/// Whether a file name is an airfoil file: `.dat`, not a spline file.
pub fn is_airfoil_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".dat") && !lower.contains(".spline.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        let cases = [
            (1e-4, "1e-4"),
            (2.5e-5, "2.5e-5"),
            (0.001, "1e-3"),
            (0.0123, "0.0123"),
            (0.5, "0.5"),
            (1e-6, "1e-6"),
            (3.33333e-7, "3.33e-7"),
        ];
        for (v, text) in cases {
            assert_eq!(num(v), text);
        }
    }

    #[test]
    fn names_taken_twice_are_numbered() {
        let names: Vec<String> =
            ["a.deg5.spline.dat", "b.deg5.spline.dat", "a.deg5.spline.dat", "A.deg5.spline.dat", "a.deg5 (2).spline.dat", "notes.txt", "notes.txt"]
                .iter()
                .map(|n| n.to_string())
                .collect();
        assert_eq!(
            numbered(&names),
            [
                "a.deg5.spline.dat",
                "b.deg5.spline.dat",
                "a.deg5 (3).spline.dat",
                "A.deg5 (4).spline.dat",
                "a.deg5 (2).spline.dat",
                "notes.txt",
                "notes (2).txt"
            ]
        );
    }

    #[test]
    fn output_names() {
        let (spline, opt) = (SplineConfig::default(), OptimizationConfig::default());
        assert_eq!(
            output_name("naca0012", &spline, &opt, false, LoadFrame::default()),
            "naca0012.deg5.n10.s2.G3.corners.varpro.knots-uniform.smooth5e-12.spline.dat"
        );
        let config = SplineConfig {
            num_control_points: 30,
            num_sections: 3,
            junction_continuity: vec!["G2".into(), "C1".into()],
            ..SplineConfig::default()
        };
        let o = OptimizationConfig {
            tolerance: Some(1e-4),
            knot_placement: KnotPlacement::Uniform,
            ..Default::default()
        };
        assert_eq!(
            output_name("naca0012", &config, &o, false, LoadFrame::default()),
            "naca0012.deg5.n30.s3.G2-C1.corners.varpro.tol1e-4.max.knots-uniform.smooth5e-12.spline.dat"
        );
        let o = OptimizationConfig {
            tolerance: Some(1e-5),
            tolerance_metric: ToleranceMetric::RmsDeviation,
            knot_placement: KnotPlacement::Free,
            ..Default::default()
        };
        assert_eq!(
            output_name("naca0012", &spline, &o, true, LoadFrame::default()),
            "naca0012.deg5.n10.s2.G3.corners.varpro.tol-auto.rms.knots-free.gap0.05.smooth5e-12.spline.dat"
        );
        let gap = OptimizationConfig { knot_placement: KnotPlacement::Free, min_knot_gap: 0.02, ..Default::default() };
        assert_eq!(
            output_name("x", &spline, &gap, false, LoadFrame::default()),
            "x.deg5.n10.s2.G3.corners.varpro.knots-free.gap0.02.smooth5e-12.spline.dat"
        );
        let config = SplineConfig {
            degree: 3,
            continuity: crate::models::ContinuityMode::G2,
            geometric_continuity: false,
            ..SplineConfig::default()
        };
        let o = OptimizationConfig {
            optimizer: OptimizerType::DirectLsq,
            parameterization: crate::models::Parameterization::ArcLength,
            knot_placement: KnotPlacement::Uniform,
            smoothing_weight: 0.01,
            optimize_le_position: true,
            ..Default::default()
        };
        assert_eq!(
            output_name("x", &config, &o, false, LoadFrame::default()),
            "x.deg3.n10.s2.C2.corners.lsq.arc-length.knots-uniform.free-le.spline.dat"
        );
        let one = SplineConfig { num_sections: 1, ..spline.clone() };
        assert_eq!(
            output_name("x", &one, &opt, false, LoadFrame::default()),
            "x.deg5.n10.s1.corners.varpro.knots-uniform.smooth5e-12.spline.dat"
        );
        let smooth = SplineConfig { split_at_corners: false, continuity: crate::models::ContinuityMode::G2, ..spline };
        assert_eq!(
            output_name("x", &smooth, &opt, false, LoadFrame::default()),
            "x.deg5.n10.s2.G2.no-corners.varpro.knots-uniform.smooth5e-12.spline.dat"
        );
        assert_eq!(
            output_name("x", &one, &opt, false, LoadFrame { normalize: false, align: true }),
            "x.deg5.n10.s1.corners.varpro.knots-uniform.smooth5e-12.aligned.spline.dat"
        );
        assert_eq!(
            output_name("x", &SplineConfig::default(), &opt, false, LoadFrame { normalize: true, align: true }),
            "x.deg5.n10.s2.G3.corners.varpro.knots-uniform.smooth5e-12.normalized.aligned.spline.dat"
        );
    }
}
