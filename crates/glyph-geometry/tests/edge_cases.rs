//! Geometry edge cases that guard the public API against degenerate input.

use glyph_geometry::bezier::{Cubic, Quad};
use glyph_geometry::{
    Bounds, Contour, FontPoint, GeometryError, Point, Segment, Transform,
};

#[test]
fn empty_bounds_are_explicit_and_safe() {
    let empty = Bounds::EMPTY;
    assert!(empty.is_empty());
    assert_eq!(empty.width(), 0.0);
    assert_eq!(empty.height(), 0.0);
    assert_eq!(empty.center(), Point::ZERO);
    assert!(!empty.contains(Point::ZERO));
    assert!(!empty.intersects(Bounds::from_point(Point::ZERO)));
    assert_eq!(empty.round_outward(), None);
    assert_eq!(empty.expand(10.0), empty);
}

#[test]
fn inverted_bounds_are_empty() {
    let bounds = Bounds::new(10.0, 10.0, 0.0, 0.0);
    assert!(bounds.is_empty());
    assert_eq!(
        bounds.union(Bounds::from_point(Point::new(5.0, 5.0))),
        Bounds::new(5.0, 5.0, 5.0, 5.0)
    );
}

#[test]
fn degenerate_curves_flatten_without_hanging() {
    let point = Point::new(3.0, 4.0);
    let quad = Quad::new(point, point, point);
    assert_eq!(quad.flatten(0.1, 100).expect("flatten"), vec![point]);
    let cubic = Cubic::new(point, point, point, point);
    assert_eq!(cubic.flatten(0.1, 100).expect("flatten"), vec![point]);
    assert_eq!(quad.length(0.1), 0.0);
    assert_eq!(cubic.length(0.1), 0.0);
}

#[test]
fn zero_length_and_non_finite_segments_are_reported() {
    let mut contour = Contour::new(Point::ZERO);
    contour.line_to(Point::new(0.0, 0.0));
    contour.quad_to(Point::new(f64::INFINITY, 0.0), Point::new(1.0, 0.0));
    assert!(matches!(contour.validate(), Err(GeometryError::NonFinite)));
}

#[test]
fn contours_require_segments_for_validation() {
    let contour = Contour::new(Point::ZERO);
    assert_eq!(contour.validate(), Err(GeometryError::EmptyContour));
    assert!(contour.flatten(0.5, 100).is_err());
    assert_eq!(contour.signed_area(), 0.0);
}

#[test]
fn transform_apply_with_non_finite_values_is_detectable() {
    let transform = Transform::new(f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0);
    assert!(!transform.is_finite());
    assert!(transform.inverse().is_none());
}

#[test]
fn open_contour_reversal_preserves_endpoints() {
    let mut contour = Contour::new(Point::new(1.0, 2.0));
    contour.line_to(Point::new(5.0, 2.0));
    contour.quad_to(Point::new(7.0, 5.0), Point::new(5.0, 8.0));
    let reversed = contour.reversed();
    assert_eq!(reversed.start, Point::new(5.0, 8.0));
    assert_eq!(reversed.end_point(), Point::new(1.0, 2.0));
    assert!(!reversed.closed);
}

#[test]
fn single_point_font_contours_are_rejected() {
    assert!(Contour::from_font_points(&[]).is_err());
    assert!(Contour::from_font_points(&[FontPoint::on(Point::ZERO)]).is_err());
}

#[test]
fn duplicate_closing_points_are_canonicalized() {
    let points = vec![
        FontPoint::on(Point::new(0.0, 0.0)),
        FontPoint::on(Point::new(10.0, 0.0)),
        FontPoint::on(Point::new(0.0, 0.0)),
    ];
    let contour = Contour::from_font_points(&points).expect("contour");
    let rebuilt = contour.to_font_points(0.25, 100).expect("points");
    assert_eq!(
        rebuilt,
        [
            FontPoint::on(Point::new(0.0, 0.0)),
            FontPoint::on(Point::new(10.0, 0.0))
        ]
    );
}

#[test]
fn segment_area_matches_flattened_shoelace() {
    let mut contour = Contour::new(Point::new(0.0, 0.0));
    contour.cubic_to(
        Point::new(20.0, 80.0),
        Point::new(90.0, 90.0),
        Point::new(120.0, 10.0),
    );
    contour.line_to(Point::new(0.0, 0.0));
    contour.close();
    let exact = contour.signed_area().abs();
    let points = contour.flatten(0.001, 65_536).expect("flatten");
    let mut approximate = 0.0;
    for pair in points.windows(2) {
        approximate += pair[0].cross(pair[1]);
    }
    approximate = (approximate * 0.5).abs();
    assert!((exact - approximate).abs() / exact < 1e-4);
}

#[test]
fn segment_endpoints_are_consistent() {
    let segments = [
        Segment::Line {
            to: Point::new(1.0, 1.0),
        },
        Segment::Quad {
            control: Point::new(2.0, 3.0),
            to: Point::new(4.0, 1.0),
        },
        Segment::Cubic {
            c1: Point::new(5.0, 0.0),
            c2: Point::new(6.0, 2.0),
            to: Point::new(7.0, 1.0),
        },
    ];
    for segment in segments {
        let to = segment.to();
        assert!(to.is_finite());
        let from = Point::ZERO;
        assert!(segment.eval(from, 0.0).approx_eq(from, 1e-9));
        assert!(segment.eval(from, 1.0).approx_eq(to, 1e-9));
    }
}
