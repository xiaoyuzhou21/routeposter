//! Command-line interface and the shared file-generation path used by
//! both the CLI and the MCP tool. All validation and in-memory
//! generation happen before any file is touched; outputs are written to
//! temporary files in the target directories and renamed into place, so
//! a failed run leaves zero residue and never clobbers existing posters.

use crate::i18n::{extract_lang, localize, Lang};
use crate::render::{Theme, Units, M_PER_MILE};
use crate::{generate, Error, Generated, Options, Result, MAX_INPUT_BYTES, VERSION};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

pub const HELP: &str = "\
routeposter — GPX track to a 1080x1920 vertical animated SVG route poster

USAGE:
    routeposter <input.gpx> [OPTIONS]
    routeposter themes
    routeposter mcp
    routeposter --help | --version

OPTIONS:
    -o, --output <path>     Animated poster SVG.
                            Default: input path with its suffix replaced by
                            .poster.svg (run.gpx -> run.poster.svg)
        --static <path>     Static poster SVG.
                            Default: input path with its suffix replaced by
                            .poster-static.svg (run.gpx -> run.poster-static.svg)
        --title <text>      Poster title (default: track/metadata name, else file name)
        --theme <name>      night (default), paper or dawn; see `routeposter themes`
        --units <name>      metric (default: km, /km pace, m) or imperial
                            (mi, /mi pace, ft) poster display units
        --trim-m <metres>   Privacy trim from BOTH start and finish (default 500)
        --duration <secs>   Animation loop duration, 1-120 (default 12)
        --json              Print the JSON manifest to stdout (nothing else)
        --lang <zh|en>      Interface + poster label language (default: locale,
                            LC_ALL > LC_MESSAGES > LANG; zh -> Chinese)
    -h, --help              Show this help
    -V, --version           Show version

Both posters are always written. Statistics use the full cleaned track;
only the remainder after the requested trim is rendered (default 500 m
each end; --trim-m 0 renders the full route, labelled as untrimmed).
The manifest never contains raw coordinates. Fully offline: no map
tiles, no scripts, no external references in the SVG.

MCP:
    `routeposter mcp` serves the Model Context Protocol over stdio with
    one tool, route_poster{input_path, output_path?, static_path?,
    title?, trim_m?, duration_s?, theme?, units?}.

Exit codes: 0 success, 2 any validation/parse/IO error (no files written).
";

pub const HELP_ZH: &str = "\
routeposter — 把 GPX 轨迹做成 1080x1920 竖屏动画 SVG 路线海报

用法:
    routeposter <input.gpx> [选项]
    routeposter themes
    routeposter mcp
    routeposter --help | --version

选项:
    -o, --output <路径>     动画版海报 SVG。
                            默认：输入路径后缀替换为 .poster.svg
                            （run.gpx -> run.poster.svg）
        --static <路径>     静态版海报 SVG。
                            默认：输入路径后缀替换为 .poster-static.svg
                            （run.gpx -> run.poster-static.svg）
        --title <文本>      海报标题（默认：轨迹/元数据名称，否则文件名）
        --theme <名称>      night（默认）、paper 或 dawn；见 `routeposter themes`
        --units <名称>      metric（默认：km、/km 配速、m）或 imperial
                            （mi、/mi 配速、ft）海报显示单位
        --trim-m <米>       隐私裁切：起点与终点各裁这么多米（默认 500）
        --duration <秒>     动画循环时长，1-120（默认 12）
        --json              把 JSON 摘要输出到 stdout（不输出其他内容）
        --lang <zh|en>      界面与海报标签语言（默认跟随 locale，
                            LC_ALL > LC_MESSAGES > LANG；含 zh 用中文）
    -h, --help              显示本帮助
    -V, --version           显示版本号

两张海报总是同时写出。统计基于完整清洗后的轨迹；只渲染裁切后剩余的
部分（默认两端各 500 米；--trim-m 0 渲染完整路线并标注未裁切）。
JSON 摘要永不包含原始坐标。完全离线：无地图瓦片、无脚本、SVG 内无
外部引用。

MCP:
    `routeposter mcp` 通过 stdio 提供 Model Context Protocol 服务，
    工具为 route_poster{input_path, output_path?, static_path?,
    title?, trim_m?, duration_s?, theme?, units?, lang?}。

