//! 2D points, axis-aligned bounds and affine transforms in font units.

use std::fmt;
use std::ops::{Add, Div, Mul, Neg, Sub};

/// Tolerance used when comparing geometric values in f64 space.
pub const EPSILON: f64 = 1e-9;

/// A point or vector in the plane.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const ZERO: Point = Point { x: 0.0, y: 0.0 };

    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub const fn from_i32(x: i32, y: i32) -> Self {
        Self {
            x: x as f64,
            y: y as f64,
        }
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    #[must_use]
    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    #[must_use]
    pub fn length_squared(self) -> f64 {
        self.x * self.x + self.y * self.y
    }

    #[must_use]
    pub fn distance(self, other: Point) -> f64 {
        (other - self).length()
    }

    #[must_use]
    pub fn distance_squared(self, other: Point) -> f64 {
        (other - self).length_squared()
    }

    #[must_use]
    pub fn dot(self, other: Point) -> f64 {
        self.x * other.x + self.y * other.y
    }

    /// The z component of the 3D cross product.
    #[must_use]
    pub fn cross(self, other: Point) -> f64 {
        self.x * other.y - self.y * other.x
    }

    #[must_use]
    pub fn lerp(self, other: Point, t: f64) -> Point {
        Point::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
        )
    }

    #[must_use]
    pub fn midpoint(self, other: Point) -> Point {
        Point::new((self.x + other.x) * 0.5, (self.y + other.y) * 0.5)
    }

    #[must_use]
    pub fn normalized(self) -> Option<Point> {
        let len = self.length();
        if len <= EPSILON {
            None
        } else {
            Some(self / len)
        }
    }

    /// Rotate counter-clockwise by `radians` around the origin.
    #[must_use]
    pub fn rotate(self, radians: f64) -> Point {
        let (s, c) = radians.sin_cos();
        Point::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }

    /// Round to the nearest font-unit grid. Ties round away from zero, matching
    /// the integer conversion used by the writer's checked path.
    #[must_use]
    pub fn round_units(self) -> (i32, i32) {
        (round_half_away(self.x), round_half_away(self.y))
    }

    /// True when both coordinates are within `units` of `other`.
    #[must_use]
    pub fn approx_eq(self, other: Point, tolerance: f64) -> bool {
        (self.x - other.x).abs() <= tolerance && (self.y - other.y).abs() <= tolerance
    }
}

fn round_half_away(value: f64) -> i32 {
    if value >= 0.0 {
        (value + 0.5).floor() as i32
    } else {
        (value - 0.5).ceil() as i32
    }
}

impl Add for Point {
    type Output = Point;
    fn add(self, rhs: Point) -> Point {
        Point::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Point {
    type Output = Point;
    fn sub(self, rhs: Point) -> Point {
        Point::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f64> for Point {
    type Output = Point;
    fn mul(self, rhs: f64) -> Point {
        Point::new(self.x * rhs, self.y * rhs)
    }
}

impl Div<f64> for Point {
    type Output = Point;
    fn div(self, rhs: f64) -> Point {
        Point::new(self.x / rhs, self.y / rhs)
    }
}

impl Neg for Point {
    type Output = Point;
    fn neg(self) -> Point {
        Point::new(-self.x, -self.y)
    }
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({:.3}, {:.3})", self.x, self.y)
    }
}

/// An axis-aligned bounding box. The empty box has inverted infinities.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Bounds {
    pub const EMPTY: Bounds = Bounds {
        min_x: f64::INFINITY,
        min_y: f64::INFINITY,
        max_x: f64::NEG_INFINITY,
        max_y: f64::NEG_INFINITY,
    };

    #[must_use]
    pub fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    #[must_use]
    pub fn from_point(point: Point) -> Self {
        Self::new(point.x, point.y, point.x, point.y)
    }

    #[must_use]
    pub fn from_points(points: &[Point]) -> Self {
        let mut bounds = Self::EMPTY;
        for &point in points {
            bounds.include(point);
        }
        bounds
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.min_x > self.max_x || self.min_y > self.max_y
    }

    pub fn include(&mut self, point: Point) {
        if !point.is_finite() {
            return;
        }
        self.min_x = self.min_x.min(point.x);
        self.min_y = self.min_y.min(point.y);
        self.max_x = self.max_x.max(point.x);
        self.max_y = self.max_y.max(point.y);
    }

    pub fn include_bounds(&mut self, other: Bounds) {
        if other.is_empty() {
            return;
        }
        self.include(Point::new(other.min_x, other.min_y));
        self.include(Point::new(other.max_x, other.max_y));
    }

    #[must_use]
    pub fn union(self, other: Bounds) -> Bounds {
        let mut result = self;
        result.include_bounds(other);
        result
    }

    #[must_use]
    pub fn expand(self, amount: f64) -> Bounds {
        if self.is_empty() {
            return self;
        }
        Self::new(
            self.min_x - amount,
            self.min_y - amount,
            self.max_x + amount,
            self.max_y + amount,
        )
    }

    #[must_use]
    pub fn width(self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            self.max_x - self.min_x
        }
    }

    #[must_use]
    pub fn height(self) -> f64 {
        if self.is_empty() {
            0.0
        } else {
            self.max_y - self.min_y
        }
    }

    #[must_use]
    pub fn min_point(self) -> Point {
        Point::new(self.min_x, self.min_y)
    }

    #[must_use]
    pub fn max_point(self) -> Point {
        Point::new(self.max_x, self.max_y)
    }

    #[must_use]
    pub fn center(self) -> Point {
        if self.is_empty() {
            Point::ZERO
        } else {
            Point::new(
                (self.min_x + self.max_x) * 0.5,
                (self.min_y + self.max_y) * 0.5,
            )
        }
    }

    #[must_use]
    pub fn contains(self, point: Point) -> bool {
        !self.is_empty()
            && point.x >= self.min_x
            && point.x <= self.max_x
            && point.y >= self.min_y
            && point.y <= self.max_y
    }

    #[must_use]
    pub fn intersects(self, other: Bounds) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.min_x <= other.max_x
            && other.min_x <= self.max_x
            && self.min_y <= other.max_y
            && other.min_y <= self.max_y
    }

