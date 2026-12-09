# Benchmarks

Glyph uses a small in-repo harness rather than an external benchmark crate.
The harness builds the authored 100-glyph variable demo font, warms each
operation, runs a fixed iteration count and reports wall-clock ns/op. Results
are from one machine and are not a claim of comparison with other engines.

## Run

```sh
cargo run --release -p glyph-bench
```

The harness is in `bench/src/main.rs`. It exercises:

- `font.write` — assemble and checksum the full SFNT;
- `font.parse` — parse and validate the exported font;
- `font.roundtrip` — parse then write;
- `shape.short` — shape an 83-character Latin string with liga/kern/mark;
- `shape.long` — shape the same string repeated four times;
- `layout.wrap` — greedy line layout of the long string at 32 px / 760 px;
- `geometry.outline` — signed area, flattening and bounds over the densest
  glyph.

`std::hint::black_box` consumes output; the benchmark does not fabricate or
reuse shaped results.

## Measured results

Environment: rustc 1.100.1 (20ddd0171 2026-11-25), macOS arm64, release profile
(`lto = "thin"`, `codegen-units = 1`), single thread, 2026-12-09.

| Benchmark | Iterations | ns/op | ops/sec |
|---|---:|---:|---:|
| `font.write` | 120 | 736,743 | 1,357 |
| `font.parse` | 120 | 636,749 | 1,570 |
| `font.roundtrip` | 80 | 1,352,359 | 739 |
| `shape.short` | 10,000 | 89,369 | 11,190 |
| `shape.long` | 1,000 | 352,761 | 2,835 |
| `layout.wrap` | 1,000 | 2,770,440 | 361 |
| `geometry.outline` | 2,000 | 10,251 | 97,551 |

## Interpretation

- Parsing is intentionally strict and reconstructs contours, GDEF classes,
  layout rules, variable tuples and validates every invariant, so it is much
  slower than a raw table directory scan. About 0.64 ms for a 176 KiB font with
  400+ outlines and three variation axes is acceptable for a local editor.
- Layout is the slowest operation because each line-break candidate is shaped
  independently. This is the documented soundness-over-speed choice; shaping
  itself is roughly 0.09 ms for a short sentence and 0.35 ms for a long run on
  this machine.
- Benchmarks are not run in CI (there is no CI) and numbers vary with machine
  load, allocator behavior and thermal state. Re-run the command above to
  reproduce; the harness prints its own environment line.

## Gaps

There is no memory profiler, allocation counter, comparative HarfBuzz run, or
multi-machine benchmark matrix. Those would require external tooling or an
oracle and are intentionally excluded. The benchmark is a truthful
single-machine baseline, not a marketing number.
