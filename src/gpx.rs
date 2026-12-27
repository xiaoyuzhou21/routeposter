//! Hand-written XML subset parser for GPX.
//!
//! Supports namespaces (matched by local name), the five predefined
//! entities plus numeric character references, CDATA sections, comments
//! and processing instructions. DTDs are rejected outright, so external
//! entities can never be expanded. Input must be UTF-8 (BOM allowed),
//! at most 64 MiB, element depth at most 64, at most 1,000,000 points.
//! Every error carries a 1-based line/column; nothing panics.

use crate::{Error, Result, MAX_DEPTH, MAX_INPUT_BYTES, MAX_POINTS};

#[derive(Debug, Clone, Copy)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
    pub ele: Option<f64>,
    /// Milliseconds since the Unix epoch (UTC).
    pub time_ms: Option<i64>,
    pub segment: usize,
}

#[derive(Debug, Clone)]
pub struct Parsed {
    pub points: Vec<Point>,
    pub title: Option<String>,
    pub segment_count: usize,
    pub used_route_points: bool,
    /// Points found in the source before any cleaning.
    pub source_point_count: usize,
}

#[derive(Debug)]
struct Node {
    name: String, // local name
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
    line: usize,
    col: usize,
}

impl Node {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
    fn child_text(&self, name: &str) -> Option<String> {
        self.children
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.text.trim().to_string())
            .filter(|t| !t.is_empty())
    }
}

struct Parser<'a> {
    s: &'a str,
    bytes: &'a [u8],
    pos: usize,
    node_count: usize,
}

