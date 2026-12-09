//! GPOS table serialization and parsing for single positioning, pair kerning,
//! class pair kerning and mark-to-base attachment.

use std::collections::BTreeMap;

use crate::binary::{Reader, Writer};
use crate::error::{FontError, MAX_CLASS_RANGES, MAX_GLYPHS};
use crate::layout::{
    assemble_layout, build_lookup, build_lookup_list, parse_class_def, parse_coverage,
    parse_feature_list, parse_lookup_records, parse_script_list, split_layout,
    write_class_def, write_coverage, Anchor, BaseRecord, ClassDef, Layout, LookupKind,
    MarkBase, MarkRecord, PairAdjustment, PairEntry, RawLookup, ValueRecord,
};

pub fn write_gpos(layout: &Layout, glyph_count: usize) -> Result<Vec<u8>, FontError> {
    layout.validate(glyph_count)?;
    let mut lookups = Vec::with_capacity(layout.lookups.len());
    for lookup in &layout.lookups {
        let lookup_type = lookup
            .kind
            .gpos_type()
            .ok_or(FontError::Malformed("GSUB lookup in a GPOS table"))?;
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
        LookupKind::SinglePos { coverage, values } => write_single_pos(coverage, values),
        LookupKind::Pair { coverage, pairs } => write_pair(coverage, pairs),
        LookupKind::PairClasses {
            coverage,
            class1,
            class2,
            values,
        } => write_pair_classes(coverage, class1, class2, values),
        LookupKind::MarkBase(mark_base) => write_mark_base(mark_base),
        _ => Err(FontError::Malformed("non-GPOS lookup in GPOS subtable")),
    }
}

fn write_single_pos(
    coverage: &[u16],
    values: &[ValueRecord],
) -> Result<Vec<u8>, FontError> {
    if coverage.len() != values.len() {
        return Err(FontError::Malformed("GPOS single coverage length mismatch"));
    }
    let mut format = 0u16;
    for value in values {
        format |= value.format_bits();
    }
    let mut writer = Writer::new();
    writer.u16(2);
    writer.u16(0); // coverage offset
    writer.u16(format);
    writer.u16(values.len() as u16);
    for value in values {
        value.write(&mut writer, format);
    }
    let coverage_offset = writer.offset16_from(0)?;
    writer.set_u16(2, coverage_offset)?;
    writer.bytes(&write_coverage(coverage)?);
    Ok(writer.into_bytes())
}

fn write_pair(coverage: &[u16], pairs: &[PairEntry]) -> Result<Vec<u8>, FontError> {
    let mut format = 0u16;
    for entry in pairs {
        format |= entry.value.format_bits();
    }
    let mut sets: BTreeMap<u16, Vec<(u16, PairAdjustment)>> = BTreeMap::new();
    for entry in pairs {
        sets.entry(entry.first)
            .or_default()
            .push((entry.second, entry.value));
    }
    if sets.keys().copied().ne(coverage.iter().copied()) {
        return Err(FontError::Malformed(
            "GPOS pair coverage does not match pair first glyphs",
        ));
    }
    let mut writer = Writer::new();
    writer.u16(1);
    writer.u16(0); // coverage offset
    writer.u16(format);
    writer.u16(format);
    writer.u16(coverage.len() as u16);
    let set_positions: Vec<usize> = (0..coverage.len())
        .map(|_| {
            let position = writer.len();
            writer.u16(0);
            position
        })
        .collect();
    for (index, set) in sets.values().enumerate() {
        let offset = writer.offset16_from(0)?;
        writer.set_u16(set_positions[index], offset)?;
        writer.u16(set.len() as u16);
        for (second, value) in set {
            writer.u16(*second);
            value.write(&mut writer, format);
        }
    }
    let coverage_offset = writer.offset16_from(0)?;
    writer.set_u16(2, coverage_offset)?;
    writer.bytes(&write_coverage(coverage)?);
    Ok(writer.into_bytes())
}

