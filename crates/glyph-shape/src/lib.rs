//! Glyph shaping: substitution, positioning, clusters and shaped glyph runs.
//!
//! The engine consumes Glyph's typed layout model and applies the supported
//! OpenType lookup subset. It never falls back to an external shaper.

#![forbid(unsafe_code)]

pub mod buffer;
pub mod error;
pub mod plan;

pub use buffer::{Buffer, BufferGlyph, MAX_BUFFER_GLYPHS};
pub use error::ShapeError;
pub use plan::{build_plan, detect_script, Direction, LookupRun, ShapeOptions, ShapePlan};
