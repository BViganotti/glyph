# Font format support

Glyph reads and writes a deliberately small, sound subset of SFNT/OpenType.
Anything outside the subset is rejected with a diagnostic; the parser never
guesses at unsupported structures. The writer always emits TrueType-flavored
SFNTs (`0x00010000`).

## Binary conventions

- Big-endian, as required by SFNT.
- `F2DOT14` (`i16 / 16384`) and `Fixed` (`i32 / 65536`) are used for variation
  data and version fields.
- Coordinates are font units. The model stores `f64`; the writer validates and
  rounds to `i16`. Any coordinate outside −32768..32767 is rejected.
- Reading and writing use a checked cursor. Every table range, subtable offset
  and string offset is verified against its enclosing buffer before access.
- Tables are assembled in ascending tag order, aligned to four bytes, with
  table checksums recalculated. `head.checkSumAdjustment` is patched so the
  whole-file checksum is `0xB1B0AFBA`.
- The parser verifies table checksums and rejects mismatches. This is stricter
  than many production font loaders, and intentional: a corrupted authored
  file must fail loudly, not shape incorrectly.

## Required tables

| Tag | Support |
|---|---|
| `head` | version 1.0, magic, units/em 16..16384, global bbox, long `loca` |
| `hhea` | version 1.0, ascender/descender/line gap, metrics counts and extrema |
| `maxp` | version 1.0, glyph count and simple-outline maxima |
| `hmtx` | advances and left side bearings, trailing-advance compression |
| `cmap` | one format 4 subtable written; formats 0, 4, 6, 12 read (BMP only) |
| `loca` | short and long formats read; long format written |
| `glyf` | simple glyphs only, quadratic point streams, no instructions |
| `name` | format 0/1 read, format 0 Windows-Unicode written |
| `post` | format 2 custom names written; format 3 read, custom names read |

`OS/2` version 4 is written for interoperability and its x-height/cap-height
fields are read when present. `kern` format 0 horizontal pairs are read and
written.

### `glyf` details

A glyph record contains a positive contour count, a bounding box, contour end
points, zero instruction length, repeat-compressed flags and x/y deltas. The
writer emits explicit on- and off-curve points and only simple glyphs.
Composite glyphs (negative contour counts) and embedded instructions are
unsupported and rejected.

An outline with no contours is encoded with equal `loca` offsets. The
canonical point conversion in `glyph-geometry` makes `glyf` point streams
round-trip exactly: implied on-curve points are inserted while reading, and a
final on-curve point equal to the start is omitted while writing.

### `cmap` details

Writing creates a single platform 3/encoding 1 format 4 subtable. Segments map
consecutive code points with constant `idDelta`; a sentinel maps U+FFFF to zero.
Reading tries Windows Unicode, Unicode platform, then BMP Windows subtables.
Format 12 groups that extend past U+FFFF are rejected as unsupported rather
than silently truncated. The last valid mapping for a code point wins, and
missing characters shape with glyph zero.

## Names and metrics

`name` strings are decoded as UTF-16BE for Unicode platforms and Latin-1 for
the Macintosh fallback. The best English Windows record is preferred, then any
Unicode record. Writing emits English Windows Unicode records. Glyph names are
ASCII, unique, and at most 255 bytes in the `post` table.

The model carries:

- units per em, ascender, descender, line gap;
- x-height, cap height, underline position/thickness;
- weight and width classes, italic angle, revision;
- family/subfamily/full/unique/PostScript/typographic names.

The writer derives `hhea` extrema, the head bounding box, `maxp` maxima and the
OS/2 first/last character from the actual outlines and cmap. `head` timestamps
are deterministic (`DEFAULT_CREATED`); wall-clock time is never written.

## Legacy kerning

The `kern` table reader accepts version 0, format 0, horizontal subtables and
merges their pairs. Values are stored in glyph-pair order, deduplicated, and
validated against the glyph count. The writer emits one sorted format 0
subtable with search parameters. Class-based kerning is represented through
GPOS PairPos format 2 instead.

## Hard limits

| Limit | Value |
|---|---:|
| font bytes | 64 MiB |
| table records | 512 |
| glyphs | 65,535 |
| points per glyph | 16,384 |
| contours per glyph | 4,096 |
| name string | 4,096 bytes |
| kerning pairs | 100,000 |
| layout scripts/features | 4,096 each |
| layout lookups | 4,096 |

Every parser loop is bounded by a validated count or by the enclosing table
length. No parser recursively visits untrusted structures without a fixed
depth bound.
