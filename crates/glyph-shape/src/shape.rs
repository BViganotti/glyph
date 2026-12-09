//! The end-to-end shaping pipeline: cmap mapping, GSUB, GPOS, metrics and
//! cluster assembly.

use std::collections::BTreeSet;

use glyph_font::{Font, Tag};

use crate::buffer::{Buffer, MAX_BUFFER_GLYPHS};
use crate::error::ShapeError;
use crate::gpos::{apply_gpos, apply_legacy_kerning, PositionedGlyph};
use crate::gsub::apply_gsub;
use crate::plan::{build_plan, Direction, ShapeOptions};

pub const MAX_INPUT_CHARS: usize = MAX_BUFFER_GLYPHS;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShapedRun {
    pub glyphs: Vec<PositionedGlyph>,
    pub script: Tag,
    pub direction: Direction,
    pub features: BTreeSet<Tag>,
    pub text: String,
}

impl ShapedRun {
    #[must_use]
    pub fn width(&self) -> i64 {
        self.glyphs
            .iter()
            .map(|glyph| i64::from(glyph.x_advance))
            .sum()
    }

    #[must_use]
    pub fn glyph_count(&self) -> usize {
        self.glyphs.len()
    }

    #[must_use]
    pub fn glyph_ids(&self) -> Vec<u16> {
        self.glyphs.iter().map(|glyph| glyph.glyph_id).collect()
    }

    #[must_use]
    pub fn clusters(&self) -> Vec<u32> {
        self.glyphs.iter().map(|glyph| glyph.cluster).collect()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }
}

/// Shape a string with Glyph's own GSUB/GPOS engine.
pub fn shape_text(
    font: &Font,
    text: &str,
    options: &ShapeOptions,
) -> Result<ShapedRun, ShapeError> {
    let char_count = text.chars().count();
    if char_count > MAX_INPUT_CHARS {
        return Err(ShapeError::InputTooLong {
            chars: char_count,
            limit: MAX_INPUT_CHARS,
        });
    }
    let plan = build_plan(font, text, options);
    let mut buffer = Buffer::new();
    let mut previous_cluster: Option<u32> = None;
    for (index, ch) in text.chars().enumerate() {
        let glyph_id = font.glyph_index(ch);
        if usize::from(glyph_id) >= font.glyphs.len() {
            return Err(ShapeError::InvalidGlyph(glyph_id));
        }
        let is_mark = is_combining_mark(ch) || font.gdef.is_mark(glyph_id);
        let cluster = if is_mark {
            previous_cluster.unwrap_or(index as u32)
        } else {
            index as u32
        };
        buffer.push(glyph_id, cluster)?;
        previous_cluster = Some(cluster);
    }
    apply_gsub(font, &mut buffer, &plan.gsub)?;
    let mut glyphs = apply_gpos(font, &buffer, &plan.gpos, &options.variations)?;
    if plan.apply_legacy_kern {
        apply_legacy_kerning(font, &mut glyphs);
    }
    if plan.direction == Direction::RightToLeft {
        glyphs.reverse();
    }
    Ok(ShapedRun {
        glyphs,
        script: plan.script,
        direction: plan.direction,
        features: plan.enabled_features,
        text: text.to_string(),
    })
}

