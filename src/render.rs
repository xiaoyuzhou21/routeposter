//! Deterministic 1080x1920 SVG poster renderer. One renderer produces
//! both the animated poster (CSS stroke-draw + SMIL moving dot and
//! elevation sync indicator) and the static poster. No scripts, no
//! external references, system font stack only. The contour shapes are
//! decoration and are labelled as such; they are not terrain.

use crate::i18n::Lang;
use crate::process::{project, Processed, RenderPoint};
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Night,
    Paper,
    Dawn,
}

impl Theme {
    pub fn parse(s: &str) -> Result<Theme> {
        match s {
            "night" => Ok(Theme::Night),
            "paper" => Ok(Theme::Paper),
            "dawn" => Ok(Theme::Dawn),
            _ => Err(Error::new("--theme must be 'night', 'paper' or 'dawn'")),
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Theme::Night => "night",
            Theme::Paper => "paper",
            Theme::Dawn => "dawn",
        }
    }
    pub fn description(&self) -> &'static str {
        self.description_lang(Lang::En)
    }
    pub fn description_lang(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Theme::Night, Lang::En) => "deep navy background, amber route, mint accents",
            (Theme::Paper, Lang::En) => "warm paper background, vermilion route, teal accents",
            (Theme::Dawn, Lang::En) => "plum sunrise background, coral route, gold accents",
            (Theme::Night, Lang::Zh) => "深海军蓝背景、琥珀色路线、薄荷绿点缀",
            (Theme::Paper, Lang::Zh) => "暖纸面背景、朱红路线、青绿点缀",
            (Theme::Dawn, Lang::Zh) => "李子色晨光背景、珊瑚色路线、金色点缀",
        }
    }
}

/// Display units for the poster. Internal statistics and the manifest
/// stay metric (metres, s/km); this only changes what the poster
/// prints: distance, pace, elevation, distance markers, scale bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Units {
    Metric,
    Imperial,
}

pub const M_PER_MILE: f64 = 1609.344;
pub const FT_PER_M: f64 = 1.0 / 0.3048;

impl Units {
    pub fn parse(s: &str) -> Result<Units> {
        match s {
            "metric" => Ok(Units::Metric),
            "imperial" => Ok(Units::Imperial),
            _ => Err(Error::new("--units must be 'metric' or 'imperial'")),
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Units::Metric => "metric",
            Units::Imperial => "imperial",
        }
    }
    /// Metres per distance-marker step unit (km or mile).
    fn marker_unit_m(&self) -> f64 {
        match self {
            Units::Metric => 1000.0,
            Units::Imperial => M_PER_MILE,
        }
    }
    fn distance_label(&self) -> &'static str {
        match self {
            Units::Metric => "km",
            Units::Imperial => "mi",
        }
    }
    /// Distance in display units (km or miles).
    fn distance(&self, metres: f64) -> f64 {
        metres / self.marker_unit_m()
    }
    /// Elevation in display units (m or ft).
    fn elevation(&self, metres: f64) -> f64 {
        match self {
            Units::Metric => metres,
            Units::Imperial => metres * FT_PER_M,
        }
    }
    fn elevation_label(&self) -> &'static str {
        match self {
            Units::Metric => "m",
            Units::Imperial => "ft",
        }
    }
}

struct Palette {
    bg_top: &'static str,
    bg_bottom: &'static str,
    panel: &'static str,
    panel_opacity: &'static str,
    text: &'static str,
    muted: &'static str,
    route: &'static str,
    route_under: &'static str,
    accent: &'static str,
    grid: &'static str,
    contour: &'static str,
    card: &'static str,
    start: &'static str,
    finish: &'static str,
}

fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Night => Palette {
            bg_top: "#131a3a",
            bg_bottom: "#070b1d",
            panel: "#ffffff",
            panel_opacity: "0.05",
            text: "#f5f7ff",
            muted: "#9aa7cc",
            route: "#ffd166",
            route_under: "#ffd166",
            accent: "#7ff0c8",
            grid: "#ffffff",
            contour: "#7ff0c8",
            card: "#ffffff",
            start: "#7ff0c8",
            finish: "#ff7a90",
        },
        Theme::Paper => Palette {
            bg_top: "#fbf6ea",
            bg_bottom: "#f1e6cf",
            panel: "#7a5c2e",
            panel_opacity: "0.06",
            text: "#26221a",
            // Darkened for WCAG AA small text (>=4.5:1) even over the
            // card overlay on the darkest gradient stop: muted 5.3:1,
            // accent 5.4:1, route 5.1:1 (was 3.4 / 3.6 / 3.3:1).
            muted: "#5f5747",
            route: "#a82c1b",
            route_under: "#a82c1b",
            accent: "#126155",
            grid: "#7a5c2e",
            contour: "#126155",
            card: "#7a5c2e",
            start: "#126155",
            finish: "#a82c1b",
        },
        Theme::Dawn => Palette {
            bg_top: "#3d1d4e",
            bg_bottom: "#1d0f2b",
            panel: "#ffffff",
            panel_opacity: "0.06",
            // Contrast vs the lighter bg_top stop (measured):
            // text 13.2:1, muted 8.2:1, route 7.0:1, accent 9.8:1,
            // finish 5.7:1 — all above WCAG AA 4.5:1 for small text.
            text: "#fff5ec",
            muted: "#dcbcd0",
            route: "#ff9e64",
            route_under: "#ff9e64",
            accent: "#ffd166",
            grid: "#ffffff",
            contour: "#ff9e64",
            card: "#ffffff",
            start: "#8ef0c8",
            finish: "#ff7a90",
        },
    }
}

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Defence in depth: XML 1.0-illegal characters never reach
            // the SVG even if a caller bypasses title sanitisation.
            // (Tab/newline/carriage-return are legal XML and kept.)
            c if (c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
                || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

fn f1(v: f64) -> String {
    format!("{v:.1}")
}

struct View {
    // Map rectangle in poster pixels.
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    scale: f64, // pixels per metre
    cx_m: f64,
    cy_m: f64,
}

impl View {
    fn px(&self, mx: f64, my: f64) -> (f64, f64) {
        (
            (self.x0 + self.x1) / 2.0 + (mx - self.cx_m) * self.scale,
            (self.y0 + self.y1) / 2.0 - (my - self.cy_m) * self.scale,
        )
    }
}

fn make_view(points: &[RenderPoint]) -> (View, Vec<(f64, f64)>) {
    let proj = project(points);
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(x, y) in &proj {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    // Degenerate (straight-line) tracks still get a sane frame.
    if max_x - min_x < 100.0 {
        let c = (min_x + max_x) / 2.0;
        min_x = c - 50.0;
        max_x = c + 50.0;
    }
    if max_y - min_y < 100.0 {
        let c = (min_y + max_y) / 2.0;
        min_y = c - 50.0;
        max_y = c + 50.0;
    }
    let (x0, y0, x1, y1) = (80.0, 350.0, 1000.0, 1170.0);
    let pad = 46.0;
    let scale =
        ((x1 - x0 - 2.0 * pad) / (max_x - min_x)).min((y1 - y0 - 2.0 * pad) / (max_y - min_y));
    (
        View {
            x0,
            y0,
            x1,
            y1,
            scale,
            cx_m: (min_x + max_x) / 2.0,
            cy_m: (min_y + max_y) / 2.0,
        },
        proj,
    )
}

/// Project arbitrary lat/lon (unwrapped) into poster pixels, using the
/// same local projection as `process::project` for the trimmed points.
fn projector(points: &[RenderPoint], view: &View) -> impl Fn(f64, f64) -> (f64, f64) {
    let lat0 = points.iter().map(|p| p.lat).sum::<f64>() / points.len() as f64;
    let lon0 = points[0].lon;
    let kx = crate::process::EARTH_RADIUS_M * lat0.to_radians().cos();
    let (x0, x1, y0, y1, scale, cx, cy) = (
        view.x0, view.x1, view.y0, view.y1, view.scale, view.cx_m, view.cy_m,
    );
    move |lat: f64, lon: f64| {
        let mx = (lon - lon0).to_radians() * kx;
        let my = (lat - lat0).to_radians() * crate::process::EARTH_RADIUS_M;
        (
            (x0 + x1) / 2.0 + (mx - cx) * scale,
            (y0 + y1) / 2.0 - (my - cy) * scale,
        )
    }
}

fn route_path(points: &[RenderPoint], proj: &[(f64, f64)], view: &View) -> String {
    let mut d = String::new();
    for (i, p) in points.iter().enumerate() {
        let (x, y) = view.px(proj[i].0, proj[i].1);
        if i == 0 || p.segment != points[i - 1].segment {
            d.push_str(&format!("M{} {}", f1(x), f1(y)));
        } else {
            d.push_str(&format!("L{} {}", f1(x), f1(y)));
        }
    }
    d
}

/// Fixed decorative contour blobs (deterministic; not terrain).
fn decorative_contours(pal: &Palette) -> String {
    let mut out = String::new();
    let blobs: [(f64, f64, f64, f64); 2] = [(960.0, 240.0, 300.0, 0.7), (90.0, 1560.0, 340.0, 2.1)];
    for (cx, cy, base_r, phase) in blobs {
        for ring in 0..5 {
            let r = base_r * (0.35 + 0.18 * ring as f64);
            let mut d = String::new();
            let steps = 48;
            for i in 0..=steps {
                let t = i as f64 / steps as f64 * std::f64::consts::TAU;
                let wobble = 1.0 + 0.16 * (3.0 * t + phase).sin() + 0.07 * (5.0 * t - phase).cos();
                let x = cx + r * wobble * t.cos();
                let y = cy + r * 0.78 * wobble * t.sin();
                d.push_str(&format!(
                    "{}{} {}",
                    if i == 0 { "M" } else { "L" },
                    f1(x),
                    f1(y)
                ));
            }
            d.push('Z');
            out.push_str(&format!(
                "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"0.13\" stroke-width=\"2\"/>",
                pal.contour
            ));
        }
    }
    out
}

fn fmt_duration(total_s: f64) -> String {
    let s = total_s.round() as i64;
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

fn fmt_pace(s_per_km: f64) -> String {
    let s = s_per_km.round() as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Rough advance width of one character, in em, for the poster font
/// stack. Character count alone overflows the poster for CJK titles:
/// 18 full-width glyphs at the old 66 px size span ~1188 px on a
/// 1080 px poster. Full-width ranges count 1 em, combining marks 0,
/// and Latin text uses a conservative average (bold face).
fn char_width_em(c: char) -> f64 {
    let cp = c as u32;
    match cp {
        // Combining diacritical marks: no advance of their own.
        0x0300..=0x036F => 0.0,
        // CJK, kana, hangul, full-width forms, emoji presentation.
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD => 1.0,
        _ if c == ' ' => 0.32,
        _ if matches!(
            c,
            'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | '…'
        ) =>
        {
            0.32
        }
        _ if c.is_ascii_uppercase() || c.is_ascii_digit() => 0.64,
        _ if c.is_ascii() => 0.56,
        _ => 0.60,
    }
}

/// Pick the largest title size whose estimated width fits the header
/// (x=80, right margin 80 → 920 px); truncate with an ellipsis only
/// when even the smallest size cannot fit the whole title.
fn title_layout(title: &str) -> (String, u32) {
    const MAX_W: f64 = 920.0;
    const SIZES: [u32; 7] = [66, 60, 54, 48, 44, 40, 36];
    let width_em: f64 = title.chars().map(char_width_em).sum();
    for size in SIZES {
        if width_em * f64::from(size) <= MAX_W {
            return (title.to_string(), size);
        }
    }
    let size = SIZES[SIZES.len() - 1];
    let budget = MAX_W / f64::from(size) - char_width_em('…');
    let mut used = 0.0;
    let mut s = String::new();
    for c in title.chars() {
        let w = char_width_em(c);
        if used + w > budget {
            break;
        }
        used += w;
        s.push(c);
    }
    s.push('…');
    (s, size)
}

pub fn render_svg(
    processed: &Processed,
    title: &str,
    theme: Theme,
    units: Units,
    duration_s: f64,
    animated: bool,
    lang: Lang,
) -> String {
    let zh = lang.is_zh();
    let pal = palette(theme);
    let stats = &processed.stats;
    let (view, proj) = make_view(&processed.simplified);
    let to_px = projector(&processed.trimmed, &view);
    let path_d = route_path(&processed.simplified, &proj, &view);
    let (display_title, title_size) = title_layout(title);
    let draw_frac = 0.85_f64;

    // The poster must only claim a privacy trim that actually
    // happened: with --trim-m 0 the full route (true start/finish
    // included) is drawn, and both the subtitle and the <desc> say so.
    let (desc, subtitle) = match (processed.trim_m > 0.0, zh) {
        (true, false) => (
            "Route poster. Start and finish are privacy-trimmed. Contour shapes are decorative, not terrain.",
            if processed.closed_loop {
                "LOOP ROUTE · PRIVACY-TRIMMED START/FINISH"
            } else {
                "PRIVACY-TRIMMED START/FINISH"
            },
        ),
        (false, false) => (
            "Route poster. Full route shown; no privacy trim applied. Contour shapes are decorative, not terrain.",
            if processed.closed_loop {
                "LOOP · FULL ROUTE·NO PRIVACY TRIM"
            } else {
                "FULL ROUTE·NO PRIVACY TRIM"
            },
        ),
        (true, true) => (
            "路线海报。起点与终点已做隐私裁切。等高线形状为装饰，非真实地形。",
            if processed.closed_loop {
                "环线 · 起终点已隐私裁切"
            } else {
                "起终点已隐私裁切"
            },
        ),
        (false, true) => (
            "路线海报。显示完整路线，未做隐私裁切。等高线形状为装饰，非真实地形。",
            if processed.closed_loop {
                "环线 · 完整路线·未隐私裁切"
            } else {
                "完整路线·未隐私裁切"
            },
        ),
    };

    let mut svg = String::with_capacity(64 * 1024);
    svg.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1080\" height=\"1920\" viewBox=\"0 0 1080 1920\" role=\"img\" data-decorative-contours=\"true\">\n<title>{}</title>\n<desc>{desc}</desc>\n",
        xml_escape(title)
    ));
    svg.push_str(&format!(
        "<defs><linearGradient id=\"bg\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient><clipPath id=\"mapclip\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"36\"/></clipPath></defs>\n",
        pal.bg_top,
        pal.bg_bottom,
        f1(view.x0),
        f1(view.y0),
        f1(view.x1 - view.x0),
        f1(view.y1 - view.y0)
    ));
    if animated {
        svg.push_str(&format!(
            "<style>.route-draw{{stroke-dasharray:1000;stroke-dashoffset:1000;animation:draw {duration_s:.2}s linear infinite}}@keyframes draw{{0%{{stroke-dashoffset:1000}}85%{{stroke-dashoffset:0}}100%{{stroke-dashoffset:0}}}}@media (prefers-reduced-motion: reduce){{.route-draw{{animation:none;stroke-dashoffset:0}}}}</style>\n"
        ));
    }
    svg.push_str(
        "<rect x=\"0\" y=\"0\" width=\"1080\" height=\"1920\" fill=\"url(#bg)\"/>\n<g font-family=\"-apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', Arial, sans-serif\">\n",
    );
    svg.push_str(&decorative_contours(&pal));

    // Header.
    svg.push_str(&format!(
        "<text x=\"80\" y=\"128\" font-size=\"30\" letter-spacing=\"6\" fill=\"{}\">{}</text>\n",
        pal.muted,
        if zh { "路线海报" } else { "ROUTE POSTER" }
    ));
    svg.push_str(&format!(
        "<text x=\"80\" y=\"{}\" font-size=\"{title_size}\" font-weight=\"700\" fill=\"{}\">{}</text>\n",
        128 + title_size + 26,
        pal.text,
        xml_escape(&display_title)
    ));
    svg.push_str(&format!(
        "<text x=\"80\" y=\"300\" font-size=\"27\" letter-spacing=\"3\" fill=\"{}\">{subtitle}</text>\n",
        pal.accent
    ));

    // Map panel, grid, route.
    svg.push_str(&format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"36\" fill=\"{}\" fill-opacity=\"{}\"/>\n",
        f1(view.x0),
        f1(view.y0),
        f1(view.x1 - view.x0),
        f1(view.y1 - view.y0),
        pal.panel,
        pal.panel_opacity
    ));
    svg.push_str("<g clip-path=\"url(#mapclip)\">");
    let mut gx = view.x0 + 92.0;
    while gx < view.x1 {
        svg.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-opacity=\"0.07\" stroke-width=\"1\"/>",
            f1(gx), f1(view.y0), f1(gx), f1(view.y1), pal.grid
        ));
        gx += 92.0;
    }
    let mut gy = view.y0 + 92.0;
    while gy < view.y1 {
        svg.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-opacity=\"0.07\" stroke-width=\"1\"/>",
            f1(view.x0), f1(gy), f1(view.x1), f1(gy), pal.grid
        ));
        gy += 92.0;
    }
    // Route underlay + main stroke.
    svg.push_str(&format!(
        "<path d=\"{path_d}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"0.22\" stroke-width=\"17\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
        pal.route_under
    ));
    if animated {
        svg.push_str(&format!(
            "<path d=\"{path_d}\" fill=\"none\" stroke=\"{}\" stroke-opacity=\"0.28\" stroke-width=\"7\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
            pal.route
        ));
        svg.push_str(&format!(
            "<path class=\"route-draw\" pathLength=\"1000\" d=\"{path_d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"7\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
            pal.route
        ));
    } else {
        svg.push_str(&format!(
            "<path d=\"{path_d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"7\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
            pal.route
        ));
    }

    // Distance markers along the trimmed route, every kilometre
    // (metric) or every mile (imperial), stepped up on long routes.
    let trimmed_units = units.distance(processed.trimmed_distance_m);
    let step = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0]
        .into_iter()
        .find(|s| trimmed_units / s <= 20.0)
        .unwrap_or(200.0);
    let mut mark = step;
    while mark < trimmed_units {
        let target = mark * units.marker_unit_m();
        if let Some(p) = point_at_distance(&processed.trimmed, target) {
            let (x, y) = to_px(p.0, p.1);
            svg.push_str(&format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"15\" fill=\"{}\" fill-opacity=\"0.9\"/><text x=\"{}\" y=\"{}\" font-size=\"19\" font-weight=\"700\" text-anchor=\"middle\" fill=\"{}\">{}</text>",
                f1(x), f1(y), pal.accent, f1(x), f1(y + 7.0), pal.bg_bottom,
                mark as i64
            ));
        }
        mark += step;
    }

    // Pause markers (compressed on the animation timeline).
    for pause in processed.pauses.iter().take(20) {
        let (x, y) = to_px(pause.lat, pause.lon);
        svg.push_str(&format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"11\" fill=\"none\" stroke=\"{}\" stroke-width=\"4\"><title>Pause {}</title></circle>",
            f1(x), f1(y), pal.muted, xml_escape(&fmt_duration(pause.duration_s))
        ));
    }

    // Start / finish markers (of the drawn route: the trimmed ends, or
    // the true ends when trim is 0). Labels sit right
    // of the marker, but flip to its left (end-anchored) when they would
    // cross the map card's right edge (x=1000) and be clipped.
    if let (Some(first), Some(last)) = (processed.trimmed.first(), processed.trimmed.last()) {
        let (sx, sy) = to_px(first.lat, first.lon);
        let (fx, fy) = to_px(last.lat, last.lon);
        // Estimated bold 22px label widths, with margin.
        let label_pos = |x: f64, width: f64| -> (f64, &'static str) {
            if x + 22.0 + width > view.x1 - 8.0 {
                (x - 22.0, "end")
            } else {
                (x + 22.0, "start")
            }
        };
        let (slx, s_anchor) = label_pos(sx, 82.0);
        let (flx, f_anchor) = label_pos(fx, 90.0);
        svg.push_str(&format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"14\" fill=\"{}\" stroke=\"{}\" stroke-width=\"5\"/><text x=\"{}\" y=\"{}\" font-size=\"22\" font-weight=\"700\" text-anchor=\"{s_anchor}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"4\" paint-order=\"stroke\">{}</text>",
            f1(sx), f1(sy), pal.start, pal.bg_bottom, f1(slx), f1(sy - 16.0), pal.text, pal.bg_bottom,
            if zh { "起点" } else { "START" }
        ));
        svg.push_str(&format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"14\" fill=\"{}\" stroke=\"{}\" stroke-width=\"5\"/><text x=\"{}\" y=\"{}\" font-size=\"22\" font-weight=\"700\" text-anchor=\"{f_anchor}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"4\" paint-order=\"stroke\">{}</text>",
            f1(fx), f1(fy), pal.finish, pal.bg_bottom, f1(flx), f1(fy + 34.0), pal.text, pal.bg_bottom,
            if zh { "终点" } else { "FINISH" }
        ));
    }

    // Moving dot (SMIL, equal-time / equal-distance samples).
    if animated {
        let n = processed.samples.len();
        let mut key_points = String::new();
        let mut key_times = String::new();
        for (i, s) in processed.samples.iter().enumerate() {
            if i > 0 {
                key_points.push(';');
                key_times.push(';');
            }
            key_points.push_str(&format!("{:.6}", s.path_fraction));
            key_times.push_str(&format!("{:.6}", draw_frac * i as f64 / (n - 1) as f64));
        }
        key_points.push_str(";1");
        key_times.push_str(";1");
        svg.push_str(&format!(
            "<circle r=\"16\" fill=\"{}\" stroke=\"{}\" stroke-width=\"6\"><animateMotion dur=\"{duration_s:.2}s\" repeatCount=\"indefinite\" calcMode=\"linear\" path=\"{path_d}\" keyPoints=\"{key_points}\" keyTimes=\"{key_times}\"/></circle>",
            pal.accent, pal.bg_bottom
        ));
    }
    svg.push_str("</g>\n");

    // North arrow + scale bar.
    svg.push_str(&format!(
        "<g transform=\"translate(946 424)\"><path d=\"M0 -26 L11 14 L0 5 L-11 14 Z\" fill=\"{}\"/><text x=\"0\" y=\"44\" font-size=\"24\" font-weight=\"700\" text-anchor=\"middle\" fill=\"{}\">N</text></g>\n",
        pal.accent, pal.text
    ));
    // Scale bar candidates as (metres, label), ascending, in the
    // display unit system so the printed length is a round number
    // in that system (never a converted approximation).
    let nice: Vec<(f64, String)> = match units {
        Units::Metric => [
            100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 20000.0, 50000.0,
        ]
        .into_iter()
        .map(|m| {
            let label = if m >= 1000.0 {
                format!("{} km", (m / 1000.0) as i64)
            } else {
                format!("{} m", m as i64)
            };
            (m, label)
        })
        .collect(),
        Units::Imperial => [
            (100.0, "100 ft"),
            (200.0, "200 ft"),
            (500.0, "500 ft"),
            (1000.0, "1000 ft"),
            (2000.0, "2000 ft"),
        ]
        .into_iter()
        .map(|(ft, label)| (ft / FT_PER_M, label.to_string()))
        .chain(
            [
                (0.5, "0.5 mi"),
                (1.0, "1 mi"),
                (2.0, "2 mi"),
                (5.0, "5 mi"),
                (10.0, "10 mi"),
                (20.0, "20 mi"),
            ]
            .into_iter()
            .map(|(mi, label)| (mi * M_PER_MILE, label.to_string())),
        )
        .collect(),
    };
    if let Some((bar_m, label)) = nice.into_iter().find(|(m, _)| {
        let px = m * view.scale;
        (90.0..=280.0).contains(&px)
    }) {
        let bar_px = bar_m * view.scale;
        svg.push_str(&format!(
            "<g stroke=\"{}\" stroke-width=\"4\"><line x1=\"116\" y1=\"1128\" x2=\"{}\" y2=\"1128\"/></g><text x=\"116\" y=\"1108\" font-size=\"22\" fill=\"{}\">{label}</text>\n",
            pal.muted,
            f1(116.0 + bar_px),
            pal.muted
        ));
    }

    // Elevation profile.
    svg.push_str(&elevation_profile(
        processed, &pal, units, duration_s, animated, draw_frac, lang,
    ));

    // Data cards (full-track statistics).
    let distance_display = units.distance(stats.distance_m);
    let distance_value = if distance_display >= 100.0 {
        format!("{distance_display:.1}")
    } else {
        format!("{distance_display:.2}")
    };
    // Pace converts exactly: s/mile = s/km * km-per-mile.
    let pace_display = stats.pace_s_per_km.map(|p| match units {
        Units::Metric => p,
        Units::Imperial => p * (M_PER_MILE / 1000.0),
    });
    let cards: [(&str, String, &str); 4] = [
        (
            if zh { "距离" } else { "DISTANCE" },
            distance_value,
            units.distance_label(),
        ),
        (
            if zh { "配速" } else { "PACE" },
            pace_display.map_or("—".to_string(), fmt_pace),
            match units {
                Units::Metric => "/km",
                Units::Imperial => "/mi",
            },
        ),
        (
            if zh { "累计爬升" } else { "ELEV GAIN" },
            stats.elevation_gain_m.map_or("—".to_string(), |g| {
                format!("{}", units.elevation(g).round() as i64)
            }),
            units.elevation_label(),
        ),
        (
            // Unknown moving time is "--", never the total duration
            // dressed up as moving time.
            if zh { "移动时间" } else { "MOVING TIME" },
            stats
                .moving_duration_s
                .map_or("--".to_string(), fmt_duration),
            "",
        ),
    ];
    for (i, (label, value, unit)) in cards.iter().enumerate() {
        let cx = 80.0 + (i % 2) as f64 * 475.0;
        let cy = 1524.0 + (i / 2) as f64 * 166.0;
        svg.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"445\" height=\"146\" rx=\"28\" fill=\"{}\" fill-opacity=\"0.07\"/>",
            f1(cx), f1(cy), pal.card
        ));
        svg.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"24\" letter-spacing=\"3\" fill=\"{}\">{label}</text>",
            f1(cx + 34.0),
            f1(cy + 48.0),
            pal.muted
        ));
        svg.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"58\" font-weight=\"700\" fill=\"{}\">{}<tspan font-size=\"30\" fill=\"{}\"> {unit}</tspan></text>",
            f1(cx + 34.0),
            f1(cy + 118.0),
            pal.text,
            xml_escape(value),
            pal.muted
        ));
    }

    svg.push_str(&format!(
        "<text x=\"80\" y=\"1884\" font-size=\"23\" fill=\"{}\">{}</text>\n</g>\n</svg>\n",
        pal.muted,
        if zh {
            "离线海报 · 等高线为装饰，非真实地形 · routeposter"
        } else {
            "Offline poster · contours are decorative, not terrain · routeposter"
        }
    ));
    svg
}

