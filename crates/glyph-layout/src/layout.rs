//! Positioned text layout: shaping, scaling, alignment and justification.

use std::collections::BTreeSet;

use glyph_font::{Font, Tag};
use glyph_shape::{shape_text, Direction, ShapeOptions, ShapedRun};

use crate::error::{LayoutError, MAX_LINES};
use crate::line::{break_lines, LineBreakConfig};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alignment {
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Debug)]
pub struct LayoutOptions {
    pub max_width: f64,
    pub font_size: f64,
    pub line_height: f64,
    pub align: Alignment,
    pub shape: ShapeOptions,
    pub max_lines: usize,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            max_width: 600.0,
            font_size: 24.0,
            line_height: 1.2,
            align: Alignment::Left,
            shape: ShapeOptions::default(),
            max_lines: 1_000,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub glyph_id: u16,
    pub cluster: u32,
    /// Pen position before the glyph, in CSS pixels, y down.
    pub x: f64,
    pub y: f64,
    pub advance: f64,
    pub x_offset: f64,
    pub y_offset: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineBox {
    pub index: usize,
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub glyphs: Vec<PlacedGlyph>,
    pub width: f64,
    pub baseline: f64,
    pub hard_break: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextLayout {
    pub lines: Vec<LineBox>,
    pub width: f64,
    pub content_width: f64,
    pub height: f64,
    pub font_size: f64,
    pub line_height_px: f64,
    pub units_per_em: u16,
    pub script: Tag,
    pub direction: Direction,
}

impl TextLayout {
    #[must_use]
    pub fn glyph_count(&self) -> usize {
        self.lines.iter().map(|line| line.glyphs.len()).sum()
    }
}

pub fn layout_text(
    font: &Font,
    text: &str,
    options: &LayoutOptions,
) -> Result<TextLayout, LayoutError> {
    if !options.max_width.is_finite() || options.max_width <= 0.0 {
        return Err(LayoutError::InvalidWidth);
    }
    if !options.font_size.is_finite() || !(0.5..=4096.0).contains(&options.font_size) {
        return Err(LayoutError::InvalidFontSize);
    }
    if !options.line_height.is_finite() || !(0.5..=5.0).contains(&options.line_height) {
        return Err(LayoutError::InvalidLineHeight);
    }
    let max_lines = options.max_lines.clamp(1, MAX_LINES);
    let scale = options.font_size / f64::from(font.metrics.units_per_em);
    let config = LineBreakConfig {
        max_width: options.max_width,
        max_lines,
        break_long_words: true,
    };
    let measure_options = options.shape.clone();
    let breaks = break_lines(text, config, |candidate| {
        match shape_text(font, candidate.trim_end(), &measure_options) {
            Ok(run) => run.width() as f64 * scale,
            Err(_) => f64::INFINITY,
        }
    })?;

    let ascent = f64::from(font.metrics.ascender) * scale;
    let descent = f64::from(font.metrics.descender) * scale;
    let line_gap = f64::from(font.metrics.line_gap) * scale;
    let natural_height = (ascent - descent + line_gap).max(options.font_size * 0.5);
    let line_height_px =
        (natural_height * options.line_height).max(options.font_size * 0.5);
    let leading = (line_height_px - natural_height).max(0.0);

    let mut lines = Vec::with_capacity(breaks.len());
    let mut content_width: f64 = 0.0;
    let mut script = *b"DFLT";
    let mut direction = options.shape.direction;
    let mut scanned_byte = 0usize;
    let mut scanned_chars = 0usize;
    for (index, line_break) in breaks.iter().enumerate() {
        let base_cluster =
            scanned_chars + text[scanned_byte..line_break.start].chars().count();
        scanned_chars =
            base_cluster + text[line_break.start..line_break.end].chars().count();
        scanned_byte = line_break.end;
        let line_text = &text[line_break.start..line_break.end];
        let render_text = line_text.trim_end();
        let run = shape_text(font, render_text, &options.shape)?;
        script = run.script;
        direction = run.direction;
        let line_width = run.width() as f64 * scale;
        content_width = content_width.max(line_width);
        let is_paragraph_end = line_break.hard_break || index + 1 == breaks.len();
        let mut positions: Vec<PlacedGlyph> = Vec::with_capacity(run.glyphs.len());
        let space_clusters = space_cluster_set(render_text);
        let mut spacing_extra = 0.0;
        if options.align == Alignment::Justify
            && !is_paragraph_end
            && !space_clusters.is_empty()
        {
            spacing_extra =
                ((options.max_width - line_width) / space_clusters.len() as f64).max(0.0);
        }
        let start_x = match options.align {
            Alignment::Left | Alignment::Justify => 0.0,
            Alignment::Center => (options.max_width - line_width) * 0.5,
            Alignment::Right => options.max_width - line_width,
        };
        let baseline = leading * 0.5 + ascent + index as f64 * line_height_px;
        let mut cursor = 0.0f64;
        for glyph in &run.glyphs {
            let advance = f64::from(glyph.x_advance) * scale;
            let x_offset = f64::from(glyph.x_offset) * scale;
            let y_offset = f64::from(glyph.y_offset) * scale;
            positions.push(PlacedGlyph {
                glyph_id: glyph.glyph_id,
                cluster: base_cluster as u32 + glyph.cluster,
                x: start_x + cursor + x_offset,
                y: baseline - y_offset,
                advance,
                x_offset,
                y_offset,
            });
            cursor += advance;
            if spacing_extra > 0.0 && space_clusters.contains(&(glyph.cluster as usize)) {
                cursor += spacing_extra;
            }
        }
        lines.push(LineBox {
            index,
            start: line_break.start,
            end: line_break.end,
            text: render_text.to_string(),
            glyphs: positions,
            width: line_width,
            baseline,
            hard_break: line_break.hard_break,
        });
    }
    let height = if lines.is_empty() {
        0.0
    } else {
        (lines.len() as f64 - 1.0) * line_height_px + natural_height
    };
    Ok(TextLayout {
        lines,
        width: options.max_width,
        content_width,
        height,
        font_size: options.font_size,
        line_height_px,
        units_per_em: font.metrics.units_per_em,
        script,
        direction,
    })
}

fn space_cluster_set(text: &str) -> BTreeSet<usize> {
    text.char_indices()
        .filter_map(|(index, ch)| ch.is_whitespace().then_some(index))
        .collect()
}

/// Convenience helper used by tests and callers inspecting a shaped line.
pub fn shaped_width(run: &ShapedRun, font: &Font, font_size: f64) -> f64 {
    let scale = font_size / f64::from(font.metrics.units_per_em);
    run.width() as f64 * scale
}

#[cfg(test)]
mod tests {
    use super::*;
    use glyph_font::{Font, Glyph};

    fn layout_font() -> Font {
        let mut font = Font::new("Layout Test");
        let a = font.add_glyph(Glyph::new("A", 600));
        let b = font.add_glyph(Glyph::new("B", 500));
        let space = font.add_glyph(Glyph::new("space", 250));
        font.map('A', a);
        font.map('B', b);
        font.map(' ', space);
        font.metrics.units_per_em = 1000;
        font.metrics.ascender = 800;
        font.metrics.descender = -200;
        font.metrics.line_gap = 0;
        font
    }

    fn options(width: f64, size: f64) -> LayoutOptions {
        LayoutOptions {
            max_width: width,
            font_size: size,
            line_height: 1.2,
            align: Alignment::Left,
            shape: ShapeOptions::default(),
            max_lines: 100,
        }
    }

    #[test]
    fn single_line_positions_glyphs_at_pen_advances() {
        let font = layout_font();
        let layout = layout_text(&font, "AB", &options(1000.0, 10.0)).expect("layout");
        assert_eq!(layout.lines.len(), 1);
        let glyphs = &layout.lines[0].glyphs;
        assert_eq!(glyphs.len(), 2);
        assert!(glyphs[0].x.abs() < 1e-9);
        assert!((glyphs[1].x - 6.0).abs() < 1e-9);
        assert!((glyphs[0].y - layout.lines[0].baseline).abs() < 1e-9);
        assert!((layout.content_width - 11.0).abs() < 1e-9);
    }

    #[test]
    fn wrapping_produces_multiple_baselines() {
        let font = layout_font();
        let layout = layout_text(&font, "AB AB AB", &options(7.0, 10.0)).expect("layout");
        assert!(layout.lines.len() >= 2);
        for pair in layout.lines.windows(2) {
            assert!(pair[1].baseline > pair[0].baseline);
        }
        assert!(layout.lines.iter().all(|line| line.width <= 7.0 + 1e-9));
    }

    #[test]
    fn line_clusters_are_global_character_indices() {
        let font = layout_font();
        let layout = layout_text(&font, "AB\nAB", &options(1000.0, 10.0)).expect("layout");
        assert_eq!(layout.lines.len(), 2);
        assert_eq!(layout.lines[1].glyphs[0].cluster, 3);
        assert_eq!(layout.lines[1].glyphs[1].cluster, 4);
    }

    #[test]
    fn center_and_right_alignment_shift_lines() {
        let font = layout_font();
        let mut opts = options(100.0, 10.0);
        opts.align = Alignment::Center;
        let centered = layout_text(&font, "AB", &opts).expect("layout");
        let centered_x = centered.lines[0].glyphs[0].x;
        assert!((centered_x - (100.0 - 11.0) * 0.5).abs() < 1e-9);
        opts.align = Alignment::Right;
        let right = layout_text(&font, "AB", &opts).expect("layout");
        assert!((right.lines[0].glyphs[0].x - (100.0 - 11.0)).abs() < 1e-9);
    }

    #[test]
    fn justification_adds_space_between_words() {
        let font = layout_font();
        let mut opts = options(25.0, 10.0);
        opts.align = Alignment::Justify;
        let layout = layout_text(&font, "AB AB AB", &opts).expect("layout");
        assert_eq!(layout.lines.len(), 2);
        let glyphs = &layout.lines[0].glyphs;
        assert_eq!(layout.lines[0].text, "AB AB");
        // Extra space is added after the space glyph, before the second word.
        assert!((glyphs[3].x - 14.0).abs() < 1e-9);
        // The last line is not justified.
        assert!((layout.lines[1].glyphs[0].x).abs() < 1e-9);
    }

    #[test]
    fn hard_newlines_are_preserved_in_layout() {
        let font = layout_font();
        let layout =
            layout_text(&font, "AB\nAB\n", &options(1000.0, 10.0)).expect("layout");
        assert_eq!(layout.lines.len(), 2);
        assert!(layout.lines[0].hard_break);
        assert!(layout.lines[1].hard_break);
    }

    #[test]
    fn empty_text_has_one_empty_line() {
        let font = layout_font();
        let layout = layout_text(&font, "", &options(100.0, 10.0)).expect("layout");
        assert_eq!(layout.lines.len(), 1);
        assert!(layout.lines[0].glyphs.is_empty());
        assert_eq!(layout.glyph_count(), 0);
    }

    #[test]
    fn invalid_options_are_rejected() {
        let font = layout_font();
        let mut opts = options(0.0, 10.0);
        assert!(layout_text(&font, "A", &opts).is_err());
        opts = options(100.0, 0.1);
        assert!(layout_text(&font, "A", &opts).is_err());
        opts = options(100.0, 10.0);
        opts.line_height = 50.0;
        assert!(layout_text(&font, "A", &opts).is_err());
    }

    #[test]
    fn layout_height_accumulates_line_heights() {
        let font = layout_font();
        let layout = layout_text(&font, "A\nB\nA", &options(1000.0, 10.0)).expect("layout");
        assert_eq!(layout.lines.len(), 3);
        assert!(layout.height > layout.line_height_px * 2.0);
        assert!(layout.glyph_count() == 3);
    }
}
