---
name: routeposter
description: 把 GPX 轨迹做成 1080x1920 竖屏动画 SVG 路线海报（--lang zh 中文界面与海报标签，默认跟随 locale）。Turn a GPX track into a 1080x1920 vertical animated SVG route poster (plus static SVG and JSON manifest), offline, with start/finish privacy trimming. Use when an agent needs a shareable route poster from a GPX file without map tiles or network access.
---

# routeposter

Zero-dependency Rust CLI + MCP server. GPX in, vertical poster out.

## CLI

```sh
routeposter <input.gpx> [-o poster.svg] [--static poster-static.svg] \
    [--title T] [--theme night|paper|dawn] [--units metric|imperial] \
    [--trim-m 500] [--duration 12] [--json] [--lang zh|en]
routeposter themes
routeposter mcp
```

- Both posters are always written. Defaults: the input path with its
  suffix replaced by `.poster.svg` (animated) and `.poster-static.svg`
  (static), e.g. `run.gpx` -> `run.poster.svg` + `run.poster-static.svg`.
- `--json` prints only the JSON manifest to stdout.
- `--units imperial` switches poster display to mi / min-per-mi / ft
  (markers and scale bar included); manifest statistics stay metric.
- Exit code 2 on any validation/parse/IO error; a failed run writes
  nothing and never clobbers existing posters (temp file + rename).

## MCP

`routeposter mcp` speaks MCP over stdio (newline-delimited JSON-RPC).
One tool:

```
route_poster{input_path, output_path?, static_path?, title?,
             trim_m?, duration_s?, theme?, units?}
```

Returns the manifest as text + `structuredContent`; failures are
`isError` results. Only the requested output paths (or the documented
defaults next to the input) are written.

## Privacy & honesty rules

- Start and finish are trimmed by `--trim-m` metres each (default 500)
  before rendering; the cut points are interpolated.
- Statistics (distance, pace, elevation gain, moving time) use the
  full cleaned track; only the trimmed remainder is drawn.
- The manifest never contains raw coordinates or absolute timestamps.
- Fully offline: no map tiles, no scripts, no external references in
  the SVG. Contour shapes are decoration, labelled
  `decorative_contours: true` in the manifest — never terrain.
- GPS spikes are removed and counted; pauses are compressed on the
  animation timeline and marked in the manifest.

## Limits

Input at most 64 MiB / 1,000,000 points; XML depth at most 64; DTDs
and external entities are rejected. Track points are preferred;
route points (`rte/rtept`) are a fallback.
