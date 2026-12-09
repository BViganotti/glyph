//! Glyph layout: line breaking, alignment and positioned text runs.

#![forbid(unsafe_code)]

pub mod error;
pub mod line;

pub use error::{LayoutError, MAX_LINES, MAX_TEXT_BYTES};
pub use line::{break_lines, LineBreak, LineBreakConfig};
