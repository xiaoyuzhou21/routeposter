//! Manifest construction. Never contains raw coordinates, absolute
//! timestamps, or anything from inside the privacy-trimmed ends.

use crate::gpx::Parsed;
use crate::json::{num, opt_num, round3, Value};
use crate::process::Processed;
use crate::{Options, VERSION};

fn obj(pairs: Vec<(&str, Value)>) -> Value {
    Value::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

pub fn build(
    source_file_name: &str,
    parsed: &Parsed,
    processed: &Processed,
    opts: &Options,
    animated_path: &str,
    static_path: &str,
) -> Value {
    let s = &processed.stats;
    obj(vec![
        ("schema_version", num(1.0)),
        (
            "generator",
            obj(vec![
                ("name", Value::Str("routeposter".to_string())),
                ("version", Value::Str(VERSION.to_string())),
            ]),
        ),
        (
            "source",
            obj(vec![
                ("file_name", Value::Str(source_file_name.to_string())),
                ("point_count", num(parsed.source_point_count as f64)),
                ("segment_count", num(parsed.segment_count as f64)),
                ("used_route_points", Value::Bool(parsed.used_route_points)),
            ]),
        ),
        (
            "privacy",
            obj(vec![
                ("trim_m_each_end", num(round3(processed.trim_m))),
                ("trimmed_start_m", num(round3(processed.trim_m))),
                ("trimmed_end_m", num(round3(processed.trim_m))),
                ("render_point_count", num(processed.trimmed.len() as f64)),
            ]),
        ),
        ("closed_loop", Value::Bool(processed.closed_loop)),
        (
            "cleaning",
            obj(vec![
                (
                    "spikes_removed",
                    num(processed.cleaning.spikes_removed as f64),
                ),
                (
                    "duplicates_removed",
                    num(processed.cleaning.duplicates_removed as f64),
                ),
                (
                    "time_anomalies",
                    num(processed.cleaning.time_anomalies as f64),
                ),
            ]),
        ),
        (
            "stats",
            obj(vec![
                ("distance_m", num(round3(s.distance_m))),
                ("duration_s", opt_num(s.duration_s)),
                ("moving_duration_s", opt_num(s.moving_duration_s)),
                ("pace_s_per_km", opt_num(s.pace_s_per_km)),
                ("elevation_gain_m", opt_num(s.elevation_gain_m)),
                ("elevation_loss_m", opt_num(s.elevation_loss_m)),
                ("elevation_min_m", opt_num(s.elevation_min_m)),
                ("elevation_max_m", opt_num(s.elevation_max_m)),
                ("elevation_coverage", num(round3(s.elevation_coverage))),
            ]),
        ),
        (
            "render",
            obj(vec![
                ("width", num(1080.0)),
                ("height", num(1920.0)),
                ("theme", Value::Str(opts.theme.name().to_string())),
                ("units", Value::Str(opts.units.name().to_string())),
                ("lang", Value::Str(opts.lang.name().to_string())),
                ("duration_s", num(round3(opts.duration_s))),
                ("animated_path", Value::Str(animated_path.to_string())),
                ("static_path", Value::Str(static_path.to_string())),
                (
                    "simplified_point_count",
                    num(processed.simplified.len() as f64),
                ),
                ("resampling", Value::Str(processed.resampling.to_string())),
                ("pause_count", num(processed.pauses.len() as f64)),
                ("pause_total_s", num(round3(processed.pause_total_s))),
                (
                    "pause_compressed",
                    Value::Bool(!processed.pauses.is_empty()),
                ),
                ("decorative_contours", Value::Bool(true)),
            ]),
        ),
        (
            "warnings",
            Value::Arr(
                processed
                    .warnings
                    .iter()
                    .map(|w| Value::Str(w.clone()))
                    .collect(),
            ),
        ),
    ])
}
