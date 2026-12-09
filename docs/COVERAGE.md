# Coverage

Coverage is measured with rustc's LLVM source-based instrumentation. No
coverage service or external crate is used.

## Command

```sh
rm -rf target/cov target/coverage
mkdir -p target/coverage
CARGO_TARGET_DIR=target/cov \
RUSTFLAGS="-C instrument-coverage" \
LLVM_PROFILE_FILE="$PWD/target/coverage/%p-%m.profraw" \
cargo test --workspace --release

SYS=$(rustc --print sysroot)
TOOLS="$SYS/lib/rustlib/aarch64-apple-darwin/bin"
"$TOOLS/llvm-profdata" merge -sparse target/coverage/*.profraw \
  -o target/coverage/all.profdata
"$TOOLS/llvm-cov" report \
  -instr-profile=target/coverage/all.profdata \
  $(find target/cov/release/build -type f -perm +111 -path '*/out/*' \
    | awk '{print "-object "$0}')
```

The `find`/`llvm-cov` invocation is macOS/BSD-`find` specific; on GNU systems
use `-executable`. `llvm-profdata` and `llvm-cov` come from the `llvm-tools`
rustup component, matching the active toolchain.

## Result

Test run: 301 Rust tests across the root package and all workspace crates, all
passing. Measured 2026-12-09 with rustc 1.100.1 after the final implementation.

| Scope | Lines | Missed | Line coverage |
|---|---:|---:|---:|
| Library sources (`crates/*/src`) | 13,714 | 1,884 | **86.26%** |
| Whole instrumented workspace (including tests/bench/fuzz) | 16,269 | 2,333 | 85.66% |
| Functions (whole run) | 1,223 | 192 missed | 84.30% |
| Regions (whole run) | 19,693 | 2,868 | 85.44% |

Selected modules:

| File | Line coverage |
|---|---:|
| `glyph-shape/src/shape.rs` | 98.26% |
| `glyph-shape/src/lookup.rs` | 99.11% |
| `glyph-shape/src/gpos.rs` | 96.57% |
| `glyph-shape/src/gsub.rs` | 95.80% |
| `glyph-layout/src/layout.rs` | 93.25% |
| `glyph-font/src/metrics.rs` | 91.85% |
| `glyph-font/src/font.rs` | 91.38% |
| `glyph-font/src/gsub.rs` | 90.84% |
| `glyph-font/src/gdef.rs` | 90.77% |
| `glyph-font/src/gpos.rs` | 89.30% |
| `glyph-studio/src/json.rs` | 87.67% |
| `glyph-studio/src/project.rs` | 81.18% |
| `glyph-studio/src/server.rs` | 81.86% |
| `glyph-font/src/var.rs` | 78.55% |
| `glyph-geometry/src/contour.rs` | 77.91% |
| `glyph-font/src/layout.rs` | 76.95% |

The browser UI (HTML/CSS/JavaScript) is not included in Rust line coverage. It
is exercised end-to-end by the Playwright scenario in `tests/studio.spec.mjs`
(editor point move, live specimen pixel change, axis slider, shaping
inspector, alternate feature, download and new glyph).

Empty error `Display` arms for variants not triggered by tests account for
some low-coverage files. No generated or vendored code is included.

## Gaps

Coverage does not prove correctness: the meaningful checks are the 100 font
round trips, 100 shaping fixtures against an independent reference, 1,000
malformed inputs, 1,000 malformed JSON/HTTP fuzz cases, variable endpoint
tests, and the browser flow. Coverage is reported as measured, not as a target
to game. Unreachable defensive branches and platform-specific browser launching
are expected gaps.
