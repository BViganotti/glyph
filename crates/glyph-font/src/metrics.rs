//! `head`, `hhea`, `maxp`, `hmtx` and `OS/2` tables.

use crate::binary::{Reader, Writer};
use crate::error::{FontError, MAX_GLYPHS};

pub const HEAD_MAGIC: u32 = 0x5f0f_3cf5;
pub const DEFAULT_CREATED: i64 = 3_816_787_200; // 2020-12-17T00:00:00Z
pub const DEFAULT_REVISION: u32 = 0x0001_0000;

/// Font-wide metric values used by layout and shaping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    pub units_per_em: u16,
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub x_height: i16,
    pub cap_height: i16,
    pub underline_position: i16,
    pub underline_thickness: i16,
    pub revision: u32,
    pub weight_class: u16,
    pub width_class: u16,
    pub italic_angle: f64,
}

impl Default for FontMetrics {
    fn default() -> Self {
        Self {
            units_per_em: 1000,
            ascender: 800,
            descender: -200,
            line_gap: 0,
            x_height: 500,
            cap_height: 700,
            underline_position: -100,
            underline_thickness: 50,
            revision: DEFAULT_REVISION,
            weight_class: 400,
            width_class: 5,
            italic_angle: 0.0,
        }
    }
}

impl FontMetrics {
    pub fn validate(&self) -> Result<(), FontError> {
        if !(16..=16_384).contains(&self.units_per_em) {
            return Err(FontError::InvalidValue {
                what: "unitsPerEm",
                value: i64::from(self.units_per_em),
            });
        }
        if self.ascender <= self.descender {
            return Err(FontError::InvalidValue {
                what: "ascender/descender ordering",
                value: i64::from(self.ascender),
            });
        }
        if !self.italic_angle.is_finite() || self.italic_angle.abs() > 90.0 {
            return Err(FontError::InvalidValue {
                what: "italic angle",
                value: self.italic_angle as i64,
            });
        }
        Ok(())
    }

