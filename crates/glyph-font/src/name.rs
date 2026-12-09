//! The `name` table: localized family, style and axis names.
//!
//! Writing emits one English Windows Unicode record per name ID. Reading picks
//! the best record per ID (English Windows first, then Unicode platform, then a
//! Macintosh/Latin-1 fallback) and bounds every string.

use std::collections::BTreeMap;

use crate::binary::{Reader, Writer};
use crate::error::{FontError, MAX_NAME_LENGTH, MAX_NAME_RECORDS};

pub const NAME_FAMILY: u16 = 1;
pub const NAME_SUBFAMILY: u16 = 2;
pub const NAME_UNIQUE: u16 = 3;
pub const NAME_FULL: u16 = 4;
pub const NAME_VERSION: u16 = 5;
pub const NAME_POSTSCRIPT: u16 = 6;
pub const NAME_TYPO_FAMILY: u16 = 16;
pub const NAME_TYPO_SUBFAMILY: u16 = 17;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameTable {
    pub names: BTreeMap<u16, String>,
}

impl NameTable {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, name_id: u16, value: impl Into<String>) {
        self.names.insert(name_id, value.into());
    }

    #[must_use]
    pub fn get(&self, name_id: u16) -> Option<&str> {
        self.names.get(&name_id).map(String::as_str)
    }

    #[must_use]
    pub fn family(&self) -> &str {
        self.get(NAME_FAMILY).unwrap_or("Untitled")
    }

    pub fn validate(&self) -> Result<(), FontError> {
        if self.names.len() > MAX_NAME_RECORDS {
            return Err(FontError::LimitExceeded {
                what: "name records",
                limit: MAX_NAME_RECORDS,
            });
        }
        for value in self.names.values() {
            if value.len() > MAX_NAME_LENGTH {
                return Err(FontError::LimitExceeded {
                    what: "name string",
                    limit: MAX_NAME_LENGTH,
                });
            }
        }
        if self.get(NAME_FAMILY).is_none_or(str::is_empty) {
            return Err(FontError::Malformed("name table has no family name"));
        }
        Ok(())
    }

    pub fn parse(bytes: &[u8]) -> Result<NameTable, FontError> {
        let mut reader = Reader::new(bytes);
        let format = reader.u16()?;
        if format != 0 && format != 1 {
            return Err(FontError::Unsupported("name table format"));
        }
        let count = reader.u16()? as usize;
        if count == 0 {
            return Err(FontError::Malformed("name table has no records"));
        }
        if count > MAX_NAME_RECORDS {
            return Err(FontError::LimitExceeded {
                what: "name records",
                limit: MAX_NAME_RECORDS,
            });
        }
        let string_offset = reader.u16()? as usize;
        if string_offset > bytes.len() {
            return Err(FontError::Malformed(
                "name string storage offset outside table",
            ));
        }
        struct RawRecord {
            platform: u16,
            encoding: u16,
            language: u16,
            name_id: u16,
            length: usize,
            offset: usize,
        }
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            let platform = reader.u16()?;
            let encoding = reader.u16()?;
            let language = reader.u16()?;
            let name_id = reader.u16()?;
            let length = reader.u16()? as usize;
            let offset = reader.u16()? as usize;
            if length > MAX_NAME_LENGTH {
                return Err(FontError::LimitExceeded {
                    what: "name string",
                    limit: MAX_NAME_LENGTH,
                });
            }
            records.push(RawRecord {
                platform,
                encoding,
                language,
                name_id,
                length,
                offset,
            });
        }
        if format == 1 {
            let _lang_tag_count = reader.u16()? as usize;
            // Language tag records are irrelevant for the supported subset.
        }
        let mut chosen: BTreeMap<u16, (u8, String)> = BTreeMap::new();
        for record in records {
            let start = string_offset
                .checked_add(record.offset)
                .ok_or(FontError::Malformed("name string offset overflow"))?;
            let end = start
                .checked_add(record.length)
                .ok_or(FontError::Malformed("name string length overflow"))?;
            if end > bytes.len() {
                return Err(FontError::Malformed("name string extends past table"));
            }
            if record.length == 0 {
                continue;
            }
            let raw = &bytes[start..end];
            let (score, decoded) =
                decode_name(record.platform, record.encoding, record.language, raw)?;
            let replace = chosen
                .get(&record.name_id)
                .is_none_or(|(best_score, _)| score > *best_score);
            if replace {
                chosen.insert(record.name_id, (score, decoded));
            }
        }
        let mut names = BTreeMap::new();
        for (name_id, (_, value)) in chosen {
            names.insert(name_id, value);
        }
        Ok(NameTable { names })
    }

    pub fn write(&self) -> Result<Vec<u8>, FontError> {
        self.validate()?;
        let count = self.names.len();
        let mut encoded = Vec::with_capacity(count);
        for (name_id, value) in &self.names {
            let utf16: Vec<u16> = value.encode_utf16().collect();
            let byte_length = utf16
                .len()
                .checked_mul(2)
                .ok_or(FontError::Malformed("name string overflow"))?;
            let length_u16 =
                u16::try_from(byte_length).map_err(|_| FontError::LimitExceeded {
                    what: "name string bytes",
                    limit: u16::MAX as usize,
                })?;
            encoded.push((*name_id, utf16, length_u16));
        }
        let string_offset = 6 + count * 12;
        let string_offset_u16 =
            u16::try_from(string_offset).map_err(|_| FontError::LimitExceeded {
                what: "name storage offset",
                limit: u16::MAX as usize,
            })?;
        let mut writer = Writer::with_capacity(string_offset + count * 32);
        writer.u16(0); // format 0
        writer.u16(count as u16);
        writer.u16(string_offset_u16);
        let mut string_data = Writer::new();
        for (name_id, utf16, length) in &encoded {
            writer.u16(3); // Windows
            writer.u16(1); // Unicode BMP
            writer.u16(0x0409); // English (US)
            writer.u16(*name_id);
            writer.u16(*length);
            writer.u16(u16::try_from(string_data.len()).map_err(|_| {
                FontError::LimitExceeded {
                    what: "name string offset",
                    limit: u16::MAX as usize,
                }
            })?);
            for unit in utf16 {
                string_data.u16(*unit);
            }
        }
        writer.bytes(string_data.as_slice());
        Ok(writer.into_bytes())
    }
}