退出码：0 成功，2 任意校验/解析/IO 错误（不写任何文件）。
";

pub fn help_text(lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => HELP_ZH,
        Lang::En => HELP,
    }
}

pub fn themes_text() -> String {
    themes_text_lang(Lang::En)
}

pub fn themes_text_lang(lang: Lang) -> String {
    format!(
        "night — {}\npaper — {}\ndawn — {}\n",
        Theme::Night.description_lang(lang),
        Theme::Paper.description_lang(lang),
        Theme::Dawn.description_lang(lang)
    )
}

/// Default output paths next to the input: suffix replaced by
/// `.poster.svg` / `.poster-static.svg`.
pub fn default_outputs(input: &Path) -> (PathBuf, PathBuf) {
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "route".to_string());
    let dir = input.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    (
        dir.join(format!("{stem}.poster.svg")),
        dir.join(format!("{stem}.poster-static.svg")),
    )
}

fn absolute_normalized(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut out = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn same_path(a: &Path, b: &Path) -> bool {
    if let (Ok(ca), Ok(cb)) = (fs::canonicalize(a), fs::canonicalize(b)) {
        return ca == cb;
    }
    absolute_normalized(a) == absolute_normalized(b)
}

fn validate_output_path(path: &Path, label: &str) -> Result<()> {
    if path.as_os_str().is_empty() || path == Path::new("-") {
        return Err(Error::new(format!("{label} path must be a file path")));
    }
    let ext_ok = path
        .extension()
        .map(|e| e.to_string_lossy().eq_ignore_ascii_case("svg"))
        .unwrap_or(false);
    if !ext_ok {
        return Err(Error::new(format!("{label} path must end in .svg")));
    }
    if path.is_dir() {
        return Err(Error::new(format!("{label} path is a directory")));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.is_dir() {
            return Err(Error::new(format!(
                "{label} directory does not exist: {}",
                parent.display()
            )));
        }
    }
    Ok(())
}

/// Validate everything, generate in memory, then atomically write both
/// posters. On any error nothing is created or modified.
pub fn generate_files(
    input: &Path,
    output: &Path,
    static_output: &Path,
    opts: &Options,
) -> Result<Generated> {
    opts.validate()?;
    let meta = fs::metadata(input)
        .map_err(|_| Error::new(format!("input file not found: {}", input.display())))?;
    if !meta.is_file() {
        return Err(Error::new(format!(
            "input is not a regular file: {}",
            input.display()
        )));
    }
    if meta.len() > MAX_INPUT_BYTES as u64 {
        return Err(Error::new("GPX input exceeds the 64 MiB limit"));
    }
    validate_output_path(output, "output")?;
    validate_output_path(static_output, "static output")?;
    if same_path(input, output) || same_path(input, static_output) {
        return Err(Error::new(
            "output paths must differ from the input GPX path",
        ));
    }
    if same_path(output, static_output) {
        return Err(Error::new("animated and static output paths must differ"));
    }
    let bytes =
        fs::read(input).map_err(|e| Error::new(format!("cannot read {}: {e}", input.display())))?;
    let file_name = input
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "route.gpx".to_string());
    let generated = generate(
        &file_name,
        &bytes,
        opts,
        &output.to_string_lossy(),
        &static_output.to_string_lossy(),
    )?;
    write_pair_atomic(
        output,
        generated.animated_svg.as_bytes(),
        static_output,
        generated.static_svg.as_bytes(),
    )?;
    Ok(generated)
}

fn temp_path_for(target: &Path, tag: &str) -> PathBuf {
    let dir = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    dir.join(format!(
        ".routeposter-{}-{nanos}-{tag}.tmp",
        std::process::id()
    ))
}

