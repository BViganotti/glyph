//! Legacy `kern` table format 0 horizontal pair kerning.
//!
//! Class-based kerning is represented by GPOS PairPos format 2 in the XP
//! model, not by this table. The legacy table is read and written for simple
//! pair kerning and interoperability.

use std::collections::BTreeMap;

use crate::binary::{Reader, Writer};
use crate::error::{FontError, MAX_KERN_PAIRS};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kerning {
    /// Sorted pair kerning in font units; positive values loosen, negative
    /// values tighten the first glyph's advance.
    pub pairs: BTreeMap<(u16, u16), i16>,
}

impl Kerning {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, left: u16, right: u16, value: i16) {
        if value == 0 {
            self.pairs.remove(&(left, right));
        } else {
            self.pairs.insert((left, right), value);
        }
    }

    #[must_use]
    pub fn lookup(&self, left: u16, right: u16) -> i16 {
        self.pairs.get(&(left, right)).copied().unwrap_or(0)
    }

    pub fn validate(&self, glyph_count: usize) -> Result<(), FontError> {
        if self.pairs.len() > MAX_KERN_PAIRS {
            return Err(FontError::LimitExceeded {
                what: "kerning pairs",
                limit: MAX_KERN_PAIRS,
            });
        }
        for (left, right) in self.pairs.keys() {
            if usize::from(*left) >= glyph_count || usize::from(*right) >= glyph_count {
                return Err(FontError::InvalidValue {
                    what: "kern glyph id",
                    value: i64::from(*left),
                });
            }
        }
        Ok(())
    }

    pub fn parse(bytes: &[u8]) -> Result<Kerning, FontError> {
        let mut reader = Reader::new(bytes);
        let version = reader.u16()?;
        if version != 0 {
            return Err(FontError::Unsupported("kern table version"));
        }
        let table_count = reader.u16()? as usize;
        if table_count > 64 {
            return Err(FontError::LimitExceeded {
                what: "kern subtables",
                limit: 64,
            });
        }
        let mut kerning = Kerning::new();
        for _ in 0..table_count {
            let start = reader.position();
            let subtable_version = reader.u16()?;
            if subtable_version != 0 {
                return Err(FontError::Unsupported("kern subtable version"));
            }
            let length = reader.u16()? as usize;
            let coverage = reader.u16()?;
            if coverage & 0x0001 == 0 {
                return Err(FontError::Unsupported(
                    "vertical or cross-stream kern subtable",
                ));
            }
            let format = coverage >> 8;
            if format != 0 {
                return Err(FontError::Unsupported("kern subtable format"));
            }
            if length < 14 {
                return Err(FontError::Malformed("kern subtable length is too short"));
            }
            let end = start
                .checked_add(length)
                .ok_or(FontError::Malformed("kern subtable length overflow"))?;
            if end > bytes.len() {
                return Err(FontError::Malformed("kern subtable extends past table"));
            }
            let pair_count = reader.u16()? as usize;
            if pair_count > MAX_KERN_PAIRS {
                return Err(FontError::LimitExceeded {
                    what: "kerning pairs",
                    limit: MAX_KERN_PAIRS,
                });
            }
            let _search_range = reader.u16()?;
            let _entry_selector = reader.u16()?;
            let _range_shift = reader.u16()?;
            for _ in 0..pair_count {
                let left = reader.u16()?;
                let right = reader.u16()?;
                let value = reader.i16()?;
                if kerning.pairs.len() >= MAX_KERN_PAIRS {
                    return Err(FontError::LimitExceeded {
                        what: "kerning pairs",
                        limit: MAX_KERN_PAIRS,
                    });
                }
                kerning.pairs.insert((left, right), value);
            }
            if reader.position() > end {
                return Err(FontError::Malformed(
                    "kern pair data exceeds subtable length",
                ));
            }
            reader.seek(end)?;
        }
        Ok(kerning)
    }

    pub fn write(&self) -> Result<Vec<u8>, FontError> {
        if self.pairs.len() > MAX_KERN_PAIRS {
            return Err(FontError::LimitExceeded {
                what: "kerning pairs",
                limit: MAX_KERN_PAIRS,
            });
        }
        if self.pairs.is_empty() {
            return Ok(Vec::new());
        }
        let pair_count = self.pairs.len();
        if pair_count > u16::MAX as usize {
            return Err(FontError::LimitExceeded {
                what: "kerning pairs",
                limit: u16::MAX as usize,
            });
        }
        let mut power = 1usize;
        let mut selector = 0u16;
        while power * 2 <= pair_count {
            power *= 2;
            selector += 1;
        }
        let search_range = (power * 6) as u16;
        let range_shift = (pair_count * 6) as u16 - search_range;
        let length = 14 + pair_count * 6;
        let length = u16::try_from(length).map_err(|_| FontError::LimitExceeded {
            what: "kern subtable length",
            limit: u16::MAX as usize,
        })?;
        let mut writer = Writer::with_capacity(length as usize + 4);
        writer.u16(0); // table version
        writer.u16(1); // one subtable
        writer.u16(0); // subtable version
        writer.u16(length);
        writer.u16(0x0001); // horizontal, format 0
        writer.u16(pair_count as u16);
        writer.u16(search_range);
        writer.u16(selector);
        writer.u16(range_shift);
        for ((left, right), value) in &self.pairs {
            writer.u16(*left);
            writer.u16(*right);
            writer.i16(*value);
        }
        Ok(writer.into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Kerning {
        let mut kerning = Kerning::new();
        kerning.insert(1, 2, -40);
        kerning.insert(1, 10, -15);
        kerning.insert(3, 7, 25);
        kerning
    }

    #[test]
    fn round_trip() {
        let kerning = sample();
        let bytes = kerning.write().expect("write");
        let parsed = Kerning::parse(&bytes).expect("parse");
        assert_eq!(parsed, kerning);
        assert_eq!(parsed.lookup(1, 2), -40);
        assert_eq!(parsed.lookup(2, 1), 0);
    }

    #[test]
    fn zero_values_are_removed() {
        let mut kerning = Kerning::new();
        kerning.insert(1, 2, 5);
        kerning.insert(1, 2, 0);
        assert!(kerning.pairs.is_empty());
    }

    #[test]
    fn empty_table_is_omitted() {
        assert!(Kerning::new().write().expect("write").is_empty());
    }

    #[test]
    fn malformed_inputs_fail_cleanly() {
        let bytes = sample().write().expect("write");
        for length in 0..bytes.len() {
            let _ = Kerning::parse(&bytes[..length]);
        }
        let mut broken = bytes.clone();
        broken[4] = 0xff; // subtable length
        broken[5] = 0xff;
        assert!(Kerning::parse(&broken).is_err());
    }

    #[test]
    fn unsupported_formats_are_rejected() {
        let mut bytes = sample().write().expect("write");
        bytes[5] = 0; // subtable coverage high byte format 0 -> set to format 2
        bytes[4] = 0x02;
        assert!(matches!(
            Kerning::parse(&bytes),
            Err(FontError::Unsupported(_))
        ));
    }

    #[test]
    fn validation_checks_glyphs() {
        let mut kerning = Kerning::new();
        kerning.insert(4, 5, -10);
        assert!(kerning.validate(6).is_ok());
        assert!(kerning.validate(5).is_err());
    }
}