impl Parser<'_> {
    fn line_col(&self, pos: usize) -> (usize, usize) {
        let mut line = 1usize;
        let mut col = 1usize;
        for &b in &self.bytes[..pos.min(self.bytes.len())] {
            if b == b'\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    }

    fn err(&self, pos: usize, msg: &str) -> Error {
        let (line, col) = self.line_col(pos);
        Error::new(format!(
            "GPX parse error at line {line}, column {col}: {msg}"
        ))
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn starts_with(&self, pat: &str) -> bool {
        self.s[self.pos..].starts_with(pat)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos += 1;
        }
    }

    /// Decode entities in `raw` (which starts at byte offset `base`).
    fn decode_entities(&self, raw: &str, base: usize) -> Result<String> {
        if !raw.contains('&') {
            return Ok(raw.to_string());
        }
        let mut out = String::with_capacity(raw.len());
        let mut rest = raw;
        let mut offset = base;
        while let Some(idx) = rest.find('&') {
            out.push_str(&rest[..idx]);
            let after = &rest[idx..];
            let semi = after
                .find(';')
                .ok_or_else(|| self.err(offset + idx, "unterminated entity reference"))?;
            if semi > 12 {
                return Err(self.err(offset + idx, "entity reference too long"));
            }
            let ent = &after[1..semi];
            let ch = match ent {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let code = if let Some(hex) =
                        ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X"))
                    {
                        u32::from_str_radix(hex, 16).map_err(|_| {
                            self.err(offset + idx, "invalid numeric character reference")
                        })?
                    } else if let Some(dec) = ent.strip_prefix('#') {
                        dec.parse::<u32>().map_err(|_| {
                            self.err(offset + idx, "invalid numeric character reference")
                        })?
                    } else {
                        return Err(self.err(
                            offset + idx,
                            "unknown entity (DTD/external entities are not expanded)",
                        ));
                    };
                    char::from_u32(code)
                        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
                        .ok_or_else(|| self.err(offset + idx, "invalid character reference"))?
                }
            };
            out.push(ch);
            offset += idx + semi + 1;
            rest = &after[semi + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn parse_name(&mut self) -> Result<String> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':') || b >= 0x80 {
                // Advance by one UTF-8 char for non-ASCII.
                let ch_len = self.s[self.pos..]
                    .chars()
                    .next()
                    .map_or(1, |c| c.len_utf8());
                self.pos += if b >= 0x80 { ch_len } else { 1 };
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(self.err(start, "expected an element or attribute name"));
        }
        let raw = &self.s[start..self.pos];
        // Local name: strip any namespace prefix.
        let local = raw.rsplit(':').next().unwrap_or(raw);
        if local.is_empty() || raw.matches(':').count() > 1 {
            return Err(self.err(start, "invalid qualified name"));
        }
        Ok(local.to_string())
    }

    /// Skip comments, processing instructions and whitespace outside/inside
    /// elements. Returns false when the next thing is real content.
    fn skip_misc(&mut self) -> Result<bool> {
        loop {
            self.skip_ws();
            if self.starts_with("<!--") {
                let start = self.pos;
                match self.s[self.pos + 4..].find("-->") {
                    Some(i) => self.pos += 4 + i + 3,
                    None => return Err(self.err(start, "unterminated comment")),
                }
            } else if self.starts_with("<?") {
                let start = self.pos;
                match self.s[self.pos + 2..].find("?>") {
                    Some(i) => self.pos += 2 + i + 2,
                    None => return Err(self.err(start, "unterminated processing instruction")),
                }
            } else if self.starts_with("<!DOCTYPE") || self.starts_with("<!doctype") {
                return Err(self.err(
                    self.pos,
                    "DOCTYPE/DTD is not accepted (external entities are never expanded)",
                ));
            } else {
                return Ok(self.pos < self.bytes.len());
            }
        }
    }

    fn parse_element(&mut self, depth: usize) -> Result<Node> {
        let start = self.pos;
        if depth > MAX_DEPTH {
            return Err(self.err(start, "element nesting deeper than 64"));
        }
        self.node_count += 1;
        if self.node_count > 3_000_000 {
            return Err(self.err(start, "too many XML elements"));
        }
        // Caller guarantees '<' and not '</', '<!--', '<?', '<!'.
        self.pos += 1;
        let name = self.parse_name()?;
        let (line, col) = self.line_col(start);
        let mut node = Node {
            name,
            attrs: Vec::new(),
            children: Vec::new(),
            text: String::new(),
            line,
            col,
        };
        // Attributes.
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b'>') => {
                    self.pos += 1;
                    break;
                }
                Some(b'/') => {
                    if self.starts_with("/>") {
                        self.pos += 2;
                        return Ok(node);
                    }
                    return Err(self.err(self.pos, "expected '/>'"));
                }
                Some(_) => {
                    let attr_pos = self.pos;
                    let aname = self.parse_name()?;
                    if node.attrs.iter().any(|(n, _)| *n == aname) {
                        return Err(self.err(attr_pos, "duplicate attribute"));
                    }
                    self.skip_ws();
                    if self.peek() != Some(b'=') {
                        return Err(self.err(self.pos, "expected '=' after attribute name"));
                    }
                    self.pos += 1;
                    self.skip_ws();
                    let quote = match self.peek() {
                        Some(q @ (b'"' | b'\'')) => q,
                        _ => return Err(self.err(self.pos, "attribute value must be quoted")),
                    };
                    self.pos += 1;
                    let vstart = self.pos;
                    let mut vend = None;
                    let mut i = self.pos;
                    while i < self.bytes.len() {
                        match self.bytes[i] {
                            b'<' => {
                                return Err(self.err(i, "'<' is not allowed in an attribute value"))
                            }
                            b if b == quote => {
                                vend = Some(i);
                                break;
                            }
                            _ => i += 1,
                        }
                    }
                    let vend =
                        vend.ok_or_else(|| self.err(vstart, "unterminated attribute value"))?;
                    let raw = &self.s[vstart..vend];
                    let value = self.decode_entities(raw, vstart)?;
                    node.attrs.push((aname, value));
                    self.pos = vend + 1;
                }
                None => return Err(self.err(start, "unterminated start tag")),
            }
        }
        // Content.
        loop {
            if self.pos >= self.bytes.len() {
                return Err(self.err(start, "unterminated element"));
            }
            if self.starts_with("</") {
                let close_pos = self.pos;
                self.pos += 2;
                let cname = self.parse_name()?;
                self.skip_ws();
                if self.peek() != Some(b'>') {
                    return Err(self.err(self.pos, "expected '>' in end tag"));
                }
                self.pos += 1;
                if cname != node.name {
                    return Err(self.err(
                        close_pos,
                        &format!("mismatched end tag </{cname}> for <{}>", node.name),
                    ));
                }
                return Ok(node);
            } else if self.starts_with("<!--") || self.starts_with("<?") {
                self.skip_misc()?;
            } else if self.starts_with("<![CDATA[") {
                let cstart = self.pos;
                match self.s[self.pos + 9..].find("]]>") {
                    Some(i) => {
                        let text = &self.s[self.pos + 9..self.pos + 9 + i];
                        node.text.push_str(text);
                        self.pos += 9 + i + 3;
                    }
                    None => return Err(self.err(cstart, "unterminated CDATA section")),
                }
            } else if self.starts_with("<!") {
                return Err(self.err(
                    self.pos,
                    "DOCTYPE/DTD is not accepted (external entities are never expanded)",
                ));
            } else if self.peek() == Some(b'<') {
                let child = self.parse_element(depth + 1)?;
                node.children.push(child);
            } else {
                let tstart = self.pos;
                let next = self.s[self.pos..]
                    .find('<')
                    .map_or(self.bytes.len(), |i| self.pos + i);
                let raw = &self.s[tstart..next];
                if raw.contains("]]>") {
                    return Err(self.err(tstart, "']]>' is not allowed in character data"));
                }
                let decoded = self.decode_entities(raw, tstart)?;
                node.text.push_str(&decoded);
                self.pos = next;
            }
        }
    }

    fn parse_document(&mut self) -> Result<Node> {
        if !self.skip_misc()? {
            return Err(self.err(0, "empty document"));
        }
        if self.peek() != Some(b'<') || self.starts_with("</") {
            return Err(self.err(self.pos, "expected the root <gpx> element"));
        }
        let root = self.parse_element(1)?;
        if self.skip_misc()? {
            return Err(self.err(self.pos, "content after the root element"));
        }
        Ok(root)
    }
}

