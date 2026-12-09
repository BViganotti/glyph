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

## Implemented layering in detail

### Geometry

`Point`, `Bounds` and `Transform` are value types with finite checks. Bezier
curves evaluate, split, compute conservative flatness and exact extrema bounds;
flattening is stack-based with a fixed depth and point budget. `Contour` stores
a start point plus line/quadratic/cubic segments and provides exact Green's
theorem area via fixed Gauss quadrature, nonzero winding, reversal, transforms
and a canonical TrueType point conversion. `Outline` validates contour counts
and area/winding over multiple contours.

### Font

The binary layer exposes a checked `Reader` and append-only `Writer`. SFNT
assembly validates ranges and overlaps, sorts tags, aligns tables and patches
the head adjustment. Table modules own their models and parse/write functions:
metrics, cmap, glyf/loca, name, post, kern, layout/GDEF/GSUB/GPOS, fvar/gvar.
`Font` composes these with `Glyph`s and validation. Parser limits are constants
in `error.rs`. Writer output is canonical and tested for byte equality.

### Shaping

`plan` resolves script/language feature sets and lookup order. `buffer` holds
glyph ids and clusters with bounded edits. `gsub` applies typed lookups with
GDEF-aware skip rules. `gpos` initializes advances from variable metrics and
applies positioning, then legacy kerning only when GPOS has no pair lookups.
`shape` maps characters, groups combining clusters, runs the pipeline and can
reverse simple RTL output.

### Layout

`break_lines` is a bounded greedy breaker with a measurement callback. It
preserves explicit newlines, trims trailing space for measurement, avoids
splitting combining marks and always makes progress. `layout_text` shapes each
line with the real engine, scales font units to CSS pixels, computes baselines
and aligns/justifies positioned glyphs. The Studio consumes this API directly.

### Studio

`Studio::bind` creates the demo project and token, binds 127.0.0.1 and exposes
the listener. `run` accepts bounded connections in threads, catches handler
panics and routes to `server`. `http` parses requests and writes hardened
responses. `project` owns the font transaction, JSON views, shaping and export.
`json` is an independent bounded parser/serializer. `assets` embeds the original
HTML/CSS/JS. SSE subscribers have bounded queues and are cleaned up on write
failure. Undo/redo snapshots are bounded to 40 and are never persisted.

## Error boundary map

| Boundary | Failure result |
|---|---|
| font bytes | `FontError`, never panic; checksums verified |
| layout bytes | `FontError::Unsupported` or `Malformed` |
| geometry inputs | `GeometryError`; finite checks at API edges |
| shaping | `ShapeError` over validated models |
| layout | `LayoutError` wrapping shape errors |
| HTTP | `HttpError` → 400/405/413/431 |
| Studio transaction | `ApiFailure` → 4xx JSON and font rollback |
| browser | toast/error text, never an uncaught page error in tests |

## Determinism boundaries

No library reads the clock, filesystem or network except the Studio token
generator, listener and fixed browser command. Font `head` timestamps are
constant. JSON object keys are sorted. Pixel output is not part of any library
contract; the Playwright test compares canvas pixels only as a UI smoke signal.
