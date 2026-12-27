# Contributing to routeposter

Thanks for your interest. routeposter is intentionally small and
zero-dependency; contributions should keep it that way.

## Ground rules

- **Zero dependencies.** No new crates. The GPX/XML and JSON parsers
  are hand-written on purpose (auditability, single binary, zero-dependency).
- **No `unsafe`.** The crate forbids it.
- **Privacy first.** Nothing from inside the trimmed start/finish may
  reach the SVG or the manifest; the manifest must never contain raw
  coordinates or absolute timestamps.
- **Honest rendering.** Decorative contours stay labelled as
  decorative. Never imply terrain, tiles, or data we do not have.
- **Deterministic output.** Same input + options = byte-identical SVG
  and manifest. No clocks, randomness, or hash-map iteration order in
  output paths.
- **Fail clean.** Invalid input exits 2 and writes nothing; outputs
  go through temp file + rename.

## Development

The toolchain is pinned in `rust-toolchain.toml` (Rust 1.85.0).

```sh
cargo +1.85.0 test
cargo +1.85.0 fmt --check
cargo +1.85.0 clippy --all-targets -- -D warnings
cargo +1.85.0 build --release
```

Please add a test for every behaviour change — especially parser
rejections, statistics truth values, privacy trimming, and MCP
protocol handling. Synthetic tracks only in tests and examples; never
commit a real person's GPX.

## Pull requests

Keep changes focused, describe the user-visible effect, and update
`CHANGELOG.md` under an "Unreleased" heading.
