//! SFNT container parsing and writing: table directory, checksums and
//! deterministic assembly.

use std::collections::BTreeMap;
use std::fmt;

use crate::binary::{Reader, Writer};
use crate::error::{FontError, MAX_FONT_BYTES, MAX_TABLES};

pub const FLAVOR_TRUETYPE: u32 = 0x0001_0000;
pub const FLAVOR_OTTO: u32 = 0x4f54_544f;
pub const FLAVOR_TRUE: u32 = 0x7472_7565;
pub const FLAVOR_TTCF: u32 = 0x7474_6366;

/// Four-byte OpenType tag.
pub type Tag = [u8; 4];

#[must_use]
pub const fn tag(bytes: &[u8; 4]) -> Tag {
    *bytes
}

#[must_use]
pub fn tag_string(value: Tag) -> String {
    value
        .iter()
        .map(|byte| {
            if byte.is_ascii_graphic() || *byte == b' ' {
                char::from(*byte)
            } else {
                '?'
            }
        })
        .collect()
}

#[must_use]
pub fn tag_from_str(text: &str) -> Option<Tag> {
    let bytes = text.as_bytes();
    if bytes.len() != 4 {
        return None;
    }
    let mut tag = [b' '; 4];
    tag.copy_from_slice(bytes);
    Some(tag)
}

impl fmt::Display for TagDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", tag_string(self.0))
    }
}

/// Small wrapper for display in logs and errors.
pub struct TagDisplay(pub Tag);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableRecord {
    pub tag: Tag,
    pub checksum: u32,
    pub offset: u32,
    pub length: u32,
}

#[derive(Clone, Debug)]
pub struct SfntFile {
    pub flavor: u32,
    pub tables: BTreeMap<Tag, Vec<u8>>,
    /// Original directory records, retained for checksum verification.
    pub records: Vec<TableRecord>,
}

impl SfntFile {
    pub fn parse(data: &[u8]) -> Result<SfntFile, FontError> {
        if data.len() > MAX_FONT_BYTES {
            return Err(FontError::LimitExceeded {
                what: "font bytes",
                limit: MAX_FONT_BYTES,
            });
        }
        let mut reader = Reader::new(data);
        let flavor = reader.u32()?;
        if flavor == FLAVOR_TTCF {
            return Err(FontError::Unsupported(
                "TrueType collections (ttcf) are not supported",
            ));
        }
        if flavor != FLAVOR_TRUETYPE && flavor != FLAVOR_OTTO {
            return Err(FontError::Unsupported("unknown SFNT flavor"));
        }
        let num_tables = reader.u16()? as usize;
        if num_tables == 0 {
            return Err(FontError::Malformed("font contains no tables"));
        }
        if num_tables > MAX_TABLES {
            return Err(FontError::LimitExceeded {
                what: "table records",
                limit: MAX_TABLES,
            });
        }
        let _search_range = reader.u16()?;
        let _entry_selector = reader.u16()?;
        let _range_shift = reader.u16()?;
        let directory_end = 12usize
            .checked_add(
                num_tables
                    .checked_mul(16)
                    .ok_or(FontError::Malformed("table directory size overflow"))?,
            )
            .ok_or(FontError::Malformed("table directory size overflow"))?;
        if directory_end > data.len() {
            return Err(FontError::UnexpectedEof {
                offset: 12,
                needed: num_tables.saturating_mul(16),
                available: data.len().saturating_sub(12),
            });
        }
        let mut records = Vec::with_capacity(num_tables);
        for _ in 0..num_tables {
            let tag = reader.tag()?;
            let checksum = reader.u32()?;
            let offset = reader.u32()?;
            let length = reader.u32()?;
            records.push(TableRecord {
                tag,
                checksum,
                offset,
                length,
            });
        }
        // Validate every range before copying.
        for record in &records {
            let start = record.offset as usize;
            let length = record.length as usize;
            let end = start
                .checked_add(length)
                .ok_or(FontError::Malformed("table range overflow"))?;
            if end > data.len() {
                return Err(FontError::Malformed("table extends past end of file"));
            }
            if start < directory_end && length > 0 {
                return Err(FontError::Malformed("table overlaps table directory"));
            }
        }
        // Reject overlapping table payloads; our fonts never need them.
        let mut sorted = records.clone();
        sorted.sort_by_key(|record| (record.offset, record.length));
        for pair in sorted.windows(2) {
            let first_end = pair[0].offset as usize + pair[0].length as usize;
            if pair[1].length > 0 && (pair[1].offset as usize) < first_end {
                return Err(FontError::Malformed("table payloads overlap"));
            }
        }
        let mut tables = BTreeMap::new();
        for record in &records {
            if tables.contains_key(&record.tag) {
                return Err(FontError::DuplicateTable { tag: record.tag });
            }
            let start = record.offset as usize;
            let end = start + record.length as usize;
            tables.insert(record.tag, data[start..end].to_vec());
        }
        Ok(SfntFile {
            flavor,
            tables,
            records,
        })
    }

