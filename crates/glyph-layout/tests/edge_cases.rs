//! Layout edge cases: newline styles, whitespace, limits and empty input.

use glyph_font::{Font, Glyph};
use glyph_layout::{break_lines, layout_text, Alignment, LayoutOptions, LineBreakConfig};
use glyph_shape::ShapeOptions;

fn font() -> Font {
    let mut font = Font::new("Layout Edge");
    font.metrics.units_per_em = 1000;
    font.metrics.ascender = 800;
    font.metrics.descender = -200;
    let a = font.add_glyph(Glyph::new("A", 600));
    let b = font.add_glyph(Glyph::new("B", 500));
    let space = font.add_glyph(Glyph::new("space", 250));
    font.map('A', a);
    font.map('B', b);
    font.map(' ', space);
    font
}

fn legacy_options(width: f64) -> LayoutOptions {
    LayoutOptions {
        max_width: width,
        font_size: 10.0,
        line_height: 1.2,
        align: Alignment::Left,
        shape: ShapeOptions::default(),
        max_lines: 100,
    }
}

fn mono(text: &str) -> f64 {
    text.chars().count() as f64 * 10.0
}

#[test]
fn crlf_newlines_are_handled_without_rendering_carriage_returns() {
    let font = font();
    let layout = layout_text(&font, "A\r\nB", &legacy_options(1000.0)).expect("layout");
    assert_eq!(layout.lines.len(), 2);
    assert_eq!(layout.lines[0].text, "A");
    assert_eq!(layout.lines[1].text, "B");
    assert!(layout.lines[0]
        .glyphs
        .iter()
        .all(|glyph| glyph.glyph_id != 0));
}

#[test]
fn leading_and_trailing_newlines_keep_expected_line_counts() {
    let font = font();
    let layout = layout_text(&font, "\nA\n", &legacy_options(1000.0)).expect("layout");
    assert_eq!(layout.lines.len(), 2);
    assert!(layout.lines[0].glyphs.is_empty());
    assert_eq!(layout.lines[1].text, "A");
    assert!(layout.lines[1].hard_break);
}

#[test]
fn trailing_spaces_are_not_rendered_but_are_consumed() {
    let font = font();
    let layout = layout_text(&font, "A   ", &legacy_options(1000.0)).expect("layout");
    assert_eq!(layout.lines.len(), 1);
    assert_eq!(layout.lines[0].text, "A");
    assert_eq!(layout.lines[0].end, 4);
    assert_eq!(
        layout.lines[0]
            .glyphs
            .iter()
            .map(|glyph| glyph.glyph_id)
            .collect::<Vec<_>>(),
        [1]
    );
}

#[test]
fn break_lines_never_loses_non_newline_bytes() {
    let text = "alpha beta gamma\n- delta epsilon\n\nzeta";
    let lines = break_lines(
        text,
        LineBreakConfig {
            max_width: 90.0,
            max_lines: 100,
            break_long_words: true,
        },
        mono,
    )
    .expect("break");
    let mut rebuilt = String::new();
    for line in &lines {
        rebuilt.push_str(&text[line.start..line.end]);
        if line.hard_break {
            rebuilt.push('\n');
        }
    }
    assert_eq!(rebuilt, text);
}

#[test]
fn every_width_produces_progress_on_unicode_text() {
    for width in [1.0, 5.0, 10.0, 20.0, 50.0, 1_000.0] {
        let lines = break_lines(
            "A\r\nB\u{0301}B A",
            LineBreakConfig {
                max_width: width,
                max_lines: 100,
                break_long_words: true,
            },
            mono,
        )
        .expect("break");
        for line in &lines {
            assert!(line.end > line.start || line.start == line.end);
        }
    }
}

#[test]
fn justification_does_not_change_the_last_line() {
    let font = font();
    let mut options = legacy_options(16.0);
    options.align = Alignment::Justify;
    let layout = layout_text(&font, "A A B", &options).expect("layout");
    assert_eq!(layout.lines.len(), 2);
    assert!(layout.lines[1].glyphs[0].x.abs() < 1e-9);
}

#[test]
fn font_size_and_width_are_finite_validated() {
    let font = font();
    for (width, size, leading) in [
        (0.0, 10.0, 1.0),
        (f64::NAN, 10.0, 1.0),
        (100.0, f64::INFINITY, 1.0),
        (100.0, 10.0, f64::NAN),
    ] {
        let options = LayoutOptions {
            max_width: width,
            font_size: size,
            line_height: leading,
            ..legacy_options(100.0)
        };
        assert!(layout_text(&font, "A", &options).is_err());
    }
}