/// Parse an ISO-8601 timestamp to epoch milliseconds.
/// Accepts `YYYY-MM-DDTHH:MM:SS(.fff)?(Z|+HH:MM|-HH:MM|+HHMM|+HH)?`.
pub fn parse_time_ms(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |from: usize, len: usize| -> Option<i64> {
        let part = s.get(from..from + len)?;
        if !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let year = num(0, 4)?;
    if b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return None;
    }
    let month = num(5, 2)?;
    let day = num(8, 2)?;
    if !matches!(b.get(10), Some(b'T') | Some(b't') | Some(b' ')) {
        return None;
    }
    let hour = num(11, 2)?;
    if b.get(13) != Some(&b':') || b.get(16) != Some(&b':') {
        return None;
    }
    let min = num(14, 2)?;
    let sec = num(17, 2)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    let mut idx = 19;
    let mut millis: i64 = 0;
    if b.get(idx) == Some(&b'.') {
        idx += 1;
        let start = idx;
        while b.get(idx).is_some_and(|c| c.is_ascii_digit()) {
            idx += 1;
        }
        if idx == start {
            return None;
        }
        let frac = &s[start..idx];
        let mut digits = String::from(&frac[..frac.len().min(3)]);
        while digits.len() < 3 {
            digits.push('0');
        }
        millis = digits.parse().ok()?;
    }
    let mut offset_min: i64 = 0;
    match b.get(idx) {
        None => {}
        Some(b'Z') | Some(b'z') => idx += 1,
        Some(sign @ (b'+' | b'-')) => {
            let sign: i64 = if *sign == b'-' { -1 } else { 1 };
            idx += 1;
            let oh = num(idx, 2)?;
            idx += 2;
            let om = if b.get(idx) == Some(&b':') {
                idx += 1;
                let v = num(idx, 2)?;
                idx += 2;
                v
            } else if b.get(idx).is_some_and(|c| c.is_ascii_digit()) {
                let v = num(idx, 2)?;
                idx += 2;
                v
            } else {
                0
            };
            if oh > 14 || om > 59 {
                return None;
            }
            offset_min = sign * (oh * 60 + om);
        }
        _ => return None,
    }
    if idx != b.len() {
        return None;
    }
    // Days since epoch (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + hour * 3600 + min * 60 + sec.min(59) - offset_min * 60;
    Some(secs * 1000 + millis)
}

fn parse_point(node: &Node, segment: usize) -> Result<Point> {
    let at = |msg: &str| {
        Error::new(format!(
            "GPX parse error at line {}, column {}: {msg}",
            node.line, node.col
        ))
    };
    let lat_s = node
        .attr("lat")
        .ok_or_else(|| at("point is missing the lat attribute"))?;
    let lon_s = node
        .attr("lon")
        .ok_or_else(|| at("point is missing the lon attribute"))?;
    let lat: f64 = lat_s
        .trim()
        .parse()
        .map_err(|_| at("lat is not a number"))?;
    let lon: f64 = lon_s
        .trim()
        .parse()
        .map_err(|_| at("lon is not a number"))?;
    if !lat.is_finite() || !(-90.0..=90.0).contains(&lat) {
        return Err(at("lat must be finite and within [-90, 90]"));
    }
    if !lon.is_finite() || !(-180.0..=180.0).contains(&lon) {
        return Err(at("lon must be finite and within [-180, 180]"));
    }
    let ele = match node.child_text("ele") {
        Some(t) => {
            let v: f64 = t.parse().map_err(|_| at("ele is not a number"))?;
            if !v.is_finite() || !(-1_000.0..=10_000.0).contains(&v) {
                return Err(at("ele must be finite and within [-1000, 10000] metres"));
            }
            Some(v)
        }
        None => None,
    };
    let time_ms = match node.child_text("time") {
        Some(t) => {
            Some(parse_time_ms(&t).ok_or_else(|| at("time is not a valid ISO-8601 timestamp"))?)
        }
        None => None,
    };
    Ok(Point {
        lat,
        lon,
        ele,
        time_ms,
        segment,
    })
}

