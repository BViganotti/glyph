//! Unicode character-to-glyph mapping (`cmap`).
//!
//! Writing uses a single format 4 subtable, which covers the Basic Multilingual
//! Plane. Reading accepts formats 0, 4, 6 and 12, but format 12 groups that
//! extend beyond U+FFFF are rejected as unsupported so that every parsed font
//! can be represented by the model.

use std::collections::BTreeMap;

use crate::binary::{Reader, Writer};
use crate::error::{FontError, MAX_GLYPHS};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cmap {
    /// Sorted by code point; never contains U+FFFF.
    pub mappings: BTreeMap<char, u16>,
}

impl Cmap {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, ch: char, glyph: u16) {
        self.mappings.insert(ch, glyph);
    }

    #[must_use]
    pub fn lookup(&self, ch: char) -> Option<u16> {
        self.mappings.get(&ch).copied()
    }

    #[must_use]
    pub fn reverse(&self, glyph: u16) -> Option<char> {
        self.mappings
            .iter()
            .find_map(|(ch, gid)| (*gid == glyph).then_some(*ch))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.mappings.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mappings.is_empty()
    }

    pub fn validate(&self, glyph_count: usize) -> Result<(), FontError> {
        if self.mappings.len() > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "cmap mappings",
                limit: MAX_GLYPHS,
            });
        }
        for (ch, gid) in &self.mappings {
            if *ch as u32 > 0xffff || *ch == '\u{ffff}' {
                return Err(FontError::Unsupported("cmap code point outside the BMP"));
            }
            if usize::from(*gid) >= glyph_count {
                return Err(FontError::InvalidValue {
                    what: "cmap glyph id",
                    value: i64::from(*gid),
                });
            }
        }
        Ok(())
    }

    /// Serialize a `cmap` table containing one Windows Unicode BMP subtable
    /// (format 4). Consecutive code points with consecutive glyph ids share a
    /// segment.
    pub fn write(&self) -> Result<Vec<u8>, FontError> {
        if self.mappings.is_empty() {
            return Err(FontError::Malformed("cmap has no mappings"));
        }
        let mappings: Vec<(u16, u16)> = self
            .mappings
            .iter()
            .map(|(ch, gid)| {
                Ok((
                    u16::try_from(*ch as u32).map_err(|_| {
                        FontError::Unsupported("cmap code point outside the BMP")
                    })?,
                    *gid,
                ))
            })
            .collect::<Result<Vec<_>, FontError>>()?;
        if mappings.iter().any(|(code, _)| *code == 0xffff) {
            return Err(FontError::InvalidValue {
                what: "cmap code point U+FFFF",
                value: 0xffff,
            });
        }

        // Build runs with a constant idDelta. A segment maps
        // [start..end] to consecutive glyphs.
        let mut segments: Vec<(u16, u16, u16)> = Vec::new();
        for &(code, gid) in &mappings {
            if let Some(last) = segments.last_mut() {
                let expected_code = last.1.wrapping_add(1);
                let expected_gid = last.2.wrapping_add(code - last.0);
                if code == expected_code && gid == expected_gid {
                    last.1 = code;
                    continue;
                }
            }
            segments.push((code, code, gid));
        }
        if segments.len() + 1 > 0x7fff {
            return Err(FontError::LimitExceeded {
                what: "cmap format 4 segments",
                limit: 0x7fff,
            });
        }
        let seg_count = segments.len() + 1; // sentinel
        let seg_count_x2 =
            u16::try_from(seg_count * 2).map_err(|_| FontError::LimitExceeded {
                what: "cmap segments",
                limit: 0x7fff,
            })?;
        let mut power = 1usize;
        let mut selector = 0u16;
        while power * 2 <= seg_count {
            power *= 2;
            selector += 1;
        }
        let search_range = (power * 2) as u16;
        let range_shift = seg_count_x2 - search_range;
        let length = 16usize
            .checked_add(seg_count * 8)
            .ok_or(FontError::Malformed("cmap length overflow"))?;
        let length_u16 = u16::try_from(length).map_err(|_| FontError::LimitExceeded {
            what: "cmap format 4 length",
            limit: u16::MAX as usize,
        })?;

        let mut writer = Writer::with_capacity(12 + length);
        writer.u16(0); // version
        writer.u16(1); // numTables
        writer.u16(3); // Windows
        writer.u16(1); // Unicode BMP
        writer.u32(12); // subtable offset

        let base = writer.len();
        writer.u16(4);
        writer.u16(length_u16);
        writer.u16(0); // language
        writer.u16(seg_count_x2);
        writer.u16(search_range);
        writer.u16(selector);
        writer.u16(range_shift);
        for segment in &segments {
            writer.u16(segment.1);
        }
        writer.u16(0xffff); // sentinel endCode
        writer.u16(0); // reservedPad
        for segment in &segments {
            writer.u16(segment.0);
        }
        writer.u16(0xffff); // sentinel startCode
        for segment in &segments {
            let delta = segment.2.wrapping_sub(segment.0);
            writer.u16(delta);
        }
        writer.u16(1); // sentinel idDelta maps U+FFFF to zero
        for _ in 0..seg_count {
            writer.u16(0); // idRangeOffset
        }
        debug_assert_eq!(writer.len() - base, length);
        Ok(writer.into_bytes())
    }

    /// Parse the best supported subtable from a `cmap` table.
    pub fn parse(bytes: &[u8]) -> Result<Cmap, FontError> {
        let mut reader = Reader::new(bytes);
        let version = reader.u16()?;
        if version != 0 {
            return Err(FontError::Unsupported("cmap table version"));
        }
        let count = reader.u16()? as usize;
        if count == 0 {
            return Err(FontError::Malformed("cmap has no encoding records"));
        }
        if count > 64 {
            return Err(FontError::LimitExceeded {
                what: "cmap encoding records",
                limit: 64,
            });
        }
        let mut candidates = Vec::new();
        for _ in 0..count {
            let platform = reader.u16()?;
            let encoding = reader.u16()?;
            let offset = reader.u32()? as usize;
            if offset >= bytes.len() {
                return Err(FontError::Malformed("cmap subtable offset outside table"));
            }
            candidates.push((platform, encoding, offset));
        }
        // Prefer a full-repertoire Windows Unicode subtable, then any Unicode
        // platform, then a BMP Windows subtable, then anything parseable.
        candidates.sort_by_key(|(platform, encoding, _)| match (platform, encoding) {
            (3, 10) => 0,
            (0, _) => 1,
            (3, 1) => 2,
            (3, 0) => 3,
            _ => 4,
        });
        let mut last_error = FontError::Malformed("cmap has no supported subtable");
        for (_, _, offset) in candidates {
            let mut sub = Reader::new(&bytes[offset..]);
            match parse_subtable(&mut sub) {
                Ok(cmap) => return Ok(cmap),
                Err(error) => last_error = error,
            }
        }
        Err(last_error)
    }
}

