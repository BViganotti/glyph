//! GSUB table serialization and parsing for single, alternate and ligature
//! substitutions.

use crate::binary::{Reader, Writer};
use crate::error::FontError;
use crate::layout::{
    assemble_layout, build_lookup, build_lookup_list, parse_coverage, parse_feature_list,
    parse_lookup_records, parse_script_list, split_layout, write_coverage, Layout, Ligature,
    LookupKind, RawLookup,
};

pub const MAX_LIGATURE_COMPONENTS: usize = 256;

pub fn write_gsub(layout: &Layout, glyph_count: usize) -> Result<Vec<u8>, FontError> {
    layout.validate(glyph_count)?;
    let mut lookups = Vec::with_capacity(layout.lookups.len());
    for lookup in &layout.lookups {
        let lookup_type = lookup.kind.gsub_type().ok_or(FontError::Malformed(
            "GPOS lookup in a GSUB table",
        ))?;
        let subtable = write_subtable(&lookup.kind)?;
        lookups.push(build_lookup(
            lookup_type,
            lookup.flags,
            lookup.mark_filtering_set,
            &subtable,
        )?);
    }
    let lookup_list = build_lookup_list(&lookups)?;
    assemble_layout(&layout.scripts, &layout.features, &lookup_list)
}

fn write_subtable(kind: &LookupKind) -> Result<Vec<u8>, FontError> {
    match kind {
        LookupKind::SingleSub {
            coverage,
            substitutes,
        } => {
            let mut writer = Writer::new();
            writer.u16(2);
            writer.u16(0); // coverage offset
            writer.u16(substitutes.len() as u16);
            for glyph in substitutes {
                writer.u16(*glyph);
            }
            let offset = writer.offset16_from(0)?;
            writer.set_u16(2, offset)?;
            writer.bytes(&write_coverage(coverage)?);
            Ok(writer.into_bytes())
        }
        LookupKind::Alternate {
            coverage,
            alternates,
        } => {
            let mut writer = Writer::new();
            writer.u16(1);
            writer.u16(0); // coverage offset
            writer.u16(alternates.len() as u16);
            let offset_positions: Vec<usize> = (0..alternates.len())
                .map(|_| {
                    let position = writer.len();
                    writer.u16(0);
                    position
                })
                .collect();
            for (index, set) in alternates.iter().enumerate() {
                let offset = writer.offset16_from(0)?;
                writer.set_u16(offset_positions[index], offset)?;
                writer.u16(set.len() as u16);
                for glyph in set {
                    writer.u16(*glyph);
                }
            }
            let coverage_offset = writer.offset16_from(0)?;
            writer.set_u16(2, coverage_offset)?;
            writer.bytes(&write_coverage(coverage)?);
            Ok(writer.into_bytes())
        }
        LookupKind::Ligature { coverage, sets } => {
            let mut writer = Writer::new();
            writer.u16(1);
            writer.u16(0); // coverage offset
            writer.u16(sets.len() as u16);
            let set_positions: Vec<usize> = (0..sets.len())
                .map(|_| {
                    let position = writer.len();
                    writer.u16(0);
                    position
                })
                .collect();
            for (index, set) in sets.iter().enumerate() {
                let set_offset = writer.offset16_from(0)?;
                writer.set_u16(set_positions[index], set_offset)?;
                let set_base = writer.len();
                writer.u16(set.len() as u16);
                let ligature_positions: Vec<usize> = (0..set.len())
                    .map(|_| {
                        let position = writer.len();
                        writer.u16(0);
                        position
                    })
                    .collect();
                for (ligature_index, ligature) in set.iter().enumerate() {
                    let ligature_offset = writer.offset16_from(set_base)?;
                    writer.set_u16(ligature_positions[ligature_index], ligature_offset)?;
                    writer.u16(ligature.glyph);
                    if ligature.components.len() < 2 {
                        return Err(FontError::Malformed(
                            "ligature must have at least two components",
                        ));
                    }
                    writer.u16(ligature.components.len() as u16);
                    for component in &ligature.components[1..] {
                        writer.u16(*component);
                    }
                }
            }
            let coverage_offset = writer.offset16_from(0)?;
            writer.set_u16(2, coverage_offset)?;
            writer.bytes(&write_coverage(coverage)?);
            Ok(writer.into_bytes())
        }
        _ => Err(FontError::Malformed("non-GSUB lookup in GSUB subtable")),
    }
}

pub fn parse_gsub(bytes: &[u8]) -> Result<Layout, FontError> {
    let slices = split_layout(bytes)?;
    let scripts = parse_script_list(slices.script_list)?;
    let features = parse_feature_list(slices.feature_list)?;
    let raw_lookups = parse_lookup_records(slices.lookup_list)?;
    let mut lookups = Vec::with_capacity(raw_lookups.len());
    for raw in raw_lookups {
        let kind = parse_subtable(&raw)?;
        lookups.push(crate::layout::Lookup {
            flags: raw.flags,
            mark_filtering_set: raw.mark_filtering_set,
            kind,
        });
    }
    Ok(Layout {
        scripts,
        features,
        lookups,
    })
}

