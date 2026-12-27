//! Track cleaning, statistics, privacy trimming, simplification and
//! resampling. Statistics always use the full cleaned track; only the
//! privacy-trimmed remainder is ever rendered.

use crate::gpx::{Parsed, Point};
use crate::{Error, Result};

pub const EARTH_RADIUS_M: f64 = 6_371_008.8;

pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let p1 = lat1.to_radians();
    let p2 = lat2.to_radians();
    let dphi = (lat2 - lat1).to_radians();
    // Normalise the longitude delta so the antimeridian is a short hop.
    let mut dlon = (lon2 - lon1) % 360.0;
    if dlon > 180.0 {
        dlon -= 360.0;
    } else if dlon < -180.0 {
        dlon += 360.0;
    }
    let dl = dlon.to_radians();
    let a = (dphi / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.clamp(0.0, 1.0).sqrt().asin()
}

fn dist(a: &Point, b: &Point) -> f64 {
    haversine_m(a.lat, a.lon, b.lat, b.lon)
}

#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub distance_m: f64,
    pub duration_s: Option<f64>,
    pub moving_duration_s: Option<f64>,
    pub pace_s_per_km: Option<f64>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
    pub elevation_min_m: Option<f64>,
    pub elevation_max_m: Option<f64>,
    pub elevation_coverage: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Cleaning {
    pub spikes_removed: usize,
    pub duplicates_removed: usize,
    pub time_anomalies: usize,
}

/// A point that survived privacy trimming and may be rendered.
/// `lon` is unwrapped (may exceed +/-180) so antimeridian tracks project
/// continuously.
#[derive(Debug, Clone, Copy)]
pub struct RenderPoint {
    pub lat: f64,
    pub lon: f64,
    pub ele: Option<f64>,
    pub time_ms: Option<i64>,
    pub segment: usize,
    /// Metres from the trimmed start, along the track.
    pub dist_m: f64,
}

#[derive(Debug, Clone)]
pub struct Pause {
    pub lat: f64,
    pub lon: f64, // unwrapped
    pub duration_s: f64,
}

#[derive(Debug, Clone)]
pub struct Sample {
    pub lat: f64,
    pub lon: f64, // unwrapped
    pub ele: Option<f64>,
    pub dist_m: f64,
    /// Fraction of the simplified path length at this sample, in [0, 1].
    pub path_fraction: f64,
}

#[derive(Debug)]
pub struct Processed {
    pub stats: Stats,
    pub cleaning: Cleaning,
    pub closed_loop: bool,
    pub trim_m: f64,
    pub trimmed_distance_m: f64,
    /// All trimmed points (for km markers / elevation profile).
    pub trimmed: Vec<RenderPoint>,
    /// Douglas-Peucker simplified trimmed points (for the route path).
    pub simplified: Vec<RenderPoint>,
    /// Equal-time (or equal-distance without time) animation samples.
    pub samples: Vec<Sample>,
    pub resampling: &'static str, // "equal_time" | "equal_distance"
    pub pauses: Vec<Pause>,
    pub pause_total_s: f64,
    pub warnings: Vec<String>,
}

fn clean(points: &[Point]) -> (Vec<Point>, Cleaning) {
    let mut cleaning = Cleaning::default();
    // 1) Consecutive duplicates (same segment, <0.5 m, <=1 s apart or
    //    untimed). A stationary point much later is kept: it marks a pause.
    let mut deduped: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        if let Some(prev) = deduped.last() {
            if prev.segment == p.segment && dist(prev, &p) < 0.5 {
                let dt_ok = match (prev.time_ms, p.time_ms) {
                    (Some(a), Some(b)) => (b - a).abs() <= 1000,
                    _ => true,
                };
                if dt_ok {
                    cleaning.duplicates_removed += 1;
                    continue;
                }
            }
        }
        deduped.push(p);
    }
    // 2) Single-point GPS spikes: a long excursion out and straight back.
    //    With timestamps both legs must also be implausibly fast, so a
    //    genuine out-and-back at running speed is kept.
    let n = deduped.len();
    let mut spike = vec![false; n];
    for i in 1..n.saturating_sub(1) {
        let (a, p, b) = (&deduped[i - 1], &deduped[i], &deduped[i + 1]);
        if a.segment != p.segment || p.segment != b.segment {
            continue;
        }
        let d1 = dist(a, p);
        let d2 = dist(p, b);
        let direct = dist(a, b);
        if d1 > 300.0 && d2 > 300.0 && direct < 0.2 * (d1 + d2) {
            let fast = match (a.time_ms, p.time_ms, b.time_ms) {
                (Some(t0), Some(t1), Some(t2)) if t1 > t0 && t2 > t1 => {
                    d1 / ((t1 - t0) as f64 / 1000.0) > 30.0
                        && d2 / ((t2 - t1) as f64 / 1000.0) > 30.0
                }
                _ => true,
            };
            if fast {
                spike[i] = true;
            }
        }
    }
    let mut cleaned = Vec::with_capacity(n);
    for (i, p) in deduped.into_iter().enumerate() {
        if spike[i] {
            cleaning.spikes_removed += 1;
        } else {
            cleaned.push(p);
        }
    }
    // 3) Non-monotonic timestamps within a segment.
    for w in cleaned.windows(2) {
        if w[0].segment == w[1].segment {
            if let (Some(a), Some(b)) = (w[0].time_ms, w[1].time_ms) {
                if b < a {
                    cleaning.time_anomalies += 1;
                }
            }
        }
    }
    (cleaned, cleaning)
}

