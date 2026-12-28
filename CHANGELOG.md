# Changelog

All notable changes to routeposter are documented here. The format is
based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

- 海报标题按显示宽度排版：中文等全角字按 1 em 估算，自动缩小字号
  适配 920 px 页眉宽度，过长才省略号截断；此前只按字符数定字号，
  16 个汉字会以 66 px 溢出 1080 px 海报。/ Poster title layout is
  now width-aware (full-width glyphs count 1 em): the font shrinks
  to fit the 920 px header and only over-long titles ellipsize;
  previously a 16-glyph CJK title rendered at 66 px and overflowed
  the 1080 px poster.

## [0.1.4] - 2026-12-28

- 中文界面补齐：`--lang zh|en`（任意位置，含 `--help` 旁）显式优先，
  未指定跟随 locale（`LC_ALL` > `LC_MESSAGES` > `LANG`，含 `zh` 用中文）；
  help/主题列表/文字摘要/错误信息/海报标签全中文，JSON 摘要字段名与
  警告代码保持英文（新增 `render.lang`）；MCP `route_poster` 新增可选
  `lang` 参数。演示页中文默认 + English 切换；README 中文首屏
  （英文版移至 `README.en.md`）；Release 说明双语中文在前。
  / Chinese interface: `--lang zh|en` (any position) wins over locale
  (`LC_ALL` > `LC_MESSAGES` > `LANG`); help/themes/summary/errors/poster
  labels localized, JSON keys unchanged; MCP `lang` argument; demo page
  gains an English toggle; Chinese-first README and release notes.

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
