use routeposter::gpx::parse_gpx;
use routeposter::json::{self, Value};
use routeposter::process::{haversine_m, process};
use routeposter::{generate, Options};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("routeposter-test-{}-{tag}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_routeposter")
}

/// Build a one-segment GPX from (lat, lon, ele, time) tuples.
fn gpx(points: &[(f64, f64, Option<f64>, Option<&str>)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" xmlns=\"http://www.topografix.com/GPX/1/1\"><trk><name>Test Route</name><trkseg>",
    );
    for (lat, lon, ele, time) in points {
        s.push_str(&format!("<trkpt lat=\"{lat}\" lon=\"{lon}\">"));
        if let Some(e) = ele {
            s.push_str(&format!("<ele>{e}</ele>"));
        }
        if let Some(t) = time {
            s.push_str(&format!("<time>{t}</time>"));
        }
        s.push_str("</trkpt>");
    }
    s.push_str("</trkseg></trk></gpx>");
    s
}

/// Straight eastward equator track: `n` points, 0.01 degrees apart
/// (~1111.95 m each), optionally with elevation/time.
fn equator(n: usize, ele: bool, time: bool) -> String {
    let pts: Vec<(f64, f64, Option<f64>, Option<&str>)> = (0..n)
        .map(|i| {
            (
                0.0,
                i as f64 * 0.01,
                if ele { Some(100.0) } else { None },
                if time {
                    Some(match i {
                        0 => "2026-01-01T06:00:00Z",
                        _ => "2026-01-01T06:00:00Z",
                    })
                } else {
                    None
                },
            )
        })
        .collect();
    // Rebuild with real increasing times when requested.
    if time {
        let mut s = String::from("<gpx version=\"1.1\"><trk><name>Eq</name><trkseg>");
        for i in 0..n {
            let secs = i * 300;
            s.push_str(&format!(
                "<trkpt lat=\"0\" lon=\"{}\"><ele>100</ele><time>2026-01-01T{:02}:{:02}:{:02}Z</time></trkpt>",
                i as f64 * 0.01,
                6 + secs / 3600,
                (secs % 3600) / 60,
                secs % 60
            ));
        }
        s.push_str("</trkseg></trk></gpx>");
        return s;
    }
    gpx(&pts)
}

fn gen(gpx_text: &str) -> routeposter::Generated {
    generate(
        "test.gpx",
        gpx_text.as_bytes(),
        &Options::default(),
        "out.poster.svg",
        "out.poster-static.svg",
    )
    .unwrap()
}

fn manifest_num(g: &routeposter::Generated, section: &str, key: &str) -> Option<f64> {
    g.manifest.get(section)?.get(key)?.as_f64()
}

#[test]
fn equator_distance_truth() {
    // 0.01 degree of longitude on the equator with R = 6371008.8 m.
    let one = haversine_m(0.0, 0.0, 0.0, 0.01);
    assert!((one - 1111.95).abs() < 0.5, "one step = {one}");
    let g = gen(&equator(11, true, true));
    let distance = manifest_num(&g, "stats", "distance_m").unwrap();
    assert!(
        (distance - 10.0 * 1111.95).abs() < 5.0,
        "distance = {distance}"
    );
    // 300 s per 1111.95 m -> pace ~269.8 s/km.
    let pace = manifest_num(&g, "stats", "pace_s_per_km").unwrap();
    assert!((pace - 269.8).abs() < 2.0, "pace = {pace}");
    assert_eq!(manifest_num(&g, "stats", "duration_s"), Some(3000.0));
}

#[test]
fn closed_loop_detected() {
    // Square loop returning to the start (~1.1 km sides).
    let pts = vec![
        (0.0, 0.0, Some(10.0), None),
        (0.0, 0.01, Some(10.0), None),
        (0.01, 0.01, Some(10.0), None),
        (0.01, 0.0, Some(10.0), None),
        (0.0, 0.0, Some(10.0), None),
    ];
    let parsed = parse_gpx(gpx(&pts).as_bytes()).unwrap();
    let processed = process(&parsed, 100.0).unwrap();
    assert!(processed.closed_loop);
    // Open equator track is not a loop.
    let parsed = parse_gpx(equator(11, true, false).as_bytes()).unwrap();
    assert!(!process(&parsed, 500.0).unwrap().closed_loop);
}

#[test]
fn elevation_gain_truth() {
    // Steady climb 0 -> 100 m in 10 m steps, then steady descent.
    let mut pts = Vec::new();
    for i in 0..=20 {
        let ele = if i <= 10 {
            i as f64 * 10.0
        } else {
            200.0 - i as f64 * 10.0
        };
        pts.push((0.0, i as f64 * 0.002, Some(ele), None));
    }
    let g = gen(&gpx(&pts));
    let gain = manifest_num(&g, "stats", "elevation_gain_m").unwrap();
    let loss = manifest_num(&g, "stats", "elevation_loss_m").unwrap();
    assert!((gain - 100.0).abs() < 3.0, "gain = {gain}");
    assert!((loss - 100.0).abs() < 3.0, "loss = {loss}");
    assert_eq!(manifest_num(&g, "stats", "elevation_coverage"), Some(1.0));
}

