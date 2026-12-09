//! Glyph shaping: substitution, positioning, clusters and shaped glyph runs.
//!
//! The engine consumes Glyph's typed layout model and applies the supported
//! OpenType lookup subset. It never falls back to an external shaper.

#![forbid(unsafe_code)]