fn decode_name(
    platform: u16,
    encoding: u16,
    language: u16,
    raw: &[u8],
) -> Result<(u8, String), FontError> {
    let score = match (platform, encoding) {
        (3, 1) if language == 0x0409 => 6,
        (3, 10) if language == 0x0409 => 5,
        (3, 1) | (3, 10) => 4,
        (0, _) => 3,
        (1, 0) => 2,
        (3, _) => 1,
        _ => 0,
    };
    let value = match platform {
        3 | 0 => decode_utf16_be(raw)?,
        1 | 2 => raw.iter().map(|byte| char::from(*byte)).collect(),
        _ => return Err(FontError::Unsupported("name platform encoding")),
    };
    Ok((score, value.trim_end_matches('\0').to_string()))
}

fn decode_utf16_be(raw: &[u8]) -> Result<String, FontError> {
    if raw.len() % 2 != 0 {
        return Err(FontError::Malformed("UTF-16 name has an odd byte length"));
    }
    let units = raw
        .chunks_exact(2)
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
    let mut output = String::new();
    for decoded in char::decode_utf16(units) {
        match decoded {
            Ok(ch) => output.push(ch),
            Err(_) => {
                return Err(FontError::Malformed(
                    "UTF-16 name has an unpaired surrogate",
                ))
            }
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_names() -> NameTable {
        let mut names = NameTable::new();
        names.set(NAME_FAMILY, "Glyph Sans");
        names.set(NAME_SUBFAMILY, "Regular");
        names.set(NAME_UNIQUE, "Glyph Sans Regular 1.0");
        names.set(NAME_FULL, "Glyph Sans Regular");
        names.set(NAME_VERSION, "Version 1.000");
        names.set(NAME_POSTSCRIPT, "GlyphSans-Regular");
        names.set(256, "Weight");
        names
    }

    #[test]
    fn round_trip_including_surrogate_pairs() {
        let mut names = sample_names();
        names.set(257, "Emoji 🜁 axis");
        let bytes = names.write().expect("write");
        let parsed = NameTable::parse(&bytes).expect("parse");
        assert_eq!(parsed, names);
        assert_eq!(parsed.family(), "Glyph Sans");
    }

    #[test]
    fn format_1_language_tag_section_is_skipped_safely() {
        let mut writer = Writer::new();
        writer.u16(1); // format 1
        writer.u16(1); // one record
        writer.u16(20); // string storage
        writer.u16(3);
        writer.u16(1);
        writer.u16(0x409);
        writer.u16(NAME_FAMILY);
        writer.u16(18);
        writer.u16(0);
        writer.u16(0); // langTagCount
        for unit in "FormatOne".encode_utf16() {
            writer.u16(unit);
        }
        let parsed = NameTable::parse(writer.as_slice()).expect("format 1");
        assert_eq!(parsed.family(), "FormatOne");
    }

    #[test]
    fn mac_latin1_fallback_is_decoded() {
        let mut writer = Writer::new();
        writer.u16(0);
        writer.u16(1);
        writer.u16(18);
        writer.u16(1); // Macintosh
        writer.u16(0);
        writer.u16(0);
        writer.u16(NAME_FAMILY);
        writer.u16(5);
        writer.u16(0);
        writer.bytes(b"Caf\xe9!");
        let parsed = NameTable::parse(writer.as_slice()).expect("parse");
        assert_eq!(parsed.family(), "Café!");
    }

    #[test]
    fn malformed_offsets_are_rejected() {
        let mut writer = Writer::new();
        writer.u16(0);
        writer.u16(1);
        writer.u16(100);
        writer.u16(3);
        writer.u16(1);
        writer.u16(0x409);
        writer.u16(NAME_FAMILY);
        writer.u16(6);
        writer.u16(0);
        writer.bytes(b"abcdef");
        assert!(NameTable::parse(writer.as_slice()).is_err());
    }

    #[test]
    fn odd_utf16_is_rejected() {
        let mut writer = Writer::new();
        let storage = 18u16;
        writer.u16(0);
        writer.u16(1);
        writer.u16(storage);
        writer.u16(3);
        writer.u16(1);
        writer.u16(0x409);
        writer.u16(NAME_FAMILY);
        writer.u16(3);
        writer.u16(0);
        writer.bytes(&[0, 65, 0]);
        assert!(NameTable::parse(writer.as_slice()).is_err());
    }

    #[test]
    fn missing_family_is_rejected_on_write() {
        let mut names = NameTable::new();
        assert!(names.write().is_err());
        names.set(NAME_SUBFAMILY, "Regular");
        assert!(names.write().is_err());
        names.set(NAME_FAMILY, "Test");
        assert!(names.write().is_ok());
    }

    #[test]
    fn language_priority_prefers_english() {
        let mut writer = Writer::new();
        let storage = 6 + 2 * 12;
        writer.u16(0);
        writer.u16(2);
        writer.u16(storage as u16);
        // French first.
        writer.u16(3);
        writer.u16(1);
        writer.u16(0x040c);
        writer.u16(NAME_FAMILY);
        writer.u16(14);
        writer.u16(0);
        // English second.
        writer.u16(3);
        writer.u16(1);
        writer.u16(0x0409);
        writer.u16(NAME_FAMILY);
        writer.u16(16);
        writer.u16(14);
        for unit in "Famille".encode_utf16() {
            writer.u16(unit);
        }
        for unit in "Typeface".encode_utf16() {
            writer.u16(unit);
        }
        let parsed = NameTable::parse(writer.as_slice()).expect("parse");
        assert_eq!(parsed.family(), "Typeface");
    }

    #[test]
    fn trailing_nul_is_trimmed() {
        let mut names = NameTable::new();
        names.set(NAME_FAMILY, "Trim\u{0}");
        let bytes = names.write().expect("write");
        let parsed = NameTable::parse(&bytes).expect("parse");
        assert_eq!(parsed.family(), "Trim");
    }
}