/// Parse GPX bytes. Track points win; route points (`rte/rtept`) are only
/// used as a fallback when the file has no track points.
pub fn parse_gpx(bytes: &[u8]) -> Result<Parsed> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(Error::new("GPX input exceeds the 64 MiB limit"));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|e| {
        let upto = e.valid_up_to();
        let mut line = 1usize;
        let mut col = 1usize;
        for &b in &bytes[..upto] {
            if b == b'\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        Error::new(format!(
            "GPX parse error at line {line}, column {col}: input is not valid UTF-8"
        ))
    })?;
    let mut parser = Parser {
        s: text,
        bytes: text.as_bytes(),
        pos: 0,
        node_count: 0,
    };
    let root = parser.parse_document()?;
    if root.name != "gpx" {
        return Err(Error::new(format!(
            "GPX parse error at line {}, column {}: root element must be <gpx>, found <{}>",
            root.line, root.col, root.name
        )));
    }

    let metadata_title = root
        .children
        .iter()
        .find(|c| c.name == "metadata")
        .and_then(|m| m.child_text("name"));

    let mut track_points: Vec<Point> = Vec::new();
    let mut track_title: Option<String> = None;
    let mut segment_count = 0usize;
    for trk in root.children.iter().filter(|c| c.name == "trk") {
        if track_title.is_none() {
            track_title = trk.child_text("name");
        }
        let segs: Vec<&Node> = trk.children.iter().filter(|c| c.name == "trkseg").collect();
        if segs.is_empty() {
            // Tolerate trkpt directly under trk as one segment.
            let pts: Vec<&Node> = trk.children.iter().filter(|c| c.name == "trkpt").collect();
            if !pts.is_empty() {
                for p in pts {
                    track_points.push(parse_point(p, segment_count)?);
                    if track_points.len() > MAX_POINTS {
                        return Err(Error::new("GPX point count exceeds the 1,000,000 limit"));
                    }
                }
                segment_count += 1;
            }
        } else {
            for seg in segs {
                let mut any = false;
                for p in seg.children.iter().filter(|c| c.name == "trkpt") {
                    track_points.push(parse_point(p, segment_count)?);
                    if track_points.len() > MAX_POINTS {
                        return Err(Error::new("GPX point count exceeds the 1,000,000 limit"));
                    }
                    any = true;
                }
                if any {
                    segment_count += 1;
                }
            }
        }
    }

    if !track_points.is_empty() {
        let count = track_points.len();
        return Ok(Parsed {
            points: track_points,
            title: track_title.or(metadata_title),
            segment_count,
            used_route_points: false,
            source_point_count: count,
        });
    }

    // Fallback: route points.
    let mut route_points: Vec<Point> = Vec::new();
    let mut route_title: Option<String> = None;
    let mut rte_segments = 0usize;
    for rte in root.children.iter().filter(|c| c.name == "rte") {
        if route_title.is_none() {
            route_title = rte.child_text("name");
        }
        let mut any = false;
        for p in rte.children.iter().filter(|c| c.name == "rtept") {
            route_points.push(parse_point(p, rte_segments)?);
            if route_points.len() > MAX_POINTS {
                return Err(Error::new("GPX point count exceeds the 1,000,000 limit"));
            }
            any = true;
        }
        if any {
            rte_segments += 1;
        }
    }
    if route_points.is_empty() {
        return Err(Error::new(
            "GPX contains no track points (trk/trkseg/trkpt) or route points (rte/rtept)",
        ));
    }
    let count = route_points.len();
    Ok(Parsed {
        points: route_points,
        title: route_title.or(metadata_title),
        segment_count: rte_segments,
        used_route_points: true,
        source_point_count: count,
    })
}
