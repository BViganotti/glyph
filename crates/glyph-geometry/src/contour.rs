//! Convex path segments, contours, quadratic-font point conversion and
//! geometric queries.
//!
//! A contour is a start point plus a sequence of line, quadratic and cubic
//! segments. Closed contours are filled using the nonzero winding rule.

use crate::bezier::{Cubic, Quad};
use crate::error::{
    GeometryError, MAX_CONTOUR_POINTS, MAX_FLATTEN_POINTS, MAX_OUTLINE_CONTOURS,
};
use crate::point::{Bounds, Point, Transform, EPSILON};

/// A single path segment. The start point lives in the owning contour/previous
/// segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Line { to: Point },
    Quad { control: Point, to: Point },
    Cubic { c1: Point, c2: Point, to: Point },
}

impl Segment {
    #[must_use]
    pub const fn to(self) -> Point {
        match self {
            Segment::Line { to } | Segment::Quad { to, .. } | Segment::Cubic { to, .. } => to,
        }
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        match self {
            Segment::Line { to } => to.is_finite(),
            Segment::Quad { control, to } => control.is_finite() && to.is_finite(),
            Segment::Cubic { c1, c2, to } => c1.is_finite() && c2.is_finite() && to.is_finite(),
        }
    }

    #[must_use]
    pub fn bounds(self, from: Point) -> Bounds {
        match self {
            Segment::Line { to } => Bounds::from_points(&[from, to]),
            Segment::Quad { control, to } => Quad::new(from, control, to).bounds(),
            Segment::Cubic { c1, c2, to } => Cubic::new(from, c1, c2, to).bounds(),
        }
    }

    #[must_use]
    pub fn eval(self, from: Point, t: f64) -> Point {
        match self {
            Segment::Line { to } => from.lerp(to, t),
            Segment::Quad { control, to } => Quad::new(from, control, to).eval(t),
            Segment::Cubic { c1, c2, to } => Cubic::new(from, c1, c2, to).eval(t),
        }
    }

    /// Flatten to points excluding `from`, including the endpoint.
    pub fn flatten(
        self,
        from: Point,
        tolerance: f64,
        max_points: usize,
    ) -> Result<Vec<Point>, GeometryError> {
        match self {
            Segment::Line { to } => Ok(vec![to]),
            Segment::Quad { control, to } => {
                Quad::new(from, control, to).flatten(tolerance, max_points)
            }
            Segment::Cubic { c1, c2, to } => {
                Cubic::new(from, c1, c2, to).flatten(tolerance, max_points)
            }
        }
    }

    #[must_use]
    pub fn transform(self, transform: Transform) -> Segment {
        match self {
            Segment::Line { to } => Segment::Line {
                to: transform.apply(to),
            },
            Segment::Quad { control, to } => Segment::Quad {
                control: transform.apply(control),
                to: transform.apply(to),
            },
            Segment::Cubic { c1, c2, to } => Segment::Cubic {
                c1: transform.apply(c1),
                c2: transform.apply(c2),
                to: transform.apply(to),
            },
        }
    }

    /// Reverse this segment when walking a contour backwards.
    #[must_use]
    pub fn reversed(self) -> Segment {
        match self {
            Segment::Line { to } => Segment::Line { to },
            Segment::Quad { control, to } => Segment::Quad { control, to },
            Segment::Cubic { c1, c2, to } => Segment::Cubic {
                c1: c2,
                c2: c1,
                to,
            },
        }
    }

    /// Contribution to the signed area integral, relative to `from`.
    #[must_use]
    pub fn area_contribution(self, from: Point) -> f64 {
        match self {
            Segment::Line { to } => from.cross(to) * 0.5,
            Segment::Quad { control, to } => {
                // Degree-elevate the quadratic to a cubic, then integrate.
                let c1 = from + (control - from) * (2.0 / 3.0);
                let c2 = to + (control - to) * (2.0 / 3.0);
                cubic_area_contribution(from, c1, c2, to)
            }
            Segment::Cubic { c1, c2, to } => cubic_area_contribution(from, c1, c2, to),
        }
    }
}

