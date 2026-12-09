# Reproducibility

Everything in Glyph is generated from repository code. This page lists the
exact commands used for the final report. Run them from the repository root.

## Toolchain

The final run used:

```
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c 2026-11-05)
macOS arm64
Node 26.14.0
Playwright 1.65.2 (development-only)
```

The declared minimum is Rust 1.82. Builds use the release profile with thin
LTO and one codegen unit.

## Clean build and Rust tests

```sh
cargo build --release
cargo test --workspace
cargo test --workspace --release
```

The first command must produce zero warnings. The tests are deterministic and
do not access the network, clock-sensitive behavior or external fonts.

## Browser acceptance

```sh
cargo build --release
npm install
node tests/studio.spec.mjs
```

The script spawns `target/release/glyph` with `GLYPH_NO_OPEN=1`, reads the
tokenized URL from stdout, launches headless Chromium, performs the edit/axis/
shape/undo/export/add-glyph flow, and writes screenshots plus the downloaded
font under `tests/artifacts/`. Exit code 0 with `PASS studio flow` is expected.
If Chromium is not installed, run `npx playwright install chromium` once
(development environment only).

## Examples

```sh
cargo run --release --example export_demo
```

Regenerates:

- `examples/glyph-sans.ttf`
- `examples/glyph-sans-project.json`
- `examples/shaping-sample.txt`

These are checked in and can be compared for deterministic changes.

## Fuzzing

```sh
cargo run --release -p glyph-fuzz -- --iterations 10000
```

The command prints accepted/rejected counts and exits non-zero on a panic. A
failing input is saved as `fuzz-repro-<mode>-<case>.bin`. The regression subset
that runs in `cargo test` is `tests/malformed.rs`,
`tests/json_malformed.rs` and `tests/http_malformed.rs`.

## Benchmarks

```sh
cargo run --release -p glyph-bench
```

The output includes the exact rustc version and OS. Results are wall-clock
nanoseconds per operation on the current machine; compare only like-for-like.
The measured table is checked into [BENCHMARKS.md](BENCHMARKS.md).

## Coverage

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

Change the Rust target triple in `TOOLS` for non-aarch64 macOS. On Linux, use
`find ... -executable` and the appropriate target triple. Coverage results are
in [COVERAGE.md](COVERAGE.md).

## Determinism checks

```sh
# Same font bytes twice
cargo test --test export_invariants
# 100 authored font round-trips, byte-for-byte
cargo test --test font_roundtrip
# shaper against independent reference
cargo test --test shaping_fixtures
# malformed inputs, 0 panics
cargo test --test malformed
```

## Git state

The final report records the commit count and the public repository. If a
remote is unavailable, `PUSH.md` contains the commands; in this run the
repository was created and pushed to `https://github.com/BViganotti/glyph`.
There are no CI workflows by requirement.
