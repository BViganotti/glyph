//! GPOS application: single positioning, pair kerning, class pair kerning and
//! mark-to-base attachment, plus legacy pair kerning fallback.

use glyph_font::{Font, Lookup, LookupKind, PairAdjustment, ValueRecord};

use crate::buffer::Buffer;
use crate::error::ShapeError;
use crate::lookup::{coverage_index, glyph_ignored};
use crate::plan::LookupRun;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositionedGlyph {
    pub glyph_id: u16,
    pub cluster: u32,
    pub x_advance: i32,
    pub y_advance: i32,
    pub x_offset: i32,
    pub y_offset: i32,
}

impl PositionedGlyph {
    #[must_use]
    pub fn new(glyph_id: u16, cluster: u32, advance: u16) -> Self {
        Self {
            glyph_id,
            cluster,
            x_advance: i32::from(advance),
            y_advance: 0,
            x_offset: 0,
            y_offset: 0,
        }
    }
}

fn value_adjust(glyph: &mut PositionedGlyph, value: ValueRecord) {
    glyph.x_offset = glyph.x_offset.saturating_add(i32::from(value.x_placement));
    glyph.y_offset = glyph.y_offset.saturating_add(i32::from(value.y_placement));
    glyph.x_advance = glyph.x_advance.saturating_add(i32::from(value.x_advance));
    glyph.y_advance = glyph.y_advance.saturating_add(i32::from(value.y_advance));
}

pub fn apply_gpos(
    font: &Font,
    buffer: &Buffer,
    runs: &[LookupRun],
    variations: &[(glyph_font::Tag, f64)],
) -> Result<Vec<PositionedGlyph>, ShapeError> {
    let mut glyphs = Vec::with_capacity(buffer.len());
    for glyph in &buffer.glyphs {
        let advance = font.instance_advance(glyph.glyph_id, variations);
        glyphs.push(PositionedGlyph::new(glyph.glyph_id, glyph.cluster, advance));
    }
    for run in runs {
        let Some(lookup) = font.gpos.lookups.get(run.lookup) else {
            continue;
        };
        apply_lookup(font, &mut glyphs, lookup)?;
    }
    Ok(glyphs)
}

fn apply_lookup(
    font: &Font,
    glyphs: &mut [PositionedGlyph],
    lookup: &Lookup,
) -> Result<(), ShapeError> {
    match &lookup.kind {
        LookupKind::SinglePos { coverage, values } => {
            for index in 0..glyphs.len() {
                if glyph_ignored(
                    &font.gdef,
                    lookup.flags,
                    lookup.mark_filtering_set,
                    glyphs[index].glyph_id,
                ) {
                    continue;
                }
                if let Some(position) = coverage_index(coverage, glyphs[index].glyph_id) {
                    if let Some(value) = values.get(position) {
                        value_adjust(&mut glyphs[index], *value);
                    }
                }
            }
        }
        LookupKind::Pair { coverage, pairs } => {
            let _ = coverage;
            for index in 0..glyphs.len() {
                if glyph_ignored(
                    &font.gdef,
                    lookup.flags,
                    lookup.mark_filtering_set,
                    glyphs[index].glyph_id,
                ) {
                    continue;
                }
                let Some(next) = next_positioned(glyphs, font, lookup, index + 1) else {
                    break;
                };
                let key = (glyphs[index].glyph_id, glyphs[next].glyph_id);
                let found =
                    pairs.binary_search_by(|entry| (entry.first, entry.second).cmp(&key));
                if let Ok(position) = found {
                    let value = pairs[position].value;
                    value_adjust(&mut glyphs[index], value.first);
                    value_adjust(&mut glyphs[next], value.second);
                }
            }
        }
        LookupKind::PairClasses {
            coverage,
            class1,
            class2,
            values,
        } => {
            for index in 0..glyphs.len() {
                if glyph_ignored(
                    &font.gdef,
                    lookup.flags,
                    lookup.mark_filtering_set,
                    glyphs[index].glyph_id,
                ) {
                    continue;
                }
                if coverage_index(coverage, glyphs[index].glyph_id).is_none() {
                    continue;
                }
                let Some(next) = next_positioned(glyphs, font, lookup, index + 1) else {
                    break;
                };
                let row = class1.class(glyphs[index].glyph_id) as usize;
                let column = class2.class(glyphs[next].glyph_id) as usize;
                if let Some(value) = values.get(row).and_then(|row| row.get(column)) {
                    value_adjust(&mut glyphs[index], value.first);
                    value_adjust(&mut glyphs[next], value.second);
                }
            }
        }
        LookupKind::MarkBase(mark_base) => {
            apply_mark_base(font, glyphs, lookup, mark_base)?;
        }
        _ => {}
    }
    Ok(())
}