fn write_temp(target: &Path, tag: &str, bytes: &[u8]) -> Result<PathBuf> {
    for attempt in 0..16 {
        let tmp = temp_path_for(target, &format!("{tag}{attempt}"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(mut file) => {
                let result = file.write_all(bytes).and_then(|_| file.sync_all());
                drop(file);
                match result {
                    Ok(()) => return Ok(tmp),
                    Err(e) => {
                        let _ = fs::remove_file(&tmp);
                        return Err(Error::new(format!(
                            "cannot write temporary file for {}: {e}",
                            target.display()
                        )));
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(Error::new(format!(
                    "cannot create temporary file in {}: {e}",
                    target
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                )))
            }
        }
    }
    Err(Error::new("cannot create a unique temporary file"))
}

/// Write both outputs via temp files + rename, restoring any previous
/// posters if the second rename fails.
fn write_pair_atomic(a: &Path, a_bytes: &[u8], b: &Path, b_bytes: &[u8]) -> Result<()> {
    let tmp_a = write_temp(a, "a", a_bytes)?;
    let tmp_b = match write_temp(b, "b", b_bytes) {
        Ok(t) => t,
        Err(e) => {
            let _ = fs::remove_file(&tmp_a);
            return Err(e);
        }
    };
    // Move existing targets aside so a failure can restore them.
    let mut backups: Vec<(PathBuf, PathBuf)> = Vec::new(); // (target, backup)
    for target in [a, b] {
        if target.exists() {
            let backup = temp_path_for(target, "backup");
            if let Err(e) = fs::rename(target, &backup) {
                for (t, bak) in &backups {
                    let _ = fs::rename(bak, t);
                }
                let _ = fs::remove_file(&tmp_a);
                let _ = fs::remove_file(&tmp_b);
                return Err(Error::new(format!(
                    "cannot replace {}: {e}",
                    target.display()
                )));
            }
            backups.push((target.to_path_buf(), backup));
        }
    }
    let mut placed: Vec<&Path> = Vec::new();
    let mut failure: Option<Error> = None;
    for (tmp, target) in [(&tmp_a, a), (&tmp_b, b)] {
        match fs::rename(tmp, target) {
            Ok(()) => placed.push(target),
            Err(e) => {
                failure = Some(Error::new(format!(
                    "cannot move poster into place at {}: {e}",
                    target.display()
                )));
                break;
            }
        }
    }
    if let Some(err) = failure {
        for target in placed {
            let _ = fs::remove_file(target);
        }
        for (target, backup) in &backups {
            let _ = fs::rename(backup, target);
        }
        let _ = fs::remove_file(&tmp_a);
        let _ = fs::remove_file(&tmp_b);
        return Err(err);
    }
    for (_, backup) in &backups {
        let _ = fs::remove_file(backup);
    }
    Ok(())
}

struct CliArgs {
    input: PathBuf,
    output: Option<PathBuf>,
    static_output: Option<PathBuf>,
    opts: Options,
    json: bool,
}

fn parse_number(flag: &str, value: &str) -> Result<f64> {
    let n: f64 = value
        .parse()
        .map_err(|_| Error::new(format!("{flag} expects a number, got '{value}'")))?;
    if !n.is_finite() {
        return Err(Error::new(format!("{flag} must be finite")));
    }
    Ok(n)
}

fn parse_args(args: &[String]) -> Result<CliArgs> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut static_output: Option<PathBuf> = None;
    let mut opts = Options::default();
    let mut json = false;
    let mut seen: Vec<&'static str> = Vec::new();
    let mut i = 0;
    let mark = |name: &'static str, seen: &mut Vec<&'static str>| -> Result<()> {
        if seen.contains(&name) {
            return Err(Error::new(format!("{name} given more than once")));
        }
        seen.push(name);
        Ok(())
    };
    while i < args.len() {
        let arg = &args[i];
        let (flag, inline_value) = match arg.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let take_value = |i: &mut usize, name: &str| -> Result<String> {
            if let Some(v) = &inline_value {
                if v.is_empty() {
                    return Err(Error::new(format!("{name} expects a value")));
                }
                return Ok(v.clone());
            }
            *i += 1;
            match args.get(*i) {
                Some(v) if !v.starts_with("--") => Ok(v.clone()),
                _ => Err(Error::new(format!("{name} expects a value"))),
            }
        };
        match flag.as_str() {
            "-o" | "--output" => {
                mark("--output", &mut seen)?;
                output = Some(PathBuf::from(take_value(&mut i, "--output")?));
            }
            "--static" => {
                mark("--static", &mut seen)?;
                static_output = Some(PathBuf::from(take_value(&mut i, "--static")?));
            }
            "--title" => {
                mark("--title", &mut seen)?;
                opts.title = Some(take_value(&mut i, "--title")?);
            }
            "--theme" => {
                mark("--theme", &mut seen)?;
                opts.theme = Theme::parse(&take_value(&mut i, "--theme")?)?;
            }
            "--units" => {
                mark("--units", &mut seen)?;
                opts.units = Units::parse(&take_value(&mut i, "--units")?)?;
            }
            "--trim-m" => {
                mark("--trim-m", &mut seen)?;
                opts.trim_m = parse_number("--trim-m", &take_value(&mut i, "--trim-m")?)?;
            }
            "--duration" => {
                mark("--duration", &mut seen)?;
                opts.duration_s = parse_number("--duration", &take_value(&mut i, "--duration")?)?;
            }
            "--json" => {
                if inline_value.is_some() {
                    return Err(Error::new("--json takes no value"));
                }
                mark("--json", &mut seen)?;
                json = true;
            }
            "-h" | "--help" | "-V" | "--version" => {
                return Err(Error::new(format!("{flag} must be used on its own")));
            }
            _ if flag.starts_with('-') && flag.len() > 1 => {
                return Err(Error::new(format!("unknown option: {flag} (see --help)")));
            }
            _ => {
                if input.is_some() {
                    return Err(Error::new(format!(
                        "unexpected extra argument: {arg} (exactly one input GPX)"
                    )));
                }
                input = Some(PathBuf::from(arg));
            }
        }
        i += 1;
    }
    let input = input.ok_or_else(|| Error::new("missing input GPX path (see --help)"))?;
    opts.validate()?;
    Ok(CliArgs {
        input,
        output,
        static_output,
        opts,
        json,
    })
}

/// Entry point. Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let (lang, rest) = match extract_lang(args) {
        Ok(v) => v,
        Err(msg) => {
            eprintln!("routeposter: {msg}");
            return 2;
        }
    };
    match run_inner(&rest, lang) {
        Ok(code) => code,
        Err(e) => {
            if lang.is_zh() {
                eprintln!("routeposter: 错误：{}", localize(lang, &e.0));
            } else {
                eprintln!("routeposter: error: {e}");
            }
            2
        }
    }
}

