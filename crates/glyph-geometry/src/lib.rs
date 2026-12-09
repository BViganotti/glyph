//! Glyph geometry: points, bounds, bezier curves, contours and outlines.
//!
//! All math is deterministic, uses `f64`, and rejects non-finite input at the
//! API boundary. Operations that can produce unbounded growth accept explicit
//! limits and return errors rather than panicking.

#![forbid(unsafe_code)]
