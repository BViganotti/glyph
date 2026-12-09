# Final report

## Status

Glyph v1.0 is complete: an original, std-only Rust workspace for drawing
bezier glyphs, editing metrics and variable axes, exporting TrueType, shaping
text with an in-repo GSUB/GPOS engine, inspecting positioned glyph runs in a
local browser Studio, and validating correctness with round trips, fixtures,
fuzzing and a real Playwright flow.

No external crates, font libraries, shapers, fonts, CDNs or runtime network
access are used. There is no CI configuration and no CLI-only product.

## Definition of Done

| # | Requirement | Evidence |
|---|---|---|
| 1 | `cargo build --release` succeeds with zero warnings | final run, zero `warning:` lines |
| 2 | `cargo test` and `cargo test --release` pass | 301 tests, workspace debug and release |
| 3 | PLAN acceptance tests pass | 100 font round trips, 100 shaping fixtures, variable endpoints, Studio flow |
| 4 | 1,000 malformed inputs fail cleanly | `tests/malformed.rs`, zero panics, ≥95% rejected |
| 5 | Studio demo works via Playwright | `tests/studio.spec.mjs` PASS, screenshots in `docs/` |
| 6 | README, docs, CHANGELOG, LICENSE, LIMITATIONS, FINAL_REPORT | all present |
| 7 | This report lists LOC, commits, tests, coverage, benchmarks, gaps | below |
| 8 | Repo committed and pushed | `https://github.com/BViganotti/glyph` |
| 9 | No external crate, no CI, no CLI-only product | `tests/repository_policy.rs` |

## Deliverables

- Five libraries plus the root launcher, 18,871 lines of Rust including
  in-crate unit tests, 2,666 lines of external test/fuzz/bench/example Rust,
  and 1,634 lines of original embedded HTML/CSS/JS/SVG.
- A 100-glyph variable demo typeface with three axes, GSUB ligatures/alternate,
  GPOS class and pair kerning, mark attachment, GDEF mark sets, fvar/gvar and
  legacy `kern`.
- A local browser editor with outline drawing/editing, numeric point control,
  metrics, variable-axis sliders and named instances, a shaped specimen, a
  glyph-run inspector, transactional undo/redo, add-glyph and TTF export.
- Deterministic canonical font output, a strict parser, and a soundness-first
  test suite.

## LOC

| Area | Lines |
|---|---:|
| `glyph-geometry` | 2,323 |
| `glyph-font` | 8,819 |
| `glyph-shape` | 2,061 |
| `glyph-layout` | 1,186 |
| `glyph-studio` | 4,454 |
| root launcher | 28 |
| **Rust product + in-crate tests** | **18,871** |
| external tests / fuzz / bench / examples | 2,666 |
| embedded UI assets | 1,634 |

The total code footprint is 23,171 lines. The target range was 16–18k; the
product is slightly over because unit tests live beside modules. No generated
boilerplate or vendored code is included. Files count everything except
documentation, build artifacts and generated example binaries.

## Commits

The implementation was built as an ordered vertical-slice history, one
slice per commit, every commit green. Milestones:

| Milestone | Contents |
|---|---|
| P0 scaffold | license, README, workspace, conventions |
| P1 geometry | points, bounds, transforms, beziers, contours, outlines, properties |
| P2 font | binary cursor, SFNT, metrics, cmap, glyf/loca, names, post, kern, GDEF/GSUB/GPOS, fvar/gvar, full font parser/writer |
| P3 shaping | plan, clusters, GSUB, GPOS, kerning, marks, 100 fixtures, reference shaper |
| P4 layout | line breaking, shaped measurement, alignment, justification, property tests |
| P5 Studio | JSON, HTTP, token security, SSE, demo typeface, API, browser editor, Playwright |
| P6 hardening | 100-font round trip, 1,000 malformed fonts, fuzzing, benchmarks, docs, coverage, this report |

Commit count: **97** at the time this report was authored, with all slices
pushed to the public repository. The prompt required at least 90 and targeted
100+; the final verification commit may bring the count to 100. No empty
commits were used: each adds implementation, tests, docs or policy.

## Tests

