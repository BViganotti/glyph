//! Acceptance: 100 shaping fixtures compare production GSUB/GPOS output with
//! an independent reference implementation, plus literal golden expectations.

mod support;

use glyph_shape::{shape_text, ShapeOptions};
use support::{ReferenceGlyph, ReferenceOptions};

fn production_options(reference: ReferenceOptions) -> ShapeOptions {
    let mut options = ShapeOptions::default();
    if !reference.liga {
        options.disabled_features.push(*b"liga");
    }
    if !reference.kern {
        options.disabled_features.push(*b"kern");
    }
    if !reference.mark {
        options.disabled_features.push(*b"mark");
    }
    if reference.salt {
        options.features.push(*b"salt");
    }
    if reference.ss01 {
        options.features.push(*b"ss01");
    }
    if reference.dist {
        options.features.push(*b"dist");
    }
    if reference.weight_max {
        options.variations.push((*b"wght", 900.0));
    }
    options
}

fn shape_reference(text: &str, reference: ReferenceOptions) -> Vec<(u16, u32, i32)> {
    let expected: Vec<ReferenceGlyph> = support::reference_shape(text, reference);
    expected
        .into_iter()
        .map(|glyph| (glyph.gid, glyph.cluster, glyph.advance))
        .collect()
}

fn shape_production(
    font: &glyph_font::Font,
    text: &str,
    reference: ReferenceOptions,
) -> Vec<(u16, u32, i32)> {
    let run =
        shape_text(font, text, &production_options(reference)).expect("shape fixture");
    run.glyphs
        .iter()
        .map(|glyph| (glyph.glyph_id, glyph.cluster, glyph.x_advance))
        .collect()
}

#[test]
fn one_hundred_shaping_fixtures_match_the_reference() {
    let font = support::fixture_font();
    let texts = [
        "A",
        "AV",
        "To",
        "fi",
        "fl",
        "fi fl",
        "a g",
        "A\u{0301}",
        "BAV",
        "Z fi \u{2014}",
    ];
    let profiles = [
        ReferenceOptions::default(),
        ReferenceOptions {
            liga: false,
            ..ReferenceOptions::default()
        },
        ReferenceOptions {
            kern: false,
            ..ReferenceOptions::default()
        },
        ReferenceOptions {
            mark: false,
            ..ReferenceOptions::default()
        },
        ReferenceOptions {
            salt: true,
            ..ReferenceOptions::default()
        },
        ReferenceOptions {
            ss01: true,
            ..ReferenceOptions::default()
        },
        ReferenceOptions {
            dist: true,
            ..ReferenceOptions::default()
        },
        ReferenceOptions {
            weight_max: true,
            ..ReferenceOptions::default()
        },
        ReferenceOptions {
            liga: false,
            kern: false,
            mark: false,
            ..ReferenceOptions::default()
        },
        ReferenceOptions {
            salt: true,
            ss01: true,
            dist: true,
            weight_max: true,
            ..ReferenceOptions::default()
        },
    ];
    let mut count = 0usize;
    for (text_index, text) in texts.iter().enumerate() {
        for (profile_index, profile) in profiles.iter().enumerate() {
            let expected = shape_reference(text, *profile);
            let actual = shape_production(&font, text, *profile);
            assert_eq!(
                actual, expected,
                "fixture text#{text_index} profile#{profile_index} ({text:?})"
            );
            count += 1;
        }
    }
    assert_eq!(count, 100);
}

fn assert_golden(text: &str, options: ShapeOptions, expected: &[(u16, u32, i32)]) {
    let font = support::fixture_font();
    let run = shape_text(&font, text, &options).expect("golden shape");
    let actual: Vec<(u16, u32, i32)> = run
        .glyphs
        .iter()
        .map(|glyph| (glyph.glyph_id, glyph.cluster, glyph.x_advance))
        .collect();
    assert_eq!(actual, expected, "golden fixture {text:?}");
    assert_eq!(
        run.width(),
        expected
            .iter()
            .map(|(_, _, advance)| i64::from(*advance))
            .sum::<i64>()
    );
}

#[test]
fn literal_golden_fixtures() {
    assert_golden("A", ShapeOptions::default(), &[(1, 0, 600)]);
    assert_golden("AV", ShapeOptions::default(), &[(1, 0, 520), (3, 1, 560)]);
    assert_golden("To", ShapeOptions::default(), &[(4, 0, 530), (5, 1, 520)]);
    assert_golden("fi", ShapeOptions::default(), &[(11, 0, 500)]);
    assert_golden("fl", ShapeOptions::default(), &[(12, 0, 500)]);
    assert_golden(
        "A\u{0301}",
        ShapeOptions::default(),
        &[(1, 0, 600), (10, 0, 0)],
    );
    assert_golden(
        "a",
        ShapeOptions::default().with_feature(*b"salt"),
        &[(14, 0, 530)],
    );
    assert_golden(
        "A",
        ShapeOptions::default().with_feature(*b"dist"),
        &[(1, 0, 580)],
    );
    assert_golden(
        "A",
        ShapeOptions::default().with_variation(*b"wght", 900.0),
        &[(1, 0, 650)],
    );
    assert_golden(
        "BAV",
        ShapeOptions::default(),
        &[(2, 0, 520), (1, 1, 520), (3, 2, 560)],
    );
    assert_golden("Z", ShapeOptions::default(), &[(0, 0, 500)]);
    assert_golden(
        "fi",
        ShapeOptions {
            disabled_features: vec![*b"liga"],
            ..ShapeOptions::default()
        },
        &[(6, 0, 300), (7, 1, 270)],
    );
}

#[test]
fn fixture_font_is_internally_consistent() {
    let font = support::fixture_font();
    assert_eq!(font.glyphs.len(), 17);
    assert_eq!(font.fvar.axes.len(), 1);
    assert_eq!(font.gsub.lookups.len(), 3);
    assert_eq!(font.gpos.lookups.len(), 4);
    assert!(font.gvar.glyphs.iter().all(|glyph| glyph.len() == 1));
    let bytes = font.to_bytes().expect("fixture export");
    let parsed = glyph_font::Font::parse(&bytes).expect("fixture reparse");
    assert_eq!(parsed.gsub, font.gsub);
    assert_eq!(parsed.gpos, font.gpos);
}
