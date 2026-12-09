//! Glyph geometry: points, bounds, bezier curves, contours and outlines.
//!
//! All math is deterministic, uses `f64`, and rejects non-finite input at the
//! API boundary. Operations that can produce unbounded growth accept explicit
//! limits and return errors rather than panicking.

#![forbid(unsafe_code)]

pub mod bezier;
pub mod contour;
pub mod error;
pub mod point;
pub mod rng;

pub use bezier::{Cubic, Quad};
pub use contour::{Contour, FontPoint, Outline, Segment};
pub use error::GeometryError;
pub use point::{Bounds, Point, Transform, EPSILON};
pub use rng::GlyphRng;
