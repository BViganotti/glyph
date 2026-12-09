//! GSUB application: single, alternate and ligature substitutions.

use glyph_font::{Font, Lookup, LookupKind};

use crate::buffer::Buffer;
use crate::error::ShapeError;
use crate::lookup::{coverage_index, glyph_ignored, next_relevant};
use crate::plan::LookupRun;

pub fn apply_gsub(
    font: &Font,
    buffer: &mut Buffer,
    runs: &[LookupRun],
) -> Result<(), ShapeError> {
    for run in runs {
        let Some(lookup) = font.gsub.lookups.get(run.lookup) else {
            continue;
        };
        apply_lookup(font, buffer, lookup, run.alternate)?;
    }
    Ok(())
}

fn apply_lookup(
    font: &Font,
    buffer: &mut Buffer,
    lookup: &Lookup,
    alternate_value: u32,
) -> Result<(), ShapeError> {
    match &lookup.kind {
        LookupKind::SingleSub {
            coverage,
            substitutes,
        } => {
            let mut index = 0usize;
            while index < buffer.len() {
                if glyph_ignored(
                    &font.gdef,
                    lookup.flags,
                    lookup.mark_filtering_set,
                    buffer.glyphs[index].glyph_id,
                ) {
                    index += 1;
                    continue;
                }
                if let Some(position) =
                    coverage_index(coverage, buffer.glyphs[index].glyph_id)
                {
                    if let Some(substitute) = substitutes.get(position) {
                        if font.glyph(*substitute).is_some() {
                            buffer.substitute(index, *substitute)?;
                        }
                    }
                }
                index += 1;
            }
        }
        LookupKind::Alternate {
            coverage,
            alternates,
        } => {
            let mut index = 0usize;
            while index < buffer.len() {
                if glyph_ignored(
                    &font.gdef,
                    lookup.flags,
                    lookup.mark_filtering_set,
                    buffer.glyphs[index].glyph_id,
                ) {
                    index += 1;
                    continue;
                }
                if let Some(position) =
                    coverage_index(coverage, buffer.glyphs[index].glyph_id)
                {
                    if let Some(set) = alternates.get(position) {
                        if let Some(substitute) = set.get(alternate_value as usize) {
                            if font.glyph(*substitute).is_some() {
                                buffer.substitute(index, *substitute)?;
                            }
                        }
                    }
                }
                index += 1;
            }
        }
        LookupKind::Ligature { coverage, sets } => {
            let mut index = 0usize;
            while index < buffer.len() {
                if glyph_ignored(
                    &font.gdef,
                    lookup.flags,
                    lookup.mark_filtering_set,
                    buffer.glyphs[index].glyph_id,
                ) {
                    index += 1;
                    continue;
                }
                let Some(coverage_position) =
                    coverage_index(coverage, buffer.glyphs[index].glyph_id)
                else {
                    index += 1;
                    continue;
                };
                let Some(set) = sets.get(coverage_position) else {
                    index += 1;
                    continue;
                };
                for ligature in set {
                    if let Some(positions) =
                        match_ligature(font, buffer, lookup, index, &ligature.components)
                    {
                        if font.glyph(ligature.glyph).is_none() {
                            continue;
                        }
                        buffer.form_ligature(index, &positions, ligature.glyph)?;
                        break;
                    }
                }
                index += 1;
            }
        }
        _ => {}
    }
    Ok(())
}

