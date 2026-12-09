//! The `post` table: glyph names and PostScript slant/underline metrics.
//!
//! Format 2.0 is written with custom glyph names. Reading also accepts format
//! 3.0 (no names), for which glyph names are synthesized from glyph ids.
//! Standard Macintosh name indices are not embedded; those become `glyphN`,
//! which is documented in LIMITATIONS.md.

use crate::binary::{Reader, Writer};
use crate::error::{FontError, MAX_GLYPHS, MAX_NAME_LENGTH};

pub const POST_FORMAT_2: u32 = 0x0002_0000;
pub const POST_FORMAT_3: u32 = 0x0003_0000;
pub const FIRST_CUSTOM_NAME: usize = 258;

#[derive(Clone, Debug, PartialEq)]
pub struct PostTable {
    pub italic_angle: f64,
    pub underline_position: i16,
    pub underline_thickness: i16,
    pub glyph_names: Vec<String>,
}

impl PostTable {
    pub fn parse(bytes: &[u8], num_glyphs: usize) -> Result<PostTable, FontError> {
        let mut reader = Reader::new(bytes);
        let version = reader.u32()?;
        let italic_angle = reader.fixed()?;
        let underline_position = reader.i16()?;
        let underline_thickness = reader.i16()?;
        let _is_fixed_pitch = reader.u32()?;
        let _min_mem42 = reader.u32()?;
        let _max_mem42 = reader.u32()?;
        let _min_mem1 = reader.u32()?;
        let _max_mem1 = reader.u32()?;
        if version == POST_FORMAT_3 {
            let names = (0..num_glyphs)
                .map(|index| format!("glyph{index}"))
                .collect();
            return Ok(PostTable {
                italic_angle,
                underline_position,
                underline_thickness,
                glyph_names: names,
            });
        }
        if version != POST_FORMAT_2 {
            return Err(FontError::Unsupported("post table version"));
        }
        let count = reader.u16()? as usize;
        if count != num_glyphs {
            return Err(FontError::Malformed("post numGlyphs does not match maxp"));
        }
        if num_glyphs > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "glyphs",
                limit: MAX_GLYPHS,
            });
        }
        let mut indices = Vec::with_capacity(count);
        let mut max_custom = 0usize;
        for _ in 0..count {
            let index = reader.u16()? as usize;
            if index >= FIRST_CUSTOM_NAME {
                max_custom = max_custom.max(index - FIRST_CUSTOM_NAME + 1);
            }
            indices.push(index);
        }
        if max_custom > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "post custom names",
                limit: MAX_GLYPHS,
            });
        }
        let mut custom = Vec::with_capacity(max_custom);
        for _ in 0..max_custom {
            let length = reader.u8()? as usize;
            if length > MAX_NAME_LENGTH {
                return Err(FontError::LimitExceeded {
                    what: "post glyph name",
                    limit: MAX_NAME_LENGTH,
                });
            }
            let bytes = reader.bytes(length)?;
            let name = std::str::from_utf8(bytes)
                .map_err(|_| FontError::Malformed("post glyph name is not UTF-8"))?;
            custom.push(name.to_string());
        }
        let mut glyph_names = Vec::with_capacity(count);
        for index in indices {
            if index >= FIRST_CUSTOM_NAME {
                let offset = index - FIRST_CUSTOM_NAME;
                let name = custom.get(offset).ok_or(FontError::Malformed(
                    "post glyph name index exceeds custom name array",
                ))?;
                glyph_names.push(name.clone());
            } else {
                glyph_names.push(standard_or_generated(index));
            }
        }
        Ok(PostTable {
            italic_angle,
            underline_position,
            underline_thickness,
            glyph_names,
        })
    }

    pub fn write(&self) -> Result<Vec<u8>, FontError> {
        if self.glyph_names.len() > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "glyphs",
                limit: MAX_GLYPHS,
            });
        }
        if self.glyph_names.len() + FIRST_CUSTOM_NAME > usize::from(u16::MAX) {
            return Err(FontError::LimitExceeded {
                what: "post custom name index",
                limit: usize::from(u16::MAX) - FIRST_CUSTOM_NAME,
            });
        }
        for name in &self.glyph_names {
            if !name.is_ascii() {
                return Err(FontError::Unsupported("non-ASCII post glyph name"));
            }
            if name.len() > 255 {
                return Err(FontError::LimitExceeded {
                    what: "post glyph name bytes",
                    limit: 255,
                });
            }
        }
        let mut writer = Writer::with_capacity(32 + self.glyph_names.len() * 8);
        writer.u32(POST_FORMAT_2);
        writer.fixed(self.italic_angle);
        writer.i16(self.underline_position);
        writer.i16(self.underline_thickness);
        writer.u32(0); // isFixedPitch
        writer.u32(0); // minMemType42
        writer.u32(0); // maxMemType42
        writer.u32(0); // minMemType1
        writer.u32(0); // maxMemType1
        writer.u16(self.glyph_names.len() as u16);
        for index in 0..self.glyph_names.len() {
            writer.u16((FIRST_CUSTOM_NAME + index) as u16);
        }
        for name in &self.glyph_names {
            writer.u8(name.len() as u8);
            writer.bytes(name.as_bytes());
        }
        Ok(writer.into_bytes())
    }
}