fn median_filter(values: &[f64], half_window: usize) -> Vec<f64> {
    let n = values.len();
    let mut out = Vec::with_capacity(n);
    let mut buf: Vec<f64> = Vec::with_capacity(2 * half_window + 1);
    for i in 0..n {
        // Preserve endpoints so a steady climb keeps its full gain.
        if i == 0 || i + 1 == n {
            out.push(values[i]);
            continue;
        }
        buf.clear();
        let lo = i.saturating_sub(half_window);
        let hi = (i + half_window + 1).min(n);
        buf.extend_from_slice(&values[lo..hi]);
        buf.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        out.push(buf[(buf.len() - 1) / 2]);
    }
    out
}

/// Despike elevation: replace a point with its 5-point median only when
/// it deviates by more than 15 m (a single-point spike). Real summits
/// and steady climbs pass through untouched, unlike full smoothing.
fn despike_elevation(values: &[f64]) -> Vec<f64> {
    let median = median_filter(values, 2);
    values
        .iter()
        .zip(median.iter())
        .map(|(v, m)| if (v - m).abs() > 15.0 { *m } else { *v })
        .collect()
}

/// Elevation gain/loss with a 4 m hysteresis over despiked values,
/// so barometric/GPS noise on flat ground does not accumulate.
fn elevation_gain_loss(filtered: &[f64]) -> (f64, f64) {
    const HYSTERESIS_M: f64 = 4.0;
    let mut gain = 0.0;
    let mut loss = 0.0;
    if filtered.is_empty() {
        return (gain, loss);
    }
    let mut reference = filtered[0];
    for &e in &filtered[1..] {
        if e - reference >= HYSTERESIS_M {
            gain += e - reference;
            reference = e;
        } else if reference - e >= HYSTERESIS_M {
            loss += reference - e;
            reference = e;
        }
    }
    (gain, loss)
}

fn compute_stats(points: &[Point]) -> Stats {
    let mut stats = Stats::default();
    let mut distance = 0.0;
    let mut moving_s = 0.0;
    let mut any_interval_time = false;
    for w in points.windows(2) {
        if w[0].segment != w[1].segment {
            continue;
        }
        let d = dist(&w[0], &w[1]);
        distance += d;
        if let (Some(a), Some(b)) = (w[0].time_ms, w[1].time_ms) {
            let dt = (b - a) as f64 / 1000.0;
            if dt > 0.0 {
                any_interval_time = true;
                if d / dt >= 0.5 {
                    moving_s += dt;
                }
            }
        }
    }
    stats.distance_m = distance;
    let timed: Vec<i64> = points.iter().filter_map(|p| p.time_ms).collect();
    if timed.len() >= 2 {
        let span = (timed[timed.len() - 1] - timed[0]) as f64 / 1000.0;
        if span > 0.0 {
            stats.duration_s = Some(span);
        }
    }
    if any_interval_time {
        stats.moving_duration_s = Some(moving_s);
        if moving_s > 0.0 && distance > 0.0 {
            stats.pace_s_per_km = Some(moving_s / (distance / 1000.0));
        }
    }
    let elevation_count = points.iter().filter(|p| p.ele.is_some()).count();
    stats.elevation_coverage = if points.is_empty() {
        0.0
    } else {
        elevation_count as f64 / points.len() as f64
    };
    if elevation_count >= 2 {
        // Gain/loss accumulate per segment only: the elevation jump
        // across a segment gap (recording paused, moved, resumed
        // elsewhere) is not climbing the athlete did, so despiking
        // and hysteresis restart at every segment boundary. Min/max
        // still span the whole track.
        let mut gain = 0.0;
        let mut loss = 0.0;
        let mut min_e: Option<f64> = None;
        let mut max_e: Option<f64> = None;
        let mut start = 0;
        while start < points.len() {
            let mut end = start + 1;
            while end < points.len() && points[end].segment == points[start].segment {
                end += 1;
            }
            let segment_elevations: Vec<f64> =
                points[start..end].iter().filter_map(|p| p.ele).collect();
            if !segment_elevations.is_empty() {
                let filtered = despike_elevation(&segment_elevations);
                let (seg_gain, seg_loss) = elevation_gain_loss(&filtered);
                gain += seg_gain;
                loss += seg_loss;
                for e in filtered {
                    min_e = Some(min_e.map_or(e, |m: f64| m.min(e)));
                    max_e = Some(max_e.map_or(e, |m: f64| m.max(e)));
                }
            }
            start = end;
        }
        stats.elevation_gain_m = Some(gain);
        stats.elevation_loss_m = Some(loss);
        stats.elevation_min_m = min_e;
        stats.elevation_max_m = max_e;
    }
    stats
}

