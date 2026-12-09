//! Bounds-checked binary reading and deterministic writing primitives.
//!
//! Parsers never index raw slices directly; every access goes through `Reader`,
//! which tracks the absolute offset and checks each request against the input
//! length. Writers are append-only and expose checked offset patching.

use crate::error::{FontError, MAX_FONT_BYTES};

#[derive(Clone, Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    #[must_use]
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    #[must_use]
    pub fn position(&self) -> usize {
        self.pos
    }

    #[must_use]
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    #[must_use]
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn seek(&mut self, offset: usize) -> Result<(), FontError> {
        if offset > self.data.len() {
            return Err(FontError::UnexpectedEof {
                offset,
                needed: 0,
                available: self.data.len(),
            });
        }
        self.pos = offset;
        Ok(())
    }

    pub fn skip(&mut self, count: usize) -> Result<(), FontError> {
        self.need(count)?;
        self.pos += count;
        Ok(())
    }

    fn need(&self, count: usize) -> Result<(), FontError> {
        let Some(end) = self.pos.checked_add(count) else {
            return Err(FontError::UnexpectedEof {
                offset: self.pos,
                needed: count,
                available: self.remaining(),
            });
        };
        if end > self.data.len() {
            return Err(FontError::UnexpectedEof {
                offset: self.pos,
                needed: count,
                available: self.remaining(),
            });
        }
        Ok(())
    }

    pub fn bytes(&mut self, count: usize) -> Result<&'a [u8], FontError> {
        self.need(count)?;
        let start = self.pos;
        self.pos += count;
        Ok(&self.data[start..start + count])
    }

    /// Create a bounded sub-reader. `offset` is relative to the current
    /// position; the parent is not advanced.
    pub fn sub_reader(
        &self,
        offset: usize,
        length: usize,
    ) -> Result<Reader<'a>, FontError> {
        let start = self
            .pos
            .checked_add(offset)
            .ok_or(FontError::UnexpectedEof {
                offset: self.pos,
                needed: offset,
                available: self.remaining(),
            })?;
        let end = start.checked_add(length).ok_or(FontError::UnexpectedEof {
            offset: start,
            needed: length,
            available: self.remaining(),
        })?;
        if end > self.data.len() {
            return Err(FontError::UnexpectedEof {
                offset: start,
                needed: length,
                available: self.data.len().saturating_sub(start),
            });
        }
        Ok(Reader::new(&self.data[start..end]))
    }

    /// Interpret a 32-bit offset relative to the start of this reader.
    pub fn at_offset(&self, offset: u32) -> Result<Reader<'a>, FontError> {
        let offset = offset as usize;
        if offset > self.data.len() {
            return Err(FontError::Malformed("table offset outside the table"));
        }
        Ok(Reader::new(&self.data[offset..]))
    }

    pub fn u8(&mut self) -> Result<u8, FontError> {
        self.need(1)?;
        let value = self.data[self.pos];
        self.pos += 1;
        Ok(value)
    }

    pub fn i8(&mut self) -> Result<i8, FontError> {
        Ok(self.u8()? as i8)
    }

    pub fn u16(&mut self) -> Result<u16, FontError> {
        self.need(2)?;
        let value = u16::from_be_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(value)
    }

    pub fn i16(&mut self) -> Result<i16, FontError> {
        Ok(self.u16()? as i16)
    }

    pub fn u24(&mut self) -> Result<u32, FontError> {
        let bytes = self.bytes(3)?;
        Ok((u32::from(bytes[0]) << 16) | (u32::from(bytes[1]) << 8) | u32::from(bytes[2]))
    }

    pub fn u32(&mut self) -> Result<u32, FontError> {
        self.need(4)?;
        let value = u32::from_be_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(value)
    }

    pub fn i32(&mut self) -> Result<i32, FontError> {
        Ok(self.u32()? as i32)
    }

    pub fn u64(&mut self) -> Result<u64, FontError> {
        let high = u64::from(self.u32()?);
        let low = u64::from(self.u32()?);
        Ok((high << 32) | low)
    }

    pub fn tag(&mut self) -> Result<[u8; 4], FontError> {
        let bytes = self.bytes(4)?;
        Ok([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    #[must_use]
    pub fn peek_u16(&self) -> Option<u16> {
        let end = self.pos.checked_add(2)?;
        if end > self.data.len() {
            return None;
        }
        Some(u16::from_be_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
        ]))
    }

    /// Read a signed 2.14 fixed-point value into an f64.
    pub fn f2dot14(&mut self) -> Result<f64, FontError> {
        Ok(f64::from(self.i16()?) / 16_384.0)
    }

    /// Read an unsigned 16.16 fixed-point value into an f64.
    pub fn fixed(&mut self) -> Result<f64, FontError> {
        Ok(f64::from(self.i32()?) / 65_536.0)
    }

    #[must_use]
    pub fn slice(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }
}