/// Unicode combining-mark ranges covered by the shaping cluster rules. This is
/// intentionally conservative: scripts outside Glyph's supported set are
/// documented in LIMITATIONS.md.
#[must_use]
pub fn is_combining_mark(ch: char) -> bool {
    let code = ch as u32;
    matches!(
        code,
        0x0300..=0x036f
            | 0x0483..=0x0489
            | 0x0591..=0x05bd
            | 0x05bf
            | 0x05c1..=0x05c2
            | 0x05c4..=0x05c5
            | 0x0610..=0x061a
            | 0x064b..=0x065f
            | 0x0670
            | 0x06d6..=0x06dc
            | 0x06df..=0x06e4
            | 0x06e7..=0x06e8
            | 0x06ea..=0x06ed
            | 0x0900..=0x0903
            | 0x093a..=0x094f
            | 0x0951..=0x0957
            | 0x0962..=0x0963
            | 0x1ab0..=0x1aff
            | 0x1dc0..=0x1dff
            | 0x20d0..=0x20ff
            | 0xfe20..=0xfe2f
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use glyph_font::{
        Anchor, Axis, BaseRecord, Delta, FeatureRecord, Glyph, Gvar, LangSys, Layout,
        Ligature, Lookup, LookupKind, MarkBase, MarkRecord, PairAdjustment, PairEntry,
        ScriptRecord, TupleVariation, ValueRecord, GDEF_CLASS_BASE, GDEF_CLASS_MARK,
        PHANTOM_POINTS,
    };

    fn base_font() -> Font {
        let mut font = Font::new("Shape Fixture");
        let mut f = Glyph::new("f", 300);
        f.left_side_bearing = 20;
        let f = font.add_glyph(f);
        let i = font.add_glyph(Glyph::new("i", 280));
        let fi = font.add_glyph(Glyph::new("fi", 500));
        let a = font.add_glyph(Glyph::new("A", 600));
        let b = font.add_glyph(Glyph::new("B", 550));
        let mark = font.add_glyph(Glyph::new("acutecomb", 0));
        font.map('f', f);
        font.map('i', i);
        font.map('A', a);
        font.map('B', b);
        font.map('\u{0301}', mark);
        font.gdef.glyph_classes.insert(f, GDEF_CLASS_BASE);
        font.gdef.glyph_classes.insert(i, GDEF_CLASS_BASE);
        font.gdef.glyph_classes.insert(fi, GDEF_CLASS_BASE);
        font.gdef.glyph_classes.insert(a, GDEF_CLASS_BASE);
        font.gdef.glyph_classes.insert(b, GDEF_CLASS_BASE);
        font.gdef.glyph_classes.insert(mark, GDEF_CLASS_MARK);
        font
    }

    fn feature_layout(feature: [u8; 4], lookup: LookupKind) -> Layout {
        Layout {
            scripts: vec![ScriptRecord {
                tag: *b"latn",
                default_lang: Some(LangSys {
                    required_feature: None,
                    features: vec![0],
                }),
                languages: Vec::new(),
            }],
            features: vec![FeatureRecord {
                tag: feature,
                lookups: vec![0],
            }],
            lookups: vec![Lookup {
                flags: 0,
                mark_filtering_set: None,
                kind: lookup,
            }],
        }
    }

    fn ligature_font() -> Font {
        let mut font = base_font();
        font.gsub = feature_layout(
            *b"liga",
            LookupKind::Ligature {
                coverage: vec![1],
                sets: vec![vec![Ligature {
                    components: vec![1, 2],
                    glyph: 3,
                }]],
            },
        );
        font
    }

    #[test]
    fn shaping_maps_characters_to_glyphs() {
        let font = base_font();
        let run = shape_text(&font, "AB", &ShapeOptions::default()).expect("shape");
        assert_eq!(run.glyph_ids(), [4, 5]);
        assert_eq!(run.clusters(), [0, 1]);
        assert_eq!(run.width(), 1150);
        assert_eq!(run.script, *b"latn");
    }

    #[test]
    fn missing_characters_use_notdef() {
        let font = base_font();
        let run = shape_text(&font, "AZ", &ShapeOptions::default()).expect("shape");
        assert_eq!(run.glyph_ids(), [4, 0]);
    }

    #[test]
    fn ligature_merges_clusters() {
        let font = ligature_font();
        let run = shape_text(&font, "fi", &ShapeOptions::default()).expect("shape");
        assert_eq!(run.glyph_ids(), [3]);
        assert_eq!(run.clusters(), [0]);
        let disabled = ShapeOptions {
            disabled_features: vec![*b"liga"],
            ..ShapeOptions::default()
        };
        let run = shape_text(&font, "fi", &disabled).expect("shape");
        assert_eq!(run.glyph_ids(), [1, 2]);
        assert_eq!(run.clusters(), [0, 1]);
    }

    #[test]
    fn alternate_feature_value_is_honoured() {
        let mut font = base_font();
        font.gsub = feature_layout(
            *b"salt",
            LookupKind::Alternate {
                coverage: vec![4],
                alternates: vec![vec![5, 6]],
            },
        );
        let options = ShapeOptions {
            features: vec![*b"salt"],
            feature_values: vec![(*b"salt", 1)],
            ..ShapeOptions::default()
        };
        let run = shape_text(&font, "A", &options).expect("shape");
        assert_eq!(run.glyph_ids(), [6]);
    }

    #[test]
    fn combining_marks_share_a_cluster() {
        let font = base_font();
        let run = shape_text(&font, "A\u{0301}", &ShapeOptions::default()).expect("shape");
        assert_eq!(run.clusters(), [0, 0]);
    }

    #[test]
    fn mark_to_base_sets_offsets() {
        let mut font = base_font();
        font.gpos = feature_layout(
            *b"mark",
            LookupKind::MarkBase(MarkBase {
                mark_coverage: vec![6],
                base_coverage: vec![4],
                marks: vec![MarkRecord {
                    class: 0,
                    anchor: Anchor { x: 0, y: 0 },
                }],
                bases: vec![BaseRecord {
                    anchors: [(0, Anchor { x: 300, y: 700 })].into_iter().collect(),
                }],
            }),
        );
        let run = shape_text(&font, "A\u{0301}", &ShapeOptions::default()).expect("shape");
        assert_eq!(run.glyphs[1].x_offset, 300 - 600);
        assert_eq!(run.glyphs[1].y_offset, 700);
    }

    #[test]
    fn pair_kerning_applies_after_substitution() {
        let mut font = ligature_font();
        font.gpos = feature_layout(
            *b"kern",
            LookupKind::Pair {
                coverage: vec![1],
                pairs: vec![PairEntry {
                    first: 1,
                    second: 2,
                    value: PairAdjustment {
                        first: ValueRecord::x_advance(-40),
                        second: ValueRecord::default(),
                    },
                }],
            },
        );
        let run = shape_text(&font, "fi", &ShapeOptions::default()).expect("shape");
        // The ligature replaced f+i, so the pair no longer matches.
        assert_eq!(run.glyph_ids(), [3]);
        assert_eq!(run.width(), 500);
    }

    #[test]
    fn legacy_kerning_is_used_without_gpos_pairs() {
        let mut font = base_font();
        font.kerning.insert(4, 5, -40);
        let run = shape_text(&font, "AB", &ShapeOptions::default()).expect("shape");
        assert_eq!(run.width(), 1110);
    }

    #[test]
    fn right_to_left_reverses_glyph_order() {
        let font = base_font();
        let options = ShapeOptions {
            direction: Direction::RightToLeft,
            ..ShapeOptions::default()
        };
        let run = shape_text(&font, "AB", &options).expect("shape");
        assert_eq!(run.glyph_ids(), [5, 4]);
        assert_eq!(run.clusters(), [1, 0]);
    }

    fn variable_font() -> Font {
        let mut font = base_font();
        let a = font.cmap.lookup('A').expect("A");
        let mut axis = Axis::new(*b"wght", 100.0, 400.0, 900.0, "Weight");
        axis.name_id = 256;
        font.fvar.axes.push(axis);
        font.names.set(256, "Weight");
        let points = font.glyphs[a as usize]
            .to_font_points(0.25)
            .expect("points");
        let total: usize = points.iter().map(Vec::len).sum();
        let mut deltas = vec![Delta::default(); total + PHANTOM_POINTS];
        deltas[total].x = 10;
        deltas[total + 1].x = 60;
        font.gvar = Gvar {
            glyphs: vec![Vec::new(); font.glyphs.len()],
        };
        font.gvar.glyphs[a as usize].push(TupleVariation {
            peak: vec![1.0],
            deltas,
        });
        font
    }

    #[test]
    fn variable_advances_change_at_endpoints() {
        let font = variable_font();
        let base = shape_text(
            &font,
            "A",
            &ShapeOptions::default().with_variation(*b"wght", 400.0),
        )
        .expect("base");
        let light = shape_text(
            &font,
            "A",
            &ShapeOptions::default().with_variation(*b"wght", 100.0),
        )
        .expect("light");
        let bold = shape_text(
            &font,
            "A",
            &ShapeOptions::default().with_variation(*b"wght", 900.0),
        )
        .expect("bold");
        assert_eq!(base.width(), 600);
        assert_eq!(light.width(), 600);
        assert_eq!(bold.width(), 650);
    }

    #[test]
    fn empty_text_produces_empty_run() {
        let font = base_font();
        let run = shape_text(&font, "", &ShapeOptions::default()).expect("shape");
        assert!(run.is_empty());
        assert_eq!(run.width(), 0);
    }

    #[test]
    fn combining_mark_detection_covers_common_ranges() {
        assert!(is_combining_mark('\u{0301}'));
        assert!(is_combining_mark('\u{20d0}'));
        assert!(!is_combining_mark('A'));
        assert!(!is_combining_mark('é'));
    }
}