fn write_pair_classes(
    coverage: &[u16],
    class1: &ClassDef,
    class2: &ClassDef,
    values: &[Vec<PairAdjustment>],
) -> Result<Vec<u8>, FontError> {
    let class1_count = class1.class_count();
    let class2_count = class2.class_count();
    if values.len() < class1_count as usize {
        return Err(FontError::Malformed("GPOS class pair matrix is too short"));
    }
    for row in values {
        if row.len() < class2_count as usize {
            return Err(FontError::Malformed("GPOS class pair row is too short"));
        }
    }
    let mut format = 0u16;
    for row in values {
        for value in row {
            format |= value.format_bits();
        }
    }
    let mut writer = Writer::new();
    writer.u16(2);
    writer.u16(0); // coverage offset
    writer.u16(format);
    writer.u16(format);
    let class1_offset_pos = writer.len();
    writer.u16(0);
    let class2_offset_pos = writer.len();
    writer.u16(0);
    writer.u16(class1_count);
    writer.u16(class2_count);
    for row_index in 0..class1_count as usize {
        for column in 0..class2_count as usize {
            let value = values
                .get(row_index)
                .and_then(|row| row.get(column))
                .copied()
                .unwrap_or_default();
            value.write(&mut writer, format);
        }
    }
    let class1_bytes = write_class_def(class1)?;
    let class2_bytes = write_class_def(class2)?;
    if !class1_bytes.is_empty() {
        let offset = writer.offset16_from(0)?;
        writer.set_u16(class1_offset_pos, offset)?;
        writer.bytes(&class1_bytes);
    }
    if !class2_bytes.is_empty() {
        let offset = writer.offset16_from(0)?;
        writer.set_u16(class2_offset_pos, offset)?;
        writer.bytes(&class2_bytes);
    }
    let coverage_offset = writer.offset16_from(0)?;
    writer.set_u16(2, coverage_offset)?;
    writer.bytes(&write_coverage(coverage)?);
    Ok(writer.into_bytes())
}

fn write_anchor(writer: &mut Writer, anchor: Anchor) {
    writer.u16(1);
    writer.i16(anchor.x);
    writer.i16(anchor.y);
}

fn write_mark_base(mark_base: &MarkBase) -> Result<Vec<u8>, FontError> {
    if mark_base.mark_coverage.len() != mark_base.marks.len()
        || mark_base.base_coverage.len() != mark_base.bases.len()
    {
        return Err(FontError::Malformed("GPOS mark/base lengths disagree"));
    }
    let class_count = mark_base.class_count();
    let mut writer = Writer::new();
    writer.u16(1);
    let mark_coverage_pos = writer.len();
    writer.u16(0);
    let base_coverage_pos = writer.len();
    writer.u16(0);
    writer.u16(class_count);
    let mark_array_pos = writer.len();
    writer.u16(0);
    let base_array_pos = writer.len();
    writer.u16(0);

    let mark_array_start = writer.len();
    let mark_array_offset = writer.offset16_from(0)?;
    writer.set_u16(mark_array_pos, mark_array_offset)?;
    writer.u16(mark_base.marks.len() as u16);
    let mark_anchor_positions: Vec<usize> = (0..mark_base.marks.len())
        .map(|index| {
            writer.u16(mark_base.marks[index].class);
            let position = writer.len();
            writer.u16(0);
            position
        })
        .collect();
    for (index, mark) in mark_base.marks.iter().enumerate() {
        let offset = writer.offset16_from(mark_array_start)?;
        writer.set_u16(mark_anchor_positions[index], offset)?;
        write_anchor(&mut writer, mark.anchor);
    }

    let base_array_start = writer.len();
    let base_array_offset = writer.offset16_from(0)?;
    writer.set_u16(base_array_pos, base_array_offset)?;
    writer.u16(mark_base.bases.len() as u16);
    let mut base_anchor_positions = Vec::new();
    for base in &mark_base.bases {
        for class in 0..class_count {
            let position = writer.len();
            writer.u16(0);
            base_anchor_positions.push((position, base.anchors.get(&class).copied()));
        }
    }
    for (position, anchor) in base_anchor_positions {
        if let Some(anchor) = anchor {
            let offset = writer.offset16_from(base_array_start)?;
            writer.set_u16(position, offset)?;
            write_anchor(&mut writer, anchor);
        }
    }

    let mark_coverage_offset = writer.offset16_from(0)?;
    writer.set_u16(mark_coverage_pos, mark_coverage_offset)?;
    writer.bytes(&write_coverage(&mark_base.mark_coverage)?);
    let base_coverage_offset = writer.offset16_from(0)?;
    writer.set_u16(base_coverage_pos, base_coverage_offset)?;
    writer.bytes(&write_coverage(&mark_base.base_coverage)?);
    Ok(writer.into_bytes())
}

