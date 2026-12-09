# Glyph

**A local browser font editor and text-shaping workbench.** Draw bezier
outlines, set metrics and variable axes, export OpenType, shape text with
Glyph's own GSUB/GPOS engine, and inspect every glyph run.

![Glyph Studio](docs/studio.png)

Glyph is not a database, CRDT, crash-analysis tool, observability product or
CLI. It is a single local application: a Rust workspace that opens a loopback
browser Studio and ships a reusable font/shaping library.

## What it does

- **Outline editor** with Select and Pen tools, on/off-curve points, cubic and
  quadratic segments, numeric point editing, metric guides and live contours.
- **Font model** with `head`, `hhea`, `maxp`, `hmtx`, `cmap`, `glyf`, `loca`,
  `name`, `post`, `OS/2` and `kern`.
- **Variable axes** (`wght`, `wdth`, `slnt`) through `fvar`/`gvar`, with
  endpoint-safe interpolation and named instances.
- **GSUB** single, alternate and ligature substitutions.
- **GPOS** single, pair, class-pair kerning and mark-to-base attachment.
- **Layout** with greedy line breaking, alignment, justification and positioned
  shaped glyphs.
- **Studio** loopback HTTP/SSE server, random auth token, embedded original
  HTML/CSS/JS, shaping inspector, undo/redo and TTF export.
- **Tests** for 100 authored-font round trips, 100 shaping fixtures against an
  independent reference shaper, 1,000 malformed fonts, variable endpoint
  invariants, fuzz and real-browser Playwright flow.

The authored demo font (`Glyph Sans`, 100 glyphs) is generated from hand-written
stroke skeletons in this repository. No external font or asset is used.

## Quick start

```sh
cargo run --release
```

The launcher:

1. binds `127.0.0.1` (ephemeral port by default);
2. prints a URL containing a fresh 128-bit token;
3. opens the default browser.

Set `GLYPH_NO_OPEN=1` for headless use or `GLYPH_PORT=7178` for a fixed port.

```sh
cargo build --release
cargo test --workspace
cargo test --workspace --release
```

Browser acceptance test (development-only Playwright dependency, not part of
the shipped app):

```sh
cargo build --release
npm install
npm run test:studio
```

Benchmarks and fuzzing:

```sh
cargo run --release -p glyph-bench
cargo run --release -p glyph-fuzz -- --iterations 10000
```

## Architecture

| Crate | Responsibility |
|---|---|
| `glyph-geometry` | points, bounds, beziers, contours, exact area, winding, font-point conversion |
| `glyph-font` | typed SFNT model, tables, parser/writer, GDEF/GSUB/GPOS, fvar/gvar, validation |
| `glyph-shape` | feature planning, GSUB/GPOS application, clusters, variable advances |
| `glyph-layout` | shaped measurement, line breaking, alignment, positioned lines |
| `glyph-studio` | auth token, HTTP/SSE, JSON, project transactions, demo font, embedded UI |
| root binary | binds the Studio, prints the tokenized URL, auto-opens the browser |

Dependencies point downward only. Geometry has no workspace dependencies;
font depends on geometry; shape on both; layout on shape; Studio on all. The
Studio is the only layer allowed to touch sockets, threads or the browser.

## Soundness and determinism

- Rust standard library only. No crates, no vendored code, no internet at
  runtime, no CDN or external assets.
- Font parsers use checked binary cursors, fixed hard limits and no unbounded
  recursion. Every offset and length is bounds-checked.
- Table checksums are verified on read and regenerated on write.
- Font output is deterministic: sorted tables, fixed timestamps, canonical
  subtable formats, checked glyph point quantization.
- Studio edits are transactional: failed validation restores the prior font and
  does not consume a revision. Undo history is bounded.
- All HTTP is loopback-only, token-authenticated, Host/Origin checked, size
  limited and CSP-restricted.
- Browser tests drive the real UI; they are not a substitute for the Rust test
  suite.

## Supported subset

The exact table, lookup and script subset is documented in
[docs/FONT_FORMAT.md](docs/FONT_FORMAT.md) and [docs/SHAPING.md](docs/SHAPING.md).
Known gaps are explicit in [LIMITATIONS.md](LIMITATIONS.md). In short: TrueType
simple glyphs, BMP cmap, fvar/gvar endpoint deltas, Latin/Greek/Cyrillic
shaping, no contextual lookups, no composite glyphs, no IUP, no bidi and no
CFF.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Conventions](docs/CONVENTIONS.md)
- [Font format subset](docs/FONT_FORMAT.md)
- [Shaping](docs/SHAPING.md)
- [Studio and API](docs/STUDIO.md)
- [Fuzzing](docs/FUZZING.md)
- [Benchmarks](docs/BENCHMARKS.md)
- [Coverage](docs/COVERAGE.md)
- [Limitations](LIMITATIONS.md)
- [Final report](FINAL_REPORT.md)
- [Changelog](CHANGELOG.md)

## License

MIT. See [LICENSE](LICENSE).
