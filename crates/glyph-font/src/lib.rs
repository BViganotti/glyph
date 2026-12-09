//! Glyph font: an original SFNT/OpenType subset parser and writer.
//!
//! The supported subset is documented in `docs/FONT_FORMAT.md`. Unsupported
//! structures are rejected with a diagnostic instead of being guessed.

#![forbid(unsafe_code)]
