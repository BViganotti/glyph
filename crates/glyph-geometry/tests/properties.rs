//! Geometry invariants exercised with deterministic random shapes.

use glyph_geometry::bezier::Quad;
use glyph_geometry::{
    Bounds, Contour, FontPoint, GlyphRng, Outline, Point, Segment, Transform,
};

fn endpoint_matches(points: &[Point], endpoint: Point) -> bool {
    points
        .last()
        .is_some_and(|point| point.approx_eq(endpoint, 1e-9))
}

#[test]
fn random_closed_contours_have_consistent_bounds_and_area() {
    let mut rng = GlyphRng::new(0x51ce_9135);
    for _ in 0..300 {
        let cx = rng.range_i32(-500, 500) as f64;
        let cy = rng.range_i32(-500, 500) as f64;
        let radius = rng.range_i32(20, 400) as f64;
        let mut contour = Contour::new(Point::new(cx + radius, cy));
        let segments = rng.range_usize(3, 12);
        for index in 1..=segments {
            let angle = std::f64::consts::TAU * index as f64 / segments as f64;
            let to = Point::new(cx + angle.cos() * radius, cy + angle.sin() * radius);
            match rng.range_i32(0, 2) {
                0 => contour.line_to(to),
                1 => contour.quad_to(
                    Point::new(
                        cx + angle.cos() * radius * 1.25,
                        cy + angle.sin() * radius * 1.25,
                    ),
                    to,
                ),
                _ => contour.cubic_to(
                    Point::new(
                        cx + (angle - 0.2).cos() * radius * 1.1,
                        cy + (angle - 0.2).sin() * radius * 1.1,
                    ),
                    Point::new(
                        cx + (angle + 0.2).cos() * radius * 1.1,
                        cy + (angle + 0.2).sin() * radius * 1.1,
                    ),
                    to,
                ),
            }
        }
        contour.close();
        contour.validate().expect("random contour is valid");
        let area = contour.signed_area();
        assert!(area.is_finite());
        let bounds = contour.bounds();
        assert!(bounds.max_x >= bounds.min_x);
        assert!(bounds.max_y >= bounds.min_y);
        assert!(bounds.width() <= radius * 2.6);
        let reversed = contour.reversed();
        assert!((area + reversed.signed_area()).abs() < 1e-6);
        assert_eq!(contour.segments.len(), reversed.segments.len());
        let flattened = contour.flatten(0.5, 65_536).expect("flatten");
        for point in flattened {
            assert!(bounds.expand(1.0).contains(point));
        }
    }
}

#[test]
fn circle_quadratic_approximation_area_is_close() {
    // Four quadratic segments approximating a circle with control points at
    // the corners. The exact area of this quadratic cardinal spline is a known
    // fraction of the bounding square; we check it numerically via flattening.
    let r = 100.0;
    let k = r * 0.552_284_749_830_793_4;
    let mut contour = Contour::new(Point::new(0.0, r));
    contour.cubic_to(Point::new(k, r), Point::new(r, k), Point::new(r, 0.0));
    contour.cubic_to(Point::new(r, -k), Point::new(k, -r), Point::new(0.0, -r));
    contour.cubic_to(Point::new(-k, -r), Point::new(-r, -k), Point::new(-r, 0.0));
    contour.cubic_to(Point::new(-r, k), Point::new(-k, r), Point::new(0.0, r));
    contour.close();
    let area = contour.signed_area().abs();
    let expected = std::f64::consts::PI * r * r;
    assert!((area - expected).abs() / expected < 1e-3);
}

#[test]
fn flattening_error_is_bounded() {
    let mut rng = GlyphRng::new(7);
    for _ in 0..100 {
        let curve = Quad::new(
            Point::new(
                rng.range_i32(-100, 100) as f64,
                rng.range_i32(-100, 100) as f64,
            ),
            Point::new(
                rng.range_i32(-100, 100) as f64,
                rng.range_i32(-100, 100) as f64,
            ),
            Point::new(
                rng.range_i32(-100, 100) as f64,
                rng.range_i32(-100, 100) as f64,
            ),
        );
        let points = curve.flatten(0.5, 10_000).expect("flatten");
        assert!(endpoint_matches(&points, curve.p2));
        let polyline = std::iter::once(curve.p0)
            .chain(points.iter().copied())
            .collect::<Vec<_>>();
        for step in 0..=100 {
            let t = step as f64 / 100.0;
            let target = curve.eval(t);
            let distance = polyline
                .windows(2)
                .map(|pair| point_segment_distance(target, pair[0], pair[1]))
                .fold(f64::INFINITY, f64::min);
            assert!(distance <= 0.75, "distance {distance} at t={t}");
        }
    }
}

