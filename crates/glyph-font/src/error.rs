//! Font errors and hard parser limits.

use std::fmt;

/// Maximum accepted font file size (64 MiB). Glyph fonts are much smaller.
pub const MAX_FONT_BYTES: usize = 64 * 1024 * 1024;
/// Maximum table records in one SFNT.
pub const MAX_TABLES: usize = 512;
/// Maximum glyphs in a font.
pub const MAX_GLYPHS: usize = 65_535;
/// Maximum points in one simple glyph.
pub const MAX_GLYPH_POINTS: usize = 16_384;
/// Maximum contours in one glyph.
pub const MAX_GLYPH_CONTOURS: usize = 4_096;
/// Maximum variation axes.
pub const MAX_AXES: usize = 16;
/// Maximum named instances.
pub const MAX_INSTANCES: usize = 1_024;
/// Maximum layout lookups per table.
pub const MAX_LOOKUPS: usize = 4_096;
/// Maximum subtables per lookup.
pub const MAX_SUBTABLES: usize = 4_096;
/// Maximum scripts/languages/features in a layout table.
pub const MAX_LAYOUT_RECORDS: usize = 4_096;
/// Maximum coverage/class ranges parsed from a table.
pub const MAX_CLASS_RANGES: usize = 65_536;
/// Maximum string length in the name table.
pub const MAX_NAME_LENGTH: usize = 4_096;
/// Maximum entries in a name table.
pub const MAX_NAME_RECORDS: usize = 4_096;
/// Maximum kerning pairs read from a legacy kern table.
pub const MAX_KERN_PAIRS: usize = 100_000;
/// Maximum tuples in one glyph's variation data.
pub const MAX_GLYPH_TUPLES: usize = 4_096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontError {
    UnexpectedEof {
        offset: usize,
        needed: usize,
        available: usize,
    },
    Malformed(&'static str),
    Unsupported(&'static str),
    LimitExceeded {
        what: &'static str,
        limit: usize,
    },
    DuplicateTable {
        tag: [u8; 4],
    },
    MissingTable {
        tag: [u8; 4],
    },
    InvalidValue {
        what: &'static str,
        value: i64,
    },
    Geometry(glyph_geometry::GeometryError),
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FontError::UnexpectedEof {
                offset,
                needed,
                available,
            } => write!(
                f,
                "unexpected end of data at offset {offset}: needed {needed} bytes, {available} available"
            ),
            FontError::Malformed(message) => write!(f, "malformed font: {message}"),
            FontError::Unsupported(message) => write!(f, "unsupported font structure: {message}"),
            FontError::LimitExceeded { what, limit } => {
                write!(f, "{what} exceeds the supported limit of {limit}")
            }
            FontError::DuplicateTable { tag } => {
                write!(f, "duplicate table '{}'", crate::sfnt::tag_string(*tag))
            }
            FontError::MissingTable { tag } => {
                write!(f, "missing required table '{}'", crate::sfnt::tag_string(*tag))
            }
            FontError::InvalidValue { what, value } => {
                write!(f, "invalid value for {what}: {value}")
            }
            FontError::Geometry(error) => write!(f, "outline geometry: {error}"),
        }
    }
}

impl std::error::Error for FontError {}

impl From<glyph_geometry::GeometryError> for FontError {
    fn from(value: glyph_geometry::GeometryError) -> Self {
        FontError::Geometry(value)
    }
}
