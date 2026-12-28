//! MCP server over stdio: newline-delimited JSON-RPC 2.0.
//!
//! One tool, `route_poster`. Notifications (messages without an `id`)
//! are never answered and never executed. Tool failures come back as
//! `isError` results. A line that is not valid UTF-8 or not valid JSON
//! gets a parse-error reply and the server keeps running. Only the
//! requested output paths (or their documented defaults next to the
//! input) are ever written.

use crate::cli::{default_outputs, generate_files};
use crate::i18n::{localize, Lang};
use crate::json::{self, Value};
use crate::render::{Theme, Units};
use crate::{Error, Options, Result, VERSION};
use std::io::{BufRead, Read, Write};
use std::path::PathBuf;

const SUPPORTED_PROTOCOLS: [&str; 2] = ["2025-03-26", "2024-11-05"];

fn obj(pairs: Vec<(&str, Value)>) -> Value {
    Value::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn respond(out: &mut impl Write, id: Value, result: Value) {
    let msg = obj(vec![
        ("jsonrpc", Value::Str("2.0".to_string())),
        ("id", id),
        ("result", result),
    ]);
    let _ = writeln!(out, "{}", json::to_string_compact(&msg));
    let _ = out.flush();
}

fn respond_error(out: &mut impl Write, id: Value, code: i64, message: &str) {
    let msg = obj(vec![
        ("jsonrpc", Value::Str("2.0".to_string())),
        ("id", id),
        (
            "error",
            obj(vec![
                ("code", json::num(code as f64)),
                ("message", Value::Str(message.to_string())),
            ]),
        ),
    ]);
    let _ = writeln!(out, "{}", json::to_string_compact(&msg));
    let _ = out.flush();
}

fn tool_schema() -> Value {
    let prop = |ty: &str, desc: &str| {
        obj(vec![
            ("type", Value::Str(ty.to_string())),
            ("description", Value::Str(desc.to_string())),
        ])
    };
    obj(vec![
        ("name", Value::Str("route_poster".to_string())),
        (
            "description",
            Value::Str(
                "把 GPX 轨迹做成 1080x1920 竖屏动画 SVG 路线海报 + 静态 SVG（lang=\"zh\" 时海报标签与错误信息为中文）。Turn a GPX track into a 1080x1920 vertical animated SVG route poster plus a static SVG. \
                 Start and finish are privacy-trimmed (default 500 m each; trim_m 0 renders the full \
                 route, labelled untrimmed) before rendering; statistics use \
                 the full cleaned track. Fully offline, no map tiles. Returns the JSON manifest (never raw \
                 coordinates). Defaults: output_path = input suffix replaced by .poster.svg, static_path = \
                 input suffix replaced by .poster-static.svg."
                    .to_string(),
            ),
        ),
        (
            "inputSchema",
            obj(vec![
                ("type", Value::Str("object".to_string())),
                (
                    "properties",
                    obj(vec![
                        ("input_path", prop("string", "Path to the input .gpx file")),
                        ("output_path", prop("string", "Animated poster .svg path (default: <input>.poster.svg)")),
                        ("static_path", prop("string", "Static poster .svg path (default: <input>.poster-static.svg)")),
                        ("title", prop("string", "Poster title (default: track/metadata name)")),
                        ("trim_m", prop("number", "Privacy trim in metres from both ends, 0-100000 (default 500)")),
                        ("duration_s", prop("number", "Animation loop seconds, 1-120 (default 12)")),
                        ("theme", prop("string", "\"night\" (default), \"paper\" or \"dawn\"")),
                        ("units", prop("string", "\"metric\" (default: km, /km pace, m) or \"imperial\" (mi, /mi pace, ft) poster display units")),
                        ("lang", prop("string", "\"zh\" or \"en\" (default \"en\"): poster label + error language / 海报标签与错误信息语言")),
                    ]),
                ),
                (
                    "required",
                    Value::Arr(vec![Value::Str("input_path".to_string())]),
                ),
                ("additionalProperties", Value::Bool(false)),
            ]),
        ),
    ])
}

fn tool_error(message: &str) -> Value {
    obj(vec![
        (
            "content",
            Value::Arr(vec![obj(vec![
                ("type", Value::Str("text".to_string())),
                ("text", Value::Str(message.to_string())),
            ])]),
        ),
        ("isError", Value::Bool(true)),
    ])
}

fn call_route_poster(arguments: &Value) -> Value {
    let lang = arguments
        .get("lang")
        .and_then(Value::as_str)
        .and_then(Lang::parse)
        .unwrap_or(Lang::En);
    match call_route_poster_inner(arguments) {
        Ok(manifest) => obj(vec![
            (
                "content",
                Value::Arr(vec![obj(vec![
                    ("type", Value::Str("text".to_string())),
                    ("text", Value::Str(json::to_string_pretty(&manifest))),
                ])]),
            ),
            ("structuredContent", manifest),
            ("isError", Value::Bool(false)),
        ]),
        Err(e) => tool_error(&localize(lang, &e.0)),
    }
}

fn call_route_poster_inner(arguments: &Value) -> Result<Value> {
    let pairs = match arguments {
        Value::Obj(pairs) => pairs,
        _ => return Err(Error::new("route_poster arguments must be an object")),
    };
    const KNOWN: [&str; 9] = [
        "input_path",
        "output_path",
        "static_path",
        "title",
        "trim_m",
        "duration_s",
        "theme",
        "units",
        "lang",
    ];
    for (key, _) in pairs {
        if !KNOWN.contains(&key.as_str()) {
            return Err(Error::new(format!("unknown argument: {key}")));
        }
    }
    let get_string = |key: &str| -> Result<Option<String>> {
        match arguments.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Str(s)) => Ok(Some(s.clone())),
            Some(_) => Err(Error::new(format!("{key} must be a string"))),
        }
    };
    let get_number = |key: &str| -> Result<Option<f64>> {
        match arguments.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Num(n)) => Ok(Some(*n)),
            Some(_) => Err(Error::new(format!("{key} must be a number"))),
        }
    };
    let input_path = get_string("input_path")?
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::new("input_path is required"))?;
    let input = PathBuf::from(&input_path);
    let (default_out, default_static) = default_outputs(&input);
    let output = get_string("output_path")?
        .map(PathBuf::from)
        .unwrap_or(default_out);
    let static_output = get_string("static_path")?
        .map(PathBuf::from)
        .unwrap_or(default_static);
    let defaults = Options::default();
    let opts = Options {
        title: get_string("title")?,
        theme: match get_string("theme")? {
            Some(theme) => Theme::parse(&theme)?,
            None => defaults.theme,
        },
        units: match get_string("units")? {
            Some(units) => Units::parse(&units)?,
            None => defaults.units,
        },
        trim_m: get_number("trim_m")?.unwrap_or(defaults.trim_m),
        duration_s: get_number("duration_s")?.unwrap_or(defaults.duration_s),
        lang: match get_string("lang")? {
            Some(lang) => {
                Lang::parse(&lang).ok_or_else(|| Error::new("lang must be 'zh' or 'en'"))?
            }
            None => defaults.lang,
        },
    };
    let generated = generate_files(&input, &output, &static_output, &opts)?;
    Ok(generated.manifest)
}

