# Changelog

All notable changes to routeposter are documented here. The format is
based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
this project adheres to [Semantic Versioning](https://semver.org/).

## [0.1.3] - 2026-12-28

- 补齐 crates.io 元数据（`readme`、`repository`、`keywords`、`categories`）/ Added crates.io metadata (`readme`, `repository`, `keywords`, `categories`).

## [0.1.2] - 2026-12-28

### Added

- Imperial poster display units: `--units imperial` (CLI) / `units`
  (MCP `route_poster`) prints distance in miles, pace per mile,
  elevation gain and profile labels in feet, mile distance markers
  and an imperial scale bar (round ft/mi lengths). Default stays
  metric; manifest statistics are metric in both modes and the chosen
  display system is reported as `render.units`. The offline demo
  page gained a matching 公制/英制 toggle.

## [0.1.1] - 2026-12-28

### Added

- Third poster theme `dawn` (plum sunrise background, coral route,
  gold accents; small-text contrast measured >= 5.7:1 against the
  lighter gradient stop). Available via `--theme dawn`, listed by
  `routeposter themes`, accepted by the MCP `route_poster` tool, and
  previewable in the offline demo page. Example poster:
  `docs/poster-dawn.svg`.

## [0.1.0] - 2026-12-28

### Added

- GPX (track points, route-point fallback) to a 1080x1920 vertical
  animated SVG route poster plus a static SVG from the same renderer.
- Privacy trimming of start and finish (default 500 m each,
  interpolated); statistics over the full cleaned track.
- Hand-written XML subset parser: namespaces, entities, CDATA,
  comments; DTD/external entities rejected; 64 MiB / depth 64 /
  1,000,000 point limits; errors with line/column.
- GPS spike filtering with counts, haversine distance, moving time,
  pace, median-despiked elevation gain/loss with 4 m hysteresis,
  elevation coverage, antimeridian longitude unwrapping,
  Douglas-Peucker simplification, equal-time resampling (equal-distance
  without timestamps), pause detection and timeline compression.
- `night` and `paper` themes (`routeposter themes`), kilometre
  markers, elevation profile with a sync indicator, data cards,
  decorative (labelled, non-terrain) contours, scale bar, north arrow.
- JSON manifest (schema_version 1) with no raw coordinates; `--json`
  prints it to stdout. Deterministic output bytes.
- MCP stdio server with the `route_poster` tool.
- Strict argument validation (exit 2, zero residue), atomic
  temp-file-plus-rename output writes.
- Synthetic example track and example posters under `examples/` and
  `docs/`.