    #[must_use]
    pub fn line_height(&self) -> f64 {
        f64::from(self.ascender) - f64::from(self.descender) + f64::from(self.line_gap)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeadTable {
    pub font_revision: u32,
    pub flags: u16,
    pub units_per_em: u16,
    pub created: i64,
    pub modified: i64,
    pub x_min: i16,
    pub y_min: i16,
    pub x_max: i16,
    pub y_max: i16,
    pub mac_style: u16,
    pub lowest_rec_ppem: u16,
    pub index_to_loc_format: i16,
}

impl HeadTable {
    pub fn parse(bytes: &[u8]) -> Result<HeadTable, FontError> {
        let mut reader = Reader::new(bytes);
        let version = reader.u32()?;
        if version != DEFAULT_REVISION {
            return Err(FontError::Unsupported("head table version is not 1.0"));
        }
        let font_revision = reader.u32()?;
        let _checksum_adjustment = reader.u32()?;
        let magic = reader.u32()?;
        if magic != HEAD_MAGIC {
            return Err(FontError::Malformed("head magic number is wrong"));
        }
        let flags = reader.u16()?;
        let units_per_em = reader.u16()?;
        if !(16..=16_384).contains(&units_per_em) {
            return Err(FontError::InvalidValue {
                what: "unitsPerEm",
                value: i64::from(units_per_em),
            });
        }
        let created = reader.u64()? as i64;
        let modified = reader.u64()? as i64;
        let x_min = reader.i16()?;
        let y_min = reader.i16()?;
        let x_max = reader.i16()?;
        let y_max = reader.i16()?;
        if x_min > x_max || y_min > y_max {
            return Err(FontError::Malformed("head bounding box is inverted"));
        }
        let mac_style = reader.u16()?;
        let lowest_rec_ppem = reader.u16()?;
        let _font_direction_hint = reader.i16()?;
        let index_to_loc_format = reader.i16()?;
        if index_to_loc_format != 0 && index_to_loc_format != 1 {
            return Err(FontError::Unsupported("head indexToLocFormat"));
        }
        let glyph_data_format = reader.i16()?;
        if glyph_data_format != 0 {
            return Err(FontError::Unsupported("head glyphDataFormat"));
        }
        Ok(HeadTable {
            font_revision,
            flags,
            units_per_em,
            created,
            modified,
            x_min,
            y_min,
            x_max,
            y_max,
            mac_style,
            lowest_rec_ppem,
            index_to_loc_format,
        })
    }

    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        let mut writer = Writer::with_capacity(54);
        writer.u32(DEFAULT_REVISION);
        writer.u32(self.font_revision);
        writer.u32(0); // checksumAdjustment, patched by the SFNT assembler
        writer.u32(HEAD_MAGIC);
        writer.u16(self.flags);
        writer.u16(self.units_per_em);
        writer.u64(self.created as u64);
        writer.u64(self.modified as u64);
        writer.i16(self.x_min);
        writer.i16(self.y_min);
        writer.i16(self.x_max);
        writer.i16(self.y_max);
        writer.u16(self.mac_style);
        writer.u16(self.lowest_rec_ppem);
        writer.i16(2); // fontDirectionHint: strongly left-to-right
        writer.i16(self.index_to_loc_format);
        writer.i16(0);
        writer.into_bytes()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HheaTable {
    pub ascender: i16,
    pub descender: i16,
    pub line_gap: i16,
    pub advance_width_max: u16,
    pub min_left_side_bearing: i16,
    pub min_right_side_bearing: i16,
    pub x_max_extent: i16,
    pub caret_offset: i16,
    pub number_of_hmetrics: u16,
}

impl HheaTable {
    pub fn parse(bytes: &[u8]) -> Result<HheaTable, FontError> {
        let mut reader = Reader::new(bytes);
        let version = reader.u32()?;
        if version != DEFAULT_REVISION {
            return Err(FontError::Unsupported("hhea table version is not 1.0"));
        }
        let ascender = reader.i16()?;
        let descender = reader.i16()?;
        let line_gap = reader.i16()?;
        let advance_width_max = reader.u16()?;
        let min_left_side_bearing = reader.i16()?;
        let min_right_side_bearing = reader.i16()?;
        let x_max_extent = reader.i16()?;
        let _caret_slope_rise = reader.i16()?;
        let _caret_slope_run = reader.i16()?;
        let caret_offset = reader.i16()?;
        reader.skip(8)?;
        let metric_data_format = reader.i16()?;
        if metric_data_format != 0 {
            return Err(FontError::Unsupported("hhea metricDataFormat"));
        }
        let number_of_hmetrics = reader.u16()?;
        if number_of_hmetrics == 0 {
            return Err(FontError::Malformed("hhea numberOfHMetrics is zero"));
        }
        Ok(HheaTable {
            ascender,
            descender,
            line_gap,
            advance_width_max,
            min_left_side_bearing,
            min_right_side_bearing,
            x_max_extent,
            caret_offset,
            number_of_hmetrics,
        })
    }

    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        let mut writer = Writer::with_capacity(36);
        writer.u32(DEFAULT_REVISION);
        writer.i16(self.ascender);
        writer.i16(self.descender);
        writer.i16(self.line_gap);
        writer.u16(self.advance_width_max);
        writer.i16(self.min_left_side_bearing);
        writer.i16(self.min_right_side_bearing);
        writer.i16(self.x_max_extent);
        writer.i16(1); // caretSlopeRise
        writer.i16(0); // caretSlopeRun
        writer.i16(self.caret_offset);
        for _ in 0..4 {
            writer.i16(0);
        }
        writer.i16(0); // metricDataFormat
        writer.u16(self.number_of_hmetrics);
        writer.into_bytes()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaxpTable {
    pub num_glyphs: u16,
    pub max_points: u16,
    pub max_contours: u16,
}

impl MaxpTable {
    pub fn parse(bytes: &[u8]) -> Result<MaxpTable, FontError> {
        let mut reader = Reader::new(bytes);
        let version = reader.u32()?;
        if version != DEFAULT_REVISION {
            return Err(FontError::Unsupported("maxp table version is not 1.0"));
        }
        let num_glyphs = reader.u16()?;
        if num_glyphs == 0 {
            return Err(FontError::Malformed("maxp numGlyphs is zero"));
        }
        if num_glyphs as usize > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "glyphs",
                limit: MAX_GLYPHS,
            });
        }
        let max_points = reader.u16()?;
        let max_contours = reader.u16()?;
        Ok(MaxpTable {
            num_glyphs,
            max_points,
            max_contours,
        })
    }

    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        let mut writer = Writer::with_capacity(32);
        writer.u32(DEFAULT_REVISION);
        writer.u16(self.num_glyphs);
        writer.u16(self.max_points);
        writer.u16(self.max_contours);
        writer.u16(0); // maxCompositePoints
        writer.u16(0); // maxCompositeContours
        writer.u16(2); // maxZones
        writer.u16(0); // maxTwilightPoints
        writer.u16(0); // maxStorage
        writer.u16(0); // maxFunctionDefs
        writer.u16(0); // maxInstructionDefs
        writer.u16(0); // maxStackElements
        writer.u16(0); // maxSizeOfInstructions
        writer.u16(0); // maxComponentElements
        writer.u16(0); // maxComponentDepth
        writer.into_bytes()
    }
}