fn parse_subtable(reader: &mut Reader<'_>) -> Result<Cmap, FontError> {
    let format = reader.u16()?;
    match format {
        0 => parse_format0(reader),
        4 => parse_format4(reader),
        6 => parse_format6(reader),
        12 => parse_format12(reader),
        _ => Err(FontError::Unsupported("cmap subtable format")),
    }
}

fn parse_format0(reader: &mut Reader<'_>) -> Result<Cmap, FontError> {
    let _length = reader.u16()?;
    let _language = reader.u16()?;
    let mut cmap = Cmap::new();
    for code in 0u16..256 {
        let gid = u16::from(reader.u8()?);
        if gid != 0 {
            if let Some(ch) = char::from_u32(u32::from(code)) {
                cmap.insert(ch, gid);
            }
        }
    }
    Ok(cmap)
}

fn parse_format4(reader: &mut Reader<'_>) -> Result<Cmap, FontError> {
    let length = reader.u16()? as usize;
    if length < 16 || length > reader.len() {
        return Err(FontError::Malformed("cmap format 4 length is invalid"));
    }
    let mut sub = reader.sub_reader(0, length - 4)?;
    let _language = sub.u16()?;
    let seg_count_x2 = sub.u16()?;
    if seg_count_x2 == 0 || seg_count_x2 % 2 != 0 {
        return Err(FontError::Malformed("cmap format 4 segCountX2 is invalid"));
    }
    let seg_count = (seg_count_x2 / 2) as usize;
    if seg_count > 0x7fff {
        return Err(FontError::LimitExceeded {
            what: "cmap segments",
            limit: 0x7fff,
        });
    }
    let _search_range = sub.u16()?;
    let _entry_selector = sub.u16()?;
    let _range_shift = sub.u16()?;
    let mut end_codes = Vec::with_capacity(seg_count);
    for _ in 0..seg_count {
        end_codes.push(sub.u16()?);
    }
    let _reserved_pad = sub.u16()?;
    let mut start_codes = Vec::with_capacity(seg_count);
    for _ in 0..seg_count {
        start_codes.push(sub.u16()?);
    }
    let mut deltas = Vec::with_capacity(seg_count);
    for _ in 0..seg_count {
        deltas.push(sub.u16()?);
    }
    let range_offset_position = sub.position();
    let mut range_offsets = Vec::with_capacity(seg_count);
    for _ in 0..seg_count {
        range_offsets.push(sub.u16()?);
    }
    let glyph_array = sub.data();
    let mut cmap = Cmap::new();
    let mut work = 0usize;
    let mut previous_end = None;
    for index in 0..seg_count {
        let start = start_codes[index];
        let end = end_codes[index];
        if start > end {
            return Err(FontError::Malformed("cmap format 4 segment is inverted"));
        }
        if let Some(previous) = previous_end {
            if start <= previous {
                return Err(FontError::Malformed("cmap format 4 segments overlap"));
            }
        }
        previous_end = Some(end);
        for code in start..=end {
            work += 1;
            if work > 0x1_0000 {
                return Err(FontError::LimitExceeded {
                    what: "cmap format 4 code points",
                    limit: 0x1_0000,
                });
            }
            if code == 0xffff {
                continue;
            }
            let gid = if range_offsets[index] == 0 {
                code.wrapping_add(deltas[index])
            } else {
                let offset = (range_offset_position as u64
                    + u64::from(range_offsets[index])
                    + 2 * u64::from(code - start)) as usize;
                if offset + 2 > glyph_array.len() {
                    return Err(FontError::Malformed(
                        "cmap format 4 glyph array offset is outside the subtable",
                    ));
                }
                let gid =
                    u16::from_be_bytes([glyph_array[offset], glyph_array[offset + 1]]);
                if gid == 0 {
                    0
                } else {
                    gid.wrapping_add(deltas[index])
                }
            };
            if gid != 0 {
                if let Some(ch) = char::from_u32(u32::from(code)) {
                    if cmap.lookup(ch).is_none() {
                        if cmap.mappings.len() >= MAX_GLYPHS {
                            return Err(FontError::LimitExceeded {
                                what: "cmap mappings",
                                limit: MAX_GLYPHS,
                            });
                        }
                        cmap.insert(ch, gid);
                    }
                }
            }
        }
    }
    Ok(cmap)
}

