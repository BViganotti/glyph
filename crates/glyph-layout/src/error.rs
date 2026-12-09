//! Text layout errors and limits.

use std::fmt;

pub const MAX_TEXT_BYTES: usize = 1_048_576;
pub const MAX_LINES: usize = 10_000;

#[derive(Clone, Debug, PartialEq)]
pub enum LayoutError {
    InvalidWidth,
    InvalidFontSize,
    InvalidLineHeight,
    InvalidMeasure,
    TooManyLines { limit: usize },
    TextTooLong { bytes: usize, limit: usize },
    Shape(glyph_shape::ShapeError),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayoutError::InvalidWidth => {
                write!(f, "layout width must be finite and positive")
            }
            LayoutError::InvalidFontSize => {
                write!(f, "font size must be between 0.5 and 4096")
            }
            LayoutError::InvalidLineHeight => {
                write!(f, "line height factor must be between 0.5 and 5")
            }
            LayoutError::InvalidMeasure => {
                write!(f, "text measurement returned an invalid width")
            }
            LayoutError::TooManyLines { limit } => {
                write!(f, "layout exceeds the limit of {limit} lines")
            }
            LayoutError::TextTooLong { bytes, limit } => {
                write!(f, "text has {bytes} bytes; the limit is {limit}")
            }
            LayoutError::Shape(error) => write!(f, "shaping failed during layout: {error}"),
        }
    }
}

impl std::error::Error for LayoutError {}

impl From<glyph_shape::ShapeError> for LayoutError {
    fn from(value: glyph_shape::ShapeError) -> Self {
        LayoutError::Shape(value)
    }
}