fn next_positioned(
    glyphs: &[PositionedGlyph],
    font: &Font,
    lookup: &Lookup,
    from: usize,
) -> Option<usize> {
    (from..glyphs.len()).find(|index| {
        !glyph_ignored(
            &font.gdef,
            lookup.flags,
            lookup.mark_filtering_set,
            glyphs[*index].glyph_id,
        )
    })
}

fn apply_mark_base(
    font: &Font,
    glyphs: &mut [PositionedGlyph],
    lookup: &Lookup,
    mark_base: &glyph_font::MarkBase,
) -> Result<(), ShapeError> {
    for index in 0..glyphs.len() {
        if glyph_ignored(
            &font.gdef,
            lookup.flags,
            lookup.mark_filtering_set,
            glyphs[index].glyph_id,
        ) {
            continue;
        }
        let Some(mark_position) =
            coverage_index(&mark_base.mark_coverage, glyphs[index].glyph_id)
        else {
            continue;
        };
        let Some(mark) = mark_base.marks.get(mark_position) else {
            continue;
        };
        let mut base_index = None;
        for candidate in (0..index).rev() {
            let glyph = &glyphs[candidate];
            if glyph_ignored(
                &font.gdef,
                lookup.flags,
                lookup.mark_filtering_set,
                glyph.glyph_id,
            ) {
                continue;
            }
            if coverage_index(&mark_base.base_coverage, glyph.glyph_id).is_some() {
                base_index = Some(candidate);
                break;
            }
        }
        let Some(base_index) = base_index else {
            continue;
        };
        let Some(base_coverage_index) =
            coverage_index(&mark_base.base_coverage, glyphs[base_index].glyph_id)
        else {
            continue;
        };
        let Some(base) = mark_base.bases.get(base_coverage_index) else {
            continue;
        };
        let Some(base_anchor) = base.anchors.get(&mark.class) else {
            continue;
        };
        let mut advance_between = 0i32;
        for glyph in &glyphs[base_index..index] {
            advance_between = advance_between.saturating_add(glyph.x_advance);
        }
        let base_offset = glyphs[base_index].x_offset;
        let base_offset_y = glyphs[base_index].y_offset;
        glyphs[index].x_offset = base_offset + i32::from(base_anchor.x)
            - i32::from(mark.anchor.x)
            - advance_between;
        glyphs[index].y_offset =
            base_offset_y + i32::from(base_anchor.y) - i32::from(mark.anchor.y);
        glyphs[index].cluster = glyphs[base_index].cluster;
    }
    Ok(())
}

/// Apply legacy `kern` table pairs to adjacent glyphs.
pub fn apply_legacy_kerning(font: &Font, glyphs: &mut [PositionedGlyph]) {
    for index in 0..glyphs.len().saturating_sub(1) {
        let value = font
            .kerning
            .lookup(glyphs[index].glyph_id, glyphs[index + 1].glyph_id);
        if value != 0 {
            glyphs[index].x_advance =
                glyphs[index].x_advance.saturating_add(i32::from(value));
        }
    }
}

