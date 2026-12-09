# Fuzzing

Glyph uses a deterministic, dependency-free mutation fuzzer plus a regression
suite of malformed fonts. The goal is not coverage-guided throughput; it is a
reproducible soundness check that every parser fails cleanly and never panics.

## Run

```sh
cargo run --release -p glyph-fuzz -- --iterations 10000
cargo run --release -p glyph-fuzz -- --mode fonts --iterations 2500 --seed 42
```

Modes: `all` (default), `fonts`, `json`, `http`. Iterations are capped at
1,000,000. A panic is caught at the case boundary, the input is written to
`fuzz-repro-<mode>-<case>.bin` in the repository root, and the process exits
non-zero.

The Makefile shortcut is:

```sh
make fuzz
```

## Mutations

Font mutations include truncation, random byte flips, boundary `u16`/`u32`
values in the directory, corrupted table counts and flavors, region copies,
randomized header pages and suffix growth. The base input is the 100-glyph
variable demo font (about 176 KiB), so cmap, glyf, GSUB, GPOS, GDEF, fvar and
gvar are all exercised.

JSON mutations start from a valid shape request and include random JSON-like
alphabets, byte corruption, truncation and appended bytes. HTTP mutations use
a valid POST request and drive the real header/body parser, including the
Content-Length and UTF-8 paths.

## What counts as success

- Panics are always failures. `catch_unwind` is used around each parse.
- A parse error is success.
- If a mutation still parses, the parsed font must pass `Font::validate`. A
  corrupt file that yields an inconsistent model is a failure.
- JSON that parses is re-serialized; serialization must not panic.
- HTTP parsing must return either a request or an error.

## Regression tests

`tests/malformed.rs` contains two acceptance tests:

1. **1,000 malformed fonts**: ten deterministic structural mutation families
   (truncation, checksum corruption, out-of-bounds offsets, duplicate tags,
   table-count corruption, bad flavor, invalid metrics table, deep maxp/loca/
   glyf/gvar/GSUB/GPOS/cmap corruption, random flips). Every case is wrapped in
   `catch_unwind`; at least 95% must be rejected, and any survivor must
   validate.
2. **Explicit structural corruption**: empty input, short files, TTC magic,
   truncated directory, half files, all-0xFF data and four-byte truncations of
   each core/variation table.

The parser has hard limits for file size, table count, glyphs, points,
contours, names, kerning, layout records, lookups and gvar tuples. Offsets and
lengths use checked arithmetic. The reader never indexes untrusted slices
directly. Recursion is limited to fixed-depth geometric subdivision; font and
layout parsers are iterative.

## Reproducing a failure

Every fuzzer case is a pure function of the base asset, mutation family and
seed. Record the seed from the header, the mode and the iteration printed on
failure. The saved binary is a complete input. Add it to `tests/malformed.rs`
or a new regression test before changing the parser.

## Non-goals

- No cargo-fuzz/libFuzzer dependency; Glyph is std-only at build and runtime.
- No coverage-guided corpus evolution or corpus downloads.
- No network or external font corpus.
- Fuzzing is not part of `cargo test`; the deterministic 1,000-case regression
  test is. The longer driver is a developer/acceptance tool.