/// Horizontal metrics in glyph order. Advances are unsigned; side bearings are
/// signed. Lengths always equal the font's glyph count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hmtx {
    pub advances: Vec<u16>,
    pub left_side_bearings: Vec<i16>,
}

impl Hmtx {
    pub fn parse(
        bytes: &[u8],
        num_glyphs: usize,
        number_of_hmetrics: usize,
    ) -> Result<Hmtx, FontError> {
        if num_glyphs == 0 || num_glyphs > MAX_GLYPHS {
            return Err(FontError::Malformed("invalid glyph count for hmtx"));
        }
        if number_of_hmetrics == 0 || number_of_hmetrics > num_glyphs {
            return Err(FontError::Malformed(
                "hhea numberOfHMetrics outside glyph range",
            ));
        }
        let expected = number_of_hmetrics
            .checked_mul(4)
            .and_then(|value| value.checked_add((num_glyphs - number_of_hmetrics) * 2))
            .ok_or(FontError::Malformed("hmtx size overflow"))?;
        if bytes.len() < expected {
            return Err(FontError::UnexpectedEof {
                offset: 0,
                needed: expected,
                available: bytes.len(),
            });
        }
        let mut reader = Reader::new(bytes);
        let mut advances = Vec::with_capacity(num_glyphs);
        let mut left_side_bearings = Vec::with_capacity(num_glyphs);
        let mut last_advance = 0u16;
        for _ in 0..number_of_hmetrics {
            last_advance = reader.u16()?;
            advances.push(last_advance);
            left_side_bearings.push(reader.i16()?);
        }
        for _ in number_of_hmetrics..num_glyphs {
            advances.push(last_advance);
            left_side_bearings.push(reader.i16()?);
        }
        Ok(Hmtx {
            advances,
            left_side_bearings,
        })
    }