fn handle(request: &Value, out: &mut impl Write) {
    // Notifications have no id: never reply, never execute.
    let id = match request.get("id") {
        Some(id) => id.clone(),
        None => return,
    };
    if request.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        respond_error(out, id, -32600, "invalid request: jsonrpc must be \"2.0\"");
        return;
    }
    let method = match request.get("method").and_then(Value::as_str) {
        Some(m) => m.to_string(),
        None => {
            respond_error(out, id, -32600, "invalid request: missing method");
            return;
        }
    };
    match method.as_str() {
        "initialize" => {
            let requested = request
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let version = if SUPPORTED_PROTOCOLS.contains(&requested) {
                requested
            } else {
                SUPPORTED_PROTOCOLS[0]
            };
            respond(
                out,
                id,
                obj(vec![
                    ("protocolVersion", Value::Str(version.to_string())),
                    ("capabilities", obj(vec![("tools", obj(vec![]))])),
                    (
                        "serverInfo",
                        obj(vec![
                            ("name", Value::Str("routeposter".to_string())),
                            ("version", Value::Str(VERSION.to_string())),
                        ]),
                    ),
                ]),
            );
        }
        "ping" => respond(out, id, obj(vec![])),
        "tools/list" => respond(
            out,
            id,
            obj(vec![("tools", Value::Arr(vec![tool_schema()]))]),
        ),
        "tools/call" => {
            let params = request.get("params").cloned().unwrap_or(Value::Null);
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            if name != "route_poster" {
                respond(out, id, tool_error(&format!("unknown tool: {name}")));
                return;
            }
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| obj(vec![]));
            respond(out, id, call_route_poster(&arguments));
        }
        _ => respond_error(out, id, -32601, &format!("method not found: {method}")),
    }
}

/// Run the stdio MCP server until EOF. Returns exit code 0.
pub fn run_stdio() -> i32 {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = stdin.lock();
    let mut out = stdout.lock();
    let mut line: Vec<u8> = Vec::new();
    loop {
        line.clear();
        // Read raw bytes so invalid UTF-8 cannot kill the process.
        let mut limited = (&mut reader).take(4 * 1024 * 1024 + 1);
        match limited.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        if line.len() > 4 * 1024 * 1024 {
            respond_error(
                &mut out,
                Value::Null,
                -32700,
                "parse error: message too large",
            );
            continue;
        }
        let text = match std::str::from_utf8(&line) {
            Ok(t) => t.trim(),
            Err(_) => {
                respond_error(&mut out, Value::Null, -32700, "parse error: invalid UTF-8");
                continue;
            }
        };
        if text.is_empty() {
            continue;
        }
        match json::parse(text) {
            Ok(value @ Value::Obj(_)) => handle(&value, &mut out),
            Ok(_) => respond_error(
                &mut out,
                Value::Null,
                -32600,
                "invalid request: expected a JSON-RPC object",
            ),
            Err(e) => respond_error(&mut out, Value::Null, -32700, &format!("parse error: {e}")),
        }
    }
    0
}