#[test]
fn noisy_elevation_does_not_accumulate() {
    // Flat track, elevation alternating +/-1.5 m: median filter +
    // 4 m hysteresis must keep gain near zero.
    let pts: Vec<_> = (0..101)
        .map(|i| {
            (
                0.0,
                i as f64 * 0.001,
                Some(if i % 2 == 0 { 98.5 } else { 101.5 }),
                None,
            )
        })
        .collect();
    let g = gen(&gpx(&pts));
    let gain = manifest_num(&g, "stats", "elevation_gain_m").unwrap();
    assert!(gain < 3.0, "noisy gain = {gain}");
}

#[test]
fn antimeridian_crossing() {
    // East across 180/-180: total ~4 * 0.01 degrees, not ~360 degrees.
    let pts: Vec<_> = [179.98, 179.99, -180.0, -179.99, -179.98]
        .iter()
        .map(|lon| (0.0, *lon, Some(5.0), None))
        .collect();
    let parsed = parse_gpx(gpx(&pts).as_bytes()).unwrap();
    let processed = process(&parsed, 100.0).unwrap();
    assert!(
        (processed.stats.distance_m - 4.0 * 1111.95).abs() < 10.0,
        "distance = {}",
        processed.stats.distance_m
    );
    // Rendered longitudes are unwrapped past +180, so projection is sane.
    assert!(processed.trimmed.last().unwrap().lon > 180.0);
}

#[test]
fn no_elevation() {
    let g = gen(&equator(11, false, false));
    assert!(g
        .manifest
        .get("stats")
        .unwrap()
        .get("elevation_gain_m")
        .unwrap()
        .is_null());
    assert!(g.manifest_json.contains("elevation_missing"));
    assert!(g.animated_svg.contains("Elevation unavailable"));
    assert!(g.animated_svg.contains("—"));
}

#[test]
fn no_time() {
    let g = gen(&equator(11, true, false));
    assert!(g
        .manifest
        .get("stats")
        .unwrap()
        .get("duration_s")
        .unwrap()
        .is_null());
    assert!(g
        .manifest
        .get("stats")
        .unwrap()
        .get("pace_s_per_km")
        .unwrap()
        .is_null());
    assert!(g.manifest_json.contains("time_missing"));
    assert!(g
        .manifest_json
        .contains("\"resampling\": \"equal_distance\""));
}

#[test]
fn gps_spike_removed() {
    // Straight equator run with one point teleported 0.09 deg north and
    // straight back (both legs far faster than any human-powered speed).
    let mut s = String::from("<gpx><trk><trkseg>");
    for i in 0..11 {
        let (lat, lon) = if i == 5 {
            (0.09, 0.05)
        } else {
            (0.0, i as f64 * 0.01)
        };
        let secs = i * 300;
        s.push_str(&format!(
            "<trkpt lat=\"{lat}\" lon=\"{lon}\"><ele>100</ele><time>2026-01-01T{:02}:{:02}:{:02}Z</time></trkpt>",
            6 + secs / 3600,
            (secs % 3600) / 60,
            secs % 60
        ));
    }
    s.push_str("</trkseg></trk></gpx>");
    let g = gen(&s);
    assert_eq!(manifest_num(&g, "cleaning", "spikes_removed"), Some(1.0));
    let distance = manifest_num(&g, "stats", "distance_m").unwrap();
    assert!(
        (distance - 10.0 * 1111.95).abs() < 30.0,
        "distance = {distance}"
    );
    assert!(g.manifest_json.contains("gps_spikes_removed"));
}

#[test]
fn privacy_trim_interpolates_and_hides_coordinates() {
    let parsed = parse_gpx(equator(11, true, true).as_bytes()).unwrap();
    let processed = process(&parsed, 500.0).unwrap();
    // Trimmed length is the full length minus 1000 m.
    let expected = processed.stats.distance_m - 1000.0;
    assert!(
        (processed.trimmed_distance_m - expected).abs() < 2.0,
        "trimmed {} vs {expected}",
        processed.trimmed_distance_m
    );
    // First rendered point sits ~500 m east of the true start (lon 0).
    let first = processed.trimmed.first().unwrap();
    let offset = haversine_m(0.0, 0.0, first.lat, first.lon);
    assert!((offset - 500.0).abs() < 2.0, "start offset = {offset}");
    let last = processed.trimmed.last().unwrap();
    let offset_end = haversine_m(0.0, 0.10, last.lat, last.lon);
    assert!(
        (offset_end - 500.0).abs() < 2.0,
        "end offset = {offset_end}"
    );
    // Manifest carries no coordinate keys at all.
    let g = gen(&equator(11, true, true));
    assert!(!g.manifest_json.contains("\"lat\""));
    assert!(!g.manifest_json.contains("\"lon\""));
    assert_eq!(manifest_num(&g, "privacy", "trim_m_each_end"), Some(500.0));
    // Trimming more than the track allows is an error, not a poster.
    assert!(process(&parsed, 6000.0).is_err());
}

