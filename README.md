# Glyph

Glyph is a local browser font editor and text-shaping workbench. Draw bezier
outlines, edit metrics, drive variable axes, shape text with Glyph's own
OpenType GSUB/GPOS engine, inspect the resulting glyph runs, and export a
TrueType font.

- Rust standard library only. No crates, no font libraries, no CDN, no network
  access at runtime.
- A loopback-only Studio server with embedded HTML/CSS/JS and an auth token.
- Original geometry, SFNT, variation, shaping and layout implementations.
- Deterministic font output and a tested parser/writer round trip.

> This project is under construction. The implementation plan lives in
> [PLAN.md](PLAN.md), requirements in [REQUIREMENTS.md](REQUIREMENTS.md), and
> current constraints in [LIMITATIONS.md](LIMITATIONS.md).

## Build

```sh
cargo build --release
cargo test
```

## Run the Studio

```sh
cargo run --release
```

The launcher binds `127.0.0.1` on an ephemeral port, prints the tokenized URL,
and opens the default browser. Set `GLYPH_NO_OPEN=1` to suppress opening the
browser, or `GLYPH_PORT=7178` for a fixed port.

## Workspace

| Crate | Responsibility |
|---|---|
| `glyph-geometry` | points, bounds, bezier math, contours, outlines |
| `glyph-font` | SFNT tables, cmap, metrics, kerning, fvar/gvar, layout tables |
| `glyph-shape` | GSUB/GPOS application, clusters, shaped runs |
| `glyph-layout` | line breaking and positioned text |
| `glyph-studio` | HTTP/SSE server, JSON, embedded UI, demo font |

## License

MIT. See [LICENSE](LICENSE).