/// Gauss-Legendre 5-point quadrature on [-1, 1]. The area integrand is a
/// degree-5 polynomial, so this is exact up to floating-point rounding.
const GAUSS_NODES: [f64; 5] = [
    0.0,
    -0.538_469_310_105_683_1,
    0.538_469_310_105_683_1,
    -0.906_179_845_938_664,
    0.906_179_845_938_664,
];
const GAUSS_WEIGHTS: [f64; 5] = [
    0.568_888_888_888_888_9,
    0.478_628_670_499_366_5,
    0.478_628_670_499_366_5,
    0.236_926_885_056_189_1,
    0.236_926_885_056_189_1,
];

fn cubic_area_contribution(p0: Point, p1: Point, p2: Point, p3: Point) -> f64 {
    let curve = Cubic::new(p0, p1, p2, p3);
    let mut sum = 0.0;
    for (node, weight) in GAUSS_NODES.iter().zip(GAUSS_WEIGHTS.iter()) {
        let t = (node + 1.0) * 0.5;
        let point = curve.eval(t);
        let derivative = curve.derivative(t);
        sum += weight * (point.x * derivative.y - point.y * derivative.x);
    }
    sum * 0.25
}

/// An on-curve or off-curve point in the TrueType point stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontPoint {
    pub point: Point,
    pub on_curve: bool,
}

impl FontPoint {
    #[must_use]
    pub const fn on(point: Point) -> Self {
        Self {
            point,
            on_curve: true,
        }
    }

    #[must_use]
    pub const fn off(point: Point) -> Self {
        Self {
            point,
            on_curve: false,
        }
    }
}

/// A path contour.
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    pub start: Point,
    pub segments: Vec<Segment>,
    pub closed: bool,
}

impl Contour {
    #[must_use]
    pub fn new(start: Point) -> Self {
        Self {
            start,
            segments: Vec::new(),
            closed: false,
        }
    }

    #[must_use]
    pub fn with_segments(start: Point, segments: Vec<Segment>, closed: bool) -> Self {
        Self {
            start,
            segments,
            closed,
        }
    }

    pub fn line_to(&mut self, to: Point) {
        self.segments.push(Segment::Line { to });
    }

    pub fn quad_to(&mut self, control: Point, to: Point) {
        self.segments.push(Segment::Quad { control, to });
    }

    pub fn cubic_to(&mut self, c1: Point, c2: Point, to: Point) {
        self.segments.push(Segment::Cubic { c1, c2, to });
    }