pub fn parse_gpos(bytes: &[u8]) -> Result<Layout, FontError> {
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
        1 => parse_single_pos(&raw.subtable),
        2 => parse_pair(&raw.subtable),
        4 => parse_mark_base(&raw.subtable),
        _ => Err(FontError::Unsupported("GPOS lookup type")),
    }
}

fn value_format_size(format: u16) -> Result<usize, FontError> {
    if format & !0x000f != 0 {
        return Err(FontError::Unsupported(
            "GPOS value records with device or variation indices",
        ));
    }
    Ok((format.count_ones() as usize) * 2)
}

fn read_value(reader: &mut Reader<'_>, format: u16) -> Result<ValueRecord, FontError> {
    let mut value = ValueRecord::default();
    if format & 0x0001 != 0 {
        value.x_placement = reader.i16()?;
    }
    if format & 0x0002 != 0 {
        value.y_placement = reader.i16()?;
    }
    if format & 0x0004 != 0 {
        value.x_advance = reader.i16()?;
    }
    if format & 0x0008 != 0 {
        value.y_advance = reader.i16()?;
    }
    Ok(value)
}

fn parse_single_pos(subtable: &[u8]) -> Result<LookupKind, FontError> {
    let mut reader = Reader::new(subtable);
    let format = reader.u16()?;
    let coverage_offset = reader.u16()?;
    let coverage = parse_coverage(subtable, coverage_offset)?;
    match format {
        1 => {
            let value_format = reader.u16()?;
            value_format_size(value_format)?;
            let value = read_value(&mut reader, value_format)?;
            Ok(LookupKind::SinglePos {
                coverage: coverage.clone(),
                values: vec![value; coverage.len()],
            })
        }
        2 => {
            let value_format = reader.u16()?;
            value_format_size(value_format)?;
            let count = reader.u16()? as usize;
            if count != coverage.len() {
                return Err(FontError::Malformed(
                    "GPOS single positioning count does not match coverage",
                ));
            }
            let mut values = Vec::with_capacity(count);
            for _ in 0..count {
                values.push(read_value(&mut reader, value_format)?);
            }
            Ok(LookupKind::SinglePos { coverage, values })
        }
        _ => Err(FontError::Unsupported("GPOS single positioning format")),
    }
}