fn standard_or_generated(index: usize) -> String {
    match index {
        0 => ".notdef".to_string(),
        1 => ".null".to_string(),
        2 => "nonmarkingreturn".to_string(),
        _ => format!("glyph{index}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PostTable {
        PostTable {
            italic_angle: -12.5,
            underline_position: -120,
            underline_thickness: 48,
            glyph_names: vec![
                ".notdef".into(),
                "space".into(),
                "A".into(),
                "Aacute".into(),
                "fi".into(),
            ],
        }
    }

    #[test]
    fn format_2_round_trip() {
        let post = sample();
        let bytes = post.write().expect("write");
        let parsed = PostTable::parse(&bytes, 5).expect("parse");
        assert_eq!(parsed, post);
        assert!((parsed.italic_angle + 12.5).abs() < 1e-9);
    }

    #[test]
    fn format_3_synthesizes_names() {
        let post = sample();
        let mut bytes = post.write().expect("write");
        bytes[0..4].copy_from_slice(&POST_FORMAT_3.to_be_bytes());
        // Format 3 tables are only 32 bytes; trailing format-2 data is ignored.
        let parsed = PostTable::parse(&bytes[..32], 3).expect("parse");
        assert_eq!(parsed.glyph_names, ["glyph0", "glyph1", "glyph2"]);
    }

    #[test]
    fn glyph_count_must_match() {
        let post = sample();
        let bytes = post.write().expect("write");
        assert!(PostTable::parse(&bytes, 4).is_err());
    }

    #[test]
    fn malformed_custom_index_is_rejected() {
        let post = sample();
        let mut bytes = post.write().expect("write");
        // First glyph name index at offset 32; set it to a custom index far
        // beyond the number of names actually present.
        bytes[32] = 0x04;
        bytes[33] = 0x00;
        assert!(PostTable::parse(&bytes, 5).is_err());
    }

    #[test]
    fn non_ascii_names_are_rejected() {
        let mut post = sample();
        post.glyph_names[2] = "Á".into();
        assert!(matches!(post.write(), Err(FontError::Unsupported(_))));
    }

    #[test]
    fn empty_font_names_are_writable() {
        let post = PostTable {
            italic_angle: 0.0,
            underline_position: 0,
            underline_thickness: 0,
            glyph_names: Vec::new(),
        };
        let bytes = post.write().expect("write");
        let parsed = PostTable::parse(&bytes, 0).expect("parse");
        assert!(parsed.glyph_names.is_empty());
    }
}
