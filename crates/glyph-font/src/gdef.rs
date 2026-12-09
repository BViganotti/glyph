//! GDEF: glyph classes, mark attachment classes and mark glyph sets.

use crate::binary::{Reader, Writer};
use crate::error::{FontError, MAX_CLASS_RANGES, MAX_GLYPHS};
use crate::layout::{
    parse_class_def, parse_coverage, write_class_def, write_coverage, ClassDef,
    GDEF_CLASS_BASE, GDEF_CLASS_COMPONENT, GDEF_CLASS_LIGATURE, GDEF_CLASS_MARK,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gdef {
    pub glyph_classes: ClassDef,
    pub mark_attach_classes: ClassDef,
    pub mark_glyph_sets: Vec<Vec<u16>>,
}

impl Gdef {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.glyph_classes.classes.is_empty()
            && self.mark_attach_classes.classes.is_empty()
            && self.mark_glyph_sets.is_empty()
    }

    #[must_use]
    pub fn glyph_class(&self, glyph: u16) -> u16 {
        self.glyph_classes.class(glyph)
    }

    #[must_use]
    pub fn is_mark(&self, glyph: u16) -> bool {
        self.glyph_class(glyph) == GDEF_CLASS_MARK
    }

    #[must_use]
    pub fn is_ligature(&self, glyph: u16) -> bool {
        self.glyph_class(glyph) == GDEF_CLASS_LIGATURE
    }

    #[must_use]
    pub fn is_base(&self, glyph: u16) -> bool {
        matches!(
            self.glyph_class(glyph),
            GDEF_CLASS_BASE | GDEF_CLASS_COMPONENT
        )
    }

    #[must_use]
    pub fn mark_set_contains(&self, set: u16, glyph: u16) -> bool {
        self.mark_glyph_sets
            .get(set as usize)
            .is_some_and(|coverage| coverage.binary_search(&glyph).is_ok())
    }

    pub fn validate(&self, glyph_count: usize) -> Result<(), FontError> {
        self.glyph_classes.validate(glyph_count)?;
        self.mark_attach_classes.validate(glyph_count)?;
        if self.mark_glyph_sets.len() > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "mark glyph sets",
                limit: MAX_GLYPHS,
            });
        }
        for coverage in &self.mark_glyph_sets {
            crate::layout::validate_coverage(coverage, glyph_count)?;
        }
        for class in self.glyph_classes.classes.values() {
            if *class > GDEF_CLASS_COMPONENT {
                return Err(FontError::Malformed("GDEF glyph class out of range"));
            }
        }
        Ok(())
    }
}

pub fn write_gdef(gdef: &Gdef) -> Result<Vec<u8>, FontError> {
    let version_1_2 = !gdef.mark_glyph_sets.is_empty();
    let header_size = if version_1_2 { 14 } else { 12 };
    let mut writer = Writer::with_capacity(header_size + 128);
    writer.u32(if version_1_2 {
        0x0001_0002
    } else {
        0x0001_0000
    });
    let glyph_class_pos = writer.len();
    writer.u16(0);
    writer.u16(0); // attachListOffset
    writer.u16(0); // ligCaretListOffset
    let mark_attach_pos = writer.len();
    writer.u16(0);
    let mut mark_sets_pos = None;
    if version_1_2 {
        mark_sets_pos = Some(writer.len());
        writer.u16(0);
    }
    if !gdef.glyph_classes.classes.is_empty() {
        let bytes = write_class_def(&gdef.glyph_classes)?;
        let offset = writer.offset16_from(0)?;
        writer.set_u16(glyph_class_pos, offset)?;
        writer.bytes(&bytes);
    }
    if !gdef.mark_attach_classes.classes.is_empty() {
        let bytes = write_class_def(&gdef.mark_attach_classes)?;
        let offset = writer.offset16_from(0)?;
        writer.set_u16(mark_attach_pos, offset)?;
        writer.bytes(&bytes);
    }
    if let Some(mark_sets_pos) = mark_sets_pos {
        let mark_sets_start = writer.len();
        let offset = writer.offset16_from(0)?;
        writer.set_u16(mark_sets_pos, offset)?;
        writer.u16(1); // format
        writer.u16(gdef.mark_glyph_sets.len() as u16);
        let coverage_positions: Vec<usize> = gdef
            .mark_glyph_sets
            .iter()
            .map(|_| {
                let position = writer.len();
                writer.u32(0);
                position
            })
            .collect();
        for (index, coverage) in gdef.mark_glyph_sets.iter().enumerate() {
            let bytes = write_coverage(coverage)?;
            let offset = writer.offset32_from(mark_sets_start)?;
            writer.set_u32(coverage_positions[index], offset)?;
            writer.bytes(&bytes);
        }
    }
    Ok(writer.into_bytes())
}