    #[must_use]
    pub fn table(&self, tag: Tag) -> Option<&[u8]> {
        self.tables.get(&tag).map(Vec::as_slice)
    }

    pub fn require_table(&self, tag: Tag) -> Result<&[u8], FontError> {
        self.table(tag).ok_or(FontError::MissingTable { tag })
    }

    /// Verify each table checksum against the directory. The `head` table is
    /// checked with its checksum-adjustment field treated as zero, as the
    /// specification requires.
    pub fn verify_checksums(&self) -> Result<(), FontError> {
        for record in &self.records {
            let bytes = self
                .tables
                .get(&record.tag)
                .ok_or(FontError::MissingTable { tag: record.tag })?;
            let actual = if record.tag == tag(b"head") && bytes.len() >= 12 {
                let mut copy = bytes.clone();
                copy[8..12].fill(0);
                checksum(&copy)
            } else {
                checksum(bytes)
            };
            if actual != record.checksum {
                return Err(FontError::Malformed("table checksum mismatch"));
            }
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, FontError> {
        write_sfnt(self.flavor, &self.tables)
    }
}

/// 32-bit OpenType table checksum over zero-padded big-endian words.
#[must_use]
pub fn checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in data.chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(word));
    }
    sum
}

#[derive(Clone)]
struct LayoutEntry {
    tag: Tag,
    checksum: u32,
    offset: u32,
    length: u32,
}

