//! Build a two-glyph font from first principles and export it.
//! Run with: `cargo run --release --example minimal_font`.

use std::error::Error;
use std::fs;

use glyph_font::{Font, Glyph};
use glyph_geometry::{Contour, Point};

fn main() -> Result<(), Box<dyn Error>> {
    let mut font = Font::new("Glyph Minimal");
    font.metrics.units_per_em = 1000;
    font.metrics.ascender = 800;
    font.metrics.descender = -200;
    let mut a = Glyph::new("A", 600);
    a.left_side_bearing = 60;
    let mut contour = Contour::new(Point::new(60.0, 0.0));
    contour.line_to(Point::new(300.0, 700.0));
    contour.line_to(Point::new(540.0, 0.0));
    contour.line_to(Point::new(440.0, 0.0));
    contour.line_to(Point::new(380.0, 200.0));
    contour.line_to(Point::new(220.0, 200.0));
    contour.line_to(Point::new(160.0, 0.0));
    contour.close();
    a.contours.push(contour);
    let a_gid = font.add_glyph(a);
    font.map('A', a_gid);
    let space_gid = font.add_glyph(Glyph::new("space", 250));
    font.map(' ', space_gid);
    let bytes = font.to_bytes()?;
    let parsed = Font::parse(&bytes)?;
    parsed.validate()?;
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/minimal.ttf");
    fs::write(&path, &bytes)?;
    println!(
        "wrote {} ({} bytes, {} glyphs, U+0041 -> gid {})",
        path.display(),
        bytes.len(),
        parsed.glyphs.len(),
        parsed.cmap.lookup('A').unwrap_or(0)
    );
    Ok(())
}