    pub fn validate(&self) -> Result<(), FontError> {
        if self.advances.is_empty() {
            return Err(FontError::Malformed("hmtx has no glyphs"));
        }
        if self.advances.len() != self.left_side_bearings.len() {
            return Err(FontError::Malformed("hmtx arrays have different lengths"));
        }
        if self.advances.len() > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "hmtx entries",
                limit: MAX_GLYPHS,
            });
        }
        Ok(())
    }

    /// Serialize and return the number of long metrics records. Trailing equal
    /// advances are compressed as permitted by the specification.
    pub fn write(&self) -> Result<(Vec<u8>, u16), FontError> {
        self.validate()?;
        let mut number_of_hmetrics = self.advances.len();
        while number_of_hmetrics > 1
            && self.advances[number_of_hmetrics - 1]
                == self.advances[number_of_hmetrics - 2]
        {
            number_of_hmetrics -= 1;
        }
        let mut writer = Writer::with_capacity(self.advances.len() * 4);
        for index in 0..number_of_hmetrics {
            writer.u16(self.advances[index]);
            writer.i16(self.left_side_bearings[index]);
        }
        for index in number_of_hmetrics..self.advances.len() {
            writer.i16(self.left_side_bearings[index]);
        }
        Ok((writer.into_bytes(), number_of_hmetrics as u16))
    }
}

/// Optional typographic fields read from `OS/2` version 2 and later.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Os2Metrics {
    pub x_height: Option<i16>,
    pub cap_height: Option<i16>,
    pub weight_class: Option<u16>,
    pub width_class: Option<u16>,
}

pub fn parse_os2(bytes: &[u8]) -> Result<Os2Metrics, FontError> {
    let mut reader = Reader::new(bytes);
    let version = reader.u16()?;
    if bytes.len() < 8 {
        return Ok(Os2Metrics::default());
    }
    reader.seek(4)?;
    let weight_class = reader.u16()?;
    let width_class = reader.u16()?;
    let (x_height, cap_height) = if version >= 2 && bytes.len() >= 90 {
        reader.seek(86)?;
        (Some(reader.i16()?), Some(reader.i16()?))
    } else {
        (None, None)
    };
    Ok(Os2Metrics {
        x_height,
        cap_height,
        weight_class: Some(weight_class),
        width_class: Some(width_class),
    })
}

/// Minimal but valid OS/2 version 4 table. Browsers and desktop systems use it
/// for font selection; Glyph's own parser only reads the x-height fields.
#[must_use]
pub fn write_os2(metrics: &FontMetrics, first_char: u16, last_char: u16) -> Vec<u8> {
    let mut writer = Writer::with_capacity(96);
    writer.u16(4); // version
    writer.i16(average_width_hint(metrics)); // xAvgCharWidth
    writer.u16(metrics.weight_class.clamp(1, 1000));
    writer.u16(metrics.width_class.clamp(1, 9));
    writer.u16(0); // fsType: installable embedding
                   // Subscript/superscript metrics scaled from the em.
    let upm = i16::try_from(metrics.units_per_em).unwrap_or(1000);
    writer.i16(upm / 2);
    writer.i16(upm / 2);
    writer.i16(0);
    writer.i16(upm / 4);
    writer.i16(upm / 2);
    writer.i16(upm / 2);
    writer.i16(0);
    writer.i16(upm / 3);
    writer.i16(upm / 12); // strikeout size
    writer.i16(upm / 4); // strikeout position
    writer.i16(0); // family class
    writer.bytes(&[0u8; 10]); // panose
    writer.u32(0x0000_0001); // Basic Latin
    writer.u32(0);
    writer.u32(0);
    writer.u32(0);
    writer.bytes(b"GLYP");
    let mut selection = 0u16;
    if metrics.weight_class >= 700 {
        selection |= 0x20; // bold
    }
    if metrics.italic_angle.abs() > 0.01 {
        selection |= 0x01; // italic
    }
    if selection == 0 {
        selection = 0x40; // regular
    }
    writer.u16(selection);
    writer.u16(first_char);
    writer.u16(last_char);
    writer.i16(metrics.ascender);
    writer.i16(metrics.descender);
    writer.i16(metrics.line_gap);
    writer.u16(metrics.ascender.max(0) as u16);
    writer.u16((-i32::from(metrics.descender)).clamp(0, 65_535) as u16);
    writer.u32(0x0000_0001);
    writer.u32(0);
    writer.i16(metrics.x_height);
    writer.i16(metrics.cap_height);
    writer.u16(0); // default char
    writer.u16(u16::from(b' ')); // break char
    writer.u16(0); // max context
    debug_assert_eq!(writer.len(), 96);
    writer.into_bytes()
}