    /// Round the box outwards to integers. Returns `None` for an empty box.
    #[must_use]
    pub fn round_outward(self) -> Option<[i32; 4]> {
        if self.is_empty() {
            return None;
        }
        Some([
            self.min_x.floor() as i32,
            self.min_y.floor() as i32,
            self.max_x.ceil() as i32,
            self.max_y.ceil() as i32,
        ])
    }
}

/// Affine transform using the familiar six-coefficient form:
/// `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    #[must_use]
    pub const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self { a, b, c, d, e, f }
    }

    #[must_use]
    pub const fn translate(dx: f64, dy: f64) -> Self {
        Self::new(1.0, 0.0, 0.0, 1.0, dx, dy)
    }

    #[must_use]
    pub const fn scale(sx: f64, sy: f64) -> Self {
        Self::new(sx, 0.0, 0.0, sy, 0.0, 0.0)
    }

    #[must_use]
    pub fn rotate(radians: f64) -> Self {
        let (s, c) = radians.sin_cos();
        Self::new(c, s, -s, c, 0.0, 0.0)
    }

    #[must_use]
    pub fn skew(x_radians: f64, y_radians: f64) -> Self {
        Self::new(1.0, y_radians.tan(), x_radians.tan(), 1.0, 0.0, 0.0)
    }

    #[must_use]
    pub fn apply(self, point: Point) -> Point {
        Point::new(
            self.a * point.x + self.c * point.y + self.e,
            self.b * point.x + self.d * point.y + self.f,
        )
    }

    /// Return `self` followed by `other`.
    #[must_use]
    pub fn then(self, other: Transform) -> Transform {
        Transform::new(
            other.a * self.a + other.c * self.b,
            other.b * self.a + other.d * self.b,
            other.a * self.c + other.c * self.d,
            other.b * self.c + other.d * self.d,
            other.a * self.e + other.c * self.f + other.e,
            other.b * self.e + other.d * self.f + other.f,
        )
    }

    #[must_use]
    pub fn determinant(self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    #[must_use]
    pub fn inverse(self) -> Option<Transform> {
        let det = self.determinant();
        if det.abs() <= EPSILON || !det.is_finite() {
            return None;
        }
        let inv = 1.0 / det;
        Some(Transform::new(
            self.d * inv,
            -self.b * inv,
            -self.c * inv,
            self.a * inv,
            (self.c * self.f - self.d * self.e) * inv,
            (self.b * self.e - self.a * self.f) * inv,
        ))
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        self.a.is_finite()
            && self.b.is_finite()
            && self.c.is_finite()
            && self.d.is_finite()
            && self.e.is_finite()
            && self.f.is_finite()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_arithmetic_and_lengths() {
        let a = Point::new(3.0, 4.0);
        assert_eq!(a.length(), 5.0);
        assert_eq!(a + Point::new(1.0, -2.0), Point::new(4.0, 2.0));
        assert_eq!(a * 2.0, Point::new(6.0, 8.0));
        assert_eq!(a.dot(Point::new(1.0, 0.0)), 3.0);
        assert_eq!(Point::new(1.0, 0.0).cross(Point::new(0.0, 1.0)), 1.0);
    }

    #[test]
    fn rotation_and_normalization() {
        let quarter = Point::new(1.0, 0.0).rotate(std::f64::consts::FRAC_PI_2);
        assert!(quarter.approx_eq(Point::new(0.0, 1.0), 1e-12));
        let unit = Point::new(8.0, 6.0).normalized().expect("nonzero");
        assert!((unit.length() - 1.0).abs() < 1e-12);
        assert!(Point::ZERO.normalized().is_none());
    }

    #[test]
    fn rounding_is_symmetric() {
        assert_eq!(Point::new(1.5, -1.5).round_units(), (2, -2));
        assert_eq!(Point::new(1.49, -1.49).round_units(), (1, -1));
    }

    #[test]
    fn bounds_union_and_rounding() {
        let mut bounds = Bounds::EMPTY;
        assert!(bounds.is_empty());
        bounds.include(Point::new(-1.2, 4.5));
        bounds.include(Point::new(7.8, -3.1));
        assert_eq!(bounds.width(), 9.0);
        assert_eq!(bounds.height(), 7.6);
        assert!(bounds.contains(Point::new(0.0, 0.0)));
        assert!(!bounds.contains(Point::new(9.0, 0.0)));
        assert_eq!(bounds.round_outward(), Some([-2, -4, 8, 5]));
        let other = Bounds::from_point(Point::new(20.0, 20.0));
        assert_eq!(bounds.union(other).max_x, 20.0);
    }

    #[test]
    fn transforms_compose_and_invert() {
        let transform = Transform::translate(10.0, 5.0)
            .then(Transform::scale(2.0, 3.0))
            .then(Transform::rotate(0.0));
        let mapped = transform.apply(Point::new(1.0, 1.0));
        assert_eq!(mapped, Point::new(22.0, 18.0));
        let inverse = transform.inverse().expect("invertible");
        assert!(inverse.apply(mapped).approx_eq(Point::new(1.0, 1.0), 1e-12));
    }

    #[test]
    fn singular_transform_has_no_inverse() {
        assert!(Transform::scale(0.0, 1.0).inverse().is_none());
    }
}
