//! Geometry errors shared by contours, outlines and flattening.

use std::fmt;

/// Hard limits for geometric operations. They keep hostile or accidental input
/// from allocating without bound.
pub const MAX_CONTOUR_POINTS: usize = 16_384;
pub const MAX_OUTLINE_CONTOURS: usize = 4_096;
pub const MAX_FLATTEN_POINTS: usize = 65_536;
pub const MAX_FLATTEN_DEPTH: u8 = 18;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GeometryError {
    /// A coordinate or transform was NaN or infinite.
    NonFinite,
    /// An explicit cap was reached.
    LimitExceeded { what: &'static str, limit: usize },
    /// A segment or contour that cannot represent a shape was supplied.
    Degenerate(&'static str),
    /// A contour has no segments or no valid start point.
    EmptyContour,
    /// A contour is not closed where a closed contour is required.
    OpenContour,
    /// Variation data did not match the default outline shape.
    IncompatibleVariation {
        expected_points: usize,
        found_points: usize,
    },
}

impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GeometryError::NonFinite => write!(f, "geometry contains a non-finite coordinate"),
            GeometryError::LimitExceeded { what, limit } => {
                write!(f, "{what} exceeds the limit of {limit}")
            }
            GeometryError::Degenerate(what) => write!(f, "degenerate geometry: {what}"),
            GeometryError::EmptyContour => write!(f, "contour has no segments"),
            GeometryError::OpenContour => write!(f, "contour is not closed"),
            GeometryError::IncompatibleVariation {
                expected_points,
                found_points,
            } => write!(
                f,
                "variation has {found_points} segments but the default has {expected_points}"
            ),
        }
    }
}

impl std::error::Error for GeometryError {}