#[test]
fn entity_injection_is_escaped() {
    let text =
        "<gpx><metadata><name>&lt;script&gt;alert(1)&lt;/script&gt; &amp; co</name></metadata>\
        <trk><trkseg>\
        <trkpt lat=\"0\" lon=\"0\"><ele>1</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.02\"><ele>2</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.04\"><ele>3</ele></trkpt>\
        </trkseg></trk></gpx>";
    let g = gen(text);
    assert!(
        !g.animated_svg.contains("<script"),
        "svg must not contain a script tag"
    );
    assert!(g.animated_svg.contains("&lt;script&gt;"));
    assert!(g.animated_svg.contains("&amp; co"));
    // Same for a CLI-supplied title.
    let opts = Options {
        title: Some("\"><img src=x onerror=alert(1)>".to_string()),
        ..Options::default()
    };
    let g2 = generate(
        "t.gpx",
        equator(11, true, false).as_bytes(),
        &opts,
        "a.svg",
        "b.svg",
    )
    .unwrap();
    assert!(!g2.animated_svg.contains("<img"));
    assert!(g2.animated_svg.contains("&lt;img"));
}

#[test]
fn malformed_inputs_error_without_panic() {
    let cases: Vec<&[u8]> = vec![
        b"",
        b"not xml at all",
        b"<gpx><trk>",
        b"<gpx><trk></trkseg></gpx>",
        b"<!DOCTYPE gpx [<!ENTITY x \"y\">]><gpx></gpx>",
        b"<gpx><trk><trkseg><trkpt lat=\"0\" lon=\"0\"><ele>&xxe;</ele></trkpt></trkseg></trk></gpx>",
        b"<gpx><trk><trkseg><trkpt lat=\"91\" lon=\"0\"/></trkseg></trk></gpx>",
        b"<gpx><trk><trkseg><trkpt lat=\"NaN\" lon=\"0\"/></trkseg></trk></gpx>",
        b"<gpx><trk><trkseg><trkpt lon=\"0\"/></trkseg></trk></gpx>",
        b"<notgpx></notgpx>",
        b"<gpx></gpx>trailing",
        b"<gpx><trk><trkseg><trkpt lat=\"0\" lon=\"0\"><time>yesterday</time></trkpt></trkseg></trk></gpx>",
        b"\xff\xfe<gpx></gpx>",
    ];
    for case in cases {
        assert!(
            parse_gpx(case).is_err(),
            "should reject: {:?}",
            String::from_utf8_lossy(case)
        );
    }
    // Deep nesting beyond 64 is rejected, not a stack overflow.
    let deep = format!("<gpx>{}</gpx>", "<a>".repeat(200));
    assert!(parse_gpx(deep.as_bytes()).is_err());
    // Errors carry line/column.
    let err = parse_gpx(b"<gpx>\n<trk>\n</wrong>\n</gpx>").unwrap_err();
    assert!(err.to_string().contains("line 3"), "error: {err}");
}

#[test]
fn deterministic_bytes() {
    let text = equator(21, true, true);
    let a = gen(&text);
    let b = gen(&text);
    assert_eq!(a.animated_svg, b.animated_svg);
    assert_eq!(a.static_svg, b.static_svg);
    assert_eq!(a.manifest_json, b.manifest_json);
}

#[test]
fn animated_vs_static_and_no_external_refs() {
    let g = gen(&equator(11, true, true));
    assert!(g.animated_svg.contains("animateMotion"));
    assert!(g.animated_svg.contains("route-draw"));
    assert!(g.animated_svg.contains("keyPoints="));
    assert!(!g.static_svg.contains("animateMotion"));
    assert!(!g.static_svg.contains("<style>"));
    for svg in [&g.animated_svg, &g.static_svg] {
        assert!(svg.contains("width=\"1080\" height=\"1920\""));
        assert!(!svg.contains("<script"));
        assert!(!svg.contains("href"));
        // The only URL allowed is the SVG namespace identifier.
        assert_eq!(svg.matches("http").count(), 1);
        assert!(svg.contains("data-decorative-contours=\"true\""));
        assert!(svg.contains("decorative, not terrain"));
    }
    assert!(g.manifest_json.contains("\"decorative_contours\": true"));
    assert!(g.manifest_json.contains("\"schema_version\": 1"));
}

#[test]
fn route_points_fallback_and_namespace_cdata_bom() {
    let mut text = Vec::new();
    text.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    text.extend_from_slice(
        b"<?xml version=\"1.0\"?><!-- comment --><x:gpx xmlns:x=\"urn:example\">\
          <x:metadata><x:name><![CDATA[CDATA Title]]></x:name></x:metadata>\
          <x:rte><x:rtept lat=\"0\" lon=\"0\"><x:ele>10</x:ele></x:rtept>\
          <x:rtept lat=\"0\" lon=\"0.02\"><x:ele>20</x:ele></x:rtept>\
          <x:rtept lat=\"0\" lon=\"0.04\"><x:ele>15</x:ele></x:rtept></x:rte></x:gpx>",
    );
    let g = generate("rte.gpx", &text, &Options::default(), "a.svg", "b.svg").unwrap();
    assert_eq!(g.title, "CDATA Title");
    assert!(g.manifest_json.contains("\"used_route_points\": true"));
    assert!(g.manifest_json.contains("route_points_used"));
}

