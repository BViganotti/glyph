//! Glyph shaping: substitution, positioning, clusters and shaped glyph runs.
//!
//! The engine consumes Glyph's typed layout model and applies the supported
//! OpenType lookup subset. It never falls back to an external shaper.

#![forbid(unsafe_code)]

pub mod buffer;
pub mod error;
pub mod gpos;
pub mod gsub;
pub mod lookup;
pub mod plan;
pub mod shape;

pub use buffer::{Buffer, BufferGlyph, MAX_BUFFER_GLYPHS};
pub use error::ShapeError;
pub use gpos::{apply_gpos, apply_legacy_kerning, PositionedGlyph};
pub use gsub::apply_gsub;
pub use plan::{build_plan, detect_script, Direction, LookupRun, ShapeOptions, ShapePlan};
pub use shape::{is_combining_mark, shape_text, ShapedRun, MAX_INPUT_CHARS};
