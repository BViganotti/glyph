//! Greedy line breaking over shaped or measured text.
//!
//! The breaker receives a measurement closure so it can be used with real
//! shaping in `layout_text` and with a simple monospace measure in tests. It
//! never splits before a combining mark, and always makes progress, so
//! pathological text cannot loop.

use crate::error::{LayoutError, MAX_LINES, MAX_TEXT_BYTES};
use glyph_shape::is_combining_mark;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineBreakConfig {
    pub max_width: f64,
    pub max_lines: usize,
    pub break_long_words: bool,
}

impl Default for LineBreakConfig {
    fn default() -> Self {
        Self {
            max_width: 600.0,
            max_lines: 1_000,
            break_long_words: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineBreak {
    pub start: usize,
    pub end: usize,
    pub width: f64,
    /// True when the line ends at an explicit newline (which is not included in
    /// `end`).
    pub hard_break: bool,
}

/// Break text into lines whose measured width does not exceed `max_width`
/// where avoidable. `measure` receives candidate text with trailing whitespace
/// removed.
pub fn break_lines<F>(
    text: &str,
    config: LineBreakConfig,
    mut measure: F,
) -> Result<Vec<LineBreak>, LayoutError>
where
    F: FnMut(&str) -> f64,
{
    if !config.max_width.is_finite() || config.max_width <= 0.0 {
        return Err(LayoutError::InvalidWidth);
    }
    if config.max_lines == 0 {
        return Err(LayoutError::TooManyLines { limit: 0 });
    }
    let max_lines = config.max_lines.min(MAX_LINES);
    if text.len() > MAX_TEXT_BYTES {
        return Err(LayoutError::TextTooLong {
            bytes: text.len(),
            limit: MAX_TEXT_BYTES,
        });
    }
    let mut lines = Vec::new();
    let mut paragraph_start = 0usize;
    loop {
        let newline = text[paragraph_start..]
            .find('\n')
            .map(|offset| paragraph_start + offset);
        let paragraph_end = newline.unwrap_or(text.len());
        break_paragraph(
            text,
            paragraph_start,
            paragraph_end,
            newline.is_some(),
            &config,
            &mut measure,
            &mut lines,
            max_lines,
        )?;
        match newline {
            Some(position) => {
                paragraph_start = position + 1;
                if paragraph_start == text.len() {
                    // A trailing newline does not create a phantom empty line.
                    break;
                }
            }
            None => break,
        }
    }
    Ok(lines)
}

#[allow(clippy::too_many_arguments)]
fn break_paragraph<F>(
    text: &str,
    start: usize,
    end: usize,
    hard_end: bool,
    config: &LineBreakConfig,
    measure: &mut F,
    lines: &mut Vec<LineBreak>,
    max_lines: usize,
) -> Result<(), LayoutError>
where
    F: FnMut(&str) -> f64,
{
    let mut cursor = start;
    if start == end {
        push_line(
            lines,
            max_lines,
            LineBreak {
                start,
                end,
                width: 0.0,
                hard_break: hard_end,
            },
        )?;
        return Ok(());
    }
    let opportunities = break_opportunities(text, start, end);
    let mut opportunity_index = 0usize;
    loop {
        if cursor >= end {
            break;
        }
        while opportunity_index < opportunities.len()
            && opportunities[opportunity_index] <= cursor
        {
            opportunity_index += 1;
        }
        let mut best: Option<(usize, f64)> = None;
        let mut scan = opportunity_index;
        while scan < opportunities.len() {
            let candidate_end = opportunities[scan];
            if candidate_end <= cursor {
                scan += 1;
                continue;
            }
            let trimmed_end = trim_end(text, cursor, candidate_end);
            let width = measure(&text[cursor..trimmed_end]);
            if !width.is_finite() || width < 0.0 {
                return Err(LayoutError::InvalidMeasure);
            }
            if width <= config.max_width {
                best = Some((candidate_end, width));
                scan += 1;
            } else {
                break;
            }
        }
        let (line_end, width) = if let Some((line_end, width)) = best {
            (line_end, width)
        } else {
            // No whole segment fits. Break inside the word, or let the first
            // word overflow when long-word breaking is disabled.
            let limit_end = opportunities
                .get(opportunity_index)
                .copied()
                .unwrap_or(end)
                .max(cursor);
            let (word_end, width) = fit_prefix(text, cursor, limit_end, config, measure)?;
            let adjusted_end = extend_over_combining_marks(text, word_end, end);
            (adjusted_end, width)
        };
        let line_end = if line_end <= cursor {
            next_char_boundary(text, cursor, end)
        } else {
            line_end.min(end)
        };
        let final_line = line_end >= end;
        let hard = hard_end && final_line;
        let trimmed_end = trim_end(text, cursor, line_end);
        let width = if final_line && hard {
            measure(&text[cursor..trimmed_end])
        } else {
            width
        };
        if !width.is_finite() || width < 0.0 {
            return Err(LayoutError::InvalidMeasure);
        }
        push_line(
            lines,
            max_lines,
            LineBreak {
                start: cursor,
                end: line_end,
                width,
                hard_break: hard,
            },
        )?;
        cursor = line_end;
        while opportunity_index < opportunities.len()
            && opportunities[opportunity_index] <= cursor
        {
            opportunity_index += 1;
        }
    }
    if cursor < end {
        // Defensive: the loop always advances, but if a future change breaks
        // that invariant, emit the remainder rather than dropping text.
        let width = measure(&text[cursor..trim_end(text, cursor, end)]);
        if !width.is_finite() || width < 0.0 {
            return Err(LayoutError::InvalidMeasure);
        }
        push_line(
            lines,
            max_lines,
            LineBreak {
                start: cursor,
                end,
                width,
                hard_break: hard_end,
            },
        )?;
    }
    Ok(())
}

fn push_line(
    lines: &mut Vec<LineBreak>,
    max_lines: usize,
    line: LineBreak,
) -> Result<(), LayoutError> {
    if lines.len() >= max_lines {
        return Err(LayoutError::TooManyLines { limit: max_lines });
    }
    lines.push(line);
    Ok(())
}

fn break_opportunities(text: &str, start: usize, end: usize) -> Vec<usize> {
    let mut opportunities = Vec::new();
    let slice = &text[start..end];
    for (offset, ch) in slice.char_indices() {
        let after = start + offset + ch.len_utf8();
        if ch.is_whitespace() || matches!(ch, '-' | '\u{2010}' | '\u{2013}' | '/') {
            if opportunities.last().copied() != Some(after) {
                opportunities.push(after);
            }
        }
    }
    if opportunities.last().copied() != Some(end) {
        opportunities.push(end);
    }
    opportunities
}

fn trim_end(text: &str, start: usize, end: usize) -> usize {
    let mut trimmed = end;
    while trimmed > start {
        let Some(ch) = text[start..trimmed].chars().next_back() else {
            break;
        };
        if ch.is_whitespace() {
            trimmed -= ch.len_utf8();
        } else {
            break;
        }
    }
    trimmed.max(start)
}

fn fit_prefix<F>(
    text: &str,
    start: usize,
    limit: usize,
    config: &LineBreakConfig,
    measure: &mut F,
) -> Result<(usize, f64), LayoutError>
where
    F: FnMut(&str) -> f64,
{
    let mut best = start;
    for (offset, ch) in text[start..limit].char_indices() {
        let end = start + offset + ch.len_utf8();
        let width = measure(&text[start..end]);
        if !width.is_finite() || width < 0.0 {
            return Err(LayoutError::InvalidMeasure);
        }
        if width <= config.max_width {
            best = end;
        } else {
            break;
        }
    }
    if best > start {
        // Include trailing combining marks that belong to the last character.
        let end = extend_over_combining_marks(text, best, limit);
        let width = measure(&text[start..end]);
        if !width.is_finite() || width < 0.0 {
            return Err(LayoutError::InvalidMeasure);
        }
        return Ok((end, width));
    }
    if !config.break_long_words {
        // Allow the word to overflow, measured in full.
        let width = measure(&text[start..limit]);
        if !width.is_finite() || width < 0.0 {
            return Err(LayoutError::InvalidMeasure);
        }
        return Ok((limit, width));
    }
    // Force at least one Unicode scalar per line (plus any combining marks).
    let first = text[start..limit]
        .chars()
        .next()
        .ok_or(LayoutError::InvalidMeasure)?;
    let end = extend_over_combining_marks(text, start + first.len_utf8(), limit);
    let width = measure(&text[start..end]);
    if !width.is_finite() || width < 0.0 {
        return Err(LayoutError::InvalidMeasure);
    }
    Ok((end, width))
}

fn next_char_boundary(text: &str, start: usize, limit: usize) -> usize {
    text[start..limit]
        .chars()
        .next()
        .map(|ch| start + ch.len_utf8())
        .unwrap_or(limit)
}

fn extend_over_combining_marks(text: &str, mut end: usize, limit: usize) -> usize {
    while end < limit {
        let Some(ch) = text[end..limit].chars().next() else {
            break;
        };
        if is_combining_mark(ch) {
            end += ch.len_utf8();
        } else {
            break;
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mono(text: &str) -> f64 {
        text.chars().count() as f64 * 10.0
    }

    fn config(width: f64) -> LineBreakConfig {
        LineBreakConfig {
            max_width: width,
            max_lines: 100,
            break_long_words: true,
        }
    }

    #[test]
    fn breaks_at_spaces() {
        let lines = break_lines("hello world again", config(120.0), mono).expect("break");
        assert_eq!(lines.len(), 2);
        assert_eq!(
            &"hello world again"[lines[0].start..lines[0].end],
            "hello world "
        );
        assert_eq!(&"hello world again"[lines[1].start..lines[1].end], "again");
        assert!(lines[0].width <= 120.0);
    }

    #[test]
    fn hard_newlines_are_preserved() {
        let lines = break_lines("one\ntwo\n\nthree", config(1000.0), mono).expect("break");
        let texts: Vec<&str> = lines
            .iter()
            .map(|line| &"one\ntwo\n\nthree"[line.start..line.end])
            .collect();
        assert_eq!(texts, ["one", "two", "", "three"]);
        assert!(lines[0].hard_break);
        assert!(lines[1].hard_break);
        assert!(lines[2].hard_break);
        assert!(!lines[3].hard_break);
    }

    #[test]
    fn trailing_newline_does_not_add_phantom_line() {
        let lines = break_lines("one\n", config(1000.0), mono).expect("break");
        assert_eq!(lines.len(), 1);
        assert_eq!(&"one\n"[lines[0].start..lines[0].end], "one");
    }

    #[test]
    fn long_words_break_at_characters() {
        let lines = break_lines("abcdefghij", config(35.0), mono).expect("break");
        assert_eq!(lines.len(), 4);
        assert!(lines.iter().all(|line| line.width <= 35.0));
        assert_eq!(
            lines
                .iter()
                .map(|line| line.end - line.start)
                .sum::<usize>(),
            10
        );
    }

    #[test]
    fn long_word_overflow_is_allowed_when_configured() {
        let mut cfg = config(5.0);
        cfg.break_long_words = false;
        let lines = break_lines("abcdefghij", cfg, mono).expect("break");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].width, 100.0);
    }

    #[test]
    fn hyphen_provides_a_break() {
        let lines = break_lines("well-known", config(60.0), mono).expect("break");
        assert_eq!(lines.len(), 2);
        assert_eq!(&"well-known"[lines[0].start..lines[0].end], "well-");
    }

    #[test]
    fn combining_marks_stay_with_their_base() {
        let text = "e\u{0301}e\u{0301}e\u{0301}";
        let lines = break_lines(text, config(25.0), mono).expect("break");
        for line in &lines {
            let slice = &text[line.start..line.end];
            assert!(!slice.starts_with('\u{0301}'));
        }
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn empty_paragraphs_are_lines() {
        let lines = break_lines("a\n\nb", config(100.0), mono).expect("break");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1].start, lines[1].end);
    }

    #[test]
    fn invalid_configuration_is_rejected() {
        assert!(break_lines("x", config(0.0), mono).is_err());
        assert!(break_lines("x", config(f64::NAN), mono).is_err());
        let mut cfg = config(10.0);
        cfg.max_lines = 1;
        assert!(break_lines("a b c", cfg, mono).is_err());
    }

    #[test]
    fn invalid_measurement_is_rejected() {
        assert!(break_lines("abc", config(10.0), |_| f64::NAN).is_err());
        assert!(break_lines("abc", config(10.0), |_| -1.0).is_err());
    }

    #[test]
    fn every_line_makes_progress() {
        let mut count = 0;
        let lines = break_lines("a b c d e", config(10.0), |text| {
            count += 1;
            mono(text)
        })
        .expect("break");
        assert_eq!(lines.len(), 5);
        for line in &lines {
            assert!(line.end > line.start);
        }
        assert!(count > 0);
    }
}