pub fn parse_gdef(bytes: &[u8], _glyph_count: usize) -> Result<Gdef, FontError> {
    let mut reader = Reader::new(bytes);
    let version = reader.u32()?;
    if version != 0x0001_0000 && version != 0x0001_0002 {
        return Err(FontError::Unsupported("GDEF version"));
    }
    let glyph_class_offset = reader.u16()?;
    let _attach_list_offset = reader.u16()?;
    let _lig_caret_offset = reader.u16()?;
    let mark_attach_offset = reader.u16()?;
    let mark_sets_offset = if version == 0x0001_0002 {
        reader.u16()?
    } else {
        0
    };
    let glyph_classes = parse_class_def(bytes, glyph_class_offset)?;
    let mark_attach_classes = parse_class_def(bytes, mark_attach_offset)?;
    let mut mark_glyph_sets = Vec::new();
    if mark_sets_offset != 0 {
        let offset = mark_sets_offset as usize;
        if offset >= bytes.len() {
            return Err(FontError::Malformed(
                "GDEF mark glyph sets offset outside table",
            ));
        }
        let mut sets_reader = Reader::new(&bytes[offset..]);
        let format = sets_reader.u16()?;
        if format != 1 {
            return Err(FontError::Unsupported("GDEF mark glyph sets format"));
        }
        let count = sets_reader.u16()? as usize;
        if count > MAX_CLASS_RANGES {
            return Err(FontError::LimitExceeded {
                what: "mark glyph sets",
                limit: MAX_CLASS_RANGES,
            });
        }
        let mut coverage_offsets = Vec::with_capacity(count);
        for _ in 0..count {
            coverage_offsets.push(sets_reader.u32()? as usize);
        }
        for coverage_offset in coverage_offsets {
            if coverage_offset > u16::MAX as usize {
                return Err(FontError::LimitExceeded {
                    what: "GDEF mark set coverage offset",
                    limit: u16::MAX as usize,
                });
            }
            mark_glyph_sets.push(parse_coverage(&bytes[offset..], coverage_offset as u16)?);
        }
    }
    Ok(Gdef {
        glyph_classes,
        mark_attach_classes,
        mark_glyph_sets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::ClassDef;

    fn sample_gdef() -> Gdef {
        let mut glyph_classes = ClassDef::default();
        glyph_classes.insert(1, GDEF_CLASS_BASE);
        glyph_classes.insert(2, GDEF_CLASS_LIGATURE);
        glyph_classes.insert(50, GDEF_CLASS_MARK);
        let mut mark_attach = ClassDef::default();
        mark_attach.insert(50, 1);
        Gdef {
            glyph_classes,
            mark_attach_classes: mark_attach,
            mark_glyph_sets: vec![vec![50, 52]],
        }
    }

    #[test]
    fn gdef_round_trip() {
        let gdef = sample_gdef();
        let bytes = write_gdef(&gdef).expect("write");
        let parsed = parse_gdef(&bytes, 60).expect("parse");
        assert_eq!(parsed, gdef);
        assert!(parsed.is_mark(50));
        assert!(parsed.is_ligature(2));
        assert!(parsed.mark_set_contains(0, 52));
        assert!(!parsed.mark_set_contains(0, 51));
        parsed.validate(60).expect("validate");
    }

    #[test]
    fn empty_gdef_is_valid() {
        let bytes = write_gdef(&Gdef::default()).expect("write");
        assert_eq!(bytes.len(), 12);
        let parsed = parse_gdef(&bytes, 1).expect("parse");
        assert!(parsed.is_empty());
    }

    #[test]
    fn version_1_0_without_mark_sets() {
        let mut gdef = sample_gdef();
        gdef.mark_glyph_sets.clear();
        let bytes = write_gdef(&gdef).expect("write");
        assert_eq!(
            u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            0x0001_0000
        );
        let parsed = parse_gdef(&bytes, 60).expect("parse");
        assert_eq!(parsed, gdef);
    }

    #[test]
    fn malformed_offsets_fail_cleanly() {
        let bytes = write_gdef(&sample_gdef()).expect("write");
        for length in 0..bytes.len() {
            let _ = parse_gdef(&bytes[..length], 60);
        }
    }

    #[test]
    fn invalid_glyph_class_is_rejected() {
        let mut gdef = sample_gdef();
        gdef.glyph_classes.insert(3, 9);
        assert!(gdef.validate(60).is_err());
    }
}