#[test]
fn segment_gap_not_counted() {
    // Two 0.02-degree segments separated by a 1-degree gap.
    let text = "<gpx><trk>\
        <trkseg><trkpt lat=\"0\" lon=\"0\"/><trkpt lat=\"0\" lon=\"0.02\"/></trkseg>\
        <trkseg><trkpt lat=\"0\" lon=\"1.02\"/><trkpt lat=\"0\" lon=\"1.04\"/></trkseg>\
        </trk></gpx>";
    let parsed = parse_gpx(text.as_bytes()).unwrap();
    assert_eq!(parsed.segment_count, 2);
    let processed = process(&parsed, 100.0).unwrap();
    assert!(
        (processed.stats.distance_m - 2.0 * 2.0 * 1111.95).abs() < 10.0,
        "distance = {}",
        processed.stats.distance_m
    );
}

#[test]
fn pause_detected_and_compressed() {
    // Run, stand still for 3 minutes, run again.
    let mut s = String::from("<gpx><trk><trkseg>");
    let mut secs = 0;
    let push = |s: &mut String, lon: f64, secs: i64| {
        s.push_str(&format!(
            "<trkpt lat=\"0\" lon=\"{lon}\"><ele>50</ele><time>2026-01-01T{:02}:{:02}:{:02}Z</time></trkpt>",
            6 + secs / 3600,
            (secs % 3600) / 60,
            secs % 60
        ));
    };
    for i in 0..6 {
        push(&mut s, i as f64 * 0.005, secs);
        secs += 180;
    }
    // Stationary points every 30 s for 180 s.
    for _ in 0..6 {
        push(&mut s, 0.025, secs);
        secs += 30;
    }
    for i in 6..12 {
        push(&mut s, i as f64 * 0.005, secs);
        secs += 180;
    }
    s.push_str("</trkseg></trk></gpx>");
    let g = gen(&s);
    assert_eq!(manifest_num(&g, "render", "pause_count"), Some(1.0));
    assert!(g.manifest_json.contains("\"pause_compressed\": true"));
    assert!(g.manifest_json.contains("pauses_compressed"));
    let moving = manifest_num(&g, "stats", "moving_duration_s").unwrap();
    let duration = manifest_num(&g, "stats", "duration_s").unwrap();
    assert!(moving < duration, "moving {moving} < duration {duration}");
}

