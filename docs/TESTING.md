# Testing

Glyph keeps the build green at every commit. The test strategy uses invariants,
self-consistency, independent reference implementations and real UI/API flows;
there is no external font/shaping oracle.

## Commands

```sh
cargo test --workspace
cargo test --workspace --release
cargo build --release
node tests/studio.spec.mjs     # after cargo build --release && npm install
cargo run --release -p glyph-fuzz -- --iterations 10000
cargo run --release -p glyph-bench
```

`make test`, `make release-test`, `make fuzz`, `make bench` and
`make example` wrap the common cases. `scripts/verify.sh` runs the local
Definition-of-Done sequence including browser tests and a fuzz smoke test. The
final report records the exact commands, test counts, coverage and benchmark
environment. The final measured run had **301 passing Rust tests** (unit,
integration and doc-test binaries).

## Suites

### Unit tests

Live beside the code in each crate. They cover binary cursors, every table
parser/writer, checksum calculation, contour math, flattening limits, JSON,
HTTP parsing, feature planning, lookup-flag filtering, kerning, mark
attachment, layout breaking and Studio transactions. There are currently more
than 100 unit tests in `glyph-font` alone.

### Acceptance tests (root package)

| File | What it proves |
|---|---|
| `tests/font_roundtrip.rs` | 100 mutated authored variable fonts write→parse→write byte-identically |
| `tests/malformed.rs` | 1,000 malformed fonts reject cleanly with zero panics |
| `tests/shaping_fixtures.rs` | 100 shaping fixtures match an independent reference; literal golden IDs/clusters/advances |
| `tests/variations.rs` | axis endpoints/midpoints, additivity and variation round-trip |
| `tests/studio_api.rs` | real HTTP edit/shape/export/undo/metrics/axis/new-glyph and error statuses |
| `tests/studio_sse.rs` | SSE hello, post-mutation state event and token auth |
| `tests/json_malformed.rs` | 1,000 malformed JSON documents never panic |
| `tests/http_malformed.rs` | 1,000 malformed HTTP requests never panic |
| `tests/export_invariants.rs` | optional-table omission, SFNT metrics/checksums, overflow behavior |
| `tests/repository_policy.rs` | std-only manifests, no CI, no external assets, unsafe bans |
| `tests/variations.rs` | variable endpoints/midpoints, additivity and parse/re-write |
| geometry `tests/edge_cases.rs` | empty bounds, degenerate curves, point canonicalization |
| layout `tests/edge_cases.rs` | CRLF, trailing space, justification, invalid options |

### Property tests

- Deterministic xorshift generation in `glyph-geometry/tests/properties.rs`
  checks random contours: finite area, bounds containment, reversal sign,
  flattening error, point-conversion stability and transform invertibility.
- `glyph-layout/tests/properties.rs` checks 100 random documents: line
  coverage, no silent byte loss, cluster monotonicity, alignment and height.
- Fuzz drivers in `fuzz/` repeat mutations with reproducible seeds.

### Browser tests

Playwright drives the real release binary over the tokenized loopback URL. The
scenario edits a glyph point through the UI, verifies the specimen canvas
pixels change, moves a variable axis, shapes ligature/kerning/mark text,
inspects glyph runs, enables an alternate feature, downloads the TTF and adds a
new glyph. It also fails on unexpected console/page errors. Screenshots and the
downloaded font land in gitignored `tests/artifacts/`.

Playwright is a development dependency only. The app has no npm or network
dependency.

## Font correctness strategy

- Round-trip binary equality for all authored tables and variations.
- Independent table readers in unit tests for alternate formats (cmap 0/6/12,
  class definition 1, single substitution 1, name format 1).
- Checksum corruption is rejected.
- Every parser mutation is wrapped in `catch_unwind`; accepted survivors must
  pass `Font::validate`.
- In-repo reference shaper encodes intended fixture rules; it shares no code
  with production GSUB/GPOS application.

## Shaping correctness strategy

- 100 fixture combinations of texts and feature profiles (liga/kern/mark,
  salt, ss01, dist, variation endpoint) compared field-by-field to the
  reference.
- Literal goldens pin exact advances for class kerning (`AV`), pair kerning
  (`To`), ligatures, combined marks, alternates, single positioning and axis
  endpoint advances.
- Unit tests cover skipped marks, mark filtering sets, attachment types,
  class-pair coverage and alternate selection bounds.

## Known untested areas

Browser UI is covered by one end-to-end flow, not every interaction. Visual
design, drag gesture feel, and accessibility beyond semantic controls/focus
styles are not automatically tested. Platform-specific browser launching is
compiled per OS but tested on macOS only. See
[LIMITATIONS.md](../LIMITATIONS.md).