/// Deterministically serialize tables as a TrueType/OpenType SFNT.
///
/// The `head` table's checksum adjustment field is forced to zero before
/// checksumming, then patched with the final font adjustment. Table order is
/// ascending tag order.
pub fn write_sfnt(
    flavor: u32,
    tables: &BTreeMap<Tag, Vec<u8>>,
) -> Result<Vec<u8>, FontError> {
    if flavor != FLAVOR_TRUETYPE && flavor != FLAVOR_OTTO {
        return Err(FontError::Unsupported(
            "can only write TrueType/OpenType SFNTs",
        ));
    }
    if tables.is_empty() {
        return Err(FontError::Malformed("cannot write a font with no tables"));
    }
    if tables.len() > MAX_TABLES {
        return Err(FontError::LimitExceeded {
            what: "table records",
            limit: MAX_TABLES,
        });
    }
    let head_bytes = tables.get(&tag(b"head"));
    let mut owned_head = head_bytes.cloned();
    if let Some(head) = &mut owned_head {
        if head.len() < 12 {
            return Err(FontError::Malformed("head table is too short"));
        }
        head[8..12].fill(0);
    }
    let num_tables = tables.len();
    let directory_size = 12 + num_tables * 16;
    let mut offset = align4(directory_size)?;
    let mut entries = Vec::with_capacity(num_tables);
    for (tag_value, bytes) in tables {
        let effective = if *tag_value == tag(b"head") {
            owned_head.as_deref().unwrap_or(bytes)
        } else {
            bytes.as_slice()
        };
        let length = u32::try_from(bytes.len()).map_err(|_| FontError::LimitExceeded {
            what: "table length",
            limit: u32::MAX as usize,
        })?;
        let start = u32::try_from(offset).map_err(|_| FontError::LimitExceeded {
            what: "font size",
            limit: u32::MAX as usize,
        })?;
        entries.push(LayoutEntry {
            tag: *tag_value,
            checksum: checksum(effective),
            offset: start,
            length,
        });
        offset = align4(
            offset
                .checked_add(bytes.len())
                .ok_or(FontError::Malformed("font size overflow"))?,
        )?;
        if offset > MAX_FONT_BYTES {
            return Err(FontError::LimitExceeded {
                what: "font bytes",
                limit: MAX_FONT_BYTES,
            });
        }
    }
    let search = search_parameters(num_tables)?;
    let mut writer = Writer::with_capacity(offset);
    writer.u32(flavor);
    writer.u16(num_tables as u16);
    writer.u16(search.search_range);
    writer.u16(search.entry_selector);
    writer.u16(search.range_shift);
    for entry in &entries {
        writer.tag(entry.tag);
        writer.u32(entry.checksum);
        writer.u32(entry.offset);
        writer.u32(entry.length);
    }
    writer.pad_to(4);
    let mut head_offset = None;
    for (entry, (tag_value, bytes)) in entries.iter().zip(tables.iter()) {
        debug_assert_eq!(entry.tag, *tag_value);
        let base = writer.len();
        if entry.tag == tag(b"head") {
            head_offset = Some(base);
            writer.bytes(owned_head.as_deref().unwrap_or(bytes));
        } else {
            writer.bytes(bytes);
        }
        writer.pad_to(4);
    }
    if let Some(head_offset) = head_offset {
        let mut font_bytes = writer.into_bytes();
        let total = checksum(&font_bytes);
        let adjustment = 0xb1b0_afba_u32.wrapping_sub(total);
        let patch = head_offset
            .checked_add(8)
            .ok_or(FontError::Malformed("head offset overflow"))?;
        let end = patch
            .checked_add(4)
            .ok_or(FontError::Malformed("head offset overflow"))?;
        if end > font_bytes.len() {
            return Err(FontError::Malformed("head table too short for adjustment"));
        }
        font_bytes[patch..end].copy_from_slice(&adjustment.to_be_bytes());
        Ok(font_bytes)
    } else {
        Ok(writer.into_bytes())
    }
}

fn align4(value: usize) -> Result<usize, FontError> {
    value
        .checked_add(3)
        .map(|value| value & !3)
        .ok_or(FontError::Malformed("alignment overflow"))
}

struct SearchParameters {
    search_range: u16,
    entry_selector: u16,
    range_shift: u16,
}