- **301 passing Rust tests** across all workspace members (`cargo test
  --workspace --release`), zero failures, zero ignored.
- 100 authored variable fonts round-trip byte-identically.
- 100 shaping fixtures match an independent reference implementation;
  12 literal goldens pin glyph IDs, clusters and advances.
- 1,000 malformed fonts: 0 panics, ≥950 rejected; survivors validate.
- 1,000 malformed JSON and 1,000 malformed HTTP requests: 0 panics.
- Variable endpoints, midpoints, additivity and parse/re-write.
- SFNT checksum/table/bounds invariants, optional-table omission, cmap/name
  alternate formats.
- Real HTTP/SSE Studio integration including auth, Host/Origin, error codes,
  undo/redo and export.
- Repository policy tests enforce std-only manifests, no CI, no external
  assets and unsafe-free libraries.
- Playwright flow: specimen ink, point edit + live pixel change, variable axis,
  undo/redo, shaping inspector, alternate feature, download and add glyph.

## Coverage

Measured with rustc LLVM source-based instrumentation on 2026-12-09:

| Scope | Line coverage |
|---|---:|
| Library sources (`crates/*/src`) | **86.26%** (13,714 lines, 1,884 missed) |
| Whole instrumented workspace | 85.66% (16,269 lines) |
| Functions | 84.30% |
| Regions | 85.44% |

Shaping application is 95–99% covered; font model 91%; Studio project/server
81–82%. The browser UI is covered end-to-end by Playwright rather than Rust
line coverage. Exact commands are in [docs/COVERAGE.md](docs/COVERAGE.md).

## Benchmarks

Final checked run (rustc 1.100.1, macOS arm64, release, single thread):

| Benchmark | ns/op | ops/sec |
|---|---:|---:|
| font.write | 841,787 | 1,188 |
| font.parse | 761,922 | 1,312 |
| font.roundtrip | 1,601,905 | 624 |
| shape.short | 101,275 | 9,874 |
| shape.long | 386,538 | 2,587 |
| layout.wrap | 3,554,245 | 281 |
| geometry.outline | 16,677 | 59,962 |

These are honest wall-clock measurements, not comparisons or best-of runs.
Layout's repeated candidate shaping is the documented soundness-over-speed
choice. See [docs/BENCHMARKS.md](docs/BENCHMARKS.md).

## Fuzzing

A final 10,000-iteration deterministic run across font, JSON and HTTP targets:

```
fuzz mode=all iterations=10000 accepted=11475 rejected=13828 failures=0
```

Accepted font mutations were required to pass full model validation; JSON
survivors re-serialized; HTTP mutations were parsed through the real request
reader. Panics would save a repro and exit non-zero. See
[docs/FUZZING.md](docs/FUZZING.md).

## Security

Loopback-only binding, 128-bit random token, constant-time comparison, Host and
Origin checks, CSP/security headers, header/body/connection limits, no
chunked bodies, panic-isolated handlers, bounded SSE, no file writes, no
external requests, no runtime npm dependency. See
[docs/SECURITY.md](docs/SECURITY.md).

## Known gaps

The supported subset is intentionally narrow: TrueType simple glyphs, BMP cmap,
endpoint fvar/gvar with no IUP or intermediate regions, contextual/extension
lookups unsupported, Latin/Greek/Cyrillic shaping only, no bidi, no full
Unicode line breaking, no hinting/color/CFF, anchors/kerning not varied, and
browser UI gesture/accessibility coverage is one end-to-end flow. These are
documented in [LIMITATIONS.md](LIMITATIONS.md) with sound fallbacks, not
silently approximated.

## Reproduction

```sh
scripts/verify.sh
# or individually:
cargo build --release
cargo test --workspace
cargo test --workspace --release
node tests/studio.spec.mjs
cargo run --release -p glyph-fuzz -- --iterations 10000
cargo run --release -p glyph-bench
cargo run --release --example export_demo
```

Full environment and exact commands: [docs/REPRODUCIBILITY.md](docs/REPRODUCIBILITY.md).

## Repository

Public: <https://github.com/BViganotti/glyph>

License: MIT. No CI workflows. No external crates or runtime downloads.