fn run_inner(args: &[String], lang: Lang) -> Result<i32> {
    match args {
        [] => Err(Error::new("missing input GPX path (see --help)")),
        [single] if single == "--help" || single == "-h" => {
            print!("{}", help_text(lang));
            Ok(0)
        }
        [single] if single == "--version" || single == "-V" => {
            println!("routeposter {VERSION}");
            Ok(0)
        }
        [single] if single == "themes" => {
            print!("{}", themes_text_lang(lang));
            Ok(0)
        }
        [single] if single == "mcp" => Ok(crate::mcp::run_stdio()),
        [single, ..] if single == "themes" || single == "mcp" => {
            Err(Error::new(format!("'{single}' takes no further arguments")))
        }
        _ => {
            let mut parsed = parse_args(args)?;
            parsed.opts.lang = lang;
            let (default_out, default_static) = default_outputs(&parsed.input);
            let output = parsed.output.unwrap_or(default_out);
            let static_output = parsed.static_output.unwrap_or(default_static);
            let generated = generate_files(&parsed.input, &output, &static_output, &parsed.opts)?;
            if parsed.json {
                println!("{}", generated.manifest_json);
            } else {
                let (distance, distance_unit) = match parsed.opts.units {
                    Units::Metric => (generated.distance_m / 1000.0, "km"),
                    Units::Imperial => (generated.distance_m / M_PER_MILE, "mi"),
                };
                if lang.is_zh() {
                    println!("动画版海报：{}", output.display());
                    println!("静态版海报：{}", static_output.display());
                    println!(
                        "标题：{} · 距离：{distance:.2} {distance_unit} · 主题：{} · 隐私裁切：两端各 {:.0} 米",
                        generated.title,
                        parsed.opts.theme.name(),
                        parsed.opts.trim_m
                    );
                } else {
                    println!("Animated poster: {}", output.display());
                    println!("Static poster:   {}", static_output.display());
                    println!(
                        "Title: {} · Distance: {distance:.2} {distance_unit} · Theme: {} · Privacy trim: {:.0} m each end",
                        generated.title,
                        parsed.opts.theme.name(),
                        parsed.opts.trim_m
                    );
                }
            }
            Ok(0)
        }
    }
}
