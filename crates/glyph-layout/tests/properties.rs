//! Layout invariants over deterministic random text and widths.

use glyph_font::{Font, Glyph};
use glyph_layout::{layout_text, Alignment, LayoutOptions};
use glyph_shape::{ShapeOptions, MAX_INPUT_CHARS};

fn font() -> Font {
    let mut font = Font::new("Layout Property Test");
    font.metrics.units_per_em = 1000;
    font.metrics.ascender = 800;
    font.metrics.descender = -200;
    font.metrics.line_gap = 0;
    let a = font.add_glyph(Glyph::new("A", 600));
    let b = font.add_glyph(Glyph::new("B", 520));
    let space = font.add_glyph(Glyph::new("space", 250));
    let hyphen = font.add_glyph(Glyph::new("hyphen", 300));
    font.map('A', a);
    font.map('B', b);
    font.map(' ', space);
    font.map('-', hyphen);
    font
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn range(&mut self, low: u64, high: u64) -> u64 {
        low + self.next() % (high - low + 1)
    }
}

#[test]
fn random_layouts_cover_text_without_overflow() {
    let font = font();
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..100 {
        let length = rng.range(0, 120) as usize;
        let mut text = String::new();
        for _ in 0..length {
            match rng.range(0, 9) {
                0 => text.push(' '),
                1 => text.push('\n'),
                2 => {
                    if !text.ends_with('\n') {
                        text.push('-');
                    }
                }
                value if value % 2 == 0 => text.push('A'),
                _ => text.push('B'),
            }
        }
        if text.chars().count() > MAX_INPUT_CHARS {
            continue;
        }
        let width = rng.range(20, 400) as f64;
        let size = rng.range(8, 28) as f64;
        let align = match rng.range(0, 3) {
            0 => Alignment::Left,
            1 => Alignment::Center,
            2 => Alignment::Right,
            _ => Alignment::Justify,
        };
        let options = LayoutOptions {
            max_width: width,
            font_size: size,
            line_height: 1.2,
            align,
            shape: ShapeOptions::default(),
            max_lines: 1000,
        };
        let layout = layout_text(&font, &text, &options).expect("layout");
        assert!(!layout.lines.is_empty());
        for (index, line) in layout.lines.iter().enumerate() {
            assert_eq!(line.index, index);
            assert!(line.start <= line.end);
            assert!(line.width.is_finite());
            assert!(line.width <= width + 1e-6 || line.glyphs.len() <= 1);
            assert!(line.baseline.is_finite());
            let mut last_cluster = None;
            for glyph in &line.glyphs {
                assert!(glyph.x.is_finite() && glyph.y.is_finite());
                assert!(glyph.advance.is_finite());
                if let Some(previous) = last_cluster {
                    assert!(glyph.cluster >= previous, "clusters must not go backwards");
                }
                last_cluster = Some(glyph.cluster);
            }
        }
        for pair in layout.lines.windows(2) {
            assert!(pair[1].start >= pair[0].end);
            let skipped = &text[pair[0].end..pair[1].start];
            assert!(
                skipped.chars().all(|ch| ch == '\n'),
                "only newlines may be skipped between lines"
            );
        }
        assert!(layout.height.is_finite() && layout.height >= 0.0);
        if let Some(last) = layout.lines.last() {
            assert!(last.end <= text.len());
            assert!(text[last.end..].chars().all(|ch| ch == '\n'));
        }
    }
}

#[test]
fn line_breaking_never_splits_combining_marks() {
    let font = font();
    let text = "A\u{0301}".repeat(40);
    let options = LayoutOptions {
        max_width: 25.0,
        font_size: 12.0,
        ..LayoutOptions::default()
    };
    let layout = layout_text(&font, &text, &options).expect("layout");
    for line in &layout.lines {
        assert!(!line.text.starts_with('\u{0301}'));
    }
    let total: usize = layout.lines.iter().map(|line| line.glyphs.len()).sum();
    assert!(total > 0);
}

#[test]
fn height_tracks_line_count() {
    let font = font();
    for count in 1..8 {
        let text = std::iter::repeat("A")
            .take(count)
            .collect::<Vec<_>>()
            .join("\n");
        let options = LayoutOptions {
            max_width: 500.0,
            font_size: 16.0,
            ..LayoutOptions::default()
        };
        let layout = layout_text(&font, &text, &options).expect("layout");
        assert_eq!(layout.lines.len(), count);
        assert!(layout.height > 0.0);
        for (index, line) in layout.lines.iter().enumerate() {
            let expected = layout.lines[0].baseline + index as f64 * layout.line_height_px;
            assert!((line.baseline - expected).abs() < 1e-9);
        }
    }
}

#[test]
fn max_line_limit_is_enforced() {
    let font = font();
    let options = LayoutOptions {
        max_width: 12.0,
        font_size: 12.0,
        max_lines: 2,
        ..LayoutOptions::default()
    };
    assert!(layout_text(&font, "A A A A A", &options).is_err());
}