fn point_at_distance(points: &[RenderPoint], target_m: f64) -> Option<(f64, f64)> {
    for w in points.windows(2) {
        if w[0].dist_m <= target_m && target_m <= w[1].dist_m && w[1].dist_m > w[0].dist_m {
            let frac = (target_m - w[0].dist_m) / (w[1].dist_m - w[0].dist_m);
            return Some((
                w[0].lat + (w[1].lat - w[0].lat) * frac,
                w[0].lon + (w[1].lon - w[0].lon) * frac,
            ));
        }
    }
    None
}

fn elevation_at_distance(points: &[RenderPoint], target_m: f64) -> Option<f64> {
    // Nearest sample with elevation, interpolated between neighbours.
    let mut prev: Option<&RenderPoint> = None;
    for p in points {
        if p.ele.is_some() {
            if p.dist_m >= target_m {
                if let (Some(a), Some(ea), Some(eb)) = (prev, prev.and_then(|q| q.ele), p.ele) {
                    if p.dist_m > a.dist_m {
                        let frac = (target_m - a.dist_m) / (p.dist_m - a.dist_m);
                        return Some(ea + (eb - ea) * frac.clamp(0.0, 1.0));
                    }
                }
                return p.ele;
            }
            prev = Some(p);
        }
    }
    prev.and_then(|p| p.ele)
}