fn search_parameters(num_tables: usize) -> Result<SearchParameters, FontError> {
    let num_tables = u16::try_from(num_tables).map_err(|_| FontError::LimitExceeded {
        what: "table records",
        limit: u16::MAX as usize,
    })?;
    let mut power = 1u16;
    let mut selector = 0u16;
    while power.saturating_mul(2) <= num_tables {
        power *= 2;
        selector += 1;
    }
    let search_range = power * 16;
    Ok(SearchParameters {
        search_range,
        entry_selector: selector,
        range_shift: num_tables * 16 - search_range,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head_table() -> Vec<u8> {
        let mut head = vec![0u8; 54];
        head[0] = 0;
        head[1] = 1;
        head[2] = 0;
        head[3] = 0;
        head[12..16].copy_from_slice(&0x5f0f_3cf5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        head
    }

    fn sample_tables() -> BTreeMap<Tag, Vec<u8>> {
        let mut tables = BTreeMap::new();
        tables.insert(tag(b"head"), head_table());
        tables.insert(tag(b"maxp"), vec![0, 1, 0, 0, 0, 2]);
        tables.insert(tag(b"name"), vec![0, 0, 0, 0, 0, 6]);
        tables
    }

    #[test]
    fn checksum_zero_pads_to_words() {
        assert_eq!(checksum(&[0, 0, 0, 1]), 1);
        assert_eq!(checksum(&[0, 0, 1]), 0x100);
        assert_eq!(checksum(&[1, 0, 0, 0]), 0x0100_0000);
        assert_eq!(checksum(&[]), 0);
    }

    #[test]
    fn sfnt_round_trip_preserves_tables() {
        let tables = sample_tables();
        let bytes = write_sfnt(FLAVOR_TRUETYPE, &tables).expect("write");
        let parsed = SfntFile::parse(&bytes).expect("parse");
        assert_eq!(parsed.flavor, FLAVOR_TRUETYPE);
        assert_eq!(parsed.tables.len(), tables.len());
        assert_eq!(parsed.tables[&tag(b"maxp")], tables[&tag(b"maxp")]);
        assert_ne!(
            parsed.tables[&tag(b"head")][8..12],
            tables[&tag(b"head")][8..12],
            "checksum adjustment is patched"
        );
        let again = parsed.to_bytes().expect("rewrite");
        assert_eq!(bytes, again);
    }

    #[test]
    fn head_checksum_adjustment_makes_total_checksum_magic() {
        let bytes = write_sfnt(FLAVOR_TRUETYPE, &sample_tables()).expect("write");
        assert_eq!(checksum(&bytes), 0xb1b0_afba);
    }

    #[test]
    fn truncated_fonts_fail_cleanly() {
        let bytes = write_sfnt(FLAVOR_TRUETYPE, &sample_tables()).expect("write");
        for length in 0..bytes.len() {
            // Truncated prefixes must never panic. A prefix that ends after
            // the final table payload is legitimately parseable even if it
            // omits optional alignment padding.
            let _ = SfntFile::parse(&bytes[..length]);
        }
    }

    #[test]
    fn duplicate_tables_are_rejected() {
        let bytes = write_sfnt(FLAVOR_TRUETYPE, &sample_tables()).expect("write");
        let mut duplicate = bytes.clone();
        // Copy the first record's tag over a later record.
        duplicate[24..28].copy_from_slice(&bytes[12..16]);
        assert!(matches!(
            SfntFile::parse(&duplicate),
            Err(FontError::DuplicateTable { .. }) | Err(FontError::Malformed(_))
        ));
    }

    #[test]
    fn unknown_flavors_are_rejected() {
        assert!(matches!(
            SfntFile::parse(&[0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]),
            Err(FontError::Unsupported(_))
        ));
        assert!(matches!(
            SfntFile::parse(b"ttcf00000000"),
            Err(FontError::Unsupported(_))
        ));
    }

    #[test]
    fn checksum_verification_detects_payload_corruption() {
        let bytes = write_sfnt(FLAVOR_TRUETYPE, &sample_tables()).expect("write");
        let mut parsed = SfntFile::parse(&bytes).expect("parse");
        parsed.verify_checksums().expect("valid checksums");
        let middle = parsed.tables.get_mut(&tag(b"maxp")).expect("maxp");
        middle[0] ^= 0xff;
        assert!(parsed.verify_checksums().is_err());
    }

    #[test]
    fn table_offsets_are_aligned_after_writing() {
        let bytes = write_sfnt(FLAVOR_TRUETYPE, &sample_tables()).expect("write");
        let parsed = SfntFile::parse(&bytes).expect("parse");
        let mut reader = Reader::new(&bytes);
        reader.seek(4).expect("seek");
        let count = reader.u16().expect("count") as usize;
        reader.skip(6).expect("header");
        for _ in 0..count {
            let _tag = reader.tag().expect("tag");
            let _checksum = reader.u32().expect("checksum");
            let offset = reader.u32().expect("offset") as usize;
            let _length = reader.u32().expect("length");
            assert_eq!(offset % 4, 0);
        }
        assert_eq!(parsed.tables.len(), 3);
    }

    #[test]
    fn search_parameters_match_spec_examples() {
        let four = search_parameters(4).expect("four");
        assert_eq!(four.search_range, 64);
        assert_eq!(four.entry_selector, 2);
        assert_eq!(four.range_shift, 0);
        let ten = search_parameters(10).expect("ten");
        assert_eq!(ten.search_range, 128);
        assert_eq!(ten.entry_selector, 3);
        assert_eq!(ten.range_shift, 32);
    }

    #[test]
    fn overlap_is_rejected() {
        let tables = sample_tables();
        let mut bytes = write_sfnt(FLAVOR_TRUETYPE, &tables).expect("write");
        let first_offset = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        let second_offset_pos = 12 + 16 + 8;
        bytes[second_offset_pos..second_offset_pos + 4]
            .copy_from_slice(&first_offset.to_be_bytes());
        assert!(SfntFile::parse(&bytes).is_err());
    }
}