fn parse_subtable(raw: &RawLookup) -> Result<LookupKind, FontError> {
    match raw.lookup_type {
        1 => parse_single(&raw.subtable),
        3 => parse_alternate(&raw.subtable),
        4 => parse_ligature(&raw.subtable),
        _ => Err(FontError::Unsupported("GSUB lookup type")),
    }
}

fn parse_single(subtable: &[u8]) -> Result<LookupKind, FontError> {
    let mut reader = Reader::new(subtable);
    let format = reader.u16()?;
    let coverage_offset = reader.u16()?;
    let coverage = parse_coverage(subtable, coverage_offset)?;
    match format {
        1 => {
            let delta = reader.i16()?;
            let substitutes = coverage
                .iter()
                .map(|glyph| glyph.wrapping_add(delta as u16))
                .collect();
            Ok(LookupKind::SingleSub {
                coverage,
                substitutes,
            })
        }
        2 => {
            let count = reader.u16()? as usize;
            if count != coverage.len() {
                return Err(FontError::Malformed(
                    "GSUB single substitution count does not match coverage",
                ));
            }
            let mut substitutes = Vec::with_capacity(count);
            for _ in 0..count {
                substitutes.push(reader.u16()?);
            }
            Ok(LookupKind::SingleSub {
                coverage,
                substitutes,
            })
        }
        _ => Err(FontError::Unsupported("GSUB single substitution format")),
    }
}

fn parse_alternate(subtable: &[u8]) -> Result<LookupKind, FontError> {
    let mut reader = Reader::new(subtable);
    let format = reader.u16()?;
    if format != 1 {
        return Err(FontError::Unsupported("GSUB alternate substitution format"));
    }
    let coverage_offset = reader.u16()?;
    let set_count = reader.u16()? as usize;
    let mut offsets = Vec::with_capacity(set_count);
    for _ in 0..set_count {
        offsets.push(reader.u16()? as usize);
    }
    let coverage = parse_coverage(subtable, coverage_offset)?;
    if coverage.len() != set_count {
        return Err(FontError::Malformed(
            "GSUB alternate set count does not match coverage",
        ));
    }
    let mut alternates = Vec::with_capacity(set_count);
    for offset in offsets {
        if offset >= subtable.len() {
            return Err(FontError::Malformed(
                "GSUB alternate set offset outside subtable",
            ));
        }
        let mut set_reader = Reader::new(&subtable[offset..]);
        let count = set_reader.u16()? as usize;
        if count == 0 || count > crate::error::MAX_GLYPHS {
            return Err(FontError::Malformed("GSUB alternate set count is invalid"));
        }
        let mut set = Vec::with_capacity(count);
        for _ in 0..count {
            set.push(set_reader.u16()?);
        }
        alternates.push(set);
    }
    Ok(LookupKind::Alternate {
        coverage,
        alternates,
    })
}