    pub fn close(&mut self) {
        self.closed = true;
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    #[must_use]
    pub fn end_point(&self) -> Point {
        self.segments
            .last()
            .map(|segment| segment.to())
            .unwrap_or(self.start)
    }

    #[must_use]
    pub fn point_count(&self) -> usize {
        self.segments
            .iter()
            .map(|segment| match segment {
                Segment::Line { .. } => 2,
                Segment::Quad { .. } => 3,
                Segment::Cubic { .. } => 4,
            })
            .sum()
    }

    pub fn validate(&self) -> Result<(), GeometryError> {
        if !self.start.is_finite() {
            return Err(GeometryError::NonFinite);
        }
        if self.segments.is_empty() {
            return Err(GeometryError::EmptyContour);
        }
        if self.segments.len() > MAX_CONTOUR_POINTS {
            return Err(GeometryError::LimitExceeded {
                what: "contour segments",
                limit: MAX_CONTOUR_POINTS,
            });
        }
        for segment in &self.segments {
            if !segment.is_finite() {
                return Err(GeometryError::NonFinite);
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn bounds(&self) -> Bounds {
        let mut bounds = Bounds::from_point(self.start);
        let mut previous = self.start;
        for segment in &self.segments {
            bounds.include_bounds(segment.bounds(previous));
            previous = segment.to();
        }
        bounds
    }

    /// Flatten into a point list beginning with the start point. Closed
    /// contours append the start point again when the final point differs, so
    /// the result is a directly drawable/fillable polygon.
    pub fn flatten(
        &self,
        tolerance: f64,
        max_points: usize,
    ) -> Result<Vec<Point>, GeometryError> {
        self.validate()?;
        let max_points = max_points.min(MAX_FLATTEN_POINTS);
        let mut points = Vec::new();
        points.push(self.start);
        let mut previous = self.start;
        for segment in &self.segments {
            let budget = max_points.saturating_sub(points.len() + 1);
            let mut segment_points = segment.flatten(previous, tolerance, budget)?;
            points.append(&mut segment_points);
            previous = segment.to();
        }
        if self.closed && points.last().copied() != Some(self.start) {
            if points.len() + 1 > max_points {
                return Err(GeometryError::LimitExceeded {
                    what: "flattened points",
                    limit: max_points,
                });
            }
            points.push(self.start);
        }
        Ok(points)
    }

    /// Signed area in font units². Counter-clockwise is positive in the usual
    /// y-up font coordinate system. Open contours are treated as implicitly
    /// closed by a straight line.
    #[must_use]
    pub fn signed_area(&self) -> f64 {
        let mut area = 0.0;
        let mut previous = self.start;
        for segment in &self.segments {
            area += segment.area_contribution(previous);
            previous = segment.to();
        }
        if previous != self.start {
            area += previous.cross(self.start) * 0.5;
        }
        area
    }

    #[must_use]
    pub fn length(&self, tolerance: f64) -> f64 {
        let mut total = 0.0;
        let mut previous = self.start;
        for segment in &self.segments {
            total += match segment {
                Segment::Line { to } => previous.distance(*to),
                Segment::Quad { control, to } => {
                    Quad::new(previous, *control, *to).length(tolerance)
                }
                Segment::Cubic { c1, c2, to } => {
                    Cubic::new(previous, *c1, *c2, *to).length(tolerance)
                }
            };
            previous = segment.to();
        }
        total
    }

    /// Nonzero winding number of `point` with respect to this contour.
    #[must_use]
    pub fn winding_number(&self, point: Point) -> i32 {
        if !self.closed {
            return 0;
        }
        let Ok(points) = self.flatten(0.25, MAX_FLATTEN_POINTS) else {
            return 0;
        };
        if points.len() < 3 {
            return 0;
        }
        let mut winding = 0i32;
        for index in 0..points.len().saturating_sub(1) {
            let a = points[index];
            let b = points[index + 1];
            if a.y <= point.y {
                if b.y > point.y && (b - a).cross(point - a) > 0.0 {
                    winding += 1;
                }
            } else if b.y <= point.y && (b - a).cross(point - a) < 0.0 {
                winding -= 1;
            }
        }
        winding
    }

    #[must_use]
    pub fn contains(&self, point: Point) -> bool {
        self.winding_number(point) != 0
    }

    #[must_use]
    pub fn transformed(&self, transform: Transform) -> Contour {
        Contour {
            start: transform.apply(self.start),
            segments: self
                .segments
                .iter()
                .map(|segment| segment.transform(transform))
                .collect(),
            closed: self.closed,
        }
    }

    /// Reverse the direction of this contour, preserving segment types.
    #[must_use]
    pub fn reversed(&self) -> Contour {
        if self.segments.is_empty() {
            return self.clone();
        }
        let new_start = if self.closed {
            self.start
        } else {
            self.end_point()
        };
        let mut reversed = Vec::with_capacity(self.segments.len());
        let mut ends = Vec::with_capacity(self.segments.len());
        let mut previous = self.start;
        for segment in &self.segments {
            ends.push(previous);
            previous = segment.to();
        }
        for (segment, from) in self.segments.iter().zip(ends.iter()).rev() {
            reversed.push(match *segment {
                Segment::Line { .. } => Segment::Line { to: *from },
                Segment::Quad { control, .. } => Segment::Quad {
                    control,
                    to: *from,
                },
                Segment::Cubic { c1, c2, .. } => Segment::Cubic {
                    c1: c2,
                    c2: c1,
                    to: *from,
                },
            });
        }
        Contour {
            start: new_start,
            segments: reversed,
            closed: self.closed,
        }
    }

    /// Convert to a TrueType point stream. Cubic segments are approximated by
    /// quadratic segments within `tolerance` font units. Returns an error for
    /// open contours because the `glyf` table stores only closed contours.
    pub fn to_font_points(
        &self,
        tolerance: f64,
        max_points: usize,
    ) -> Result<Vec<FontPoint>, GeometryError> {
        self.validate()?;
        if !self.closed {
            return Err(GeometryError::OpenContour);
        }
        let max_points = max_points.min(MAX_CONTOUR_POINTS);
        let mut points = vec![FontPoint::on(self.start)];
        let mut previous = self.start;
        for segment in &self.segments {
            match *segment {
                Segment::Line { to } => {
                    points.push(FontPoint::on(to));
                }
                Segment::Quad { control, to } => {
                    points.push(FontPoint::off(control));
                    points.push(FontPoint::on(to));
                }
                Segment::Cubic { c1, c2, to } => {
                    let quads = cubic_to_quads(previous, c1, c2, to, tolerance)?;
                    for (control, end) in quads {
                        points.push(FontPoint::off(control));
                        points.push(FontPoint::on(end));
                    }
                }
            }
            if points.len() > max_points {
                return Err(GeometryError::LimitExceeded {
                    what: "font points",
                    limit: max_points,
                });
            }
            previous = segment.to();
        }
        // A closed contour is implicitly closed by the rasterizer. If the last
        // generated on-curve point duplicates the start, omit it so that
        // `from_font_points` and `to_font_points` form an exact round trip for
        // the canonical TrueType representation.
        if self.closed
            && points.len() > 1
            && points
                .last()
                .is_some_and(|point| point.on_curve && point.point.approx_eq(self.start, 1e-9))
        {
            points.pop();
        }
        Ok(points)
    }

    /// Build a contour from a TrueType point stream. Implied on-curve points
    /// between consecutive off-curve points are inserted per the TrueType
    /// specification. The resulting contour is closed.
    pub fn from_font_points(points: &[FontPoint]) -> Result<Contour, GeometryError> {
        if points.is_empty() {
            return Err(GeometryError::EmptyContour);
        }
        if points.len() > MAX_CONTOUR_POINTS {
            return Err(GeometryError::LimitExceeded {
                what: "font points",
                limit: MAX_CONTOUR_POINTS,
            });
        }
        for point in points {
            if !point.point.is_finite() {
                return Err(GeometryError::NonFinite);
            }
        }

        // Expand the circular point stream, inserting implied on-curve points
        // wherever two off-curve points are adjacent.
        let len = points.len();
        let mut expanded = Vec::with_capacity(len.saturating_mul(2).saturating_add(1));
        for index in 0..len {
            let current = points[index];
            expanded.push(current);
            let next = points[(index + 1) % len];
            if !current.on_curve && !next.on_curve {
                expanded.push(FontPoint::on(current.point.midpoint(next.point)));
            }
        }
        let Some(first_on) = expanded.iter().position(|point| point.on_curve) else {
            return Err(GeometryError::Degenerate(
                "contour has no on-curve point even after implied points",
            ));
        };
        let start = expanded[first_on].point;
        let mut contour = Contour::new(start);
        contour.closed = true;
        let mut pending_control: Option<Point> = None;
        for offset in 1..expanded.len() {
            let point = expanded[(first_on + offset) % expanded.len()];
            if point.on_curve {
                match pending_control.take() {
                    Some(control) => contour.quad_to(control, point.point),
                    None => contour.line_to(point.point),
                }
            } else {
                pending_control = Some(point.point);
            }
        }
        if let Some(control) = pending_control {
            contour.quad_to(control, start);
        }
        if contour.segments.is_empty() {
            return Err(GeometryError::Degenerate("contour has a single point"));
        }
        Ok(contour)
    }

    /// Normalize so the closing segment ends exactly at `start` for closed
    /// contours. Editor operations may leave a tiny gap; export calls this.
    pub fn normalized_closed(&self) -> Result<Contour, GeometryError> {
        self.validate()?;
        if !self.closed {
            return Ok(self.clone());
        }
        let end = self.end_point();
        if end.approx_eq(self.start, EPSILON) {
            return Ok(self.clone());
        }
        let mut result = self.clone();
        result.segments.push(Segment::Line { to: self.start });
        Ok(result)
    }
}

/// Approximate a cubic curve with quadratic segments within a tolerance.
fn cubic_to_quads(
    p0: Point,
    p1: Point,
    p2: Point,
    p3: Point,
    tolerance: f64,
) -> Result<Vec<(Point, Point)>, GeometryError> {
    let tolerance = tolerance.max(1e-6);
    let mut quads = Vec::new();
    let mut stack = vec![(Cubic::new(p0, p1, p2, p3), 0u8)];
    while let Some((curve, depth)) = stack.pop() {
        let approx = curve.as_quad_midpoint();
        let error = curve.eval(0.25).distance(approx.eval(0.25))
            + curve.eval(0.5).distance(approx.eval(0.5))
            + curve.eval(0.75).distance(approx.eval(0.75));
        if error <= tolerance || depth >= 10 {
            quads.push((approx.p1, curve.p3));
        } else {
            let (left, right) = curve.split(0.5);
            stack.push((right, depth + 1));
            stack.push((left, depth + 1));
        }
        if quads.len() > MAX_CONTOUR_POINTS {
            return Err(GeometryError::LimitExceeded {
                what: "quadratic conversion segments",
                limit: MAX_CONTOUR_POINTS,
            });
        }
    }
    Ok(quads)
}

/// A collection of contours with a single coordinate system.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub contours: Vec<Contour>,
}

impl Outline {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, contour: Contour) -> Result<(), GeometryError> {
        if self.contours.len() >= MAX_OUTLINE_CONTOURS {
            return Err(GeometryError::LimitExceeded {
                what: "outline contours",
                limit: MAX_OUTLINE_CONTOURS,
            });
        }
        contour.validate()?;
        self.contours.push(contour);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), GeometryError> {
        if self.contours.len() > MAX_OUTLINE_CONTOURS {
            return Err(GeometryError::LimitExceeded {
                what: "outline contours",
                limit: MAX_OUTLINE_CONTOURS,
            });
        }
        for contour in &self.contours {
            contour.validate()?;
        }
        Ok(())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.contours.is_empty()
    }

    #[must_use]
    pub fn bounds(&self) -> Bounds {
        let mut bounds = Bounds::EMPTY;
        for contour in &self.contours {
            bounds.include_bounds(contour.bounds());
        }
        bounds
    }

    pub fn flatten(
        &self,
        tolerance: f64,
        max_points: usize,
    ) -> Result<Vec<Vec<Point>>, GeometryError> {
        self.validate()?;
        let mut result = Vec::with_capacity(self.contours.len());
        let mut remaining = max_points.min(MAX_FLATTEN_POINTS);
        for contour in &self.contours {
            let points = contour.flatten(tolerance, remaining)?;
            remaining = remaining.saturating_sub(points.len());
            result.push(points);
        }
        Ok(result)
    }

    #[must_use]
    pub fn area(&self) -> f64 {
        self.contours
            .iter()
            .map(Contour::signed_area)
            .sum()
    }

    #[must_use]
    pub fn contains(&self, point: Point) -> bool {
        self.contours
            .iter()
            .map(|contour| contour.winding_number(point))
            .sum::<i32>()
            != 0
    }

    #[must_use]
    pub fn transformed(&self, transform: Transform) -> Outline {
        Outline {
            contours: self
                .contours
                .iter()
                .map(|contour| contour.transformed(transform))
                .collect(),
        }
    }

    #[must_use]
    pub fn reversed(&self) -> Outline {
        Outline {
            contours: self.contours.iter().map(Contour::reversed).collect(),
        }
    }

    pub fn to_font_points(
        &self,
        tolerance: f64,
        max_points_per_contour: usize,
    ) -> Result<Vec<Vec<FontPoint>>, GeometryError> {
        self.validate()?;
        self.contours
            .iter()
            .map(|contour| contour.to_font_points(tolerance, max_points_per_contour))
            .collect()
    }

    #[must_use]
    pub fn point_count(&self) -> usize {
        self.contours.iter().map(Contour::point_count).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
        let mut contour = Contour::new(Point::new(x0, y0));
        contour.line_to(Point::new(x1, y0));
        contour.line_to(Point::new(x1, y1));
        contour.line_to(Point::new(x0, y1));
        contour.line_to(Point::new(x0, y0));
        contour.close();
        contour
    }

    #[test]
    fn rectangle_area_bounds_and_winding() {
        let contour = rectangle(0.0, 0.0, 100.0, 50.0);
        assert!((contour.signed_area().abs() - 5000.0).abs() < 1e-9);
        let bounds = contour.bounds();
        assert_eq!(bounds.round_outward(), Some([0, 0, 100, 50]));
        assert!(contour.contains(Point::new(50.0, 25.0)));
        assert!(!contour.contains(Point::new(150.0, 25.0)));
        assert_eq!(contour.winding_number(Point::new(50.0, 25.0)).abs(), 1);
    }

    #[test]
    fn reversing_changes_area_sign_and_preserves_bounds() {
        let contour = rectangle(0.0, 0.0, 100.0, 50.0);
        let reversed = contour.reversed();
        assert!((contour.signed_area() + reversed.signed_area()).abs() < 1e-9);
        assert_eq!(
            contour.bounds().round_outward(),
            reversed.bounds().round_outward()
        );
    }

    #[test]
    fn quadratic_area_is_exact() {
        // A parabolic cap above a 200-wide base has area 2/3 * base * height.
        let mut contour = Contour::new(Point::new(0.0, 0.0));
        contour.quad_to(Point::new(100.0, 100.0), Point::new(200.0, 0.0));
        contour.line_to(Point::new(0.0, 0.0));
        contour.close();
        let expected = 2.0 / 3.0 * 200.0 * 50.0;
        assert!((contour.signed_area().abs() - expected).abs() < 1e-6);
    }

    #[test]
    fn flatten_closes_contours() {
        let contour = rectangle(0.0, 0.0, 10.0, 10.0);
        let points = contour.flatten(0.1, 100).expect("flatten");
        assert_eq!(points.first().copied(), Some(contour.start));
        assert_eq!(points.last().copied(), Some(contour.start));
    }

    #[test]
    fn font_point_round_trip_for_quads() {
        let mut contour = Contour::new(Point::new(0.0, 0.0));
        contour.quad_to(Point::new(50.0, 100.0), Point::new(100.0, 0.0));
        contour.line_to(Point::new(100.0, -50.0));
        contour.quad_to(Point::new(50.0, -80.0), Point::new(0.0, -50.0));
        contour.line_to(Point::new(0.0, 0.0));
        contour.close();
        let points = contour.to_font_points(0.5, 1000).expect("font points");
        let rebuilt = Contour::from_font_points(&points).expect("rebuild");
        assert_eq!(contour.signed_area().signum(), rebuilt.signed_area().signum());
        assert!((contour.signed_area() - rebuilt.signed_area()).abs() < 1e-6);
    }

    #[test]
    fn font_point_stream_round_trips_exactly() {
        let streams = [
            vec![
                FontPoint::on(Point::new(0.0, 0.0)),
                FontPoint::on(Point::new(100.0, 0.0)),
                FontPoint::on(Point::new(100.0, 100.0)),
            ],
            vec![
                FontPoint::on(Point::new(0.0, 0.0)),
                FontPoint::off(Point::new(50.0, 100.0)),
            ],
            vec![
                FontPoint::on(Point::new(0.0, 0.0)),
                FontPoint::off(Point::new(50.0, 80.0)),
                FontPoint::on(Point::new(100.0, 0.0)),
                FontPoint::off(Point::new(50.0, -80.0)),
            ],
        ];
        for stream in streams {
            let contour = Contour::from_font_points(&stream).expect("contour");
            let rebuilt = contour.to_font_points(0.1, 1000).expect("points");
            assert_eq!(stream, rebuilt);
        }
    }

    #[test]
    fn implied_on_curve_points_are_inserted() {
        let points = [
            FontPoint::on(Point::new(0.0, 0.0)),
            FontPoint::off(Point::new(50.0, 100.0)),
            FontPoint::off(Point::new(100.0, 100.0)),
            FontPoint::off(Point::new(150.0, 0.0)),
        ];
        let contour = Contour::from_font_points(&points).expect("contour");
        assert!(contour.closed);
        assert!(contour.segments.len() >= 3);
        let bounds = contour.bounds();
        assert!(bounds.max_y > 50.0);
    }

    #[test]
    fn cubic_conversion_stays_close() {
        let mut contour = Contour::new(Point::new(0.0, 0.0));
        contour.cubic_to(
            Point::new(0.0, 100.0),
            Point::new(100.0, 100.0),
            Point::new(100.0, 0.0),
        );
        contour.line_to(Point::new(0.0, 0.0));
        contour.close();
        let quads = contour.to_font_points(0.1, 1000).expect("convert");
        assert!(quads.len() > 4);
        let rebuilt = Contour::from_font_points(&quads).expect("rebuild");
        let original_bounds = contour.bounds();
        let rebuilt_bounds = rebuilt.bounds();
        assert!((original_bounds.max_y - rebuilt_bounds.max_y).abs() < 1.0);
    }

    #[test]
    fn open_contours_cannot_export() {
        let mut contour = Contour::new(Point::new(0.0, 0.0));
        contour.line_to(Point::new(10.0, 0.0));
        assert_eq!(
            contour.to_font_points(0.1, 100),
            Err(GeometryError::OpenContour)
        );
    }

    #[test]
    fn outline_combines_areas_and_winding() {
        let mut outline = Outline::new();
        outline.push(rectangle(0.0, 0.0, 100.0, 100.0)).expect("outer");
        outline
            .push(rectangle(25.0, 25.0, 75.0, 75.0).reversed())
            .expect("inner");
        assert!((outline.area().abs() - (10_000.0 - 2_500.0)).abs() < 1e-6);
        assert!(outline.contains(Point::new(10.0, 10.0)));
        assert!(!outline.contains(Point::new(50.0, 50.0)));
    }

    #[test]
    fn transformations_are_applied_to_controls() {
        let mut contour = Contour::new(Point::new(0.0, 0.0));
        contour.quad_to(Point::new(10.0, 20.0), Point::new(20.0, 0.0));
        contour.close();
        let moved = contour.transformed(Transform::translate(5.0, 7.0));
        assert_eq!(moved.start, Point::new(5.0, 7.0));
        assert_eq!(moved.end_point(), Point::new(25.0, 7.0));
    }

    #[test]
    fn limits_are_enforced() {
        let mut contour = Contour::new(Point::ZERO);
        for index in 0..MAX_CONTOUR_POINTS + 1 {
            contour.line_to(Point::new(index as f64, 0.0));
        }
        assert!(matches!(
            contour.validate(),
            Err(GeometryError::LimitExceeded { .. })
        ));
    }
}
