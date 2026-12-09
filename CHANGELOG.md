# Changelog

All notable changes to Glyph. The format follows the spirit of Keep a
Changelog; this repository has a single v1.0 release.

## [1.0.0] — 2026-12-09

### Added

- Cargo workspace with `glyph-geometry`, `glyph-font`, `glyph-shape`,
  `glyph-layout`, `glyph-studio` and the root launcher.
- Geometry: points/bounds/transforms, exact quadratic/cubic bounds, adaptive
  flattening with limits, contours, Green's-theorem area, nonzero winding,
  reversal, transformations, outlines and canonical TrueType point conversion.
- Font binary layer: checked reader/writer, SFNT assembly, checksums,
  deterministic table order and head adjustment.
- Tables: head, hhea, maxp, hmtx, cmap (0/4/6/12 read; 4 write), glyf/loca
  simple glyphs, name, post, kern, GDEF, GSUB, GPOS, fvar and gvar.
- GSUB single/alternate/ligature, lookup flags, clusters, feature planning,
  script detection and legacy kern fallback.
- GPOS single/pair/class-pair/mark-to-base positioning and variable advances.
- Layout: bounded greedy line breaking, combining-mark safety, shaped
  measurement, alignment, justification, multiline positioned output.
- Studio: loopback HTTP/1.1 server, random token, Host/Origin/CSP hardening,
  bounded SSE, JSON parser/serializer, embedded original UI, demo font,
  transactional edits, bounded undo/redo, glyph/point editing, Pen/Select
  tools, metrics, axis sliders/instances, shaping inspector, export.
- Authored 100-glyph variable **Glyph Sans** with 3 axes, ligatures, alternate,
  class/pair kerning and combining-mark attachment.
- Example TTF/project/shaping report generator and checked-in generated files.
- Deterministic fuzz driver for fonts, JSON and HTTP.
- Self-contained benchmark harness.
- Browser acceptance test via Playwright.
- 100-font round-trip acceptance, 1,000 malformed-font regression, 100 shaping
  fixtures against an independent reference, 1,000 malformed JSON and 1,000
  malformed HTTP regressions, and variable endpoint/midpoint tests.
- Documentation: architecture, conventions, font format, shaping, Studio,
  security, typeface, testing, fuzzing, benchmarks, coverage and limitations.

### Changed

- Raised the declared minimum Rust version to 1.82 to match the standard
  library APIs used by tests and demos.
- Structural outline edits drop stale per-glyph variation tuples instead of
  misapplying deltas.
- OS/2 weight and width classes are preserved through parsing.
- Class-pair positioning now requires the first glyph to be covered.

### Fixed

- Canonicalized the final closing point of TrueType point streams so
  `glyf`/`loca` round-trips point-for-point.
- Corrected cmap format 4 segment delta construction for multi-glyph runs.
- Corrected layout/word-breaking edge cases around empty lines and trailing
  newlines.
- Made Studio edits transactional so failed validation cannot leave an invalid
  font or a consumed revision.
- Rebuilt the bitmap cache/editor state around server revisions so undo, redo
  and external SSE updates are consistent.

### Security

- Loopback-only listener, 128-bit token, constant-time token comparison,
  Host and Origin validation, request-size limits, connection/subscriber caps,
  panic-isolated handlers, CSP and security headers.
- All embedded assets are original; no runtime network or CDN access.

### Documentation and delivery

- MIT license.
- No CI/CD workflows by requirement.
- Repository initialized as the public GitHub project `BViganotti/glyph` and
  pushed during development.
- Final report with LOC, commit/test counts, coverage, benchmarks and gaps.