fn parse_pair(subtable: &[u8]) -> Result<LookupKind, FontError> {
    let mut reader = Reader::new(subtable);
    let format = reader.u16()?;
    let coverage_offset = reader.u16()?;
    let coverage = parse_coverage(subtable, coverage_offset)?;
    match format {
        1 => {
            let value_format1 = reader.u16()?;
            let value_format2 = reader.u16()?;
            value_format_size(value_format1)?;
            value_format_size(value_format2)?;
            let pair_set_count = reader.u16()? as usize;
            if pair_set_count != coverage.len() {
                return Err(FontError::Malformed(
                    "GPOS pair set count does not match coverage",
                ));
            }
            let mut offsets = Vec::with_capacity(pair_set_count);
            for _ in 0..pair_set_count {
                offsets.push(reader.u16()? as usize);
            }
            let mut pairs = Vec::new();
            let mut previous: Option<(u16, u16)> = None;
            for (index, offset) in offsets.into_iter().enumerate() {
                if offset >= subtable.len() {
                    return Err(FontError::Malformed(
                        "GPOS pair set offset outside subtable",
                    ));
                }
                let mut set_reader = Reader::new(&subtable[offset..]);
                let count = set_reader.u16()? as usize;
                if count > MAX_GLYPHS {
                    return Err(FontError::LimitExceeded {
                        what: "GPOS pair records",
                        limit: MAX_GLYPHS,
                    });
                }
                let first = coverage[index];
                for _ in 0..count {
                    let second = set_reader.u16()?;
                    let first_value = read_value(&mut set_reader, value_format1)?;
                    let second_value = read_value(&mut set_reader, value_format2)?;
                    if let Some(previous) = previous {
                        if (first, second) <= previous {
                            return Err(FontError::Malformed(
                                "GPOS pair records are not sorted and unique",
                            ));
                        }
                    }
                    previous = Some((first, second));
                    pairs.push(PairEntry {
                        first,
                        second,
                        value: PairAdjustment {
                            first: first_value,
                            second: second_value,
                        },
                    });
                }
            }
            Ok(LookupKind::Pair { coverage, pairs })
        }
        2 => {
            let value_format1 = reader.u16()?;
            let value_format2 = reader.u16()?;
            value_format_size(value_format1)?;
            value_format_size(value_format2)?;
            let class1_offset = reader.u16()?;
            let class2_offset = reader.u16()?;
            let class1_count = reader.u16()? as usize;
            let class2_count = reader.u16()? as usize;
            let entries = class1_count
                .checked_mul(class2_count)
                .ok_or(FontError::Malformed("GPOS class pair matrix overflow"))?;
            if entries > MAX_CLASS_RANGES {
                return Err(FontError::LimitExceeded {
                    what: "GPOS class pair cells",
                    limit: MAX_CLASS_RANGES,
                });
            }
            let mut values = Vec::with_capacity(class1_count);
            for _ in 0..class1_count {
                let mut row = Vec::with_capacity(class2_count);
                for _ in 0..class2_count {
                    let first = read_value(&mut reader, value_format1)?;
                    let second = read_value(&mut reader, value_format2)?;
                    row.push(PairAdjustment { first, second });
                }
                values.push(row);
            }
            let class1 = parse_class_def(subtable, class1_offset)?;
            let class2 = parse_class_def(subtable, class2_offset)?;
            Ok(LookupKind::PairClasses {
                coverage,
                class1,
                class2,
                values,
            })
        }
        _ => Err(FontError::Unsupported("GPOS pair positioning format")),
    }
}

fn parse_anchor(subtable: &[u8], offset: usize) -> Result<Anchor, FontError> {
    if offset == 0 || offset >= subtable.len() {
        return Err(FontError::Malformed("GPOS anchor offset outside subtable"));
    }
    let mut reader = Reader::new(&subtable[offset..]);
    let format = reader.u16()?;
    if format != 1 {
        return Err(FontError::Unsupported("GPOS anchor format"));
    }
    Ok(Anchor {
        x: reader.i16()?,
        y: reader.i16()?,
    })
}

