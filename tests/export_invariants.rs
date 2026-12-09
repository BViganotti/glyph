//! Acceptance: exported SFNT invariants and optional-table omission.

mod support;

use glyph_font::{tag, Font, Glyph, HeadTable, HheaTable, MaxpTable, SfntFile};
use glyph_geometry::{Contour, Point};

fn rectangle(width: u16) -> Contour {
    let mut contour = Contour::new(Point::new(20.0, 0.0));
    contour.line_to(Point::new(f64::from(width) - 20.0, 0.0));
    contour.line_to(Point::new(f64::from(width) - 20.0, 700.0));
    contour.line_to(Point::new(20.0, 700.0));
    contour.close();
    contour
}

#[test]
fn minimal_static_font_omits_optional_tables() {
    let mut font = Font::new("Minimal");
    let mut a = Glyph::new("A", 620);
    a.left_side_bearing = 20;
    a.contours.push(rectangle(620));
    let gid = font.add_glyph(a);
    font.map('A', gid);
    font.validate().expect("valid minimal font");
    let bytes = font.to_bytes().expect("export");
    let sfnt = SfntFile::parse(&bytes).expect("sfnt");
    sfnt.verify_checksums().expect("checksums");
    for required in [
        b"head", b"hhea", b"maxp", b"hmtx", b"cmap", b"loca", b"glyf", b"name", b"post",
    ] {
        assert!(
            sfnt.table(tag(required)).is_some(),
            "missing {:?}",
            required
        );
    }
    assert!(sfnt.table(tag(b"OS/2")).is_some());
    for optional in [b"GDEF", b"GSUB", b"GPOS", b"fvar", b"gvar", b"kern"] {
        assert!(
            sfnt.table(tag(optional)).is_none(),
            "unexpected optional table {:?}",
            optional
        );
    }
    let head = HeadTable::parse(sfnt.table(tag(b"head")).expect("head")).expect("head");
    let hhea = HheaTable::parse(sfnt.table(tag(b"hhea")).expect("hhea")).expect("hhea");
    let maxp = MaxpTable::parse(sfnt.table(tag(b"maxp")).expect("maxp")).expect("maxp");
    assert_eq!(head.units_per_em, 1000);
    assert_eq!(head.index_to_loc_format, 1);
    assert_eq!(maxp.num_glyphs, 2);
    assert_eq!(hhea.advance_width_max, 620);
    assert!(head.x_max >= 600);
    assert_eq!(Font::parse(&bytes).expect("parse").glyphs.len(), 2);
}

#[test]
fn demo_export_contains_expected_optional_tables() {
    let font = support::fixture_font();
    let bytes = font.to_bytes().expect("export");
    let sfnt = SfntFile::parse(&bytes).expect("sfnt");
    sfnt.verify_checksums().expect("checksums");
    for table in [b"GDEF", b"GSUB", b"GPOS", b"fvar", b"gvar", b"kern"] {
        assert!(
            sfnt.table(tag(table)).is_some(),
            "missing optional fixture table {:?}",
            table
        );
    }
    let first = SfntFile::parse(&bytes).expect("sfnt");
    let second = Font::parse(&bytes)
        .expect("parse")
        .to_bytes()
        .expect("rewrite");
    assert_eq!(bytes, second);
    assert_eq!(first.tables, sfnt.tables);
}

#[test]
fn head_bbox_contains_every_glyph_bounds() {
    let font = glyph_studio::demo::demo_font().expect("demo");
    let bytes = font.to_bytes().expect("export");
    let sfnt = SfntFile::parse(&bytes).expect("sfnt");
    let head = HeadTable::parse(sfnt.table(tag(b"head")).expect("head")).expect("head");
    let mut bounds = glyph_geometry::Bounds::EMPTY;
    for glyph in &font.glyphs {
        bounds.include_bounds(glyph.bounds());
    }
    let rounded = bounds.round_outward().expect("bounds");
    assert!(i32::from(head.x_min) <= rounded[0]);
    assert!(i32::from(head.y_min) <= rounded[1]);
    assert!(i32::from(head.x_max) >= rounded[2]);
    assert!(i32::from(head.y_max) >= rounded[3]);
}

#[test]
fn empty_cmap_cannot_be_exported() {
    let font = Font::new("No Mapping");
    assert!(font.validate().is_ok());
    assert!(font.to_bytes().is_err());
}
