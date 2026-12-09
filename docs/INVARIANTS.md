# Invariants

These are the contracts the code and tests enforce. They are listed here so
that a change that violates one is understood as a correctness bug, not a test
inconvenience.

## Geometry

- Every public geometry input is finite at the API boundary, or the operation
  returns `GeometryError::NonFinite`.
- Flattening never exceeds depth 18 or the explicit point budget. A curve that
  cannot be flattened within budget returns an error, never an unbounded list.
- Closing a contour and then reversing it negates signed area and preserves
  bounds up to floating point.
- A contour's signed area is exactly the Green's-theorem integral for its
  segments (Gauss quadrature is exact for the cubic degree used).
- Winding is nonzero: overlapping same-winding contours fill; opposite-winding
  holes cut out.
- `to_font_points` / `from_font_points` is exact for canonical quadratic point
  streams, including implied on-curve points and a missing explicit duplicate
  final start point.

## Font

- A font has 1..65,535 glyphs, a unique non-empty ASCII name per glyph, and a
  family name in the `name` table.
- Every cmap, kerning, GDEF, coverage, class and layout glyph index is within
  the glyph count.
- Coverage arrays are sorted and unique; layout features, scripts and language
  systems reference in-range feature/lookup indices.
- All tables are within the file, do not overlap, and have valid checksums on
  read. Table writes are sorted, aligned and checksum-adjusted.
- Simple glyph point counts are within limits; contours are closed before
  export; point coordinates fit `i16`; deltas fit the `glyf` encoding.
- `gvar` tuples cover every glyph point plus four phantoms when axes exist, or
  the table is omitted. Parsed sparse/intermediate data is rejected.
- Variation endpoint values are exact master deltas; interior values are
  piecewise-linear per axis and additive across axes.
- `advance` and `lsb` are non-negative/`i16` respectively after instancing;
  structural edits invalidate stale variation tuples.
- Writer output parses back to the same model; authored fonts rewrite
  byte-identically.

## Shaping

- Buffer size is bounded by input chars/lookup limits; GSUB never grows it.
- Ligature cluster = minimum component cluster; mark cluster = base cluster.
- Lookup flags skip the appropriate GDEF classes and mark sets; class pair
  positioning only applies when the first glyph is in coverage.
- A feature not referenced by the selected language system (and not required)
  does not contribute lookups.
- GPOS pair kerning and legacy kerning never both apply to the same run.
- Shaping over a validated model never panics; malformed models fail at parse.
- A run's width equals the sum of its glyph advances.

## Layout

- Line ranges are non-overlapping and progress through the text; only newline
  bytes may be skipped between lines.
- No line starts with a combining mark.
- Rendered lines never exceed the configured width except when a single
  unbreakable unit is wider, which is reported as an overflow rather than
  silently truncated.
- Clusters within a line are nondecreasing for LTR runs.
- Alignment shifts do not change advances; justification only adds inter-word
  spacing; the final line of a paragraph is not justified.
- All positioned coordinates are finite; invalid font size/width/leading is
  rejected before shaping.

## Studio

- Every mutation validates the full font and either commits a new revision or
  restores the previous font exactly.
- Revisions increase after successful mutations and after undo/redo; failed
  edits do not consume revisions.
- API JSON responses have deterministic object key order.
- All state-changing HTTP requests are authenticated, same-origin, JSON and
  size-bounded.
- The exported TTF is re-parsed and validated before being sent.
- The UI never injects server strings with `innerHTML`; text content is used for
  user-controlled glyph names and text.

## Tests as enforcement

Violations are expected to fail at least one of:

- geometry unit/property/edge tests;
- 100-font round-trip and export-invariant tests;
- 1,000 malformed-font and 1,000 JSON/HTTP regressions;
- 100 shaping fixtures and literal goldens;
- variable endpoint/midpoint tests;
- Studio transaction/API/SSE and Playwright tests.