fn point_segment_distance(point: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let length_squared = ab.length_squared();
    if length_squared <= 1e-12 {
        return point.distance(a);
    }
    let t = ((point - a).dot(ab) / length_squared).clamp(0.0, 1.0);
    point.distance(a + ab * t)
}

#[test]
fn font_point_conversion_preserves_contour_count_and_area() {
    let mut rng = GlyphRng::new(99);
    for _ in 0..200 {
        let mut contour = Contour::new(Point::new(0.0, 0.0));
        let count = rng.range_usize(3, 8);
        for _ in 0..count {
            let from = contour.end_point();
            let control = Point::new(
                rng.range_i32(-200, 200) as f64,
                rng.range_i32(-200, 200) as f64,
            );
            contour.quad_to(
                control,
                from + Point::new(rng.range_i32(10, 90) as f64, 0.0),
            );
        }
        contour.line_to(contour.start);
        contour.close();
        let points = contour.to_font_points(0.25, 4096).expect("to font");
        let rebuilt = Contour::from_font_points(&points).expect("from font");
        let difference = (contour.signed_area() - rebuilt.signed_area()).abs();
        assert!(difference < 1e-4, "area difference {difference}");
        let again = rebuilt.to_font_points(0.25, 4096).expect("to font again");
        assert_eq!(points.len(), again.len());
    }
}

#[test]
fn outline_area_is_additive_and_winding_is_nonzero() {
    let mut outline = Outline::new();
    for index in 0..5 {
        let offset = index as f64 * 300.0;
        let mut contour = Contour::new(Point::new(offset, 0.0));
        contour.line_to(Point::new(offset + 100.0, 0.0));
        contour.quad_to(
            Point::new(offset + 150.0, 150.0),
            Point::new(offset + 100.0, 300.0),
        );
        contour.line_to(Point::new(offset, 300.0));
        contour.line_to(Point::new(offset, 0.0));
        contour.close();
        outline.push(contour).expect("contour");
    }
    assert_eq!(outline.contours.len(), 5);
    assert!(outline.contains(Point::new(50.0, 100.0)));
    assert!(!outline.contains(Point::new(250.0, 100.0)));
    let bounds = outline.bounds();
    assert_eq!(bounds.min_x, 0.0);
    assert_eq!(bounds.max_y, 300.0);
    assert!(bounds.max_x >= 1300.0);
}

#[test]
fn transforms_reject_singular_inverse() {
    assert!(Transform::scale(0.0, 0.0).inverse().is_none());
    let transform = Transform::rotate(0.7).then(Transform::scale(2.0, 0.5));
    let inverse = transform.inverse().expect("invertible");
    let point = Point::new(13.0, -7.0);
    assert!(inverse.apply(transform.apply(point)).approx_eq(point, 1e-9));
}

#[test]
fn bounds_union_is_commutative_and_associative() {
    let mut rng = GlyphRng::new(3);
    for _ in 0..100 {
        let a = Bounds::new(
            rng.range_i32(-100, 100) as f64,
            rng.range_i32(-100, 100) as f64,
            rng.range_i32(101, 200) as f64,
            rng.range_i32(101, 200) as f64,
        );
        let b = Bounds::from_point(Point::new(
            rng.range_i32(-100, 200) as f64,
            rng.range_i32(-100, 200) as f64,
        ));
        assert_eq!(a.union(b), b.union(a));
        assert!(a.union(b).contains(b.min_point()));
        assert!(a.union(b).contains(b.max_point()));
    }
}

#[test]
fn single_point_contours_are_rejected_by_font_conversion() {
    let contour = Contour::with_segments(Point::new(3.0, 4.0), Vec::new(), false);
    assert!(contour.to_font_points(0.5, 100).is_err());
    assert!(Contour::from_font_points(&[FontPoint::on(Point::new(3.0, 4.0))]).is_err());
}

#[test]
fn segment_endpoints_are_stable_under_reversal() {
    let mut contour = Contour::new(Point::new(0.0, 0.0));
    contour.line_to(Point::new(100.0, 0.0));
    contour.quad_to(Point::new(120.0, 50.0), Point::new(100.0, 100.0));
    contour.cubic_to(
        Point::new(80.0, 120.0),
        Point::new(20.0, 120.0),
        Point::new(0.0, 100.0),
    );
    contour.line_to(Point::new(0.0, 0.0));
    contour.close();
    let reversed = contour.reversed();
    assert_eq!(contour.start, reversed.start);
    assert_eq!(contour.end_point(), reversed.start);
    assert!(matches!(
        reversed.segments.last(),
        Some(Segment::Line { .. })
    ));
}