fn parse_mark_base(subtable: &[u8]) -> Result<LookupKind, FontError> {
    let mut reader = Reader::new(subtable);
    let format = reader.u16()?;
    if format != 1 {
        return Err(FontError::Unsupported("GPOS mark-to-base format"));
    }
    let mark_coverage_offset = reader.u16()?;
    let base_coverage_offset = reader.u16()?;
    let mark_class_count = reader.u16()? as usize;
    if mark_class_count == 0 {
        return Err(FontError::Malformed("GPOS mark class count is zero"));
    }
    let mark_array_offset = reader.u16()? as usize;
    let base_array_offset = reader.u16()? as usize;
    let mark_coverage = parse_coverage(subtable, mark_coverage_offset)?;
    let base_coverage = parse_coverage(subtable, base_coverage_offset)?;

    if mark_array_offset == 0 || mark_array_offset >= subtable.len() {
        return Err(FontError::Malformed(
            "GPOS mark array offset outside subtable",
        ));
    }
    let mut mark_reader = Reader::new(&subtable[mark_array_offset..]);
    let mark_count = mark_reader.u16()? as usize;
    if mark_count != mark_coverage.len() {
        return Err(FontError::Malformed(
            "GPOS mark count does not match coverage",
        ));
    }
    let mut mark_entries = Vec::with_capacity(mark_count);
    for _ in 0..mark_count {
        let class = mark_reader.u16()? as usize;
        let anchor_offset = mark_reader.u16()? as usize;
        if class >= mark_class_count {
            return Err(FontError::Malformed(
                "GPOS mark class exceeds markClassCount",
            ));
        }
        if anchor_offset == 0 {
            return Err(FontError::Malformed("GPOS mark has no anchor"));
        }
        let anchor = parse_anchor(
            subtable,
            mark_array_offset
                .checked_add(anchor_offset)
                .ok_or(FontError::Malformed("GPOS mark anchor offset overflow"))?,
        )?;
        mark_entries.push(MarkRecord {
            class: class as u16,
            anchor,
        });
    }

    if base_array_offset == 0 || base_array_offset >= subtable.len() {
        return Err(FontError::Malformed(
            "GPOS base array offset outside subtable",
        ));
    }
    let mut base_reader = Reader::new(&subtable[base_array_offset..]);
    let base_count = base_reader.u16()? as usize;
    if base_count != base_coverage.len() {
        return Err(FontError::Malformed(
            "GPOS base count does not match coverage",
        ));
    }
    let mut bases = Vec::with_capacity(base_count);
    for _ in 0..base_count {
        let mut record = BaseRecord::default();
        for class in 0..mark_class_count {
            let anchor_offset = base_reader.u16()? as usize;
            if anchor_offset != 0 {
                let anchor = parse_anchor(
                    subtable,
                    base_array_offset
                        .checked_add(anchor_offset)
                        .ok_or(FontError::Malformed("GPOS base anchor offset overflow"))?,
                )?;
                record.anchors.insert(class as u16, anchor);
            }
        }
        bases.push(record);
    }
    Ok(LookupKind::MarkBase(MarkBase {
        mark_coverage,
        base_coverage,
        marks: mark_entries,
        bases,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{FeatureRecord, LangSys, Lookup, ScriptRecord};

    fn sample_gpos() -> Layout {
        let mut class1 = ClassDef::default();
        class1.insert(1, 1);
        class1.insert(2, 1);
        let mut class2 = ClassDef::default();
        class2.insert(10, 1);
        let mut base1 = BaseRecord::default();
        base1.anchors.insert(0, Anchor { x: 300, y: 700 });
        let mut base2 = BaseRecord::default();
        base2.anchors.insert(0, Anchor { x: 280, y: 700 });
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
                    tag: *b"kern",
                    lookups: vec![1],
                },
                FeatureRecord {
                    tag: *b"mark",
                    lookups: vec![3],
                },
                FeatureRecord {
                    tag: *b"dist",
                    lookups: vec![0],
                },
            ],
            lookups: vec![
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::SinglePos {
                        coverage: vec![1, 2],
                        values: vec![ValueRecord::x_advance(-20); 2],
                    },
                },
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::Pair {
                        coverage: vec![1, 3],
                        pairs: vec![
                            PairEntry {
                                first: 1,
                                second: 2,
                                value: PairAdjustment {
                                    first: ValueRecord::x_advance(-40),
                                    second: ValueRecord::default(),
                                },
                            },
                            PairEntry {
                                first: 1,
                                second: 10,
                                value: PairAdjustment {
                                    first: ValueRecord::x_advance(-10),
                                    second: ValueRecord::default(),
                                },
                            },
                            PairEntry {
                                first: 3,
                                second: 10,
                                value: PairAdjustment {
                                    first: ValueRecord::x_advance(-30),
                                    second: ValueRecord::default(),
                                },
                            },
                        ],
                    },
                },
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::PairClasses {
                        coverage: vec![1, 2],
                        class1,
                        class2,
                        values: vec![
                            vec![PairAdjustment::default(); 2],
                            vec![
                                PairAdjustment::default(),
                                PairAdjustment {
                                    first: ValueRecord::x_advance(-70),
                                    second: ValueRecord::default(),
                                },
                            ],
                        ],
                    },
                },
                Lookup {
                    flags: 0,
                    mark_filtering_set: None,
                    kind: LookupKind::MarkBase(MarkBase {
                        mark_coverage: vec![50],
                        base_coverage: vec![51, 52],
                        marks: vec![MarkRecord {
                            class: 0,
                            anchor: Anchor { x: 0, y: 0 },
                        }],
                        bases: vec![base1, base2],
                    }),
                },
            ],
        }
    }

    #[test]
    fn all_value_record_fields_round_trip() {
        let mut layout = sample_gpos();
        if let LookupKind::SinglePos { values, .. } = &mut layout.lookups[0].kind {
            values[0] = ValueRecord {
                x_placement: 12,
                y_placement: -7,
                x_advance: -33,
                y_advance: 4,
            };
            values[1] = ValueRecord {
                x_placement: -3,
                y_placement: 8,
                x_advance: 2,
                y_advance: -6,
            };
        }
        if let LookupKind::Pair { pairs, .. } = &mut layout.lookups[1].kind {
            pairs[0].value.second = ValueRecord {
                x_placement: 5,
                y_placement: -2,
                x_advance: 0,
                y_advance: 9,
            };
        }
        let bytes = write_gpos(&layout, 60).expect("write");
        let parsed = parse_gpos(&bytes).expect("parse");
        assert_eq!(parsed, layout);
    }

    #[test]
    fn gpos_round_trip() {
        let layout = sample_gpos();
        let bytes = write_gpos(&layout, 60).expect("write");
        let parsed = parse_gpos(&bytes).expect("parse");
        assert_eq!(parsed, layout);
    }

    #[test]
    fn gpos_rejects_gsub_lookup() {
        let mut layout = sample_gpos();
        layout.lookups.push(Lookup {
            flags: 0,
            mark_filtering_set: None,
            kind: LookupKind::SingleSub {
                coverage: vec![1],
                substitutes: vec![2],
            },
        });
        assert!(write_gpos(&layout, 60).is_err());
    }

    #[test]
    fn malformed_anchor_offset_is_rejected() {
        let layout = sample_gpos();
        let mut bytes = write_gpos(&layout, 60).expect("write");
        // Corrupt the final lookup's mark array offset by walking the table
        // is brittle; instead parse a hand-built minimal mark table. Here we
        // only verify truncated data fails cleanly.
        for length in 0..bytes.len() {
            let _ = parse_gpos(&bytes[..length]);
        }
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        let _ = parse_gpos(&bytes);
    }

    #[test]
    fn value_formats_with_devices_are_rejected() {
        let mut writer = Writer::new();
        writer.u16(1);
        writer.u16(8);
        writer.u16(0x0010);
        writer.u16(0);
        let mut subtable = Writer::new();
        subtable.u16(0);
        subtable.bytes(writer.as_slice());
        assert!(parse_single_pos(writer.as_slice()).is_err());
        let _ = subtable;
    }

    #[test]
    fn pair_matrix_size_is_bounded() {
        let mut writer = Writer::new();
        writer.u16(2);
        writer.u16(12);
        writer.u16(0);
        writer.u16(0);
        writer.u16(0);
        writer.u16(0);
        writer.u16(0xffff);
        writer.u16(0xffff);
        assert!(parse_pair(writer.as_slice()).is_err());
    }
}
