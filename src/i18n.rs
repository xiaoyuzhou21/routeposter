//! Interface language: `--lang zh|en` explicitly (any position,
//! including next to `--help`), otherwise the locale (`LC_ALL` >
//! `LC_MESSAGES` > `LANG`; the first non-empty value containing `zh`
//! means Chinese, anything else English). Help, the human summary,
//! errors, theme descriptions and poster labels follow the selected
//! language; JSON manifest field names and warning codes stay English
//! for stable machine consumption.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    /// Parse an explicit `--lang` value: `zh`, `zh-CN`, `zh_CN.UTF-8`, `en`, …
    pub fn parse(value: &str) -> Option<Lang> {
        let v = value.trim().to_ascii_lowercase();
        if v == "zh" || v.starts_with("zh-") || v.starts_with("zh_") {
            Some(Lang::Zh)
        } else if v == "en" || v.starts_with("en-") || v.starts_with("en_") {
            Some(Lang::En)
        } else {
            None
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::Zh => "zh",
            Lang::En => "en",
        }
    }

    /// Locale detection from the environment, POSIX precedence:
    /// the first non-empty of LC_ALL, LC_MESSAGES, LANG decides.
    pub fn from_env() -> Lang {
        let get = |k: &str| std::env::var(k).ok();
        Self::detect(
            get("LC_ALL").as_deref(),
            get("LC_MESSAGES").as_deref(),
            get("LANG").as_deref(),
        )
    }

    pub fn detect(lc_all: Option<&str>, lc_messages: Option<&str>, lang: Option<&str>) -> Lang {
        for v in [lc_all, lc_messages, lang].into_iter().flatten() {
            let v = v.trim();
            if !v.is_empty() {
                return if v.to_ascii_lowercase().contains("zh") {
                    Lang::Zh
                } else {
                    Lang::En
                };
            }
        }
        Lang::En
    }

    pub fn is_zh(self) -> bool {
        self == Lang::Zh
    }
}

/// Extract `--lang zh|en` / `--lang=zh` from anywhere in the argument
/// list. Returns the resolved language (explicit wins over locale)
/// and the remaining arguments. On error returns the message already
/// rendered in the best-known language (locale, since the explicit
/// value itself is what is wrong).
pub fn extract_lang(args: &[String]) -> Result<(Lang, Vec<String>), String> {
    let locale = Lang::from_env();
    let mut explicit: Option<Lang> = None;
    let mut rest: Vec<String> = Vec::with_capacity(args.len());
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let value = if arg == "--lang" {
            i += 1;
            match args.get(i) {
                Some(v) if !v.starts_with("--") => Some(v.clone()),
                _ => {
                    return Err(match locale {
                        Lang::Zh => "--lang 需要一个值（zh 或 en）".to_string(),
                        Lang::En => "--lang expects a value (zh or en)".to_string(),
                    })
                }
            }
        } else if let Some(v) = arg.strip_prefix("--lang=") {
            if v.is_empty() {
                return Err(match locale {
                    Lang::Zh => "--lang 需要一个值（zh 或 en）".to_string(),
                    Lang::En => "--lang expects a value (zh or en)".to_string(),
                });
            }
            Some(v.to_string())
        } else {
            None
        };
        if let Some(v) = value {
            if explicit.is_some() {
                return Err(match locale {
                    Lang::Zh => "--lang 只能指定一次".to_string(),
                    Lang::En => "--lang given more than once".to_string(),
                });
            }
            explicit = Some(Lang::parse(&v).ok_or_else(|| match locale {
                Lang::Zh => format!("--lang 只接受 zh 或 en，收到 '{v}'"),
                Lang::En => format!("--lang must be zh or en, got '{v}'"),
            })?);
        } else {
            rest.push(arg.clone());
        }
        i += 1;
    }
    Ok((explicit.unwrap_or(locale), rest))
}

fn before<'a>(msg: &'a str, pat: &str) -> &'a str {
    msg.split(pat).next().unwrap_or(msg)
}

fn after<'a>(msg: &'a str, pat: &str) -> &'a str {
    msg.split_once(pat).map(|(_, r)| r).unwrap_or("")
}

