//! Quadratic and cubic bezier curves: evaluation, splitting, exact bounds,
//! adaptive flattening and length.

use crate::error::{GeometryError, MAX_FLATTEN_DEPTH, MAX_FLATTEN_POINTS};
use crate::point::{Bounds, Point};

fn lerp(a: Point, b: Point, t: f64) -> Point {
    a.lerp(b, t)
}

/// A quadratic bezier curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub p0: Point,
    pub p1: Point,
    pub p2: Point,
}

impl Quad {
    #[must_use]
    pub const fn new(p0: Point, p1: Point, p2: Point) -> Self {
        Self { p0, p1, p2 }
    }

    #[must_use]
    pub fn eval(self, t: f64) -> Point {
        let mt = 1.0 - t;
        self.p0 * (mt * mt) + self.p1 * (2.0 * mt * t) + self.p2 * (t * t)
    }

    #[must_use]
    pub fn derivative(self, t: f64) -> Point {
        let mt = 1.0 - t;
        (self.p1 - self.p0) * (2.0 * mt) + (self.p2 - self.p1) * (2.0 * t)
    }

    /// Split at `t` using de Casteljau's algorithm.
    #[must_use]
    pub fn split(self, t: f64) -> (Quad, Quad) {
        let a = lerp(self.p0, self.p1, t);
        let b = lerp(self.p1, self.p2, t);
        let mid = lerp(a, b, t);
        (Quad::new(self.p0, a, mid), Quad::new(mid, b, self.p2))
    }

    #[must_use]
    pub fn bounds(self) -> Bounds {
        let mut bounds = Bounds::from_points(&[self.p0, self.p2]);
        if let Some(t) = solve_quadratic_extremum(self.p0.x, self.p1.x, self.p2.x) {
            bounds.include(self.eval(t));
        }
        if let Some(t) = solve_quadratic_extremum(self.p0.y, self.p1.y, self.p2.y) {
            bounds.include(self.eval(t));
        }
        bounds
    }

    /// Flatten to a polyline whose deviation is at most `tolerance` font units.
    /// The returned vector excludes `p0` and includes `p2`.
    pub fn flatten(
        self,
        tolerance: f64,
        max_points: usize,
    ) -> Result<Vec<Point>, GeometryError> {
        if !self.p0.is_finite() || !self.p1.is_finite() || !self.p2.is_finite() {
            return Err(GeometryError::NonFinite);
        }
        let tolerance = tolerance.max(1e-6);
        let max_points = max_points.min(MAX_FLATTEN_POINTS);
        let mut out = Vec::new();
        let mut stack = vec![(self, 0u8)];
        while let Some((curve, depth)) = stack.pop() {
            if out.len() + stack.len() + 2 > max_points {
                return Err(GeometryError::LimitExceeded {
                    what: "flattened points",
                    limit: max_points,
                });
            }
            let flatness = quad_flatness(curve);
            if flatness <= tolerance || depth >= MAX_FLATTEN_DEPTH {
                out.push(curve.p2);
                continue;
            }
            let (left, right) = curve.split(0.5);
            stack.push((right, depth + 1));
            stack.push((left, depth + 1));
        }
        Ok(out)
    }

    /// Approximate arc length by flattening.
    #[must_use]
    pub fn length(self, tolerance: f64) -> f64 {
        match self.flatten(tolerance, MAX_FLATTEN_POINTS) {
            Ok(points) => polyline_length(self.p0, &points),
            Err(_) => self.p0.distance(self.p2),
        }
    }
}

/// A cubic bezier curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cubic {
    pub p0: Point,
    pub p1: Point,
    pub p2: Point,
    pub p3: Point,
}

impl Cubic {
    #[must_use]
    pub const fn new(p0: Point, p1: Point, p2: Point, p3: Point) -> Self {
        Self { p0, p1, p2, p3 }
    }

    #[must_use]
    pub fn eval(self, t: f64) -> Point {
        let mt = 1.0 - t;
        self.p0 * (mt * mt * mt)
            + self.p1 * (3.0 * mt * mt * t)
            + self.p2 * (3.0 * mt * t * t)
            + self.p3 * (t * t * t)
    }

    #[must_use]
    pub fn derivative(self, t: f64) -> Point {
        let mt = 1.0 - t;
        (self.p1 - self.p0) * (3.0 * mt * mt)
            + (self.p2 - self.p1) * (6.0 * mt * t)
            + (self.p3 - self.p2) * (3.0 * t * t)
    }

