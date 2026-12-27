# Security Policy

## Supported versions

Only the latest release of routeposter receives security fixes.

## Reporting a vulnerability

Please report vulnerabilities privately to the maintainer (Alejandro)
via the repository's private vulnerability reporting channel if
available, or by opening an issue that describes the impact without
publishing exploit details. Do not attach real GPX tracks — a minimal
synthetic reproduction is enough.

## Security model

routeposter treats GPX input as untrusted:

- Hand-written XML subset parser. DTDs are rejected outright, so
  external entities (XXE) and entity-expansion ("billion laughs")
  attacks cannot occur. Only the five predefined entities and numeric
  character references are decoded.
- Hard limits: 64 MiB input, element depth 64, 1,000,000 points.
  Malformed input produces an error with line/column; the parser does
  not panic on adversarial input.
- Generated SVG contains no scripts and no external references; all
  text (including titles from the GPX) is XML-escaped.
- Privacy: start/finish are trimmed before rendering (default 500 m
  each), and the JSON manifest never contains raw coordinates or
  absolute timestamps. Note that trimming reduces, but does not
  eliminate, the risk of identifying a home location from a route
  shape — review posters before sharing.
- The MCP server only writes the output paths requested by the tool
  caller (or the documented defaults next to the input), validates
  arguments strictly, and writes via temp file + rename so failures
  leave no partial files. Run it only for clients you trust: like any
  local MCP server, it acts with your filesystem permissions.
- No network access, no telemetry, no dependencies to audit beyond
  the Rust standard library.