fn average_width_hint(metrics: &FontMetrics) -> i16 {
    (i32::from(metrics.units_per_em) / 2).min(i32::from(i16::MAX)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_head() -> HeadTable {
        HeadTable {
            font_revision: DEFAULT_REVISION,
            flags: 3,
            units_per_em: 1000,
            created: DEFAULT_CREATED,
            modified: DEFAULT_CREATED,
            x_min: -20,
            y_min: -200,
            x_max: 900,
            y_max: 800,
            mac_style: 0,
            lowest_rec_ppem: 8,
            index_to_loc_format: 1,
        }
    }

    #[test]
    fn head_round_trip() {
        let head = sample_head();
        let bytes = head.write();
        assert_eq!(bytes.len(), 54);
        let parsed = HeadTable::parse(&bytes).expect("head");
        assert_eq!(parsed, head);
    }

    #[test]
    fn head_rejects_bad_magic() {
        let mut bytes = sample_head().write();
        bytes[12] ^= 0xff;
        assert!(HeadTable::parse(&bytes).is_err());
    }

    #[test]
    fn hhea_round_trip() {
        let hhea = HheaTable {
            ascender: 800,
            descender: -200,
            line_gap: 50,
            advance_width_max: 1000,
            min_left_side_bearing: 0,
            min_right_side_bearing: -20,
            x_max_extent: 980,
            caret_offset: 0,
            number_of_hmetrics: 3,
        };
        let bytes = hhea.write();
        assert_eq!(bytes.len(), 36);
        assert_eq!(HheaTable::parse(&bytes).expect("hhea"), hhea);
    }

    #[test]
    fn maxp_round_trip() {
        let maxp = MaxpTable {
            num_glyphs: 12,
            max_points: 40,
            max_contours: 4,
        };
        let bytes = maxp.write();
        assert_eq!(bytes.len(), 32);
        assert_eq!(MaxpTable::parse(&bytes).expect("maxp"), maxp);
    }

    #[test]
    fn hmtx_compresses_trailing_advances_and_round_trips() {
        let hmtx = Hmtx {
            advances: vec![500, 600, 600, 600],
            left_side_bearings: vec![10, 20, 30, 40],
        };
        let (bytes, count) = hmtx.write().expect("write");
        assert_eq!(count, 2);
        let parsed = Hmtx::parse(&bytes, 4, count as usize).expect("parse");
        assert_eq!(parsed, hmtx);
    }

    #[test]
    fn hmtx_rejects_counts_outside_range() {
        let bytes = vec![0u8; 16];
        assert!(Hmtx::parse(&bytes, 4, 0).is_err());
        assert!(Hmtx::parse(&bytes, 4, 5).is_err());
        assert!(Hmtx::parse(&bytes, 4, 2).is_ok());
    }

    #[test]
    fn os2_round_trips_selected_metrics() {
        let metrics = FontMetrics {
            x_height: 512,
            cap_height: 710,
            ..FontMetrics::default()
        };
        let bytes = write_os2(&metrics, 32, 0x4e2d);
        assert_eq!(bytes.len(), 96);
        let parsed = parse_os2(&bytes).expect("os2");
        assert_eq!(parsed.x_height, Some(512));
        assert_eq!(parsed.cap_height, Some(710));
        assert_eq!(parsed.weight_class, Some(400));
        assert_eq!(parsed.width_class, Some(5));
    }

    #[test]
    fn metrics_validation_rejects_nonsense() {
        let mut metrics = FontMetrics::default();
        assert!(metrics.validate().is_ok());
        metrics.units_per_em = 0;
        assert!(metrics.validate().is_err());
        metrics.units_per_em = 1000;
        metrics.descender = 1000;
        assert!(metrics.validate().is_err());
    }
}
