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

Test run: 249 Rust tests across the root package and all workspace crates, all
passing. Measured 2026-12-09 with rustc 1.100.1.

| Scope | Lines | Missed | Line coverage |
|---|---:|---:|---:|
| Library sources (`crates/*/src`) | 12,804 | 1,950 | **84.77%** |
| Whole instrumented workspace (including tests/bench/fuzz) | 14,537 | 2,347 | 83.85% |
| Functions (whole run) | 1,144 | 205 executed | 82.08% |
| Regions (whole run) | 18,062 | 2,980 | 83.50% |

Selected modules:

| File | Line coverage |
|---|---:|
| `glyph-shape/src/shape.rs` | 98.26% |
| `glyph-shape/src/lookup.rs` | 99.15% |
| `glyph-shape/src/gpos.rs` | 95.59% |
| `glyph-shape/src/gsub.rs` | 93.96% |
| `glyph-layout/src/layout.rs` | 92.74% |
| `glyph-font/src/font.rs` | 90.21% |
| `glyph-font/src/gdef.rs` | 90.62% |
| `glyph-font/src/gpos.rs` | 90.33% |
| `glyph-font/src/gsub.rs` | 90.35% |
| `glyph-font/src/metrics.rs` | 92.31% |
| `glyph-studio/src/project.rs` | 79.89% |
| `glyph-studio/src/server.rs` | 79.14% |
| `glyph-studio/src/json.rs` | 81.31% |
| `glyph-font/src/var.rs` | 79.20% |
| `glyph-font/src/layout.rs` | 76.09% |
| `glyph-geometry/src/contour.rs` | 76.30% |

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