/// Cumulative along-track distance for every point (segment gaps add 0).
fn cumulative(points: &[Point]) -> Vec<f64> {
    let mut cum = Vec::with_capacity(points.len());
    let mut acc = 0.0;
    for (i, p) in points.iter().enumerate() {
        if i > 0 && points[i - 1].segment == p.segment {
            acc += dist(&points[i - 1], p);
        }
        cum.push(acc);
    }
    cum
}

fn unwrap_lon(prev_unwrapped: f64, lon: f64) -> f64 {
    let mut out = lon;
    while out - prev_unwrapped > 180.0 {
        out -= 360.0;
    }
    while out - prev_unwrapped < -180.0 {
        out += 360.0;
    }
    out
}

fn interpolate(a: &Point, b: &Point, frac: f64, a_lon_unwrapped: f64) -> RenderPoint {
    let b_lon = unwrap_lon(a_lon_unwrapped, b.lon);
    let ele = match (a.ele, b.ele) {
        (Some(x), Some(y)) => Some(x + (y - x) * frac),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    };
    let time_ms = match (a.time_ms, b.time_ms) {
        (Some(x), Some(y)) => Some(x + ((y - x) as f64 * frac).round() as i64),
        _ => None,
    };
    RenderPoint {
        lat: a.lat + (b.lat - a.lat) * frac,
        lon: a_lon_unwrapped + (b_lon - a_lon_unwrapped) * frac,
        ele,
        time_ms,
        segment: a.segment,
        dist_m: 0.0,
    }
}