/// Helper trait for converting font-unit floats into integers safely.
pub trait ToFontUnit {
    fn to_i16_checked(self, what: &'static str) -> Result<i16, FontError>;
    fn to_u16_checked(self, what: &'static str) -> Result<u16, FontError>;
}

impl ToFontUnit for f64 {
    fn to_i16_checked(self, what: &'static str) -> Result<i16, FontError> {
        if !self.is_finite() || self < -32_768.0 || self > 32_767.0 {
            return Err(FontError::InvalidValue {
                what,
                value: if self.is_finite() {
                    self.round() as i64
                } else {
                    i64::MAX
                },
            });
        }
        Ok(self.round() as i16)
    }

    fn to_u16_checked(self, what: &'static str) -> Result<u16, FontError> {
        if !self.is_finite() || self < 0.0 || self > 65_535.0 {
            return Err(FontError::InvalidValue {
                what,
                value: if self.is_finite() {
                    self.round() as i64
                } else {
                    i64::MAX
                },
            });
        }
        Ok(self.round() as u16)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Writer {
    data: Vec<u8>,
}

impl Writer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            data: Vec::with_capacity(capacity.min(MAX_FONT_BYTES)),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    pub fn u8(&mut self, value: u8) {
        self.data.push(value);
    }

    pub fn i8(&mut self, value: i8) {
        self.data.push(value as u8);
    }

    pub fn u16(&mut self, value: u16) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    pub fn i16(&mut self, value: i16) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    pub fn u24(&mut self, value: u32) {
        let bytes = value.to_be_bytes();
        self.data.extend_from_slice(&bytes[1..]);
    }

    pub fn u32(&mut self, value: u32) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    pub fn i32(&mut self, value: i32) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    pub fn u64(&mut self, value: u64) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    pub fn tag(&mut self, value: [u8; 4]) {
        self.data.extend_from_slice(&value);
    }

    pub fn bytes(&mut self, value: &[u8]) {
        self.data.extend_from_slice(value);
    }

    pub fn f2dot14(&mut self, value: f64) {
        let scaled = (value * 16_384.0).round().clamp(-32_768.0, 32_767.0) as i16;
        self.i16(scaled);
    }

    pub fn fixed(&mut self, value: f64) {
        let scaled = (value * 65_536.0)
            .round()
            .clamp(i32::MIN as f64, i32::MAX as f64) as i32;
        self.i32(scaled);
    }

    pub fn pad_to(&mut self, alignment: usize) {
        debug_assert!(alignment.is_power_of_two());
        while self.data.len() % alignment != 0 {
            self.data.push(0);
        }
    }

    pub fn set_u16(&mut self, offset: usize, value: u16) -> Result<(), FontError> {
        let end = offset
            .checked_add(2)
            .ok_or(FontError::Malformed("offset overflow"))?;
        if end > self.data.len() {
            return Err(FontError::Malformed("write offset outside buffer"));
        }
        self.data[offset..end].copy_from_slice(&value.to_be_bytes());
        Ok(())
    }

    pub fn set_u32(&mut self, offset: usize, value: u32) -> Result<(), FontError> {
        let end = offset
            .checked_add(4)
            .ok_or(FontError::Malformed("offset overflow"))?;
        if end > self.data.len() {
            return Err(FontError::Malformed("write offset outside buffer"));
        }
        self.data[offset..end].copy_from_slice(&value.to_be_bytes());
        Ok(())
    }

    #[must_use]
    pub fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
        let end = offset.checked_add(2)?;
        if end > data.len() {
            return None;
        }
        Some(u16::from_be_bytes([data[offset], data[offset + 1]]))
    }

    #[must_use]
    pub fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
        let end = offset.checked_add(4)?;
        if end > data.len() {
            return None;
        }
        Some(u32::from_be_bytes([
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ]))
    }

    /// Offset from `base` to the current end, with a range check for 16-bit
    /// subtable offsets.
    pub fn offset16_from(&self, base: usize) -> Result<u16, FontError> {
        let offset = self
            .data
            .len()
            .checked_sub(base)
            .ok_or(FontError::Malformed("negative subtable offset"))?;
        if offset > u16::MAX as usize {
            return Err(FontError::LimitExceeded {
                what: "16-bit offset",
                limit: u16::MAX as usize,
            });
        }
        Ok(offset as u16)
    }

    pub fn offset32_from(&self, base: usize) -> Result<u32, FontError> {
        let offset = self
            .data
            .len()
            .checked_sub(base)
            .ok_or(FontError::Malformed("negative table offset"))?;
        if offset > u32::MAX as usize {
            return Err(FontError::LimitExceeded {
                what: "32-bit offset",
                limit: u32::MAX as usize,
            });
        }
        Ok(offset as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_all_numeric_widths() {
        let data = [
            0xff, 0x80, 0x12, 0x34, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x40, 0x00,
        ];
        let mut reader = Reader::new(&data);
        assert_eq!(reader.u8().expect("u8"), 0xff);
        assert_eq!(reader.i8().expect("i8"), -128);
        assert_eq!(reader.u16().expect("u16"), 0x1234);
        assert_eq!(reader.u24().expect("u24"), 0x010203);
        assert_eq!(reader.u32().expect("u32"), 0x04050607);
        assert_eq!(reader.f2dot14().expect("f2dot14"), 1.0);
        assert_eq!(reader.remaining(), 0);
    }

    #[test]
    fn truncation_is_reported_not_panicked() {
        let mut reader = Reader::new(&[0, 1]);
        assert!(matches!(reader.u32(), Err(FontError::UnexpectedEof { .. })));
        assert_eq!(reader.position(), 0);
    }

    #[test]
    fn subreaders_are_bounded() {
        let data = [1u8, 2, 3, 4, 5, 6];
        let reader = Reader::new(&data);
        let mut sub = reader.sub_reader(2, 3).expect("sub");
        assert_eq!(sub.u8().expect("byte"), 3);
        assert!(sub.bytes(4).is_err());
        assert!(reader.sub_reader(5, 2).is_err());
    }

    #[test]
    fn writer_patches_and_offsets() {
        let mut writer = Writer::new();
        writer.u16(0);
        writer.bytes(b"abcd");
        writer.set_u16(0, 0xbeef).expect("patch");
        assert_eq!(writer.as_slice()[..2], [0xbe, 0xef]);
        assert_eq!(writer.offset16_from(0).expect("offset"), 6);
        assert!(writer.set_u32(5, 1).is_err());
    }

    #[test]
    fn font_unit_conversion_is_checked() {
        assert_eq!(10.6f64.to_i16_checked("x").expect("ok"), 11);
        assert_eq!((-32768.0).to_i16_checked("x").expect("min"), -32768);
        assert!(32768.0f64.to_i16_checked("x").is_err());
        assert!(f64::NAN.to_i16_checked("x").is_err());
        assert_eq!(65535.0f64.to_u16_checked("x").expect("max"), 65535);
        assert!((-1.0).to_u16_checked("x").is_err());
    }

    #[test]
    fn padding_aligns() {
        let mut writer = Writer::new();
        writer.u8(1);
        writer.pad_to(4);
        assert_eq!(writer.len(), 4);
        writer.pad_to(4);
        assert_eq!(writer.len(), 4);
    }
}