fn run_cli(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(bin())
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn dir_listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn cli_default_outputs_and_json_stdout() {
    let dir = temp_dir("defaults");
    fs::write(dir.join("run.gpx"), equator(11, true, true)).unwrap();
    let (code, stdout, _) = run_cli(&dir, &["run.gpx", "--json"]);
    assert_eq!(code, 0);
    assert!(dir.join("run.poster.svg").exists());
    assert!(dir.join("run.poster-static.svg").exists());
    // --json stdout is exactly the manifest.
    let value = json::parse(stdout.trim()).unwrap();
    assert_eq!(value.get("schema_version").unwrap().as_f64(), Some(1.0));
    assert_eq!(
        value
            .get("render")
            .unwrap()
            .get("animated_path")
            .unwrap()
            .as_str(),
        Some("run.poster.svg")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_help_version_themes() {
    let dir = temp_dir("meta");
    let (code, stdout, _) = run_cli(&dir, &["--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains(".poster.svg"));
    assert!(stdout.contains(".poster-static.svg"));
    let (code, stdout, _) = run_cli(&dir, &["--version"]);
    assert_eq!(code, 0);
    assert!(stdout.contains(env!("CARGO_PKG_VERSION")));
    let (code, stdout, _) = run_cli(&dir, &["themes"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("night"));
    assert!(stdout.contains("paper"));
    assert!(stdout.contains("dawn"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn invalid_args_leave_zero_residue() {
    let dir = temp_dir("invalid");
    fs::write(dir.join("run.gpx"), equator(11, true, true)).unwrap();
    // A pre-existing poster must survive failed runs untouched.
    fs::write(dir.join("keep.svg"), "ORIGINAL").unwrap();
    let before = dir_listing(&dir);
    let bad_runs: Vec<Vec<&str>> = vec![
        vec!["run.gpx", "--bogus"],
        vec!["run.gpx", "--theme", "neon"],
        vec!["run.gpx", "--units", "yards"],
        vec!["run.gpx", "--trim-m", "-5"],
        vec!["run.gpx", "--trim-m", "abc"],
        vec!["run.gpx", "--duration", "0"],
        vec!["run.gpx", "--duration", "9999"],
        vec!["run.gpx", "--title"],
        vec!["run.gpx", "extra.gpx"],
        vec!["missing.gpx"],
        vec!["run.gpx", "-o", "same.svg", "--static", "same.svg"],
        vec!["run.gpx", "-o", "run.gpx"],
        vec!["run.gpx", "-o", "poster.txt"],
        vec!["run.gpx", "-o", "no/such/dir/poster.svg"],
        vec!["run.gpx", "--trim-m", "99999"],
        vec!["themes", "extra"],
        vec![],
    ];
    for args in bad_runs {
        let (code, _, stderr) = run_cli(&dir, &args);
        assert_eq!(code, 2, "args {args:?} should exit 2, stderr: {stderr}");
        assert_eq!(dir_listing(&dir), before, "args {args:?} left residue");
        assert_eq!(
            fs::read_to_string(dir.join("keep.svg")).unwrap(),
            "ORIGINAL"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

/// Escape a string for embedding inside a JSON string literal.
/// Windows paths contain backslashes (`C:\Users\...`), which are
/// invalid JSON escapes (`\U`) when interpolated raw.
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[test]
fn mcp_smoke() {
    let dir = temp_dir("mcp");
    fs::write(dir.join("run.gpx"), equator(11, true, true)).unwrap();
    let input_path = dir.join("run.gpx").to_string_lossy().into_owned();
    let output_path = dir.join("mcp.poster.svg").to_string_lossy().into_owned();
    let static_path = dir
        .join("mcp.poster-static.svg")
        .to_string_lossy()
        .into_owned();
    let notify_output = dir.join("notify.poster.svg").to_string_lossy().into_owned();
    // JSON-escaped copies for interpolation into request lines; the
    // raw paths above stay in use for filesystem assertions.
    let input_path_json = json_escape(&input_path);
    let output_path_json = json_escape(&output_path);
    let static_path_json = json_escape(&static_path);
    let notify_output_json = json_escape(&notify_output);

    let mut child = Command::new(bin())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        let lines = [
            // Older supported protocol version is echoed back.
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#.to_string(),
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#.to_string(),
            format!(
                r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"route_poster","arguments":{{"input_path":"{input_path_json}","output_path":"{output_path_json}","static_path":"{static_path_json}","theme":"paper","units":"imperial"}}}}}}"#
            ),
            // Notification tool call: must not execute, must not reply.
            format!(
                r#"{{"jsonrpc":"2.0","method":"tools/call","params":{{"name":"route_poster","arguments":{{"input_path":"{input_path_json}","output_path":"{notify_output_json}"}}}}}}"#
            ),
            // Unknown tool and bad arguments come back as isError.
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"route_poster","arguments":{"input_path":"/no/such.gpx"}}}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":7,"method":"bogus/method"}"#.to_string(),
            "this is not json".to_string(),
        ];
        for line in &lines {
            writeln!(stdin, "{line}").unwrap();
        }
        // Invalid UTF-8 must not kill the server.
        stdin.write_all(b"\xff\xfe\xfd\n").unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":8,"method":"ping"}}"#).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let replies: Vec<Value> = stdout.lines().map(|l| json::parse(l).unwrap()).collect();
    // ids 1,2,3,4,5,6,7 + parse errors (null, null) + id 8 = 10 replies;
    // the two notifications produce none.
    assert_eq!(replies.len(), 10, "replies: {stdout}");
    let by_id = |id: f64| {
        replies
            .iter()
            .find(|r| r.get("id").and_then(Value::as_f64) == Some(id))
            .unwrap_or_else(|| panic!("no reply for id {id}"))
    };
    assert_eq!(
        by_id(1.0)
            .get("result")
            .unwrap()
            .get("protocolVersion")
            .unwrap()
            .as_str(),
        Some("2024-11-05")
    );
    let tools = by_id(3.0).get("result").unwrap().get("tools").unwrap();
    assert!(json::to_string_compact(tools).contains("route_poster"));
    let call = by_id(4.0).get("result").unwrap();
    assert_eq!(call.get("isError"), Some(&Value::Bool(false)));
    assert!(call
        .get("structuredContent")
        .unwrap()
        .get("stats")
        .is_some());
    assert_eq!(
        call.get("structuredContent")
            .unwrap()
            .get("render")
            .and_then(|r| r.get("units"))
            .and_then(|u| u.as_str()),
        Some("imperial")
    );
    assert!(Path::new(&output_path).exists());
    assert!(Path::new(&static_path).exists());
    assert!(
        !Path::new(&notify_output).exists(),
        "notification must not execute"
    );
    assert_eq!(
        by_id(5.0).get("result").unwrap().get("isError"),
        Some(&Value::Bool(true))
    );
    assert_eq!(
        by_id(6.0).get("result").unwrap().get("isError"),
        Some(&Value::Bool(true))
    );
    assert!(by_id(7.0).get("error").is_some());
    // Server survived invalid UTF-8 and answered the final ping.
    assert!(by_id(8.0).get("result").is_some());
    let parse_errors = replies
        .iter()
        .filter(|r| {
            r.get("error")
                .and_then(|e| e.get("code"))
                .and_then(Value::as_f64)
                == Some(-32700.0)
        })
        .count();
    assert_eq!(parse_errors, 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn trim_zero_poster_does_not_claim_privacy_trim() {
    // Regression: --trim-m 0 draws the true start/finish, so neither
    // the subtitle nor the <desc> may claim a privacy trim happened.
    let opts = Options {
        trim_m: 0.0,
        ..Options::default()
    };
    let g = generate(
        "test.gpx",
        equator(11, true, true).as_bytes(),
        &opts,
        "a.svg",
        "b.svg",
    )
    .unwrap();
    for svg in [&g.animated_svg, &g.static_svg] {
        assert!(
            svg.contains("FULL ROUTE·NO PRIVACY TRIM"),
            "subtitle: {svg:.200}"
        );
        assert!(svg.contains("<desc>Route poster. Full route shown; no privacy trim applied."));
        assert!(!svg.contains("PRIVACY-TRIMMED"));
        assert!(!svg.contains("privacy-trimmed"));
    }
    assert_eq!(manifest_num(&g, "privacy", "trim_m_each_end"), Some(0.0));

    // A closed loop keeps its loop label without claiming a trim.
    let pts = vec![
        (0.0, 0.0, Some(10.0), None),
        (0.0, 0.01, Some(10.0), None),
        (0.01, 0.01, Some(10.0), None),
        (0.01, 0.0, Some(10.0), None),
        (0.0, 0.0, Some(10.0), None),
    ];
    let g = generate("loop.gpx", gpx(&pts).as_bytes(), &opts, "a.svg", "b.svg").unwrap();
    assert!(g.animated_svg.contains("LOOP · FULL ROUTE·NO PRIVACY TRIM"));
    assert!(!g.animated_svg.contains("PRIVACY-TRIMMED"));

    // Any positive trim may (and must) claim the trim, as before.
    let g = gen(&equator(11, true, true));
    for svg in [&g.animated_svg, &g.static_svg] {
        assert!(svg.contains("PRIVACY-TRIMMED START/FINISH"));
        assert!(svg.contains("Start and finish are privacy-trimmed."));
        assert!(!svg.contains("FULL ROUTE"));
        assert!(!svg.contains("no privacy trim"));
    }
}

#[test]
fn derived_title_control_chars_stripped_and_counted() {
    // Regression: a GPX title carrying raw XML 1.0-illegal characters
    // (and the U+FFFF noncharacter) must not reach the SVG; the
    // removal is counted in a manifest warning. Policy: derived
    // titles are stripped + counted, explicit titles are rejected.
    let text = "<gpx><trk><name>Mor\u{1}ning\u{2} Run\u{ffff}</name><trkseg>\
        <trkpt lat=\"0\" lon=\"0\"><ele>1</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.02\"><ele>2</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.04\"><ele>3</ele></trkpt>\
        </trkseg></trk></gpx>";
    let g = gen(text);
    assert_eq!(g.title, "Morning Run");
    assert!(g.animated_svg.contains("<title>Morning Run</title>"));
    for bad in ['\u{1}', '\u{2}', '\u{ffff}'] {
        assert!(!g.animated_svg.contains(bad), "svg contains {bad:?}");
        assert!(!g.static_svg.contains(bad), "static svg contains {bad:?}");
    }
    assert!(
        g.manifest_json.contains("title_control_chars_removed:3"),
        "manifest: {}",
        g.manifest_json
    );

    // A title that is nothing but illegal characters falls back to
    // the file name instead of rendering an empty/illegal title.
    let text = "<gpx><trk><name>\u{1}\u{2}</name><trkseg>\
        <trkpt lat=\"0\" lon=\"0\"><ele>1</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.02\"><ele>2</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.04\"><ele>3</ele></trkpt>\
        </trkseg></trk></gpx>";
    let g = generate(
        "fallback-route.gpx",
        text.as_bytes(),
        &Options::default(),
        "a.svg",
        "b.svg",
    )
    .unwrap();
    assert_eq!(g.title, "fallback route");
    assert!(g.manifest_json.contains("title_control_chars_removed:2"));

    // Explicit titles keep the reject branch of the policy.
    for bad_title in ["Bad\u{1}Title", "Bad\u{fffe}Title"] {
        let opts = Options {
            title: Some(bad_title.to_string()),
            ..Options::default()
        };
        assert!(
            generate(
                "t.gpx",
                equator(11, true, false).as_bytes(),
                &opts,
                "a.svg",
                "b.svg"
            )
            .is_err(),
            "explicit title {bad_title:?} must be rejected"
        );
    }
}

#[test]
fn derived_title_truncated_to_200_chars() {
    // Regression: an over-long GPX title was copied whole into the
    // SVG <title> (only the visible heading was truncated).
    let long = "a".repeat(250);
    let text = format!(
        "<gpx><trk><name>{long}</name><trkseg>\
         <trkpt lat=\"0\" lon=\"0\"><ele>1</ele></trkpt>\
         <trkpt lat=\"0\" lon=\"0.02\"><ele>2</ele></trkpt>\
         <trkpt lat=\"0\" lon=\"0.04\"><ele>3</ele></trkpt>\
         </trkseg></trk></gpx>"
    );
    let g = gen(&text);
    assert_eq!(g.title.chars().count(), 200);
    assert!(g
        .animated_svg
        .contains(&format!("<title>{}</title>", "a".repeat(200))));
    assert!(!g.animated_svg.contains(&"a".repeat(201)));
    assert!(g.manifest_json.contains("title_truncated_to_200_chars"));

    // Same cleaning for a file-name title: illegal characters
    // stripped and counted, then truncated to 200 characters.
    let no_name = "<gpx><trk><trkseg>\
        <trkpt lat=\"0\" lon=\"0\"><ele>1</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.02\"><ele>2</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.04\"><ele>3</ele></trkpt>\
        </trkseg></trk></gpx>";
    let file_name = format!("\u{1}{}.gpx", "y".repeat(250));
    let g = generate(
        &file_name,
        no_name.as_bytes(),
        &Options::default(),
        "a.svg",
        "b.svg",
    )
    .unwrap();
    assert_eq!(g.title, "y".repeat(200));
    assert!(g.manifest_json.contains("title_control_chars_removed:1"));
    assert!(g.manifest_json.contains("title_truncated_to_200_chars"));
    assert!(!g.animated_svg.contains('\u{1}'));
}

#[test]
fn elevation_gain_does_not_jump_across_segments() {
    // Regression: gain/loss were accumulated over the flat elevation
    // list, so resuming 1000 m higher in a new segment counted as
    // 1000 m of climbing. Each segment here climbs 50 m: gain ~100.
    let text = "<gpx><trk>\
        <trkseg>\
        <trkpt lat=\"0\" lon=\"0\"><ele>0</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.01\"><ele>25</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.02\"><ele>50</ele></trkpt>\
        </trkseg>\
        <trkseg>\
        <trkpt lat=\"0\" lon=\"1.00\"><ele>1000</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"1.01\"><ele>1025</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"1.02\"><ele>1050</ele></trkpt>\
        </trkseg></trk></gpx>";
    let g = gen(text);
    let gain = manifest_num(&g, "stats", "elevation_gain_m").unwrap();
    let loss = manifest_num(&g, "stats", "elevation_loss_m").unwrap();
    assert!((gain - 100.0).abs() < 3.0, "gain = {gain}");
    assert!(loss < 3.0, "loss = {loss}");
    // Min/max still span the whole track.
    assert_eq!(manifest_num(&g, "stats", "elevation_min_m"), Some(0.0));
    assert_eq!(manifest_num(&g, "stats", "elevation_max_m"), Some(1050.0));

    // Flat segments at very different heights: no gain at all.
    let text = "<gpx><trk>\
        <trkseg>\
        <trkpt lat=\"0\" lon=\"0\"><ele>0</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"0.02\"><ele>0</ele></trkpt>\
        </trkseg>\
        <trkseg>\
        <trkpt lat=\"0\" lon=\"1.00\"><ele>1000</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"1.02\"><ele>1000</ele></trkpt>\
        </trkseg></trk></gpx>";
    let g = gen(text);
    assert_eq!(manifest_num(&g, "stats", "elevation_gain_m"), Some(0.0));
    assert_eq!(manifest_num(&g, "stats", "elevation_loss_m"), Some(0.0));
}

#[test]
fn unknown_moving_time_card_shows_dashes_not_total_duration() {
    // Regression: when moving time was unknown the MOVING TIME card
    // fell back to the total duration. Here only the first and last
    // points carry timestamps (in different segments), so the total
    // duration is known (3600 s) but no within-segment interval is
    // timed and moving time is genuinely unknown.
    let text = "<gpx><trk>\
        <trkseg>\
        <trkpt lat=\"0\" lon=\"0\"><ele>100</ele><time>2026-01-01T06:00:00Z</time></trkpt>\
        <trkpt lat=\"0\" lon=\"0.02\"><ele>100</ele></trkpt>\
        </trkseg>\
        <trkseg>\
        <trkpt lat=\"0\" lon=\"1.00\"><ele>100</ele></trkpt>\
        <trkpt lat=\"0\" lon=\"1.02\"><ele>100</ele><time>2026-01-01T07:00:00Z</time></trkpt>\
        </trkseg></trk></gpx>";
    let g = gen(text);
    assert_eq!(manifest_num(&g, "stats", "duration_s"), Some(3600.0));
    assert!(g
        .manifest
        .get("stats")
        .unwrap()
        .get("moving_duration_s")
        .unwrap()
        .is_null());
    for svg in [&g.animated_svg, &g.static_svg] {
        assert!(svg.contains("MOVING TIME"));
        assert!(svg.contains(">--<tspan"), "moving card must show --");
        assert!(
            !svg.contains("1:00:00"),
            "total duration must not pose as moving time"
        );
    }

    // No timestamps at all: same "--", not a fabricated duration.
    let g = gen(&equator(11, true, false));
    assert!(g.animated_svg.contains(">--<tspan"));
}

#[test]
fn dawn_theme_renders_and_reports_in_manifest() {
    let opts = Options {
        theme: routeposter::render::Theme::Dawn,
        ..Options::default()
    };
    let g = generate(
        "test.gpx",
        equator(11, true, true).as_bytes(),
        &opts,
        "a.svg",
        "b.svg",
    )
    .unwrap();
    for svg in [&g.animated_svg, &g.static_svg] {
        // Dawn palette anchors: plum gradient, coral route, gold accent.
        assert!(svg.contains("#3d1d4e"), "dawn bg_top missing");
        assert!(svg.contains("#1d0f2b"), "dawn bg_bottom missing");
        assert!(svg.contains("#ff9e64"), "dawn route missing");
        assert!(svg.contains("#ffd166"), "dawn accent missing");
        // Privacy wording is theme-independent.
        assert!(svg.contains("PRIVACY-TRIMMED START/FINISH"));
    }
    assert_eq!(
        g.manifest
            .get("render")
            .and_then(|r| r.get("theme"))
            .and_then(|t| t.as_str()),
        Some("dawn")
    );
    assert!(routeposter::render::Theme::parse("dawn").is_ok());
    assert!(routeposter::render::Theme::parse("neon").is_err());
}

#[test]
fn imperial_units_convert_poster_but_manifest_stats_stay_metric() {
    // equator(11): 10 x ~1111.95 m = ~11119.5 m in 3000 s moving,
    // flat 100 m elevation. Truth: 6.91 mi, pace 4:30/km = 7:14/mi,
    // trimmed shown length ~10119.5 m = 6.29 mi, peak 100 m = 328 ft.
    let metric = gen(&equator(11, true, true));
    let opts = Options {
        units: routeposter::render::Units::Imperial,
        ..Options::default()
    };
    let g = generate(
        "test.gpx",
        equator(11, true, true).as_bytes(),
        &opts,
        "a.svg",
        "b.svg",
    )
    .unwrap();
    for svg in [&g.animated_svg, &g.static_svg] {
        assert!(svg.contains(">6.91<tspan"), "distance card must be miles");
        assert!(svg.contains(" mi</tspan>"));
        assert!(svg.contains(">7:14<tspan"), "pace must convert to /mi");
        assert!(svg.contains(" /mi</tspan>"));
        assert!(svg.contains(" ft</tspan>"), "elev gain card must be ft");
        assert!(svg.contains("6.29 MI SHOWN"));
        assert!(svg.contains(">328 ft</text>"), "peak label must be ft");
        assert!(svg.contains(">1 mi</text>"), "scale bar must be imperial");
        assert!(!svg.contains("KM SHOWN"));
        assert!(!svg.contains(" /km</tspan>"));
        // Privacy wording is unit-independent.
        assert!(svg.contains("PRIVACY-TRIMMED START/FINISH"));
    }
    // Metric default is unchanged.
    assert!(metric.animated_svg.contains(">11.12<tspan"));
    assert!(metric.animated_svg.contains(" km</tspan>"));
    assert!(metric.animated_svg.contains("10.12 KM SHOWN"));
    // Manifest stats stay metric in both modes; only render.units differs.
    assert_eq!(
        manifest_num(&g, "stats", "distance_m"),
        manifest_num(&metric, "stats", "distance_m")
    );
    assert_eq!(
        manifest_num(&g, "stats", "pace_s_per_km"),
        manifest_num(&metric, "stats", "pace_s_per_km")
    );
    assert_eq!(
        g.manifest
            .get("render")
            .and_then(|r| r.get("units"))
            .and_then(|u| u.as_str()),
        Some("imperial")
    );
    assert_eq!(
        metric
            .manifest
            .get("render")
            .and_then(|r| r.get("units"))
            .and_then(|u| u.as_str()),
        Some("metric")
    );
    assert!(routeposter::render::Units::parse("imperial").is_ok());
    assert!(routeposter::render::Units::parse("yards").is_err());
}

#[test]
fn cjk_title_shrinks_to_fit_poster_width() {
    // Regression: title size used to depend on character count only,
    // so 18 full-width glyphs rendered at 66 px (~1188 px wide) and
    // overflowed the 1080 px poster. Width-aware layout must shrink
    // the font instead of truncating a title that fits smaller.
    let title = "清晨沿江骑行到山顶看日出全程记录"; // 16 full-width glyphs
    assert_eq!(title.chars().count(), 16);
    let opts = Options {
        title: Some(title.to_string()),
        ..Options::default()
    };
    let g = generate(
        "t.gpx",
        equator(11, true, false).as_bytes(),
        &opts,
        "a.svg",
        "b.svg",
    )
    .unwrap();
    // 16 em fits at 54 px (864 px <= 920) but not at 60 px (960 px).
    assert!(
        g.animated_svg
            .contains("font-size=\"54\" font-weight=\"700\""),
        "CJK title must shrink to fit, svg header: {:.400}",
        g.animated_svg
    );
    assert!(g.animated_svg.contains(title), "title must not truncate");

    // A title too long even at the smallest size truncates with an
    // ellipsis in the header, while <title> keeps the full text.
    let long = "这是一条非常非常长的中文路线标题用来测试海报页眉的截断行为是否正确工作";
    let opts = Options {
        title: Some(long.to_string()),
        ..Options::default()
    };
    let g = generate(
        "t.gpx",
        equator(11, true, false).as_bytes(),
        &opts,
        "a.svg",
        "b.svg",
    )
    .unwrap();
    assert!(g.animated_svg.contains(&format!("<title>{long}</title>")));
    assert!(g.animated_svg.contains("…</text>"), "header must ellipsize");

    // Short Latin titles keep the large display size.
    let opts = Options {
        title: Some("Morning Run".to_string()),
        ..Options::default()
    };
    let g = generate(
        "t.gpx",
        equator(11, true, false).as_bytes(),
        &opts,
        "a.svg",
        "b.svg",
    )
    .unwrap();
    assert!(g
        .animated_svg
        .contains("font-size=\"66\" font-weight=\"700\""));
}