/// Cut `trim_m` from both ends (interpolating the cut points) and return
/// the renderable remainder with unwrapped longitudes.
fn privacy_trim(points: &[Point], cum: &[f64], trim_m: f64) -> Result<Vec<RenderPoint>> {
    let total = *cum.last().unwrap_or(&0.0);
    if total <= 0.0 {
        return Err(Error::new("track has zero distance; nothing to render"));
    }
    if 2.0 * trim_m >= total {
        return Err(Error::new(format!(
            "track is {total:.0} m long, too short to privacy-trim {trim_m:.0} m from each end (lower --trim-m)"
        )));
    }
    let start_at = trim_m;
    let end_at = total - trim_m;
    // Unwrapped longitudes for the whole track first.
    let mut unwrapped = Vec::with_capacity(points.len());
    for (i, p) in points.iter().enumerate() {
        if i == 0 {
            unwrapped.push(p.lon);
        } else {
            unwrapped.push(unwrap_lon(unwrapped[i - 1], p.lon));
        }
    }
    let mut out: Vec<RenderPoint> = Vec::new();
    // Interpolated start cut.
    let mut i = 0;
    while i + 1 < points.len() && cum[i + 1] < start_at {
        i += 1;
    }
    if trim_m == 0.0 {
        out.push(RenderPoint {
            lat: points[0].lat,
            lon: unwrapped[0],
            ele: points[0].ele,
            time_ms: points[0].time_ms,
            segment: points[0].segment,
            dist_m: 0.0,
        });
    } else if i + 1 < points.len()
        && points[i].segment == points[i + 1].segment
        && cum[i + 1] > cum[i]
    {
        let frac = (start_at - cum[i]) / (cum[i + 1] - cum[i]);
        out.push(interpolate(&points[i], &points[i + 1], frac, unwrapped[i]));
    } else {
        // Cut lands exactly on a point or in a segment gap: take the next point.
        let j = (i + 1).min(points.len() - 1);
        out.push(RenderPoint {
            lat: points[j].lat,
            lon: unwrapped[j],
            ele: points[j].ele,
            time_ms: points[j].time_ms,
            segment: points[j].segment,
            dist_m: 0.0,
        });
    }
    // Interior points.
    for (idx, p) in points.iter().enumerate() {
        if cum[idx] > start_at && cum[idx] < end_at {
            // Avoid duplicating the interpolated start cut when it
            // coincides with this point. (Stationary points later in
            // the track must be kept: they mark pauses.)
            if out.len() == 1 {
                if let Some(last) = out.last() {
                    if (last.lat - p.lat).abs() < 1e-12
                        && (last.lon - unwrapped[idx]).abs() < 1e-12
                        && last.segment == p.segment
                    {
                        continue;
                    }
                }
            }
            out.push(RenderPoint {
                lat: p.lat,
                lon: unwrapped[idx],
                ele: p.ele,
                time_ms: p.time_ms,
                segment: p.segment,
                dist_m: 0.0,
            });
        }
    }
    // Interpolated end cut.
    if trim_m == 0.0 {
        let last = points[points.len() - 1];
        out.push(RenderPoint {
            lat: last.lat,
            lon: unwrapped[unwrapped.len() - 1],
            ele: last.ele,
            time_ms: last.time_ms,
            segment: last.segment,
            dist_m: 0.0,
        });
    } else {
        let mut k = points.len() - 1;
        while k > 0 && cum[k - 1] > end_at {
            k -= 1;
        }
        if k > 0 && points[k - 1].segment == points[k].segment && cum[k] > cum[k - 1] {
            let frac = (end_at - cum[k - 1]) / (cum[k] - cum[k - 1]);
            out.push(interpolate(
                &points[k - 1],
                &points[k],
                frac,
                unwrapped[k - 1],
            ));
        } else {
            let j = k.saturating_sub(1);
            out.push(RenderPoint {
                lat: points[j].lat,
                lon: unwrapped[j],
                ele: points[j].ele,
                time_ms: points[j].time_ms,
                segment: points[j].segment,
                dist_m: 0.0,
            });
        }
    }
    if out.len() < 2 {
        return Err(Error::new(
            "privacy trimming left fewer than two points to render",
        ));
    }
    // Along-track distance from the trimmed start.
    let mut acc = 0.0;
    for idx in 0..out.len() {
        if idx > 0 && out[idx - 1].segment == out[idx].segment {
            acc += haversine_m(
                out[idx - 1].lat,
                out[idx - 1].lon,
                out[idx].lat,
                out[idx].lon,
            );
        }
        out[idx].dist_m = acc;
    }
    Ok(out)
}

/// Local equirectangular projection to metres around the mean latitude.
pub fn project(points: &[RenderPoint]) -> Vec<(f64, f64)> {
    if points.is_empty() {
        return Vec::new();
    }
    let lat0 = points.iter().map(|p| p.lat).sum::<f64>() / points.len() as f64;
    let lon0 = points[0].lon;
    let kx = EARTH_RADIUS_M * lat0.to_radians().cos();
    points
        .iter()
        .map(|p| {
            (
                (p.lon - lon0).to_radians() * kx,
                (p.lat - lat0).to_radians() * EARTH_RADIUS_M,
            )
        })
        .collect()
}

fn simplify(points: &[RenderPoint]) -> Vec<RenderPoint> {
    const MAX_RENDER_POINTS: usize = 2000;
    let mut epsilon = 4.0_f64;
    loop {
        let kept = douglas_peucker(points, epsilon);
        if kept.len() <= MAX_RENDER_POINTS || epsilon > 100_000.0 {
            return kept;
        }
        epsilon *= 2.0;
    }
}