fn elevation_profile(
    processed: &Processed,
    pal: &Palette,
    units: Units,
    duration_s: f64,
    animated: bool,
    draw_frac: f64,
    lang: Lang,
) -> String {
    let zh = lang.is_zh();
    let (x0, y0, x1, y1) = (80.0, 1210.0, 1000.0, 1484.0);
    // Plot top sits well below the header row so the peak label above
    // the profile never collides with the ELEVATION title.
    let (px0, py0, px1, py1) = (x0 + 36.0, y0 + 92.0, x1 - 36.0, y1 - 44.0);
    let mut out = String::new();
    out.push_str(&format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"28\" fill=\"{}\" fill-opacity=\"0.07\"/>",
        f1(x0), f1(y0), f1(x1 - x0), f1(y1 - y0), pal.card
    ));
    out.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" font-size=\"24\" letter-spacing=\"3\" fill=\"{}\">{}</text>",
        f1(x0 + 36.0),
        f1(y0 + 46.0),
        pal.muted,
        if zh { "海拔剖面" } else { "ELEVATION" }
    ));
    // Distance badges count from the trimmed START, while the DISTANCE
    // card is the full track; state the shown (trimmed) length so the
    // last badge and the card reconcile instead of looking short.
    if processed.trimmed_distance_m > 0.0 {
        let shown_units = units.distance(processed.trimmed_distance_m);
        let shown = if shown_units >= 100.0 {
            format!("{shown_units:.1}")
        } else {
            format!("{shown_units:.2}")
        };
        let shown_label = match (units, zh) {
            (Units::Metric, false) => "KM SHOWN",
            (Units::Imperial, false) => "MI SHOWN",
            (Units::Metric, true) => "公里（图中）",
            (Units::Imperial, true) => "英里（图中）",
        };
        out.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"23\" letter-spacing=\"2\" text-anchor=\"end\" fill=\"{}\">{shown} {shown_label}</text>",
            f1(x1 - 36.0),
            f1(y0 + 46.0),
            pal.muted
        ));
    }
    let has_ele = processed.trimmed.iter().any(|p| p.ele.is_some());
    if !has_ele || processed.trimmed_distance_m <= 0.0 {
        out.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"3\" stroke-dasharray=\"10 10\"/><text x=\"540\" y=\"{}\" font-size=\"28\" text-anchor=\"middle\" fill=\"{}\">{}</text>",
            f1(px0), f1((py0 + py1) / 2.0), f1(px1), f1((py0 + py1) / 2.0), pal.muted,
            f1((py0 + py1) / 2.0 - 22.0), pal.muted,
            if zh { "海拔数据不可用" } else { "Elevation unavailable" }
        ));
        return out;
    }
    let samples_n = 240usize;
    let mut values: Vec<f64> = Vec::with_capacity(samples_n);
    for i in 0..samples_n {
        let d = processed.trimmed_distance_m * i as f64 / (samples_n - 1) as f64;
        values.push(elevation_at_distance(&processed.trimmed, d).unwrap_or(0.0));
    }
    let min_e = values.iter().copied().reduce(f64::min).unwrap_or(0.0);
    let max_e = values.iter().copied().reduce(f64::max).unwrap_or(0.0);
    let span = (max_e - min_e).max(10.0);
    let lo = min_e - span * 0.12;
    let hi = max_e + span * 0.12;
    let xy = |i: usize, e: f64| -> (f64, f64) {
        (
            px0 + (px1 - px0) * i as f64 / (samples_n - 1) as f64,
            py1 - (py1 - py0) * (e - lo) / (hi - lo),
        )
    };
    let mut line = String::new();
    for (i, e) in values.iter().enumerate() {
        let (x, y) = xy(i, *e);
        line.push_str(&format!(
            "{}{} {}",
            if i == 0 { "M" } else { "L" },
            f1(x),
            f1(y)
        ));
    }
    out.push_str(&format!(
        "<path d=\"{line}L{} {}L{} {}Z\" fill=\"{}\" fill-opacity=\"0.18\"/>",
        f1(px1),
        f1(py1),
        f1(px0),
        f1(py1),
        pal.accent
    ));
    out.push_str(&format!(
        "<path d=\"{line}\" fill=\"none\" stroke=\"{}\" stroke-width=\"4\" stroke-linejoin=\"round\"/>",
        pal.accent
    ));
    // Peak value above the highest point (not stacked under the title),
    // horizontally clamped inside the panel; minimum at bottom right.
    let peak_i = values
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map_or(0, |(i, _)| i);
    let (peak_x, peak_y) = xy(peak_i, max_e);
    let peak_label_x = peak_x.clamp(px0 + 44.0, px1 - 44.0);
    out.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" font-size=\"23\" font-weight=\"700\" text-anchor=\"middle\" fill=\"{}\" stroke=\"{}\" stroke-width=\"4\" paint-order=\"stroke\">{} {}</text><text x=\"{}\" y=\"{}\" font-size=\"23\" text-anchor=\"end\" fill=\"{}\">{} {}</text>",
        f1(peak_label_x), f1(peak_y - 14.0), pal.muted, pal.bg_bottom,
        units.elevation(max_e).round() as i64, units.elevation_label(),
        f1(px1), f1(py1 + 34.0), pal.muted,
        units.elevation(min_e).round() as i64, units.elevation_label()
    ));
    // Sync indicator following the animation samples.
    let ele_to_y = |e: f64| py1 - (py1 - py0) * (e - lo) / (hi - lo);
    if animated {
        let n = processed.samples.len();
        let mut cx_values = String::new();
        let mut cy_values = String::new();
        let mut key_times = String::new();
        for (i, s) in processed.samples.iter().enumerate() {
            if i > 0 {
                cx_values.push(';');
                cy_values.push(';');
                key_times.push(';');
            }
            let frac = if processed.trimmed_distance_m > 0.0 {
                (s.dist_m / processed.trimmed_distance_m).clamp(0.0, 1.0)
            } else {
                0.0
            };
            cx_values.push_str(&f1(px0 + (px1 - px0) * frac));
            let e = s
                .ele
                .or_else(|| elevation_at_distance(&processed.trimmed, s.dist_m))
                .unwrap_or(min_e);
            cy_values.push_str(&f1(ele_to_y(e.clamp(lo, hi))));
            key_times.push_str(&format!("{:.6}", draw_frac * i as f64 / (n - 1) as f64));
        }
        let last_x = f1(px1);
        let last_e = processed
            .samples
            .last()
            .and_then(|s| s.ele)
            .unwrap_or(max_e);
        cx_values.push_str(&format!(";{last_x}"));
        cy_values.push_str(&format!(";{}", f1(ele_to_y(last_e.clamp(lo, hi)))));
        key_times.push_str(";1");
        out.push_str(&format!(
            "<circle r=\"11\" fill=\"{}\" stroke=\"{}\" stroke-width=\"5\"><animate attributeName=\"cx\" dur=\"{duration_s:.2}s\" repeatCount=\"indefinite\" calcMode=\"linear\" values=\"{cx_values}\" keyTimes=\"{key_times}\"/><animate attributeName=\"cy\" dur=\"{duration_s:.2}s\" repeatCount=\"indefinite\" calcMode=\"linear\" values=\"{cy_values}\" keyTimes=\"{key_times}\"/></circle>",
            pal.route, pal.bg_bottom
        ));
    } else {
        let e = *values.last().unwrap_or(&min_e);
        out.push_str(&format!(
            "<circle cx=\"{}\" cy=\"{}\" r=\"11\" fill=\"{}\" stroke=\"{}\" stroke-width=\"5\"/>",
            f1(px1),
            f1(ele_to_y(e)),
            pal.route,
            pal.bg_bottom
        ));
    }
    out
}