    #[must_use]
    pub fn split(self, t: f64) -> (Cubic, Cubic) {
        let a = lerp(self.p0, self.p1, t);
        let b = lerp(self.p1, self.p2, t);
        let c = lerp(self.p2, self.p3, t);
        let d = lerp(a, b, t);
        let e = lerp(b, c, t);
        let mid = lerp(d, e, t);
        (
            Cubic::new(self.p0, a, d, mid),
            Cubic::new(mid, e, c, self.p3),
        )
    }

    #[must_use]
    pub fn bounds(self) -> Bounds {
        let mut bounds = Bounds::from_points(&[self.p0, self.p3]);
        for t in solve_cubic_extrema(self.p0.x, self.p1.x, self.p2.x, self.p3.x) {
            bounds.include(self.eval(t));
        }
        for t in solve_cubic_extrema(self.p0.y, self.p1.y, self.p2.y, self.p3.y) {
            bounds.include(self.eval(t));
        }
        bounds
    }

    pub fn flatten(
        self,
        tolerance: f64,
        max_points: usize,
    ) -> Result<Vec<Point>, GeometryError> {
        if !self.p0.is_finite()
            || !self.p1.is_finite()
            || !self.p2.is_finite()
            || !self.p3.is_finite()
        {
            return Err(GeometryError::NonFinite);
        }
        let tolerance = tolerance.max(1e-6);
        let max_points = max_points.min(MAX_FLATTEN_POINTS);
        let mut out = Vec::new();
        let mut stack = vec![(self, 0u8)];
        while let Some((curve, depth)) = stack.pop() {
            if out.len() + stack.len() + 2 > max_points {
                return Err(GeometryError::LimitExceeded {
                    what: "flattened points",
                    limit: max_points,
                });
            }
            // Scale flatness by chord length: long segments deserve a tighter
            // absolute measure, short ones should finish quickly.
            let flatness = cubic_flatness(curve);
            if flatness <= tolerance || depth >= MAX_FLATTEN_DEPTH {
                out.push(curve.p3);
                continue;
            }
            let (left, right) = curve.split(0.5);
            stack.push((right, depth + 1));
            stack.push((left, depth + 1));
        }
        Ok(out)
    }

    #[must_use]
    pub fn length(self, tolerance: f64) -> f64 {
        match self.flatten(tolerance, MAX_FLATTEN_POINTS) {
            Ok(points) => polyline_length(self.p0, &points),
            Err(_) => self.p0.distance(self.p3),
        }
    }

    /// A single quadratic curve that shares endpoints and matches the cubic at
    /// t=0.5. Used only as a preview/approximation; callers that need bounded
    /// error should split first.
    #[must_use]
    pub fn as_quad_midpoint(self) -> Quad {
        let mid = self.eval(0.5);
        let control = mid * 2.0 - (self.p0 + self.p3) * 0.5;
        Quad::new(self.p0, control, self.p3)
    }
}

fn polyline_length(start: Point, points: &[Point]) -> f64 {
    let mut total = 0.0;
    let mut previous = start;
    for &point in points {
        total += previous.distance(point);
        previous = point;
    }
    total
}

fn quad_flatness(curve: Quad) -> f64 {
    // Distance of the control point from the chord; exact maximum deviation is
    // half this value, but using the control distance gives a conservative
    // subdivision criterion.
    let chord = curve.p2 - curve.p0;
    let chord_len = chord.length();
    if chord_len <= 1e-12 {
        curve.p1.distance(curve.p0)
    } else {
        ((curve.p1 - curve.p0).cross(chord) / chord_len).abs()
    }
}

fn cubic_flatness(curve: Cubic) -> f64 {
    let chord = curve.p3 - curve.p0;
    let chord_len = chord.length();
    if chord_len <= 1e-12 {
        curve.p1.distance(curve.p0).max(curve.p2.distance(curve.p0))
    } else {
        let d1 = ((curve.p1 - curve.p0).cross(chord) / chord_len).abs();
        let d2 = ((curve.p2 - curve.p0).cross(chord) / chord_len).abs();
        d1.max(d2)
    }
}

