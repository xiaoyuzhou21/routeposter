//! Language tests: `--lang zh|en` explicit priority (any position,
//! including next to `--help`), locale detection precedence, Chinese
//! help/report/errors/poster labels, English non-regression, and JSON
//! manifest keys staying English.

use routeposter::i18n::{extract_lang, translate_zh, Lang};
use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_routeposter"))
}

fn run(args: &[&str], envs: &[(&str, &str)]) -> (i32, String, String) {
    let mut cmd = Command::new(bin());
    cmd.args(args)
        .env_remove("LC_ALL")
        .env_remove("LC_MESSAGES")
        .env_remove("LANG");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("run routeposter");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

#[test]
fn locale_detection_precedence() {
    // LC_ALL beats LC_MESSAGES beats LANG; first non-empty decides.
    assert_eq!(
        Lang::detect(Some("zh_CN.UTF-8"), Some("en_US"), Some("en_US")),
        Lang::Zh
    );
    assert_eq!(
        Lang::detect(Some("en_US.UTF-8"), Some("zh_CN"), Some("zh_CN")),
        Lang::En
    );
    assert_eq!(
        Lang::detect(Some(""), Some("zh_TW"), Some("en_US")),
        Lang::Zh
    );
    assert_eq!(Lang::detect(None, None, Some("zh")), Lang::Zh);
    assert_eq!(Lang::detect(None, None, Some("C.UTF-8")), Lang::En);
    assert_eq!(Lang::detect(None, None, None), Lang::En);
    assert_eq!(Lang::detect(Some("ZH_cn"), None, None), Lang::Zh);
}

#[test]
fn extract_lang_any_position() {
    let args: Vec<String> = ["run.gpx", "--json", "--lang", "zh"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (lang, rest) = extract_lang(&args).unwrap();
    assert_eq!(lang, Lang::Zh);
    assert_eq!(rest, vec!["run.gpx".to_string(), "--json".to_string()]);

    let args: Vec<String> = ["--lang=en", "--help"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let (lang, rest) = extract_lang(&args).unwrap();
    assert_eq!(lang, Lang::En);
    assert_eq!(rest, vec!["--help".to_string()]);

    let args: Vec<String> = ["--lang", "fr"].iter().map(|s| s.to_string()).collect();
    assert!(extract_lang(&args).is_err());
    let args: Vec<String> = ["--lang"].iter().map(|s| s.to_string()).collect();
    assert!(extract_lang(&args).is_err());
    let args: Vec<String> = ["--lang", "zh", "--lang", "en"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert!(extract_lang(&args).is_err());
}

#[test]
fn zh_help_and_en_help() {
    let (code, out, _) = run(&["--lang", "zh", "--help"], &[]);
    assert_eq!(code, 0);
    assert!(out.contains("用法"), "{out}");
    assert!(out.contains("--lang"), "{out}");

    let (code, out, _) = run(&["--help", "--lang=zh"], &[]);
    assert_eq!(code, 0);
    assert!(has_cjk(&out), "{out}");

    let (code, out, _) = run(&["--help"], &[("LANG", "zh_CN.UTF-8")]);
    assert_eq!(code, 0);
    assert!(out.contains("用法"), "{out}");

    // Explicit en beats a Chinese locale.
    let (code, out, _) = run(&["--lang", "en", "--help"], &[("LANG", "zh_CN.UTF-8")]);
    assert_eq!(code, 0);
    assert!(out.contains("USAGE"), "{out}");
    assert!(!has_cjk(&out), "{out}");

    let (code, out, _) = run(&["--help"], &[]);
    assert_eq!(code, 0);
    assert!(out.contains("USAGE"), "{out}");
}

#[test]
fn zh_themes_and_errors() {
    let (code, out, _) = run(&["themes", "--lang", "zh"], &[]);
    assert_eq!(code, 0);
    assert!(out.contains("深海军蓝"), "{out}");

    let (code, _, err) = run(&["--lang", "zh", "no-such-file.gpx"], &[]);
    assert_eq!(code, 2);
    assert!(err.contains("错误"), "{err}");
    assert!(err.contains("找不到输入文件"), "{err}");

    let (code, _, err) = run(&["--lang", "zh", "x.gpx", "--bogus"], &[]);
    assert_eq!(code, 2);
    assert!(err.contains("未知选项"), "{err}");

    let (code, _, err) = run(&["no-such-file.gpx"], &[("LC_ALL", "zh_CN.UTF-8")]);
    assert_eq!(code, 2);
    assert!(err.contains("找不到输入文件"), "{err}");

    // English errors unchanged.
    let (code, _, err) = run(&["no-such-file.gpx"], &[]);
    assert_eq!(code, 2);
    assert!(err.contains("input file not found"), "{err}");
}

#[test]
fn error_translation_coverage() {
    for (en, zh_part) in [
        ("GPX input exceeds the 64 MiB limit", "超过"),
        ("--theme must be 'night', 'paper' or 'dawn'", "只能是"),
        ("missing input GPX path (see --help)", "缺少"),
        (
            "GPX parse error at line 3, column 5: unterminated element",
            "第 3 列5",
        ),
        (
            "track is 800 m long, too short to privacy-trim 500 m from each end (lower --trim-m)",
            "太短",
        ),
        ("output path must end in .svg", "输出路径"),
        (
            "static output directory does not exist: /nope",
            "静态版输出目录不存在",
        ),
        ("unknown option: --bogus (see --help)", "未知选项"),
        ("--trim-m expects a number, got 'x'", "需要数字"),
    ] {
        let zh = translate_zh(en);
        assert!(has_cjk(&zh), "{en} -> {zh}");
        assert!(zh.contains(zh_part), "{en} -> {zh}");
    }
}

#[test]
fn zh_report_poster_and_json_keys() {
    let dir = std::env::temp_dir().join(format!("routeposter-i18n-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let gpx = dir.join("run.gpx");
    // ~2.2 km straight track, 21 points.
    let mut pts = String::new();
    for i in 0..21 {
        pts.push_str(&format!(
            "<trkpt lat=\"{:.6}\" lon=\"{:.6}\"><ele>{}</ele></trkpt>",
            30.0 + i as f64 * 0.001,
            120.0,
            100 + i
        ));
    }
    std::fs::write(
        &gpx,
        format!(
            "<?xml version=\"1.0\"?><gpx version=\"1.1\"><trk><name>晨跑</name><trkseg>{pts}</trkseg></trk></gpx>"
        ),
    )
    .unwrap();

    let (code, out, err) = run(&[gpx.to_str().unwrap(), "--lang", "zh"], &[]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("动画版海报"), "{out}");
    assert!(out.contains("距离"), "{out}");

    let svg = std::fs::read_to_string(dir.join("run.poster.svg")).unwrap();
    assert!(svg.contains("路线海报"), "poster kicker zh");
    assert!(
        svg.contains("起点") && svg.contains("终点"),
        "poster start/finish zh"
    );
    assert!(svg.contains("累计爬升"), "poster card zh");
    assert!(svg.contains("海拔剖面"), "poster elevation zh");

    let (code, out, err) = run(&[gpx.to_str().unwrap(), "--lang", "zh", "--json"], &[]);
    assert_eq!(code, 0, "{err}");
    // JSON keys stay English; lang is reported.
    assert!(out.contains("\"schema_version\""), "{out}");
    assert!(out.contains("\"distance_m\""), "{out}");
    assert!(out.contains("\"lang\": \"zh\""), "{out}");
    assert!(!out.contains("距离"), "json keys must stay english: {out}");

    // English poster unchanged labels.
    let (code, out, err) = run(&[gpx.to_str().unwrap(), "--lang", "en"], &[]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Animated poster"), "{out}");
    let svg = std::fs::read_to_string(dir.join("run.poster.svg")).unwrap();
    assert!(
        svg.contains("ROUTE POSTER") && svg.contains("START"),
        "en poster"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