fn parse_ligature(subtable: &[u8]) -> Result<LookupKind, FontError> {
    let mut reader = Reader::new(subtable);
    let format = reader.u16()?;
    if format != 1 {
        return Err(FontError::Unsupported("GSUB ligature substitution format"));
    }
    let coverage_offset = reader.u16()?;
    let set_count = reader.u16()? as usize;
    let mut offsets = Vec::with_capacity(set_count);
    for _ in 0..set_count {
        offsets.push(reader.u16()? as usize);
    }
    let coverage = parse_coverage(subtable, coverage_offset)?;
    if coverage.len() != set_count {
        return Err(FontError::Malformed(
            "GSUB ligature set count does not match coverage",
        ));
    }
    let mut sets = Vec::with_capacity(set_count);
    for (set_index, offset) in offsets.into_iter().enumerate() {
        if offset >= subtable.len() {
            return Err(FontError::Malformed(
                "GSUB ligature set offset outside subtable",
            ));
        }
        let mut set_reader = Reader::new(&subtable[offset..]);
        let count = set_reader.u16()? as usize;
        if count == 0 || count > u16::MAX as usize {
            return Err(FontError::Malformed("GSUB ligature set count is invalid"));
        }
        let mut ligature_offsets = Vec::with_capacity(count);
        for _ in 0..count {
            ligature_offsets.push(set_reader.u16()? as usize);
        }
        let mut ligatures = Vec::with_capacity(count);
        for ligature_offset in ligature_offsets {
            if ligature_offset >= subtable.len() - offset {
                return Err(FontError::Malformed(
                    "GSUB ligature offset outside set",
                ));
            }
            let mut ligature_reader = Reader::new(&subtable[offset + ligature_offset..]);
            let glyph = ligature_reader.u16()?;
            let component_count = ligature_reader.u16()? as usize;
            if component_count < 2 {
                return Err(FontError::Malformed(
                    "GSUB ligature has fewer than two components",
                ));
            }
            if component_count > MAX_LIGATURE_COMPONENTS {
                return Err(FontError::LimitExceeded {
                    what: "ligature components",
                    limit: MAX_LIGATURE_COMPONENTS,
                });
            }
            let mut components = Vec::with_capacity(component_count);
            components.push(coverage[set_index]);
            for _ in 1..component_count {
                components.push(ligature_reader.u16()?);
            }
            ligatures.push(Ligature { components, glyph });
        }
        sets.push(ligatures);
    }
    Ok(LookupKind::Ligature { coverage, sets })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{
        FeatureRecord, LangSys, Lookup, ScriptRecord, GDEF_CLASS_MARK,
    };

    fn sample_gsub() -> Layout {
        Layout {
            scripts: vec![ScriptRecord {
                tag: *b"latn",
                default_lang: Some(LangSys {
                    required_feature: None,
                    features: vec![0, 1, 2],
                }),
                languages: Vec::new(),
            }],
            features: vec![
                FeatureRecord {
                    tag: *b"liga",
                    lookups: vec![2],
                },
                FeatureRecord {
                    tag: *b"salt",
                    lookups: vec![1],
                },
                FeatureRecord {
                    tag: *b"ss01",
                    lookups: vec![0],
                },
            ],
            lookups: vec![
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::SingleSub {
                        coverage: vec![1, 3, 5],
                        substitutes: vec![10, 11, 12],
                    },
                },
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::Alternate {
                        coverage: vec![2, 4],
                        alternates: vec![vec![20, 21], vec![22]],
                    },
                },
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::Ligature {
                        coverage: vec![7, 9],
                        sets: vec![
                            vec![
                                Ligature {
                                    components: vec![7, 8],
                                    glyph: 30,
                                },
                                Ligature {
                                    components: vec![7, 8, 8],
                                    glyph: 31,
                                },
                            ],
                            vec![Ligature {
                                components: vec![9, 6],
                                glyph: 32,
                            }],
                        ],
                    },
                },
            ],
        }
    }

    #[test]
    fn gsub_round_trip() {
        let layout = sample_gsub();
        let bytes = write_gsub(&layout, 40).expect("write");
        let parsed = parse_gsub(&bytes).expect("parse");
        assert_eq!(parsed, layout);
    }

    #[test]
    fn single_format1_is_supported() {
        let mut subtable = Writer::new();
        subtable.u16(1);
        subtable.u16(6);
        subtable.i16(2);
        let coverage = write_coverage(&[3, 7]).expect("coverage");
        subtable.bytes(&coverage);
        let mut lookup = Writer::new();
        lookup.u16(1);
        lookup.u16(0);
        lookup.u16(1);
        lookup.u16(8);
        lookup.bytes(subtable.as_slice());
        let mut lookup_list = Writer::new();
        lookup_list.u16(1);
        lookup_list.u16(4);
        lookup_list.bytes(lookup.as_slice());
        let bytes = assemble_layout(&[], &[], lookup_list.as_slice()).expect("assemble");
        let parsed = parse_gsub(&bytes).expect("parse");
        assert!(matches!(
            &parsed.lookups[0].kind,
            LookupKind::SingleSub { substitutes, .. } if substitutes == &[5, 9]
        ));
    }

    #[test]
    fn gsub_rejects_gpos_lookup() {
        let mut layout = sample_gsub();
        layout.lookups.push(Lookup {
            flags: 0,
            mark_filtering_set: None,
            kind: LookupKind::SinglePos {
                coverage: vec![1],
                values: vec![Default::default()],
            },
        });
        assert!(write_gsub(&layout, 40).is_err());
    }

    #[test]
    fn malformed_coverage_offsets_fail() {
        let layout = sample_gsub();
        let mut bytes = write_gsub(&layout, 40).expect("write");
        // Corrupt the first lookup's subtable coverage offset. Locate the
        // lookup list from the header.
        let lookup_offset = u16::from_be_bytes([bytes[8], bytes[9]]) as usize;
        let first_lookup_offset =
            u16::from_be_bytes([bytes[lookup_offset + 2], bytes[lookup_offset + 3]]) as usize;
        let subtable_offset = lookup_offset
            + first_lookup_offset
            + 8;
        let coverage_pos = subtable_offset + 2;
        bytes[coverage_pos] = 0xff;
        bytes[coverage_pos + 1] = 0xff;
        assert!(parse_gsub(&bytes).is_err());
    }

    #[test]
    fn ligature_components_are_bounded() {
        let mut layout = sample_gsub();
        if let LookupKind::Ligature { sets, .. } = &mut layout.lookups[2].kind {
            sets[0][0].components = vec![7; MAX_LIGATURE_COMPONENTS + 1];
        }
        assert!(layout.validate(40).is_err());
    }

    #[test]
    fn mark_class_constant_is_reexported() {
        assert_eq!(GDEF_CLASS_MARK, 3);
    }
}
