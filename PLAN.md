# Glyph — Implementation Plan

Status: ready for one-shot implementation.

## Mission

Glyph is a local browser font editor and text-shaping workbench: draw bezier
glyphs, set metrics and variable axes, export OpenType, shape real text with your
own GSUB/GPOS engine, and inspect the result.

No database, no CRDT, no crash analysis, no observability, no CLI product.

## Product shape

- `glyph-geometry`: points, contours, bezier math, outlines.
- `glyph-font`: SFNT tables, cmap, metrics, variable axes, writer/parser.
- `glyph-shape`: GSUB/GPOS, shaping, glyph runs, cluster mapping.
- `glyph-layout`: line breaking, positioning, text layout.
- `glyph-studio`: local loopback HTTP/SSE Studio with embedded assets.
- `examples/`: fonts, kerning and shaping fixtures.
- `tests/`, `fuzz/`, `bench/`.

The user-facing product is the Studio and the library. A CLI may exist only for
tests, benchmarks and batch export.

## Scope

### In v1
- Bezier contour editor and glyph model.
- Advance widths, side bearings, bounding boxes, units per em.
- Kerning pairs and class-based kerning.
- Variable font axes: weight, width, slant; interpolation.
- SFNT/OpenType writer and parser for the supported subset.
- cmap, glyf/CFF-like outlines, hmtx, kern, GDEF/GSUB/GPOS subset.
- Shaping engine: substitution (ligatures, alternates), positioning (kerning,
  marks), cluster mapping.
- Line layout and text specimen.
- Browser editor, variable axis slider, shaping inspector.
- Deterministic output and round-trip.

### Out of v1
- Full OpenType/CFF2, color fonts, complex script shaping beyond documented
  scripts, font hinting, font editors' advanced drawing tools.
- HarfBuzz/FreeType or any font library.
- Databases, CRDTs, crash analysis, observability.

## Architecture

```
glyph/
  Cargo.toml
  crates/
    glyph-geometry/
      src/point.rs
      src/contour.rs
      src/bezier.rs
    glyph-font/
      src/sfnt.rs
      src/cmap.rs
      src/metrics.rs
      src/var.rs
    glyph-shape/
      src/gsub.rs
      src/gpos.rs
      src/shape.rs
    glyph-layout/
      src/line.rs
      src/layout.rs
    glyph-studio/
      src/server.rs
      src/json.rs
      src/assets.rs
  assets/
  examples/
  tests/ fuzz/ bench/
```

Rust std only. Own JSON, HTTP/SSE, font tables and UI assets.

## LOC budget (target 16–18k)

| Module | LOC |
|---|---:|
| Geometry/contours | 1,400 |
| SFNT/metrics/variable axes | 2,600 |
| GSUB/GPOS/shaping | 2,800 |
| Layout | 1,400 |
| Studio server/API | 1,200 |
| UI/editor/inspector | 2,600 |
| Tests/fuzz/bench | 1,800 |

## Milestones and commit ranges

### P0 Scaffold (commits 1–8)
Cargo workspace, test harness, README, LICENSE, Makefile, no CI, no crates.

### P1 Geometry and glyphs (commits 9–20)
Points/contours → bezier → outlines → metrics → bounds → fixtures.

### P2 Font format (commits 21–36)
SFNT tables → cmap → metrics → writer/parser → round-trip → variable axes.

### P3 Shaping (commits 37–52)
GSUB → GPOS → clusters → ligatures/alternates → marks/kerning → fixtures.

### P4 Layout (commits 53–64)
Line breaking → positioning → text runs → layout tests.

### P5 Studio (commits 65–80)
HTTP/JSON/SSE → embedded assets → glyph editor → axis slider → specimen →
shaping inspector.

### P6 Hardening (commits 81–96)
100 fonts round-trip → 1,000 malformed fonts → shaping fixtures → benchmarks →
docs → FINAL_REPORT.

## Testing

- Authored fonts round-trip through parser/writer without lost glyphs.
- 100 shaping fixtures produce expected glyph IDs, advances and clusters.
- Kerning/ligatures/marks apply according to fixtures.
- Variable axes interpolate at endpoints and midpoints.
- 1,000 malformed fonts fail cleanly.
- Studio Playwright edits a glyph and updates the specimen.

## Acceptance criteria

- Build zero warnings; tests pass.
- Font round-trip and shaping fixtures pass.
- Variable axis interpolation passes.
- Studio runs the full flow.
- No external crates; no font library; no CI; no CLI-only product.

## Risks and fallbacks

- Full OpenType is huge: document the supported table/feature subset and reject
  unsupported fonts cleanly.
- Shaping complex scripts: document supported scripts and fixtures.
- Variable interpolation: enforce endpoint invariants.
