# Contributing

Glyph is a single-maintainer demonstration project built in one continuous run,
but these rules keep changes honest.

## Environment

- Stable Rust ≥1.82.
- No external crates, dev-dependencies, vendored code or network access for the
  product.
- Node/Playwright is only for optional browser acceptance tests; never import
  it into application code.
- macOS is the primary development platform; the browser opener also compiles
  for Linux and Windows.

## Before changing code

Read [INVARIANTS.md](INVARIANTS.md) and [DECISIONS.md](DECISIONS.md). Changes to
supported tables or shaping features must update
[FONT_FORMAT.md](FONT_FORMAT.md), [SHAPING.md](SHAPING.md) and
[LIMITATIONS.md](../LIMITATIONS.md) in the same slice.

## Quality gates

```sh
cargo build --release
cargo test --workspace
cargo test --workspace --release
```

Both must be clean with zero warnings. New parser code must:

- use the checked `Reader`/`Writer`, never direct unchecked slicing of
  untrusted bytes;
- add explicit limits and checked arithmetic;
- bound recursion or use iteration;
- add malformed-input tests with `catch_unwind`;
- preserve deterministic output.

New shaper code must have unit fixtures plus an entry in the independent
reference model or a justification for why it is not expressible there. New UI
behavior should extend `tests/studio.spec.mjs` if it is part of the demo flow.

## Commit rules

- One vertical slice per commit: implementation, tests and docs.
- Every commit builds and passes the workspace tests.
- No CI configuration and no `.github/workflows`.
- Do not commit `target/`, `node_modules/`, artifacts or downloaded data.
- Generated examples must be produced by repository code and re-runnable.
- If a feature is blocked, implement the smallest sound fallback and document
  it in LIMITATIONS.md. Never fabricate shaping/round-trip results.

## Style

`rustfmt.toml` uses a 92-column width. Public items have doc comments. Errors
use specific enums and lowercase actionable messages. Unsafe code is forbidden
in every library. Tests use deterministic xorshift generators, not wall clock
or entropy.

## Reporting problems

Include the release build, the command, the exact input file if shareable, and
the failing assertion. Do not attach tokens from a running Studio. See
[SECURITY.md](SECURITY.md) for security reports.
