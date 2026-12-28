#![forbid(unsafe_code)]
//! routeposter: GPX track -> 1080x1920 vertical animated SVG poster.
//!
//! Zero dependencies. The start and finish are privacy-trimmed (500 m each
//! by default) before anything is rendered; statistics are computed over the
//! full cleaned track. The manifest never contains raw coordinates.

pub mod cli;
pub mod gpx;
pub mod i18n;
pub mod json;
pub mod manifest;
pub mod mcp;
pub mod process;
pub mod render;

use std::fmt;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_POINTS: usize = 1_000_000;
pub const MAX_DEPTH: usize = 64;

/// Single error type; every user-facing failure maps to exit code 2.
#[derive(Debug, Clone)]
pub struct Error(pub String);

impl Error {
    pub fn new(msg: impl Into<String>) -> Self {
        Error(msg.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// Poster generation options shared by the CLI and the MCP tool.
#[derive(Debug, Clone)]
pub struct Options {
    pub title: Option<String>,
    /// Poster label + interface language (default English; the CLI
    /// resolves `--lang`/locale into this).
    pub lang: i18n::Lang,
    pub theme: render::Theme,
    pub units: render::Units,
    pub trim_m: f64,
    pub duration_s: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            title: None,
            lang: i18n::Lang::En,
            theme: render::Theme::Night,
            units: render::Units::Metric,
            trim_m: 500.0,
            duration_s: 12.0,
        }
    }
}

impl Options {
    pub fn validate(&self) -> Result<()> {
        if !self.trim_m.is_finite() || !(0.0..=100_000.0).contains(&self.trim_m) {
            return Err(Error::new(
                "--trim-m must be a finite number in [0, 100000]",
            ));
        }
        if !self.duration_s.is_finite() || !(1.0..=120.0).contains(&self.duration_s) {
            return Err(Error::new(
                "--duration must be a finite number in [1, 120] seconds",
            ));
        }
        if let Some(t) = &self.title {
            validate_title(t)?;
        }
        Ok(())
    }
}

/// Maximum length, in characters, of the final poster title (the SVG
/// `<title>` element included), whatever its source.
pub const MAX_TITLE_CHARS: usize = 200;

/// A character that must never reach the SVG title: every control
/// character (which covers all XML 1.0-illegal controls) plus the two
/// XML 1.0-illegal noncharacters U+FFFE and U+FFFF.
fn title_char_must_go(c: char) -> bool {
    c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}')
}

/// Validate an explicitly supplied title. The user typed it, so it is
/// rejected (not silently altered) when empty, over
/// [`MAX_TITLE_CHARS`] characters, or containing control / XML-invalid
/// characters. Titles derived from the GPX file or the file name take
/// the other branch of the policy: they are cleaned by
/// [`sanitize_title`] and the removal is counted in a manifest warning.
pub fn validate_title(t: &str) -> Result<()> {
    if t.trim().is_empty() {
        return Err(Error::new("title must not be empty"));
    }
    if t.chars().count() > MAX_TITLE_CHARS {
        return Err(Error::new("title must be at most 200 characters"));
    }
    if t.chars().any(title_char_must_go) {
        return Err(Error::new(
            "title must not contain control or XML-invalid characters",
        ));
    }
    Ok(())
}

/// Clean a derived (GPX or file-name) title for the poster: strip
/// control / XML 1.0-illegal characters (whitespace controls become a
/// space so words do not fuse), trim, and truncate to
/// [`MAX_TITLE_CHARS`] characters. Returns the cleaned title, how many
/// characters were removed, and whether truncation happened, so the
/// caller can count both in manifest warnings instead of silently
/// presenting an altered title as the original.
pub fn sanitize_title(raw: &str) -> (String, usize, bool) {
    let mut removed = 0usize;
    let mut cleaned = String::with_capacity(raw.len());
    for c in raw.chars() {
        if title_char_must_go(c) {
            if c.is_whitespace() {
                cleaned.push(' ');
            } else {
                removed += 1;
            }
        } else {
            cleaned.push(c);
        }
    }
    let trimmed = cleaned.trim();
    let truncated = trimmed.chars().count() > MAX_TITLE_CHARS;
    let title: String = trimmed.chars().take(MAX_TITLE_CHARS).collect();
    (title.trim_end().to_string(), removed, truncated)
}

/// Everything generated in memory before any file is touched.
pub struct Generated {
    pub animated_svg: String,
    pub static_svg: String,
    pub manifest: json::Value,
    pub manifest_json: String,
    pub title: String,
    pub distance_m: f64,
}

/// Generate both SVGs and the manifest entirely in memory.
///
/// `animated_path` / `static_path` are only recorded in the manifest;
/// nothing is written here.
pub fn generate(
    source_file_name: &str,
    bytes: &[u8],
    opts: &Options,
    animated_path: &str,
    static_path: &str,
) -> Result<Generated> {
    opts.validate()?;
    let parsed = gpx::parse_gpx(bytes)?;
    let mut processed = process::process(&parsed, opts.trim_m)?;
    // Every final title passes the same cleaning, whatever its source:
    // explicit titles were already validated above (so cleaning is a
    // no-op trim for them), while GPX / file-name titles have control
    // and XML 1.0-illegal characters stripped and are truncated to
    // MAX_TITLE_CHARS, with both counted in manifest warnings.
    let mut title_chars_removed = 0usize;
    let mut title_truncated = false;
    let mut clean = |raw: &str| {
        let (title, removed, truncated) = sanitize_title(raw);
        title_chars_removed += removed;
        title_truncated |= truncated;
        title
    };
    let title = match &opts.title {
        Some(t) => clean(t),
        None => {
            let from_gpx = parsed
                .title
                .as_deref()
                .filter(|t| !t.trim().is_empty())
                .map(&mut clean)
                .filter(|t| !t.is_empty());
            match from_gpx {
                Some(t) => t,
                None => {
                    let from_file = clean(&default_title(source_file_name));
                    if from_file.is_empty() {
                        "Route".to_string()
                    } else {
                        from_file
                    }
                }
            }
        }
    };
    if title_chars_removed > 0 {
        processed
            .warnings
            .push(format!("title_control_chars_removed:{title_chars_removed}"));
    }
    if title_truncated {
        processed
            .warnings
            .push("title_truncated_to_200_chars".to_string());
    }
    let animated_svg = render::render_svg(
        &processed,
        &title,
        opts.theme,
        opts.units,
        opts.duration_s,
        true,
        opts.lang,
    );
    let static_svg = render::render_svg(
        &processed,
        &title,
        opts.theme,
        opts.units,
        opts.duration_s,
        false,
        opts.lang,
    );
    let manifest = manifest::build(
        source_file_name,
        &parsed,
        &processed,
        opts,
        animated_path,
        static_path,
    );
    let manifest_json = json::to_string_pretty(&manifest);
    Ok(Generated {
        animated_svg,
        static_svg,
        manifest,
        manifest_json,
        title,
        distance_m: processed.stats.distance_m,
    })
}

fn default_title(file_name: &str) -> String {
    let stem = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let stem = match stem.rfind('.') {
        Some(i) if i > 0 => &stem[..i],
        _ => stem,
    };
    let cleaned: String = stem
        .chars()
        .map(|c| if c == '-' || c == '_' { ' ' } else { c })
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        "Route".to_string()
    } else {
        cleaned
    }
}
