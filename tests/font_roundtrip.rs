//! Acceptance: authored fonts round-trip through writer and parser.

mod support;

use glyph_font::{Font, Glyph};

fn mutate(font: &mut Font, iteration: usize) {
    font.names.set(1, format!("Glyph Fixture {iteration}"));
    font.names
        .set(4, format!("Glyph Fixture {iteration} Regular"));
    font.metrics.ascender = 780 + (iteration % 20) as i16;
    font.metrics.descender = -180 - (iteration % 20) as i16;
    font.metrics.x_height = 490 + (iteration % 20) as i16;
    font.glyphs[support::GID_A as usize].advance = 600 + (iteration % 40) as u16;
    font.glyphs[support::GID_A as usize].left_side_bearing = 18 + (iteration % 10) as i16;
    font.glyphs[support::GID_B as usize].contours[0].start = glyph_geometry::Point::new(
        20.0 + (iteration % 5) as f64,
        10.0 + (iteration % 7) as f64,
    );
    font.kerning
        .insert(support::GID_A, support::GID_B, -((iteration % 30) as i16));
    if iteration % 10 == 0 {
        let gid = font.glyphs.len() as u16;
        let mut extra = Glyph::new(format!("extra{gid}"), 400 + (iteration % 30) as u16);
        extra.left_side_bearing = 10;
        font.glyphs.push(extra);
        if !font.fvar.axes.is_empty() {
            while font.gvar.glyphs.len() < font.glyphs.len() {
                font.gvar.glyphs.push(Vec::new());
            }
        }
    }
}

#[test]
fn one_hundred_authored_fonts_round_trip() {
    let base = support::fixture_font();
    for iteration in 0..100 {
        let mut font = base.clone();
        mutate(&mut font, iteration);
        font.validate().expect("mutated font is valid");
        let first = font.to_bytes().expect("write font");
        let parsed = Font::parse(&first).expect("parse font");
        let second = parsed.to_bytes().expect("rewrite font");
        assert_eq!(
            first, second,
            "binary round trip failed at iteration {iteration}"
        );
        assert_eq!(parsed.glyphs.len(), font.glyphs.len());
        assert_eq!(parsed.cmap, font.cmap);
        assert_eq!(parsed.kerning, font.kerning);
        assert_eq!(parsed.fvar, font.fvar);
        assert_eq!(
            parsed.glyphs[support::GID_A as usize].advance,
            font.glyphs[support::GID_A as usize].advance
        );
        assert_eq!(
            parsed.glyphs[support::GID_B as usize].contours[0].start,
            font.glyphs[support::GID_B as usize].contours[0].start
        );
    }
}

#[test]
fn variable_metrics_survive_the_round_trip() {
    let font = support::fixture_font();
    let bytes = font.to_bytes().expect("write");
    let parsed = Font::parse(&bytes).expect("parse");
    let a = support::GID_A;
    assert_eq!(parsed.instance_advance(a, &[]), 600);
    assert_eq!(parsed.instance_advance(a, &[(*b"wght", 900.0)]), 650);
    let outline = parsed
        .instance_outline(a, &[(*b"wght", 900.0)])
        .expect("outline");
    assert!(!outline.is_empty());
}