/// Convenience wrapper retained for tests and callers that only need pair
/// adjustments without the rest of the pipeline.
pub fn apply_pair_adjustment(glyph: &mut PositionedGlyph, adjustment: PairAdjustment) {
    value_adjust(glyph, adjustment.first);
}

#[cfg(test)]
mod tests {
    use super::*;
    use glyph_font::{
        Anchor, BaseRecord, ClassDef, FeatureRecord, Glyph, LangSys, Layout, MarkBase,
        MarkRecord, PairEntry, ScriptRecord, GDEF_CLASS_BASE, GDEF_CLASS_MARK,
    };

    fn shape_font(gpos: Layout) -> Font {
        let mut font = Font::new("Position Test");
        for index in 1..20u16 {
            font.add_glyph(Glyph::new(format!("g{index}"), 500));
        }
        for glyph in 1..20u16 {
            if glyph == 8 {
                font.gdef.glyph_classes.insert(glyph, GDEF_CLASS_MARK);
            } else {
                font.gdef.glyph_classes.insert(glyph, GDEF_CLASS_BASE);
            }
        }
        font.gpos = gpos;
        font
    }

    fn layout(kind: LookupKind, feature: [u8; 4]) -> Layout {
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
                kind,
            }],
        }
    }

    fn buffer(glyphs: &[u16]) -> Buffer {
        let mut buffer = Buffer::new();
        for (cluster, glyph) in glyphs.iter().enumerate() {
            buffer.push(*glyph, cluster as u32).expect("push");
        }
        buffer
    }

    #[test]
    fn single_position_adjusts_advance() {
        let font = shape_font(layout(
            LookupKind::SinglePos {
                coverage: vec![1, 2],
                values: vec![ValueRecord::x_advance(-20), ValueRecord::default()],
            },
            *b"dist",
        ));
        let glyphs = apply_gpos(
            &font,
            &buffer(&[1, 2]),
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
            &[],
        )
        .expect("gpos");
        assert_eq!(glyphs[0].x_advance, 480);
        assert_eq!(glyphs[1].x_advance, 500);
    }

    #[test]
    fn pair_position_kerning_applies() {
        let font = shape_font(layout(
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
            *b"kern",
        ));
        let glyphs = apply_gpos(
            &font,
            &buffer(&[1, 2, 1]),
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
            &[],
        )
        .expect("gpos");
        assert_eq!(glyphs[0].x_advance, 460);
        assert_eq!(glyphs[1].x_advance, 500);
    }

    #[test]
    fn class_pair_kerning_applies() {
        let mut class1 = ClassDef::default();
        class1.insert(1, 1);
        class1.insert(2, 1);
        let mut class2 = ClassDef::default();
        class2.insert(5, 1);
        let font = shape_font(layout(
            LookupKind::PairClasses {
                coverage: vec![1, 2],
                class1,
                class2,
                values: vec![
                    vec![PairAdjustment::default(), PairAdjustment::default()],
                    vec![
                        PairAdjustment::default(),
                        PairAdjustment {
                            first: ValueRecord::x_advance(-70),
                            second: ValueRecord::default(),
                        },
                    ],
                ],
            },
            *b"kern",
        ));
        let glyphs = apply_gpos(
            &font,
            &buffer(&[2, 5]),
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
            &[],
        )
        .expect("gpos");
        assert_eq!(glyphs[0].x_advance, 430);
    }

    #[test]
    fn class_pairs_require_coverage() {
        let mut class1 = ClassDef::default();
        class1.insert(2, 1);
        let mut class2 = ClassDef::default();
        class2.insert(5, 1);
        let font = shape_font(layout(
            LookupKind::PairClasses {
                coverage: vec![1],
                class1,
                class2,
                values: vec![
                    vec![PairAdjustment::default(), PairAdjustment::default()],
                    vec![
                        PairAdjustment::default(),
                        PairAdjustment {
                            first: ValueRecord::x_advance(-70),
                            second: ValueRecord::default(),
                        },
                    ],
                ],
            },
            *b"kern",
        ));
        let glyphs = apply_gpos(
            &font,
            &buffer(&[2, 5]),
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
            &[],
        )
        .expect("gpos");
        assert_eq!(glyphs[0].x_advance, 500, "coverage excludes glyph 2");
    }

    #[test]
    fn all_placement_fields_are_applied() {
        let font = shape_font(layout(
            LookupKind::SinglePos {
                coverage: vec![1],
                values: vec![ValueRecord {
                    x_placement: 7,
                    y_placement: -4,
                    x_advance: -12,
                    y_advance: 3,
                }],
            },
            *b"dist",
        ));
        let glyphs = apply_gpos(
            &font,
            &buffer(&[1]),
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
            &[],
        )
        .expect("gpos");
        assert_eq!(glyphs[0].x_offset, 7);
        assert_eq!(glyphs[0].y_offset, -4);
        assert_eq!(glyphs[0].x_advance, 488);
        assert_eq!(glyphs[0].y_advance, 3);
    }

    #[test]
    fn pair_second_record_is_applied_to_the_next_glyph() {
        let font = shape_font(layout(
            LookupKind::Pair {
                coverage: vec![1],
                pairs: vec![PairEntry {
                    first: 1,
                    second: 2,
                    value: PairAdjustment {
                        first: ValueRecord::default(),
                        second: ValueRecord {
                            x_placement: 3,
                            y_placement: 4,
                            x_advance: -10,
                            y_advance: 5,
                        },
                    },
                }],
            },
            *b"kern",
        ));
        let glyphs = apply_gpos(
            &font,
            &buffer(&[1, 2]),
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
            &[],
        )
        .expect("gpos");
        assert_eq!(glyphs[1].x_offset, 3);
        assert_eq!(glyphs[1].y_offset, 4);
        assert_eq!(glyphs[1].x_advance, 490);
        assert_eq!(glyphs[1].y_advance, 5);
    }

    #[test]
    fn mark_to_base_positions_mark() {
        let font = shape_font(layout(
            LookupKind::MarkBase(MarkBase {
                mark_coverage: vec![8],
                base_coverage: vec![1],
                marks: vec![MarkRecord {
                    class: 0,
                    anchor: Anchor { x: 10, y: 20 },
                }],
                bases: vec![BaseRecord {
                    anchors: [(0, Anchor { x: 250, y: 700 })].into_iter().collect(),
                }],
            }),
            *b"mark",
        ));
        let glyphs = apply_gpos(
            &font,
            &buffer(&[1, 8]),
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
            &[],
        )
        .expect("gpos");
        assert_eq!(glyphs[1].x_offset, 250 - 10 - 500);
        assert_eq!(glyphs[1].y_offset, 700 - 20);
        assert_eq!(glyphs[1].cluster, 0);
    }

    #[test]
    fn legacy_kerning_fallback_applies() {
        let mut font = shape_font(Layout::default());
        font.kerning.insert(1, 2, -25);
        let mut glyphs = apply_gpos(&font, &buffer(&[1, 2]), &[], &[]).expect("gpos");
        apply_legacy_kerning(&font, &mut glyphs);
        assert_eq!(glyphs[0].x_advance, 475);
    }

    #[test]
    fn ignored_marks_do_not_break_pairs() {
        let font = shape_font(layout(
            LookupKind::Pair {
                coverage: vec![1],
                pairs: vec![PairEntry {
                    first: 1,
                    second: 2,
                    value: PairAdjustment {
                        first: ValueRecord::x_advance(-30),
                        second: ValueRecord::default(),
                    },
                }],
            },
            *b"kern",
        ));
        let mut font = font;
        font.gpos.lookups[0].flags = glyph_font::LOOKUP_FLAG_IGNORE_MARKS;
        let glyphs = apply_gpos(
            &font,
            &buffer(&[1, 8, 2]),
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
            &[],
        )
        .expect("gpos");
        assert_eq!(glyphs[0].x_advance, 470);
    }
}