/// Chinese rendering of an English error message produced anywhere in
/// the crate. The English original stays the source of truth (MCP and
/// JSON consumers see it unchanged); dynamic parts (paths, numbers,
/// OS error strings) are carried over verbatim.
pub fn translate_zh(msg: &str) -> String {
    // GPX parse errors carry a line/column prefix; translate the tail.
    if let Some(rest) = msg.strip_prefix("GPX parse error at line ") {
        if let Some((pos, tail)) = rest.split_once(": ") {
            let pos = pos.replace(", column ", " 列");
            return format!("GPX 解析错误（第 {pos}）：{}", translate_zh(tail));
        }
    }
    if let Some(rest) = msg.strip_prefix("JSON parse error at byte ") {
        if let Some((pos, tail)) = rest.split_once(": ") {
            return format!("JSON 解析错误（字节 {pos} 处）：{}", translate_zh(tail));
        }
    }
    let exact = match msg {
        "GPX input exceeds the 64 MiB limit" => Some("GPX 输入超过 64 MiB 上限"),
        "GPX point count exceeds the 1,000,000 limit" => Some("GPX 点数超过 1,000,000 上限"),
        "GPX contains no track points (trk/trkseg/trkpt) or route points (rte/rtept)" => {
            Some("GPX 里没有轨迹点（trk/trkseg/trkpt）也没有路线点（rte/rtept）")
        }
        "GPX contains fewer than two points; nothing to render" => {
            Some("GPX 点数少于两个，无可渲染")
        }
        "fewer than two points remain after cleaning" => Some("清洗后剩余点数少于两个"),
        "track has zero distance; nothing to render" => Some("轨迹距离为零，无可渲染"),
        "privacy trimming left fewer than two points to render" => {
            Some("隐私裁切后剩余点数少于两个，无可渲染")
        }
        "input is not valid UTF-8" => Some("输入不是有效的 UTF-8"),
        "entity reference too long" => Some("实体引用过长"),
        "invalid numeric character reference" => Some("无效的数字字符引用"),
        "unknown entity (DTD/external entities are not expanded)" => {
            Some("未知实体（不展开 DTD/外部实体）")
        }
        "unterminated comment" => Some("注释未闭合"),
        "unterminated processing instruction" => Some("处理指令未闭合"),
        "element nesting deeper than 64" => Some("元素嵌套深度超过 64"),
        "too many XML elements" => Some("XML 元素过多"),
        "expected '/>'" => Some("应为 '/>'"),
        "unterminated start tag" => Some("起始标签未闭合"),
        "unterminated element" => Some("元素未闭合"),
        "expected '>' in end tag" => Some("结束标签应以 '>' 结尾"),
        "unterminated CDATA section" => Some("CDATA 段未闭合"),
        "empty document" => Some("文档为空"),
        "expected the root <gpx> element" => Some("应为根元素 <gpx>"),
        "content after the root element" => Some("根元素之后还有内容"),
        "point is missing the lat attribute" => Some("轨迹点缺少 lat 属性"),
        "point is missing the lon attribute" => Some("轨迹点缺少 lon 属性"),
        "lat is not a number" => Some("lat 不是数字"),
        "lon is not a number" => Some("lon 不是数字"),
        "lat must be finite and within [-90, 90]" => Some("lat 必须是 [-90, 90] 内的有限数"),
        "lon must be finite and within [-180, 180]" => Some("lon 必须是 [-180, 180] 内的有限数"),
        "ele must be finite and within [-1000, 10000] metres" => {
            Some("ele 必须是 [-1000, 10000] 米内的有限数")
        }
        "--theme must be 'night', 'paper' or 'dawn'" => {
            Some("--theme 只能是 'night'、'paper' 或 'dawn'")
        }
        "--units must be 'metric' or 'imperial'" => Some("--units 只能是 'metric' 或 'imperial'"),
        "--trim-m must be a finite number in [0, 100000]" => {
            Some("--trim-m 必须是 [0, 100000] 内的有限数")
        }
        "--duration must be a finite number in [1, 120] seconds" => {
            Some("--duration 必须是 [1, 120] 秒内的有限数")
        }
        "title must not be empty" => Some("标题不能为空"),
        "title must be at most 200 characters" => Some("标题最多 200 个字符"),
        "title must not contain control or XML-invalid characters" => {
            Some("标题不能包含控制字符或 XML 无效字符")
        }
        "output paths must differ from the input GPX path" => {
            Some("输出路径不能与输入 GPX 路径相同")
        }
        "animated and static output paths must differ" => Some("动画版与静态版输出路径不能相同"),
        "cannot create a unique temporary file" => Some("无法创建唯一的临时文件"),
        "--json takes no value" => Some("--json 不接受值"),
        "missing input GPX path (see --help)" => Some("缺少输入 GPX 路径（见 --help）"),
        "route_poster arguments must be an object" => Some("route_poster 参数必须是对象"),
        "input_path is required" => Some("input_path 必填"),
        "arguments must be valid UTF-8" => Some("参数必须是有效的 UTF-8"),
        _ => None,
    };
    if let Some(zh) = exact {
        return zh.to_string();
    }
    // Parameterised messages.
    if let Some(rest) = msg.strip_prefix("mismatched end tag ") {
        // </{cname}> for <{name}>
        if let Some((close, open)) = rest.split_once(" for ") {
            return format!("结束标签 {close} 与 {open} 不匹配");
        }
    }
    if let Some(rest) = msg.strip_prefix("root element must be <gpx>, found ") {
        return format!("根元素必须是 <gpx>，实际是 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("track is ") {
        // {total} m long, too short to privacy-trim {trim} m from each end (lower --trim-m)
        let total = before(rest, " m long");
        let trim = before(after(rest, "privacy-trim "), " m from");
        if !trim.is_empty() {
            return format!(
                "轨迹长 {total} 米，太短，无法两端各隐私裁切 {trim} 米（请调小 --trim-m）"
            );
        }
    }
    for (label_en, label_zh) in [("output", "输出"), ("static output", "静态版输出")] {
        if let Some(rest) = msg.strip_prefix(&format!("{label_en} ")) {
            return match rest {
                "path must be a file path" => format!("{label_zh}路径必须是文件路径"),
                "path must end in .svg" => format!("{label_zh}路径必须以 .svg 结尾"),
                "path is a directory" => format!("{label_zh}路径是目录"),
                _ => match rest.strip_prefix("directory does not exist: ") {
                    Some(dir) => format!("{label_zh}目录不存在：{dir}"),
                    None => msg.to_string(),
                },
            };
        }
    }
    if let Some(rest) = msg.strip_prefix("input file not found: ") {
        return format!("找不到输入文件：{rest}");
    }
    if let Some(rest) = msg.strip_prefix("input is not a regular file: ") {
        return format!("输入不是普通文件：{rest}");
    }
    if let Some(rest) = msg.strip_prefix("cannot read ") {
        return format!("无法读取 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("cannot write temporary file for ") {
        return format!("无法为 {rest} 写临时文件");
    }
    if let Some(rest) = msg.strip_prefix("cannot create temporary file in ") {
        return format!("无法在 {rest} 创建临时文件");
    }
    if let Some(rest) = msg.strip_prefix("cannot replace ") {
        return format!("无法替换 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("cannot move poster into place at ") {
        return format!("无法把海报移到 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("unknown option: ") {
        return format!(
            "未知选项：{}",
            rest.replace("(see --help)", "（见 --help）")
        );
    }
    if let Some(rest) = msg.strip_prefix("unexpected extra argument: ") {
        return format!(
            "多余的参数：{}",
            rest.replace("(exactly one input GPX)", "（只能有一个输入 GPX）")
        );
    }
    if msg.starts_with('\'') {
        if let Some(rest) = msg.strip_suffix("' takes no further arguments") {
            return format!("{rest}' 不接受更多参数");
        }
    }
    if let Some(flag) = msg.strip_suffix(" given more than once") {
        return format!("{flag} 只能指定一次");
    }
    if let Some(flag) = msg.strip_suffix(" expects a value") {
        return format!("{flag} 需要一个值");
    }
    if let Some(flag) = msg.strip_suffix(" must be used on its own") {
        return format!("{flag} 必须单独使用");
    }
    if let Some(flag) = msg.strip_suffix(" must be finite") {
        return format!("{flag} 必须是有限数");
    }
    if let Some((flag, value)) = msg.split_once(" expects a number, got ") {
        return format!("{flag} 需要数字，收到 {value}");
    }
    if let Some(rest) = msg.strip_prefix("unknown argument: ") {
        return format!("未知参数：{rest}");
    }
    if let Some(key) = msg.strip_suffix(" must be a string") {
        return format!("{key} 必须是字符串");
    }
    if let Some(key) = msg.strip_suffix(" must be a number") {
        return format!("{key} 必须是数字");
    }
    if let Some(rest) = msg.strip_prefix("unknown tool: ") {
        return format!("未知工具：{rest}");
    }
    if let Some(rest) = msg.strip_prefix("method not found: ") {
        return format!("方法不存在：{rest}");
    }
    if let Some(rest) = msg.strip_prefix("parse error: ") {
        return format!("解析错误：{}", translate_zh(rest));
    }
    msg.to_string()
}

/// Localize an error message for display.
pub fn localize(lang: Lang, msg: &str) -> String {
    match lang {
        Lang::Zh => translate_zh(msg),
        Lang::En => msg.to_string(),
    }
}