/// Iterative Douglas-Peucker, applied per segment.
fn douglas_peucker(points: &[RenderPoint], epsilon_m: f64) -> Vec<RenderPoint> {
    let proj = project(points);
    let n = points.len();
    let mut keep = vec![false; n];
    // Segment ranges.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    for i in 1..=n {
        if i == n || points[i].segment != points[start].segment {
            ranges.push((start, i - 1));
            start = i;
        }
    }
    for (lo, hi) in ranges {
        keep[lo] = true;
        keep[hi] = true;
        if hi <= lo + 1 {
            continue;
        }
        let mut stack = vec![(lo, hi)];
        while let Some((a, b)) = stack.pop() {
            let (ax, ay) = proj[a];
            let (bx, by) = proj[b];
            let dx = bx - ax;
            let dy = by - ay;
            let len2 = dx * dx + dy * dy;
            let mut worst = 0.0_f64;
            let mut worst_i = None;
            for (i, &(px, py)) in proj.iter().enumerate().take(b).skip(a + 1) {
                let d = if len2 == 0.0 {
                    ((px - ax).powi(2) + (py - ay).powi(2)).sqrt()
                } else {
                    ((px - ax) * dy - (py - ay) * dx).abs() / len2.sqrt()
                };
                if d > worst {
                    worst = d;
                    worst_i = Some(i);
                }
            }
            if worst > epsilon_m {
                if let Some(i) = worst_i {
                    keep[i] = true;
                    stack.push((a, i));
                    stack.push((i, b));
                }
            }
        }
    }
    points
        .iter()
        .zip(keep.iter())
        .filter(|(_, k)| **k)
        .map(|(p, _)| *p)
        .collect()
}

fn detect_pauses(trimmed: &[RenderPoint]) -> (Vec<Pause>, f64) {
    let mut pauses = Vec::new();
    let mut total = 0.0;
    let mut i = 0;
    while i + 1 < trimmed.len() {
        // Grow a run of slow intervals within one segment.
        let mut j = i;
        let mut duration = 0.0;
        let mut distance = 0.0;
        while j + 1 < trimmed.len() && trimmed[j].segment == trimmed[j + 1].segment {
            let (a, b) = (&trimmed[j], &trimmed[j + 1]);
            let dt = match (a.time_ms, b.time_ms) {
                (Some(x), Some(y)) if y > x => (y - x) as f64 / 1000.0,
                _ => break,
            };
            let d = haversine_m(a.lat, a.lon, b.lat, b.lon);
            if d / dt >= 0.5 {
                break;
            }
            duration += dt;
            distance += d;
            j += 1;
        }
        if j > i && duration >= 20.0 && distance <= (duration * 0.5).max(50.0) {
            let mid = &trimmed[(i + j) / 2];
            pauses.push(Pause {
                lat: mid.lat,
                lon: mid.lon,
                duration_s: duration,
            });
            total += duration;
            i = j;
        } else {
            i += 1;
        }
    }
    (pauses, total)
}

