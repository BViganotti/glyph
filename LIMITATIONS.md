# Limitations

Glyph intentionally implements a small, sound subset. When a format or feature
is not supported, the parser or shaper returns an error rather than fabricating
behavior. This file lists every known gap in v1.

## Font formats

- **TrueType only.** The reader accepts `0x00010000`/`true` SFNTs. CFF/CFF2,
  `OTTO` flavor, TrueType collections (`ttcf`), WOFF/WOFF2 and SVG-in-OpenType
  are rejected.
- **Simple glyphs only.** Composite glyphs, instructions/hinting, and glyph
  variations using composite components are not supported.
- **One subtable per layout lookup.** Extension lookups, contextual lookups,
  chaining lookups, multiple subtables, feature parameters, Device tables and
  variation indices are rejected.
- **No IUP.** `gvar` tuples must either be implicit all-point tuples or list
  every point explicitly. Sparse tuples are rejected because interpolating
  unmentioned points incorrectly would be worse than an error.
- **No intermediate `gvar` regions.** Peak tuples with intermediate start/end
  records are rejected. Glyph writes axis-end tuples only.
- **BMP `cmap` only.** Format 12 groups extending beyond U+FFFF are rejected.
  Supplementary-plane characters are not mappable.
- **One name table encoding on write.** English Windows Unicode records are
  written; localized records from parsed fonts are preserved in the model when
  present, but writing re-emits one Windows record per name ID.
- **Standard Macintosh `post` names are not embedded.** Format 2 standard
  indices become `glyphN`; custom names are preserved. Glyph's own writer uses
  custom names.
- **Legacy kerning is format 0 horizontal only.** Class-based kerning is
  provided through GPOS PairPos format 2, not legacy `kern` classes.
- **No hinting or rasterization.** Glyph stores and exports outlines and
  metrics; the browser test draws outlines on a canvas. There is no font
  rasterizer.
- **No color fonts, emoji presentation, vertical metrics/layout, or OT-SVG.**

## Shaping

- Supported scripts are Latin, Greek, Cyrillic and common punctuation. Script
  detection is range-based and falls back to `DFLT`.
- Arabic, Hebrew, Devanagari, other Indic scripts, Thai, Khmer, Myanmar, Hangul
  composition, Mongolian, and complex SE Asian shaping are not implemented.
- No bidi algorithm, no joining/cursive attachment, no syllable reordering, no
  contextual GSUB, no mark-to-ligature, no mark-to-mark attachment, no
  required-ligature handling beyond the selected feature set.
- Right-to-left support reverses glyph order for simple runs. It does not
  reverse kerning appropriately for RTL scripts.
- GPOS anchors and kerning are default-instance values. `gvar` variation of
  anchors is not applied to positioning.
- Legacy `kern` is only used when the GPOS plan has no pair lookups; the engine
  does not attempt to combine legacy and GPOS kerning.
- Clusters are scalar indices, not grapheme clusters or UTF-8 byte offsets.
- Combining-mark detection is a common-range list, not full Unicode general
  category data.
- The engine caps input at 100,000 characters. No line/itemization UAX #14 or
  UAX #29 segmentation is implemented; line breaking is a documented greedy
  breaker over spaces, hyphens and long-word fallback.

## Layout

- Greedy line breaking only. No Knuth–Plass optimal breaking, hyphenation
  dictionary, kinsoku, or full Unicode line-break classes.
- Justification distributes extra width equally at inter-word spaces; it does
  not use glyph-specific space components or variable tracking.
- No vertical text layout, ruby, tabs with tab stops, floats, bidi runs, or
  shaping across line boundaries (each line is shaped independently, so a
  ligature never spans a line).
- The layout engine shapes candidate lines repeatedly; this is correct but
  intentionally favors soundness over speed for very large documents.
- Maximum text is 1 MiB and 10,000 lines per layout.

## Studio

- The UI is an editor for the default instance. Axis sliders preview variable
  advances/outlines and update the specimen; there is not a full per-master
  point editor for editing individual variation tuples.
- Structural point edits (changing point counts) drop that glyph's variation
  tuples. This is a documented fallback, not a hidden approximation.
- No font import/file-open UI. The working font is the authored demo font;
  export produces a complete TrueType file.
- No project persistence to disk. State lives in memory until the process
  exits; export is the save path.
- Kerning is displayed through shaping but there is no dedicated pair editor.
- Undo history is bounded to 40 states and is not persisted.
- SSE can drop a notification if a subscriber's bounded queue is full; the UI
  re-fetches state on the next event and exposes a revision pill.
- Playwright is a development-only npm dependency. The shipped binary and UI
  have no npm/runtime dependency and make no network requests. Browser tests
  are not run by `cargo test`.

## Engineering and delivery

- No CI/CD workflows by requirement.
- No external crates; custom JSON, HTTP, font, variation, shaping and layout
  code.
- Benchmarks are single-machine wall-clock measurements, not statistical
  benchmark-framework results. They are reported as measured and are not used
  to claim performance parity.
- Coverage is measured with LLVM source-based instrumentation when the
  toolchain provides it. Generated code and test harnesses are included in the
  denominator; the report names the exact command.
- Fonts produced by other tools may parse but are not guaranteed to rewrite
  byte-identically if they use equivalent alternate encodings. Glyph's own
  output is canonical and binary-stable.

If something is blocked in a future change, the smallest sound fallback belongs
here, with a test proving the behavior is explicit rather than fabricated.