fn match_ligature(
    font: &Font,
    buffer: &Buffer,
    lookup: &Lookup,
    start: usize,
    components: &[u16],
) -> Option<Vec<usize>> {
    if components.len() < 2 {
        return None;
    }
    if buffer.glyphs.get(start)?.glyph_id != components[0] {
        return None;
    }
    let mut positions = Vec::with_capacity(components.len());
    positions.push(start);
    let mut scan = start + 1;
    for component in &components[1..] {
        let index = next_relevant(
            &buffer.glyphs,
            &font.gdef,
            lookup.flags,
            lookup.mark_filtering_set,
            scan,
        )?;
        if buffer.glyphs[index].glyph_id != *component {
            return None;
        }
        positions.push(index);
        scan = index + 1;
    }
    Some(positions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glyph_font::{
        FeatureRecord, Glyph, LangSys, Layout, Ligature, ScriptRecord, GDEF_CLASS_BASE,
        GDEF_CLASS_MARK,
    };

    fn font_with_gsub(gsub: Layout) -> Font {
        let mut font = Font::new("Shape Test");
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
        font.gsub = gsub;
        font
    }

    fn layout(lookup: LookupKind, feature: [u8; 4], flags: u16) -> Layout {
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
                flags,
                mark_filtering_set: None,
                kind: lookup,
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
    fn single_substitution_applies() {
        let font = font_with_gsub(layout(
            LookupKind::SingleSub {
                coverage: vec![1, 2],
                substitutes: vec![10, 11],
            },
            *b"ss01",
            0,
        ));
        let mut buf = buffer(&[1, 2, 3]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
        )
        .expect("gsub");
        assert_eq!(
            buf.glyphs
                .iter()
                .map(|glyph| glyph.glyph_id)
                .collect::<Vec<_>>(),
            [10, 11, 3]
        );
    }

    #[test]
    fn alternate_uses_feature_value() {
        let font = font_with_gsub(layout(
            LookupKind::Alternate {
                coverage: vec![1],
                alternates: vec![vec![10, 11, 12]],
            },
            *b"salt",
            0,
        ));
        let mut buf = buffer(&[1]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 2,
            }],
        )
        .expect("gsub");
        assert_eq!(buf.glyphs[0].glyph_id, 12);
        let mut buf = buffer(&[1]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 99,
            }],
        )
        .expect("gsub");
        assert_eq!(buf.glyphs[0].glyph_id, 1);
    }

    #[test]
    fn ligature_merges_clusters_and_ignores_marks() {
        let font = font_with_gsub(layout(
            LookupKind::Ligature {
                coverage: vec![1],
                sets: vec![vec![Ligature {
                    components: vec![1, 2],
                    glyph: 10,
                }]],
            },
            *b"liga",
            glyph_font::LOOKUP_FLAG_IGNORE_MARKS,
        ));
        let mut buf = buffer(&[1, 8, 2]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
        )
        .expect("gsub");
        assert_eq!(buf.glyphs.len(), 2);
        assert_eq!(buf.glyphs[0].glyph_id, 10);
        assert_eq!(buf.glyphs[0].cluster, 0);
        assert_eq!(buf.glyphs[1].glyph_id, 8);
        assert_eq!(buf.glyphs[1].cluster, 1);
    }

    #[test]
    fn ligature_requires_adjacent_components_without_ignore_flags() {
        let font = font_with_gsub(layout(
            LookupKind::Ligature {
                coverage: vec![1],
                sets: vec![vec![Ligature {
                    components: vec![1, 2],
                    glyph: 10,
                }]],
            },
            *b"liga",
            0,
        ));
        let mut buf = buffer(&[1, 8, 2]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
        )
        .expect("gsub");
        assert_eq!(
            buf.glyphs
                .iter()
                .map(|glyph| glyph.glyph_id)
                .collect::<Vec<_>>(),
            [1, 8, 2]
        );
    }

    #[test]
    fn multiple_ligatures_apply_in_one_lookup() {
        let font = font_with_gsub(layout(
            LookupKind::Ligature {
                coverage: vec![1],
                sets: vec![vec![Ligature {
                    components: vec![1, 2],
                    glyph: 10,
                }]],
            },
            *b"liga",
            0,
        ));
        let mut buf = buffer(&[1, 2, 1, 2]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
        )
        .expect("gsub");
        assert_eq!(
            buf.glyphs
                .iter()
                .map(|glyph| glyph.glyph_id)
                .collect::<Vec<_>>(),
            [10, 10]
        );
    }

    #[test]
    fn mark_filtering_sets_and_attachment_types_skip_selected_marks() {
        let mut font = font_with_gsub(layout(
            LookupKind::Ligature {
                coverage: vec![1],
                sets: vec![vec![Ligature {
                    components: vec![1, 2],
                    glyph: 10,
                }]],
            },
            *b"liga",
            glyph_font::LOOKUP_FLAG_USE_MARK_FILTERING_SET,
        ));
        font.gdef.glyph_classes.insert(9, GDEF_CLASS_MARK);
        font.gdef.mark_glyph_sets = vec![vec![8]];
        font.gsub.lookups[0].mark_filtering_set = Some(0);
        let mut buf = buffer(&[1, 9, 2]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
        )
        .expect("gsub");
        assert_eq!(
            buf.glyphs[0].glyph_id, 10,
            "mark 9 is outside the set and must be skipped"
        );
        let mut buf = buffer(&[1, 8, 2]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
        )
        .expect("gsub");
        assert_eq!(
            buf.glyphs.len(),
            3,
            "mark 8 is in the set and blocks the ligature"
        );

        font.gsub.lookups[0].flags = 1 << 8;
        font.gsub.lookups[0].mark_filtering_set = None;
        font.gdef.mark_attach_classes.insert(8, 1);
        font.gdef.mark_attach_classes.insert(9, 2);
        let mut buf = buffer(&[1, 9, 2]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
        )
        .expect("gsub");
        assert_eq!(
            buf.glyphs[0].glyph_id, 10,
            "mark 9 has the wrong attachment class"
        );
        let mut buf = buffer(&[1, 8, 2]);
        apply_gsub(
            &font,
            &mut buf,
            &[LookupRun {
                lookup: 0,
                alternate: 0,
            }],
        )
        .expect("gsub");
        assert_eq!(buf.glyphs.len(), 3, "mark 8 matches the attachment class");
    }

    #[test]
    fn gsub_ignores_features_not_in_plan() {
        let font = font_with_gsub(layout(
            LookupKind::SingleSub {
                coverage: vec![1],
                substitutes: vec![10],
            },
            *b"ss01",
            0,
        ));
        let mut buf = buffer(&[1]);
        apply_gsub(&font, &mut buf, &[]).expect("gsub");
        assert_eq!(buf.glyphs[0].glyph_id, 1);
    }
}