/// Solve derivative of the quadratic bezier for t in (0,1).
fn solve_quadratic_extremum(p0: f64, p1: f64, p2: f64) -> Option<f64> {
    let denom = p0 - 2.0 * p1 + p2;
    if denom.abs() <= 1e-12 {
        return None;
    }
    let t = (p0 - p1) / denom;
    if t > 0.0 && t < 1.0 && t.is_finite() {
        Some(t)
    } else {
        None
    }
}

/// Solve derivative of the cubic bezier for roots in (0,1).
fn solve_cubic_extrema(p0: f64, p1: f64, p2: f64, p3: f64) -> Vec<f64> {
    // derivative / 3 = a t² + b t + c
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = 2.0 * (p0 - 2.0 * p1 + p2);
    let c = p1 - p0;
    let mut roots = Vec::new();
    if a.abs() <= 1e-12 {
        if b.abs() > 1e-12 {
            let t = -c / b;
            if t > 0.0 && t < 1.0 {
                roots.push(t);
            }
        }
        return roots;
    }
    let discriminant = b * b - 4.0 * a * c;
    if discriminant < 0.0 {
        return roots;
    }
    let sqrt = discriminant.sqrt();
    for t in [(-b + sqrt) / (2.0 * a), (-b - sqrt) / (2.0 * a)] {
        if t > 0.0 && t < 1.0 && t.is_finite() {
            roots.push(t);
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quad_endpoints_and_midpoint() {
        let curve = Quad::new(
            Point::new(0.0, 0.0),
            Point::new(50.0, 100.0),
            Point::new(100.0, 0.0),
        );
        assert_eq!(curve.eval(0.0), curve.p0);
        assert_eq!(curve.eval(1.0), curve.p2);
        assert_eq!(curve.eval(0.5), Point::new(50.0, 50.0));
        let bounds = curve.bounds();
        assert_eq!(bounds.min_x, 0.0);
        assert_eq!(bounds.max_x, 100.0);
        assert!((bounds.max_y - 50.0).abs() < 1e-9);
    }

    #[test]
    fn cubic_split_preserves_endpoints_and_midpoint() {
        let curve = Cubic::new(
            Point::new(0.0, 0.0),
            Point::new(20.0, 80.0),
            Point::new(80.0, 80.0),
            Point::new(100.0, 0.0),
        );
        let mid = curve.eval(0.5);
        let (left, right) = curve.split(0.5);
        assert_eq!(left.p0, curve.p0);
        assert_eq!(left.p3, mid);
        assert_eq!(right.p0, mid);
        assert_eq!(right.p3, curve.p3);
        for t in [0.0, 0.1, 0.3, 0.49] {
            assert!(left.eval(t).approx_eq(curve.eval(t * 0.5), 1e-9));
        }
    }

    #[test]
    fn cubic_bounds_are_exact_at_extrema() {
        let curve = Cubic::new(
            Point::new(0.0, 0.0),
            Point::new(0.0, 100.0),
            Point::new(100.0, 100.0),
            Point::new(100.0, 0.0),
        );
        let bounds = curve.bounds();
        assert_eq!(bounds.min_x, 0.0);
        assert_eq!(bounds.max_x, 100.0);
        assert!((bounds.max_y - 75.0).abs() < 1e-9);
    }

    #[test]
    fn flattening_respects_tolerance_and_limits() {
        let curve = Cubic::new(
            Point::new(0.0, 0.0),
            Point::new(0.0, 500.0),
            Point::new(500.0, 500.0),
            Point::new(500.0, 0.0),
        );
        let points = curve.flatten(0.05, 4096).expect("flatten");
        assert!(points.len() > 4);
        assert_eq!(*points.last().expect("points"), curve.p3);
        let coarse = curve.flatten(50.0, 4096).expect("flatten");
        assert!(coarse.len() < points.len());
        assert!(matches!(
            curve.flatten(0.0001, 3),
            Err(GeometryError::LimitExceeded { .. })
        ));
    }

    #[test]
    fn length_of_straight_cubic_matches_chord() {
        let curve = Cubic::new(
            Point::new(0.0, 0.0),
            Point::new(30.0, 0.0),
            Point::new(60.0, 0.0),
            Point::new(100.0, 0.0),
        );
        assert!((curve.length(0.01) - 100.0).abs() < 1e-6);
    }

    #[test]
    fn non_finite_curves_are_rejected() {
        let curve = Quad::new(Point::ZERO, Point::new(f64::NAN, 1.0), Point::new(1.0, 1.0));
        assert_eq!(curve.flatten(0.1, 10), Err(GeometryError::NonFinite));
    }
}