fn parse_format6(reader: &mut Reader<'_>) -> Result<Cmap, FontError> {
    let length = reader.u16()? as usize;
    if length < 10 || length > reader.len() {
        return Err(FontError::Malformed("cmap format 6 length is invalid"));
    }
    let _language = reader.u16()?;
    let first = reader.u16()?;
    let count = reader.u16()? as usize;
    if 10 + count * 2 > length {
        return Err(FontError::Malformed("cmap format 6 entry count too large"));
    }
    let mut cmap = Cmap::new();
    for index in 0..count {
        let gid = reader.u16()?;
        if gid != 0 {
            if let Some(code) = first.checked_add(index as u16) {
                if let Some(ch) = char::from_u32(u32::from(code)) {
                    cmap.insert(ch, gid);
                }
            }
        }
    }
    Ok(cmap)
}

fn parse_format12(reader: &mut Reader<'_>) -> Result<Cmap, FontError> {
    let _reserved = reader.u16()?;
    let length = reader.u32()? as usize;
    if length < 16 || length > reader.len() {
        return Err(FontError::Malformed("cmap format 12 length is invalid"));
    }
    let _language = reader.u32()?;
    let groups = reader.u32()? as usize;
    if groups > 0x1_0000 {
        return Err(FontError::LimitExceeded {
            what: "cmap format 12 groups",
            limit: 0x1_0000,
        });
    }
    let mut cmap = Cmap::new();
    let mut work = 0usize;
    for _ in 0..groups {
        let start = reader.u32()?;
        let end = reader.u32()?;
        let start_gid = reader.u32()?;
        if start > end {
            return Err(FontError::Malformed("cmap format 12 group is inverted"));
        }
        if end > 0xffff {
            return Err(FontError::Unsupported(
                "cmap format 12 supplementary-plane mappings",
            ));
        }
        for code in start..=end {
            work += 1;
            if work > 0x1_0000 {
                return Err(FontError::LimitExceeded {
                    what: "cmap format 12 code points",
                    limit: 0x1_0000,
                });
            }
            let gid = start_gid + (code - start);
            if gid > u32::from(u16::MAX) {
                return Err(FontError::Malformed("cmap format 12 glyph id overflow"));
            }
            let gid = gid as u16;
            if gid != 0 {
                if let Some(ch) = char::from_u32(code) {
                    cmap.insert(ch, gid);
                }
            }
        }
    }
    Ok(cmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cmap() -> Cmap {
        let mut cmap = Cmap::new();
        for (index, ch) in "ABCabc 012".chars().enumerate() {
            cmap.insert(ch, index as u16 + 1);
        }
        // A non-contiguous mapping to exercise segment splitting.
        cmap.insert('Ω', 40);
        cmap
    }

    #[test]
    fn round_trip_preserves_mappings() {
        let cmap = sample_cmap();
        let bytes = cmap.write().expect("write");
        let parsed = Cmap::parse(&bytes).expect("parse");
        assert_eq!(cmap, parsed);
        assert_eq!(parsed.lookup('A'), Some(1));
        assert_eq!(parsed.lookup(' '), Some(7));
        assert_eq!(parsed.lookup('Ω'), Some(40));
        assert_eq!(parsed.lookup('Z'), None);
    }

    #[test]
    fn consecutive_runs_are_merged() {
        let mut cmap = Cmap::new();
        for index in 0..26u16 {
            cmap.insert(char::from(b'a' + index as u8), 10 + index);
        }
        let bytes = cmap.write().expect("write");
        let parsed = Cmap::parse(&bytes).expect("parse");
        assert_eq!(parsed.len(), 26);
        // One real segment plus the sentinel.
        let count = u16::from_be_bytes([bytes[18], bytes[19]]) as usize / 2;
        assert_eq!(count, 2);
    }

    #[test]
    fn format_0_is_supported() {
        let mut sub = Writer::new();
        sub.u16(0);
        sub.u16(262);
        sub.u16(0);
        for index in 0..256u16 {
            sub.u8(if index == u16::from(b'A') { 9 } else { 0 });
        }
        let mut table = Writer::new();
        table.u16(0);
        table.u16(1);
        table.u16(1);
        table.u16(0);
        table.u32(12);
        table.bytes(sub.as_slice());
        let cmap = Cmap::parse(table.as_slice()).expect("parse");
        assert_eq!(cmap.lookup('A'), Some(9));
        assert_eq!(cmap.len(), 1);
    }

    #[test]
    fn format_6_is_supported() {
        let mut sub = Writer::new();
        sub.u16(6);
        sub.u16(14);
        sub.u16(0);
        sub.u16(u16::from(b'a'));
        sub.u16(2);
        sub.u16(5);
        sub.u16(6);
        let mut table = Writer::new();
        table.u16(0);
        table.u16(1);
        table.u16(3);
        table.u16(1);
        table.u32(12);
        table.bytes(sub.as_slice());
        let cmap = Cmap::parse(table.as_slice()).expect("parse");
        assert_eq!(cmap.lookup('a'), Some(5));
        assert_eq!(cmap.lookup('b'), Some(6));
    }

    #[test]
    fn format_12_bmp_groups_are_supported() {
        let mut sub = Writer::new();
        sub.u16(12);
        sub.u16(0);
        sub.u32(28);
        sub.u32(0);
        sub.u32(1);
        sub.u32(u32::from(b'a'));
        sub.u32(u32::from(b'c'));
        sub.u32(5);
        let mut table = Writer::new();
        table.u16(0);
        table.u16(1);
        table.u16(3);
        table.u16(10);
        table.u32(12);
        table.bytes(sub.as_slice());
        let cmap = Cmap::parse(table.as_slice()).expect("format 12");
        assert_eq!(cmap.lookup('a'), Some(5));
        assert_eq!(cmap.lookup('b'), Some(6));
        assert_eq!(cmap.lookup('c'), Some(7));
        assert_eq!(cmap.len(), 3);
    }

    #[test]
    fn format_12_rejects_supplementary_mappings() {
        let mut sub = Writer::new();
        sub.u16(12);
        sub.u16(0);
        sub.u32(28);
        sub.u32(0);
        sub.u32(1);
        sub.u32(0x1_0000);
        sub.u32(0x1_0001);
        sub.u32(5);
        let mut table = Writer::new();
        table.u16(0);
        table.u16(1);
        table.u16(3);
        table.u16(10);
        table.u32(12);
        table.bytes(sub.as_slice());
        assert!(matches!(
            Cmap::parse(table.as_slice()),
            Err(FontError::Unsupported(_))
        ));
    }

    #[test]
    fn malformed_offsets_are_rejected() {
        let mut table = Writer::new();
        table.u16(0);
        table.u16(1);
        table.u16(3);
        table.u16(1);
        table.u32(9999);
        assert!(Cmap::parse(table.as_slice()).is_err());

        let mut bytes = sample_cmap().write().expect("write");
        let index = 14;
        bytes[index] = 0xff;
        bytes[index + 1] = 0xff;
        assert!(Cmap::parse(&bytes).is_err());
    }

    #[test]
    fn validation_checks_glyph_range() {
        let mut cmap = Cmap::new();
        cmap.insert('A', 5);
        assert!(cmap.validate(6).is_ok());
        assert!(cmap.validate(5).is_err());
    }

    #[test]
    fn empty_cmap_cannot_be_written() {
        assert!(Cmap::new().write().is_err());
    }
}
