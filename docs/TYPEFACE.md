# The Glyph Sans typeface

The demo font is authored in this repository, not imported. It exists to make
every Studio feature immediately visible and to give shaping tests a realistic
but fully controlled font.

## Construction

- 1000-unit em; baseline 0; cap height 700; x-height 500; ascender 800;
  descender −200.
- 100 glyphs: `.notdef`, space, printable ASCII, combining acute, `fi`, `fl`,
  and a single-storey `g.alt` alternate.
- Each character is a set of centerline strokes. At build time, strokes expand
  into rectangles plus diamond joins with a weight-dependent thickness
  (70 font units at weight 100, 190 at weight 900). Overlapping same-winding
  contours create solid, join-free shapes under nonzero fill.
- Curves (O, C, G, S, etc.) are sampled arcs; outlines are line segments. This
  keeps point counts stable across masters and avoids cubic-to-quadratic
  surprises in the variable data.
- The Pen tool in the Studio draws true cubic beziers; exported cubics are
  approximated to quadratic TrueType outlines within a tolerance.

## Variable design space

| Axis | Tag | Min | Default | Max |
|---|---|---:|---:|---:|
| Weight | `wght` | 100 | 400 | 900 |
| Width | `wdth` | 75 | 100 | 125 |
| Slant | `slnt` | 0 | 0 | 12 |

- Weight changes stroke thickness only. The ink mass increases while skeleton
  positions stay put.
- Width scales x around each glyph's advance center and scales the advance.
- Slant skews x by `y · tan(angle)`; the slant axis starts at 0.
- Six `gvar` tuples per glyph (two per axis) are generated from endpoint
  masters. Each tuple carries every outline point plus four phantom points,
  including advance/lsb deltas, so metrics vary correctly.
- Named instances: Light, Regular, Bold, Bold Italic.

## OpenType features

- GSUB `liga`: `f i → fi`, `f l → fl`.
- GSUB `salt`: `g → g.alt`.
- GPOS `kern`: class pair kerning (A/T/Y/L against V/W/Y/T/o) plus explicit
  pairs (`Ta`, `Ya`, `Wa`).
- GPOS `mark`: combining acute attaches to A, o, a and the other base glyphs
  at category-appropriate top anchors.
- GDEF: base, ligature and mark classes; mark attachment class 1; mark glyph
  set containing the acute.

## Why this font

- It exercises cmap, glyf/loca, hmtx, name/post, GDEF, GSUB, GPOS, `kern`,
  `fvar` and `gvar` in one export.
- Its simple topology makes shape fixtures deterministic and comprehensible.
- Its axes can be inspected at endpoints and midpoints without an external
  master file.
- It demonstrates real shaping features while remaining original work
  generated from code in `crates/glyph-studio/src/demo/glyphs.rs`.

It is not a production text face and does not attempt optical sizing, hinting,
kerning completeness or language coverage.
