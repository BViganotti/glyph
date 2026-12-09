//! Acceptance: variable axes interpolate at endpoints and midpoints.

mod support;

use glyph_font::{Font, Tag};
use glyph_geometry::Point;

fn midpoint_of(a: Point, b: Point) -> Point {
    Point::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5)
}

#[test]
fn fixture_advance_interpolates_linearly() {
    let font = support::fixture_font();
    let a = support::GID_A;
    assert_eq!(font.instance_advance(a, &[]), 600);
    assert_eq!(font.instance_advance(a, &[(*b"wght", 100.0)]), 600);
    assert_eq!(font.instance_advance(a, &[(*b"wght", 650.0)]), 625);
    assert_eq!(font.instance_advance(a, &[(*b"wght", 900.0)]), 650);
    let midpoint = font
        .instance_outline(a, &[(*b"wght", 650.0)])
        .expect("outline");
    let base = font.instance_outline(a, &[]).expect("base");
    let maximum = font.instance_outline(a, &[(*b"wght", 900.0)]).expect("max");
    assert_eq!(midpoint.len(), base.len());
    for ((mid, base), max) in midpoint.iter().zip(base.iter()).zip(maximum.iter()) {
        let mid_start = mid.start;
        let base_start = base.start;
        let max_start = max.start;
        assert!((mid_start.x - (base_start.x + max_start.x) * 0.5).abs() <= 1.0);
        assert!((mid_start.y - base_start.y).abs() <= 1.0);
    }
}

#[test]
fn demo_width_and_slant_axes_have_stable_endpoints() {
    let font = glyph_studio::demo::demo_font().expect("demo");
    let a = font.cmap.lookup('A').expect("A");
    let narrow = font.instance_advance(a, &[(*b"wdth", 75.0)]);
    let default = font.instance_advance(a, &[(*b"wdth", 100.0)]);
    let wide = font.instance_advance(a, &[(*b"wdth", 125.0)]);
    assert!(narrow < default && default < wide);
    assert_eq!(
        font.instance_advance(a, &[(*b"wdth", 112.5)]),
        default + (wide - default) / 2
    );

    let plain = font.instance_outline(a, &[]).expect("plain");
    let italic = font
        .instance_outline(a, &[(*b"slnt", 12.0)])
        .expect("italic");
    assert_eq!(plain.len(), italic.len());
    let moved = plain
        .iter()
        .zip(italic.iter())
        .any(|(left, right)| left.start.x != right.start.x);
    assert!(moved, "slant must move outline points");

    let weight_light = font
        .instance_outline(a, &[(*b"wght", 100.0)])
        .expect("light");
    let weight_default = font.instance_outline(a, &[]).expect("default");
    let weight_bold = font
        .instance_outline(a, &[(*b"wght", 900.0)])
        .expect("bold");
    let stroke = |outline: &[glyph_geometry::Contour]| {
        outline
            .iter()
            .map(glyph_geometry::Contour::signed_area)
            .sum::<f64>()
            .abs()
    };
    assert!(stroke(&weight_light) < stroke(&weight_default));
    assert!(stroke(&weight_default) < stroke(&weight_bold));
    assert!((stroke(&weight_default) - stroke(&weight_bold)).abs() > 1.0);
    let midpoint = font.instance_outline(a, &[(*b"wght", 650.0)]).expect("mid");
    let base = font.instance_outline(a, &[]).expect("base");
    let max = font.instance_outline(a, &[(*b"wght", 900.0)]).expect("max");
    for ((mid, base), max) in midpoint.iter().zip(base.iter()).zip(max.iter()) {
        let expected = midpoint_of(base.start, max.start);
        assert!(
            mid.start.approx_eq(expected, 1.0),
            "midpoint {} != expected {}",
            mid.start,
            expected
        );
    }
}

#[test]
fn multi_axis_deltas_are_additive() {
    let font = glyph_studio::demo::demo_font().expect("demo");
    let a = font.cmap.lookup('A').expect("A");
    let base = font.instance_advance(a, &[]);
    let wide_delta =
        i32::from(font.instance_advance(a, &[(*b"wdth", 125.0)])) - i32::from(base);
    let weight_advance = font.instance_advance(a, &[(*b"wght", 900.0)]);
    let weight_delta = i32::from(weight_advance) - i32::from(base);
    let both =
        font.instance_advance(a, &[(*b"wdth", 125.0), (*b"wght", 900.0), (*b"slnt", 12.0)]);
    assert_eq!(i32::from(both) - i32::from(base), wide_delta + weight_delta);
}

#[test]
fn variation_survives_parse_and_round_trip() {
    let font = glyph_studio::demo::demo_font().expect("demo");
    let bytes = font.to_bytes().expect("write");
    let parsed = Font::parse(&bytes).expect("parse");
    let a = parsed.cmap.lookup('A').expect("A");
    let coordinates: &[(Tag, f64)] = &[(*b"wght", 650.0), (*b"wdth", 112.5)];
    assert_eq!(
        parsed.instance_advance(a, coordinates),
        font.instance_advance(a, coordinates)
    );
    let original = font.instance_outline(a, coordinates).expect("outline");
    let roundtripped = parsed.instance_outline(a, coordinates).expect("outline");
    assert_eq!(original, roundtripped);
}
