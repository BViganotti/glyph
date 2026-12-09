# Shaping

Glyph's shaping engine is an original implementation of the OpenType GSUB and
GPOS subsets in [FONT_FORMAT.md](FONT_FORMAT.md). It does not call HarfBuzz,
FreeType, ICU, a browser shaper, or any oracle. Tests compare it with an
independent, intentionally small reference implementation in the repository.

## Pipeline

```
text --cmap--> glyph buffer (gid + cluster)
     --GSUB--> substituted buffer
     --GPOS--> positioned glyphs (advance + offset)
     --legacy kern fallback--> final glyph run
```

`shape_text(font, text, options)` returns a `ShapedRun` containing positioned
glyphs, cluster indices, script, direction, enabled feature tags and the
original text. Each `PositionedGlyph` has `glyph_id`, `cluster`, `x_advance`,
`y_advance`, `x_offset` and `y_offset` in font units.

## Planning

Default features are:

```
ccmp locl rlig calt clig liga kern mark mkmk
```

`ShapeOptions::features` adds tags (for example `salt`, `ss01`, `dist`);
`disabled_features` removes tags. The plan selects the script/language system
from the GSUB/GPOS layout, gathers referenced feature indices, filters by the
enabled tags, sorts lookup indices in lookup-list order and deduplicates them.
A required feature is always enabled. If a layout table has no script records,
all features whose tags are enabled are considered.

Script detection uses Latin, Greek and Cyrillic ranges and falls back to
`DFLT`; options can override it. This is a Latin/Greek/Cyrillic workbench, not
a universal shaper. Arabic, Indic, Hebrew, SE Asian and other complex scripts
need context lookups, reordering and IUP behavior that are outside the
supported subset.

## Clusters

Clusters are Unicode scalar indices in the input string. Combining marks
(common combining ranges plus glyphs classified as marks in GDEF) take the
cluster of the preceding base. A ligature's cluster is the minimum of its
components. Mark-to-base attachment also copies the base cluster to the mark.
The shaped order is left-to-right; right-to-left is an explicit glyph-order
reversal for simple runs, not a full bidi/joining implementation.

## GSUB application

Lookups are applied left to right in lookup order:

- **Single** replaces a coverage glyph with its parallel substitute.
- **Alternate** selects `feature_value` from the alternate set, bounded; an
  out-of-range value leaves the glyph unchanged.
- **Ligature** matches components in set order, skipping glyphs according to
  lookup flags. The first component becomes the ligature, matched component
  positions are removed, skipped marks remain, and clusters merge.

Lookup flags are honored through GDEF classes:

| Flag | Behavior |
|---|---|
| `IgnoreBaseGlyphs` | skips base/component class glyphs |
| `IgnoreLigatures` | skips ligature class glyphs |
| `IgnoreMarks` | skips mark class glyphs |
| mark attachment type | only marks of the matching attachment class participate |
| mark filtering set | only marks in the named GDEF set participate |

## GPOS application

- **Single positioning** adds x/y placement and advance adjustments.
- **Pair positioning** finds the next non-ignored glyph and applies both value
  records. Pair records are sorted and binary-searched.
- **Class pair positioning** maps both glyphs to classes and applies the matrix
  cell. The demo font uses this for `A/V`-style class kerning.
- **Mark-to-base** finds the nearest preceding base covered by the lookup,
  applies `base anchor − mark anchor` and subtracts the intervening advances.
  The mark advance is not changed; its cluster becomes the base cluster.

If the `kern` feature is enabled and the GPOS plan contains no pair lookups,
legacy `kern` pairs are applied to adjacent glyphs. When GPOS pair lookups are
present, they exclusively determine pair kerning. This prevents double
kerning.

Variable metrics are initialized per glyph from `fvar`/`gvar`; GPOS anchors and
kerning values remain default-instance values. The demo font's variable axes
therefore affect advances and outlines, not anchor positions.

## Example

```rust
use glyph_shape::{shape_text, ShapeOptions};

let run = shape_text(&font, "fi AV e\u{301}", &ShapeOptions::default())?;
for glyph in &run.glyphs {
    println!("{} cluster={} advance={}", glyph.glyph_id, glyph.cluster, glyph.x_advance);
}
```

## Bounds and soundness

- Input is capped at 100,000 characters and the buffer at 100,000 glyphs.
- Substitutions never grow the buffer; ligatures shrink it.
- Feature values and alternate indices are bounded.
- Coverage lookup uses binary search over validated sorted arrays.
- Malformed lookup data is rejected at font parse time; the shaper is total
  over validated models and returns `ShapeError` rather than panicking.
- Integer advances and offsets saturate in `i32`.

## Testing

`tests/shaping_fixtures.rs` contains 100 fixtures produced from ten texts and
ten feature profiles. Each compares glyph IDs, clusters and advances against a
separate reference shaper. Twelve literal golden fixtures pin concrete expected
values (including `AV`, `To`, `fi`, marks, alternates, single positioning and
axis endpoints). Unit tests cover lookup flags, ligature clusters, alternating
selection, class kerning, mark attachment and legacy kerning fallback.

## Limits and non-goals

Not supported: contextual and chaining substitutions, extension lookups,
multiple subtables per lookup, device/variation indices in value records,
mark-to-ligature, cursive attachment, script-specific reordering, bidi,
line-level Indian/Southeast Asian shaping, color glyphs, and IUP. These are
documented in [LIMITATIONS.md](../LIMITATIONS.md) rather than approximated.
