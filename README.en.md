**🌐 语言 / Language：[简体中文](README.md) · English**

# routeposter

> 🧭 **One entry point**: this tool is now collected under
> [guardvet](https://github.com/xiaoyuzhou21/guardvet) (`guardvet make poster <file.gpx>`) (one binary + one MCP server +
> one routing Skill, with the full tool index and install guide).
> This repo stays and remains usable; maintenance is now a slower weekly pass —
> bug fixes and real-world reports still welcome. Main line:
> [pipefit](https://github.com/xiaoyuzhou21/pipefit) · Featured:
> [unpackvet](https://github.com/xiaoyuzhou21/unpackvet).

**Turn a GPX track into a shareable vertical poster** — a zero-dependency Rust CLI that renders a GPX route as a 1080×1920 animated SVG poster, a static SVG, and a JSON summary, with MCP and SKILL support for AI agents.

```bash
routeposter run.gpx --json
# writes run.poster.svg (animated) and run.poster-static.svg (static)
```

![Night-theme route poster example](docs/poster-night.svg)


**No command line?** Grab the [desktop app](https://github.com/xiaoyuzhou21/routeposter/releases/tag/app-v0.1.4): drop a GPX in, get a poster with preview (macOS .dmg for both archs / Windows setup.exe / Linux .deb + AppImage, unsigned — see release notes for first-open steps). The tar.gz/zip below is the CLI build for terminals and AI agents.

## What it does

- **Vertical animated poster**: renders your route on a 1080×1920 (9:16) canvas as an animated SVG — sized for phone screens and vertical feeds.
- **Static SVG too**: every run also writes a static version (`run.poster-static.svg` for input `run.gpx`) for places that do not animate SVG, or where you want a still image.
- **Privacy trim by default**: the first 500 m and the last 500 m of the track are trimmed before rendering, so the poster does not start or end exactly at your door. This reduces exposure; it is not a guarantee of anonymity — check the poster before sharing it, since a route's shape can still be recognisable.
- **Three themes**: `night` (dark navy), `paper` (light) and `dawn` (plum sunrise).
- **Metric or imperial display**: `--units imperial` prints miles, min/mile pace and feet (distance markers and scale bar included); the JSON manifest statistics stay metric either way.
- **JSON summary**: with `--json`, a machine-readable summary of the run is printed for scripts and agents.
- **Agent-ready**: ships with MCP support and a `SKILL.md`, so AI agents can generate posters as a tool call instead of shelling out blindly.
- **Zero-dependency single binary**: a single Rust binary. No runtime, no map tiles to download, no network access needed.

## Install

Download a prebuilt binary from the [Releases](https://github.com/xiaoyuzhou21/routeposter/releases) page (current version: **v0.1.4**). The v0.1.4 release assets are:

| Platform | Asset |
| --- | --- |
| Linux (x86_64) | `routeposter-v0.1.4-linux-x86_64.tar.gz` |
| Linux (arm64) | `routeposter-v0.1.4-linux-arm64.tar.gz` |
| macOS (Apple Silicon, arm64) | `routeposter-v0.1.4-macos-arm64.tar.gz` |
| macOS (Intel, x86_64) | `routeposter-v0.1.4-macos-x86_64.tar.gz` |
| Windows (x86_64) | `routeposter-v0.1.4-windows-x86_64.zip` |
| Offline demo page | `routeposter-demo.html` |
| Checksums | `SHA256SUMS.txt` |

Each archive contains a folder (for example `routeposter-v0.1.4-linux-x86_64/`) holding the `routeposter` binary (`routeposter.exe` on Windows) plus LICENSE and the READMEs. On Linux/macOS:

```bash
tar -xzf routeposter-v0.1.4-linux-x86_64.tar.gz
cd routeposter-v0.1.4-linux-x86_64
chmod +x ./routeposter
./routeposter --version
```

(Use your platform's archive and folder names.) On Windows, unzip `routeposter-v0.1.4-windows-x86_64.zip` and run `routeposter.exe` inside the extracted folder. Verify downloads against `SHA256SUMS.txt` with `sha256sum -c SHA256SUMS.txt` (macOS: `shasum -a 256 -c SHA256SUMS.txt`) in the folder containing the downloaded assets. `routeposter-demo.html` is a single-file offline demo page — open it in a browser, no install needed.

Or build from source with a Rust toolchain:

```bash
git clone https://github.com/xiaoyuzhou21/routeposter.git
cd routeposter
cargo build --release
```

With a Rust toolchain, install from [crates.io](https://crates.io/crates/routeposter): `cargo install routeposter`.

Binary size: **534,944 bytes** (Linux x86_64 release, stripped, measured) — zero dependencies, no network.

## Usage

```bash
# Animated + static poster from a GPX file, with JSON summary
routeposter run.gpx --json

# Light "paper" theme instead of the dark "night" theme
routeposter run.gpx --theme paper

# Explicit dark theme
routeposter run.gpx --theme night --json

# Plum-sunrise "dawn" theme
routeposter run.gpx --theme dawn

# Imperial poster units (mi, min/mi pace, ft)
routeposter run.gpx --units imperial
```

By default, `routeposter run.gpx` writes two files next to the input naming scheme: `run.poster.svg` (the 1080×1920 animated poster) and `run.poster-static.svg` (the static version). The first and last 500 m of the track are trimmed for privacy before rendering. Add `--json` to print the machine-readable summary of the run to stdout instead of a human summary.

| Option | Meaning | Default |
| --- | --- | --- |
| `<file.gpx>` | Input GPX track file (positional) | required |
| `-o, --output <path>` | Animated poster SVG path | input path with its suffix replaced by `.poster.svg` (e.g. `run.gpx` → `run.poster.svg`) |
| `--static <path>` | Static poster SVG path | input path with its suffix replaced by `.poster-static.svg` (e.g. `run.gpx` → `run.poster-static.svg`) |
| `--title <text>` | Poster title | track/metadata name, else the file name |
| `--theme <name>` | Poster theme: `night`, `paper` or `dawn` | `night` |
| `--units <name>` | Poster display units: `metric` (km, min/km, m) or `imperial` (mi, min/mi, ft); manifest statistics stay metric | `metric` |
| `--trim-m <metres>` | Privacy trim from **both** the start and the finish | `500` |
| `--duration <secs>` | Animation loop duration in seconds (range 1–120) | `12` |
| `--json` | Print the JSON summary to stdout (nothing else) | off |
| `--lang <zh\|en>` | Interface + poster label language (any position, incl. next to `--help`) | follows locale (`LC_ALL` > `LC_MESSAGES` > `LANG`; containing `zh` means Chinese) |
| `themes` | Subcommand: list the available themes (`night`, `paper`, `dawn`) and exit | — |
| `mcp` | Subcommand: serve MCP over stdio (see [MCP](#mcp) below) | — |
| `-h, --help` | Print the help text and exit | — |
| `-V, --version` | Print the version and exit | — |

Run `routeposter --help` for the authoritative option list of your build.

## Themes

| Theme | Mood |
| --- | --- |
| `night` | Dark background, glowing route line — made for night runs and dark feeds |
| `paper` | Light, paper-like background with dark ink — made for print-like, minimal shares |
| `dawn` | Plum sunrise background, coral route, gold accents — made for early-morning runs |

## Privacy trim

Routes usually start and end at home, work, or a regular meeting point. By default routeposter trims 500 m from the start and 500 m from the end of the track before drawing anything, so the shared poster does not pinpoint those places. Treat this as a safety margin, not a promise: a distinctive loop, a rare trailhead, or the remaining route shape may still identify where you were. Always look at the finished poster before posting it.

## MCP

routeposter can be used as an MCP (Model Context Protocol) server, exposing poster generation as a tool that MCP-capable agents and editors can call directly. Start it with `routeposter mcp` (stdio JSON-RPC); the tool is `route_poster`. It returns the JSON summary of what was generated, so an agent can create a poster and immediately know where the animated and static SVGs landed.

The complete `route_poster` input (only `input_path` is required; unknown fields are rejected):

| Field | Type | Meaning | Default |
| --- | --- | --- | --- |
| `input_path` | string | Path to the input `.gpx` file | required |
| `output_path` | string | Animated poster `.svg` path | input path with its suffix replaced by `.poster.svg` |
| `static_path` | string | Static poster `.svg` path | input path with its suffix replaced by `.poster-static.svg` |
| `title` | string | Poster title | track/metadata name, else the file name |
| `trim_m` | number | Privacy trim in metres from both ends (range 0–100000) | `500` |
| `duration_s` | number | Animation loop duration in seconds (range 1–120) | `12` |
| `theme` | string | Poster theme: `night`, `paper` or `dawn` | `night` |
| `units` | string | Poster display units: `metric` or `imperial` | `metric` |

## SKILL

The repository ships a [`SKILL.md`](SKILL.md) describing how an AI agent should use routeposter: when to reach for it, the exact command shape, the theme choices, the privacy-trim default, and how to read the JSON summary to verify the result. Point your agent framework at the skill file, or copy it into your agent's skills directory.

## What it does not do

Honest boundaries, up front:

- **No basemap.** The poster draws your route on a styled background — there is no street map, satellite imagery, or map-tile layer underneath, and nothing is downloaded.
- **No MP4 or GIF.** The animated output is an animated SVG, plus a static SVG. There is no video or GIF export; whether the animation plays depends on the viewer or platform you share it to, which is why the static version is always written alongside.
- **GPX only.** Input is a GPX track file. Other formats (FIT, TCX, KML, …) are not read — export or convert to GPX first.
- **Decorative contours, not real terrain.** Any contour-like lines on the poster are decoration for texture and mood. They are not surveyed topography and must not be used for navigation or terrain judgement.
- **Elevation accuracy is not guaranteed.** Elevation figures and profiles come from whatever your GPX file recorded; GPS/barometric elevation is noisy, and routeposter does not correct it against a terrain model. Treat elevation numbers as approximate.

## Part of a small Rust tool portfolio

routeposter is one of a family of small, single-purpose, agent-friendly Rust tools:

- [pipefit](https://github.com/xiaoyuzhou21/pipefit) — scores how agent-friendly a CLI is
- [enclofit](https://github.com/xiaoyuzhou21/enclofit) — parametric enclosure STL generation
- [unpackvet](https://github.com/xiaoyuzhou21/unpackvet) — checks archives before extraction
- [sendvet](https://github.com/xiaoyuzhou21/sendvet) — checks Office documents for leaks before sending
- [allowvet](https://github.com/xiaoyuzhou21/allowvet) — audits agent allow-rules across Claude/Codex/Cursor
- [dioramafit](https://github.com/xiaoyuzhou21/dioramafit) — seeded miniature island dioramas as GLB + PNG

## License

MIT. See [LICENSE](LICENSE). Release history: [CHANGELOG.md](CHANGELOG.md).
