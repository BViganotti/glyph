# Architecture

Glyph is a Cargo workspace with a thin launcher at the root and five libraries.
Every layer is deterministic and testable without the browser.

```
         +-------------------+
         |  glyph (launcher) |
         +---------+---------+
                   |
           +-------v--------+
           | glyph-studio   |  HTTP/SSE, JSON, embedded UI, demo font
           +-------+--------+
                   |
        +----------+-----------+
        |                      |
 +------v------+        +------v------+
 | glyph-layout|        | glyph-shape |
 +------+------+        +------+------+
        |                      |
        +----------+-----------+
                   |
           +-------v--------+
           |  glyph-font    |  SFNT model, tables, variations
           +-------+--------+
                   |
           +-------v--------+
           | glyph-geometry |  points, curves, contours
           +----------------+
```

## Dependency rules

- Dependencies point downward only. `glyph-geometry` has no workspace
  dependencies. `glyph-font` depends on geometry. `glyph-shape` depends on both.
  `glyph-layout` adds shaping. `glyph-studio` sits on top.
- No library depends on the Studio, the filesystem, the network or the clock,
  except the Studio server itself.
- Font parsing and writing are pure functions over bytes and typed models.
- The shaping engine consumes typed GSUB/GPOS rules; it never inspects raw
  table bytes.

## Error philosophy

Public fallible APIs return `Result<T, E>` with specific error enums. Parsers
carry an I/O cursor that checks every offset and length against the input and
against compile-time or table-local limits. There is no `unwrap` on untrusted
data. Numeric conversions are checked. Recursion is forbidden in parsers; all
walks are iterative.

## Determinism

- Fonts serialize tables in tag order, glyphs in glyph order, cmap segments in
  code point order, and kerning pairs in numeric order.
- Points are stored as integer font units. Parser and writer use checked
  conversion; out-of-range values are rejected at validation time.
- Timestamps in `head` come from a fixed build epoch by default. The Studio can
  pass an explicit revision but does not write wall-clock time into a font.
- JSON serialization uses sorted object keys.

## Shaping model

`glyph-font` owns a typed layout model (`gsub`, `gpos`, `gdef`, scripts,
features, lookups). `glyph-shape` builds an enabled-lookup plan for a script,
language and feature set, applies GSUB then GPOS over a bounded glyph buffer,
and returns glyphs with cluster indices, advances and offsets. Variation
instances affect advances and outlines; anchors and kerning remain
default-instance values, which is documented in LIMITATIONS.md.

## Studio model

The server owns a `Mutex<Project>` and a bounded list of SSE subscribers.
Requests are size-limited, parsed without recursion, and authenticated by a
per-process random token. Every mutation validates the edited glyph/font,
broadcasts a small event, and responds with the updated state. The browser is
same-origin; there are no external resources.

## Testing strategy

- Unit tests next to modules.
- Property tests with an in-repo deterministic PRNG (no proptest crate).
- Golden binary tests for tables and complete fonts.
- Round-trip tests (model -> bytes -> model -> bytes).
- Shaping fixtures with explicit expected glyph/cluster/advance data.
- A separate, deliberately simple reference shaper in tests for cross-checking
  a subset of GSUB/GPOS behavior.
- Deterministic malformed-input campaigns over mutated fonts.
- Studio smoke tests through the real HTTP server without a browser; a
  Playwright script exercises the browser flow.
