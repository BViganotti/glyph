//! Shaping errors.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShapeError {
    InputTooLong { chars: usize, limit: usize },
    GlyphLimit { glyphs: usize, limit: usize },
    InvalidGlyph(u16),
    InvalidLookup(&'static str),
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShapeError::InputTooLong { chars, limit } => {
                write!(f, "input has {chars} characters; limit is {limit}")
            }
            ShapeError::GlyphLimit { glyphs, limit } => {
                write!(f, "shaped run has {glyphs} glyphs; limit is {limit}")
            }
            ShapeError::InvalidGlyph(glyph) => write!(f, "invalid glyph id {glyph}"),
            ShapeError::InvalidLookup(what) => write!(f, "invalid shaping lookup: {what}"),
        }
    }
}

impl std::error::Error for ShapeError {}