/// Resample the simplified route for the animation dot. With usable
/// timestamps the samples are equal-time, with slow/pause intervals
/// compressed to 5% of their real duration on the animation timeline;
/// without timestamps they are equal-distance.
fn resample(simplified: &[RenderPoint], trimmed_distance: f64) -> (Vec<Sample>, &'static str) {
    const SAMPLES: usize = 181;
    let timed = simplified.iter().filter(|p| p.time_ms.is_some()).count();
    let use_time = timed * 2 >= simplified.len()
        && simplified.first().and_then(|p| p.time_ms).is_some()
        && simplified.last().and_then(|p| p.time_ms).is_some();
    // Interval weights on the animation timeline.
    let mut weights: Vec<f64> = Vec::with_capacity(simplified.len().saturating_sub(1));
    for w in simplified.windows(2) {
        let d = if w[0].segment == w[1].segment {
            haversine_m(w[0].lat, w[0].lon, w[1].lat, w[1].lon)
        } else {
            0.0
        };
        let weight = if use_time {
            match (w[0].time_ms, w[1].time_ms) {
                (Some(a), Some(b)) if b > a => {
                    let dt = (b - a) as f64 / 1000.0;
                    if d / dt < 0.5 {
                        (dt * 0.05).max(0.01) // pause compression
                    } else {
                        dt
                    }
                }
                _ => (d / 3.0).max(0.01),
            }
        } else {
            d.max(0.01)
        };
        weights.push(weight);
    }
    let total_weight: f64 = weights.iter().sum();
    // Projected path length per interval (moveto gaps excluded).
    let proj = project(simplified);
    let mut path_lens: Vec<f64> = Vec::with_capacity(weights.len());
    for (i, w) in simplified.windows(2).enumerate() {
        if w[0].segment == w[1].segment {
            let dx = proj[i + 1].0 - proj[i].0;
            let dy = proj[i + 1].1 - proj[i].1;
            path_lens.push((dx * dx + dy * dy).sqrt());
        } else {
            path_lens.push(0.0);
        }
    }
    let total_path: f64 = path_lens.iter().sum();
    let mut samples = Vec::with_capacity(SAMPLES);
    let mut interval = 0usize;
    let mut weight_before = 0.0;
    let mut path_before = 0.0;
    for s in 0..SAMPLES {
        let target = total_weight * s as f64 / (SAMPLES - 1) as f64;
        while interval + 1 < weights.len() && weight_before + weights[interval] < target {
            weight_before += weights[interval];
            path_before += path_lens[interval];
            interval += 1;
        }
        let (a, b) = (&simplified[interval], &simplified[interval + 1]);
        let frac = if weights[interval] > 0.0 {
            ((target - weight_before) / weights[interval]).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let ele = match (a.ele, b.ele) {
            (Some(x), Some(y)) => Some(x + (y - x) * frac),
            (Some(x), None) => Some(x),
            (None, Some(y)) => Some(y),
            (None, None) => None,
        };
        let path_at = path_before + path_lens[interval] * frac;
        samples.push(Sample {
            lat: a.lat + (b.lat - a.lat) * frac,
            lon: a.lon + (b.lon - a.lon) * frac,
            ele,
            dist_m: a.dist_m + (b.dist_m - a.dist_m) * frac,
            path_fraction: if total_path > 0.0 {
                (path_at / total_path).clamp(0.0, 1.0)
            } else {
                s as f64 / (SAMPLES - 1) as f64
            },
        });
    }
    // Pin the ends exactly.
    if let (Some(first), Some(src)) = (samples.first_mut(), simplified.first()) {
        first.lat = src.lat;
        first.lon = src.lon;
        first.dist_m = src.dist_m;
        first.path_fraction = 0.0;
    }
    if let (Some(last), Some(src)) = (samples.last_mut(), simplified.last()) {
        last.lat = src.lat;
        last.lon = src.lon;
        last.dist_m = trimmed_distance;
        last.path_fraction = 1.0;
    }
    // Enforce monotonic path fractions for SMIL keyPoints.
    let mut prev = 0.0;
    for s in samples.iter_mut() {
        if s.path_fraction < prev {
            s.path_fraction = prev;
        }
        prev = s.path_fraction;
    }
    (
        samples,
        if use_time {
            "equal_time"
        } else {
            "equal_distance"
        },
    )
}

pub fn process(parsed: &Parsed, trim_m: f64) -> Result<Processed> {
    if parsed.points.len() < 2 {
        return Err(Error::new(
            "GPX contains fewer than two points; nothing to render",
        ));
    }
    let (cleaned, cleaning) = clean(&parsed.points);
    if cleaned.len() < 2 {
        return Err(Error::new("fewer than two points remain after cleaning"));
    }
    let stats = compute_stats(&cleaned);
    let cum = cumulative(&cleaned);
    let trimmed = privacy_trim(&cleaned, &cum, trim_m)?;
    let trimmed_distance_m = trimmed.last().map_or(0.0, |p| p.dist_m);
    let simplified = simplify(&trimmed);
    let (samples, resampling) = resample(&simplified, trimmed_distance_m);
    let (pauses, pause_total_s) = detect_pauses(&trimmed);
    let closed_loop =
        stats.distance_m >= 500.0 && dist(&cleaned[0], &cleaned[cleaned.len() - 1]) <= 50.0;

    let mut warnings: Vec<String> = Vec::new();
    if parsed.used_route_points {
        warnings.push("route_points_used".to_string());
    }
    if cleaning.spikes_removed > 0 {
        warnings.push("gps_spikes_removed".to_string());
    }
    if cleaning.duplicates_removed > 0 {
        warnings.push("duplicate_points_removed".to_string());
    }
    if cleaning.time_anomalies > 0 {
        warnings.push("time_anomalies".to_string());
    }
    if stats.duration_s.is_none() {
        warnings.push("time_missing".to_string());
    }
    if stats.elevation_gain_m.is_none() {
        warnings.push("elevation_missing".to_string());
    } else if stats.elevation_coverage < 0.9 {
        warnings.push("elevation_coverage_low".to_string());
    }
    if !pauses.is_empty() {
        warnings.push("pauses_compressed".to_string());
    }

    Ok(Processed {
        stats,
        cleaning,
        closed_loop,
        trim_m,
        trimmed_distance_m,
        trimmed,
        simplified,
        samples,
        resampling,
        pauses,
        pause_total_s,
        warnings,
    })
}
