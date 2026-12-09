//! Simple TrueType outlines: `glyf` and `loca`.
//!
//! Composite glyphs and instructions are not part of Glyph's supported subset.
//! Simple glyphs are encoded with quadratic points, repeat-compressed flags and
//! per-point deltas. Empty glyphs (such as space) use equal `loca` offsets.

use glyph_geometry::{FontPoint, Point};

use crate::binary::{Reader, ToFontUnit, Writer};
use crate::error::{
    FontError, MAX_FONT_BYTES, MAX_GLYPHS, MAX_GLYPH_CONTOURS, MAX_GLYPH_POINTS,
};

/// One glyph as a list of contours of TrueType points.
pub type GlyphPoints = Vec<Vec<FontPoint>>;

pub const ON_CURVE: u8 = 0x01;
pub const X_SHORT: u8 = 0x02;
pub const Y_SHORT: u8 = 0x04;
pub const REPEAT: u8 = 0x08;
pub const X_SAME_OR_POSITIVE: u8 = 0x10;
pub const Y_SAME_OR_POSITIVE: u8 = 0x20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphBounds {
    pub x_min: i16,
    pub y_min: i16,
    pub x_max: i16,
    pub y_max: i16,
}

#[must_use]
pub fn glyph_bounds(glyph: &GlyphPoints) -> Option<GlyphBounds> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut any = false;
    for contour in glyph {
        for point in contour {
            any = true;
            min_x = min_x.min(point.point.x);
            min_y = min_y.min(point.point.y);
            max_x = max_x.max(point.point.x);
            max_y = max_y.max(point.point.y);
        }
    }
    if !any {
        return None;
    }
    Some(GlyphBounds {
        x_min: min_x.floor() as i16,
        y_min: min_y.floor() as i16,
        x_max: max_x.ceil() as i16,
        y_max: max_y.ceil() as i16,
    })
}

/// Encode one simple glyph. Returns `None` for an outline with no contours.
pub fn write_glyph(glyph: &GlyphPoints) -> Result<Option<Vec<u8>>, FontError> {
    if glyph.is_empty() {
        return Ok(None);
    }
    if glyph.len() > MAX_GLYPH_CONTOURS {
        return Err(FontError::LimitExceeded {
            what: "glyph contours",
            limit: MAX_GLYPH_CONTOURS,
        });
    }
    let mut total_points = 0usize;
    for contour in glyph {
        if contour.is_empty() {
            return Err(FontError::Malformed("glyph contains an empty contour"));
        }
        total_points = total_points
            .checked_add(contour.len())
            .ok_or(FontError::Malformed("glyph point count overflow"))?;
        for point in contour {
            if !point.point.is_finite() {
                return Err(FontError::Geometry(
                    glyph_geometry::GeometryError::NonFinite,
                ));
            }
        }
    }
    if total_points > MAX_GLYPH_POINTS {
        return Err(FontError::LimitExceeded {
            what: "glyph points",
            limit: MAX_GLYPH_POINTS,
        });
    }
    if total_points > u16::MAX as usize {
        return Err(FontError::LimitExceeded {
            what: "glyph points",
            limit: u16::MAX as usize,
        });
    }
    let bounds = glyph_bounds(glyph).ok_or(FontError::Malformed("empty glyph bounds"))?;

    // Quantize all points once and validate.
    let mut flat_points = Vec::with_capacity(total_points);
    let mut end_points = Vec::with_capacity(glyph.len());
    for contour in glyph {
        for point in contour {
            let x = point.point.x.to_i16_checked("glyph x coordinate")?;
            let y = point.point.y.to_i16_checked("glyph y coordinate")?;
            flat_points.push((x, y, point.on_curve));
        }
        end_points.push((flat_points.len() - 1) as u16);
    }

    let mut flags = Vec::with_capacity(total_points);
    let mut x_bytes = Writer::new();
    let mut y_bytes = Writer::new();
    let mut previous_x = 0i32;
    let mut previous_y = 0i32;
    for &(x, y, on_curve) in &flat_points {
        let mut flag = if on_curve { ON_CURVE } else { 0 };
        let dx = i32::from(x) - previous_x;
        let dy = i32::from(y) - previous_y;
        previous_x = i32::from(x);
        previous_y = i32::from(y);
        if dx == 0 {
            flag |= X_SAME_OR_POSITIVE;
        } else if dx.abs() <= 255 {
            flag |= X_SHORT;
            if dx > 0 {
                flag |= X_SAME_OR_POSITIVE;
            }
            x_bytes.u8(dx.unsigned_abs() as u8);
        } else {
            if !(-32_768..=32_767).contains(&dx) {
                return Err(FontError::InvalidValue {
                    what: "glyph x delta",
                    value: i64::from(dx),
                });
            }
            x_bytes.i16(dx as i16);
        }
        if dy == 0 {
            flag |= Y_SAME_OR_POSITIVE;
        } else if dy.abs() <= 255 {
            flag |= Y_SHORT;
            if dy > 0 {
                flag |= Y_SAME_OR_POSITIVE;
            }
            y_bytes.u8(dy.unsigned_abs() as u8);
        } else {
            if !(-32_768..=32_767).contains(&dy) {
                return Err(FontError::InvalidValue {
                    what: "glyph y delta",
                    value: i64::from(dy),
                });
            }
            y_bytes.i16(dy as i16);
        }
        flags.push(flag);
    }

    let mut writer = Writer::with_capacity(
        10 + glyph.len() * 2 + flags.len() + x_bytes.len() + y_bytes.len(),
    );
    writer.i16(glyph.len() as i16);
    writer.i16(bounds.x_min);
    writer.i16(bounds.y_min);
    writer.i16(bounds.x_max);
    writer.i16(bounds.y_max);
    for end in &end_points {
        writer.u16(*end);
    }
    writer.u16(0); // instructionLength
    write_flags(&mut writer, &flags);
    writer.bytes(x_bytes.as_slice());
    writer.bytes(y_bytes.as_slice());
    Ok(Some(writer.into_bytes()))
}

fn write_flags(writer: &mut Writer, flags: &[u8]) {
    let mut index = 0usize;
    while index < flags.len() {
        let flag = flags[index];
        let mut run = 1usize;
        while index + run < flags.len() && flags[index + run] == flag && run < 256 {
            run += 1;
        }
        if run > 1 {
            writer.u8(flag | REPEAT);
            writer.u8((run - 1) as u8);
        } else {
            writer.u8(flag);
        }
        index += run;
    }
}

/// Build a `glyf` table and its long-format `loca` offsets.
pub fn write_glyf(glyphs: &[GlyphPoints]) -> Result<(Vec<u8>, Vec<u32>), FontError> {
    if glyphs.len() > MAX_GLYPHS {
        return Err(FontError::LimitExceeded {
            what: "glyphs",
            limit: MAX_GLYPHS,
        });
    }
    let mut glyf = Writer::new();
    let mut loca = Vec::with_capacity(glyphs.len() + 1);
    loca.push(0u32);
    for glyph in glyphs {
        match write_glyph(glyph)? {
            Some(bytes) => {
                glyf.bytes(&bytes);
                glyf.pad_to(4);
                let offset =
                    u32::try_from(glyf.len()).map_err(|_| FontError::LimitExceeded {
                        what: "glyf table size",
                        limit: u32::MAX as usize,
                    })?;
                loca.push(offset);
            }
            None => {
                loca.push(loca.last().copied().unwrap_or(0));
            }
        }
    }
    if glyf.len() > MAX_FONT_BYTES {
        return Err(FontError::LimitExceeded {
            what: "glyf bytes",
            limit: MAX_FONT_BYTES,
        });
    }
    Ok((glyf.into_bytes(), loca))
}

#[must_use]
pub fn write_loca(offsets: &[u32]) -> Vec<u8> {
    let mut writer = Writer::with_capacity(offsets.len() * 4);
    for offset in offsets {
        writer.u32(*offset);
    }
    writer.into_bytes()
}

pub fn parse_loca(
    bytes: &[u8],
    num_glyphs: usize,
    long_format: bool,
) -> Result<Vec<u32>, FontError> {
    if num_glyphs == 0 || num_glyphs > MAX_GLYPHS {
        return Err(FontError::Malformed("invalid glyph count for loca"));
    }
    let size = if long_format { 4 } else { 2 };
    let needed = (num_glyphs + 1)
        .checked_mul(size)
        .ok_or(FontError::Malformed("loca size overflow"))?;
    if bytes.len() < needed {
        return Err(FontError::UnexpectedEof {
            offset: 0,
            needed,
            available: bytes.len(),
        });
    }
    let mut reader = Reader::new(bytes);
    let mut offsets = Vec::with_capacity(num_glyphs + 1);
    for _ in 0..=num_glyphs {
        let offset = if long_format {
            reader.u32()?
        } else {
            u32::from(reader.u16()?) * 2
        };
        if let Some(previous) = offsets.last() {
            if offset < *previous {
                return Err(FontError::Malformed("loca offsets are not monotonic"));
            }
        }
        offsets.push(offset);
    }
    Ok(offsets)
}

/// Parse all simple glyphs. `glyf` is the table payload; `loca` offsets include
/// the terminating entry and are absolute within `glyf`.
pub fn parse_glyf(glyf: &[u8], loca: &[u32]) -> Result<Vec<GlyphPoints>, FontError> {
    if loca.is_empty() {
        return Err(FontError::Malformed("loca has no offsets"));
    }
    let glyph_count = loca.len() - 1;
    if glyph_count > MAX_GLYPHS {
        return Err(FontError::LimitExceeded {
            what: "glyphs",
            limit: MAX_GLYPHS,
        });
    }
    if let Some(last) = loca.last() {
        if *last as usize > glyf.len() {
            return Err(FontError::Malformed("loca extends past glyf table"));
        }
    }
    let mut glyphs = Vec::with_capacity(glyph_count);
    for index in 0..glyph_count {
        let start = loca[index] as usize;
        let end = loca[index + 1] as usize;
        if end < start {
            return Err(FontError::Malformed("loca offsets decrease"));
        }
        if end == start {
            glyphs.push(Vec::new());
            continue;
        }
        let bytes = &glyf[start..end];
        glyphs.push(parse_glyph(bytes)?);
    }
    Ok(glyphs)
}

/// Parse a single simple glyph record.
pub fn parse_glyph(bytes: &[u8]) -> Result<GlyphPoints, FontError> {
    let mut reader = Reader::new(bytes);
    let number_of_contours = reader.i16()?;
    if number_of_contours < 0 {
        return Err(FontError::Unsupported("composite glyphs"));
    }
    if number_of_contours as usize > MAX_GLYPH_CONTOURS {
        return Err(FontError::LimitExceeded {
            what: "glyph contours",
            limit: MAX_GLYPH_CONTOURS,
        });
    }
    let _x_min = reader.i16()?;
    let _y_min = reader.i16()?;
    let _x_max = reader.i16()?;
    let _y_max = reader.i16()?;
    let contour_count = number_of_contours as usize;
    let mut end_points = Vec::with_capacity(contour_count);
    let mut previous = None;
    for _ in 0..contour_count {
        let end = reader.u16()?;
        if let Some(previous_end) = previous {
            if end <= previous_end {
                return Err(FontError::Malformed(
                    "glyph contour endpoints are not increasing",
                ));
            }
        }
        previous = Some(end);
        end_points.push(end as usize);
    }
    let num_points = end_points.last().map_or(0, |end| end + 1);
    if num_points == 0 {
        if contour_count == 0 {
            return Ok(Vec::new());
        }
        return Err(FontError::Malformed("glyph has contours but no points"));
    }
    if num_points > MAX_GLYPH_POINTS {
        return Err(FontError::LimitExceeded {
            what: "glyph points",
            limit: MAX_GLYPH_POINTS,
        });
    }
    let instruction_length = reader.u16()? as usize;
    reader.skip(instruction_length)?;
    let mut flags = Vec::with_capacity(num_points);
    while flags.len() < num_points {
        let flag = reader.u8()?;
        flags.push(flag);
        if flag & REPEAT != 0 {
            let repeat = reader.u8()? as usize;
            if flags.len() + repeat > num_points {
                return Err(FontError::Malformed(
                    "glyph flag repeat exceeds point count",
                ));
            }
            for _ in 0..repeat {
                flags.push(flag);
            }
        }
    }
    let mut x_coords = Vec::with_capacity(num_points);
    let mut x = 0i32;
    for flag in &flags {
        let delta = if flag & X_SHORT != 0 {
            let magnitude = reader.u8()? as i32;
            if flag & X_SAME_OR_POSITIVE != 0 {
                magnitude
            } else {
                -magnitude
            }
        } else if flag & X_SAME_OR_POSITIVE != 0 {
            0
        } else {
            i32::from(reader.i16()?)
        };
        x = x
            .checked_add(delta)
            .ok_or(FontError::Malformed("glyph x coordinate overflow"))?;
        if x < -32_768 || x > 32_767 {
            return Err(FontError::Malformed("glyph x coordinate outside i16"));
        }
        x_coords.push(x);
    }
    let mut y_coords = Vec::with_capacity(num_points);
    let mut y = 0i32;
    for flag in &flags {
        let delta = if flag & Y_SHORT != 0 {
            let magnitude = reader.u8()? as i32;
            if flag & Y_SAME_OR_POSITIVE != 0 {
                magnitude
            } else {
                -magnitude
            }
        } else if flag & Y_SAME_OR_POSITIVE != 0 {
            0
        } else {
            i32::from(reader.i16()?)
        };
        y = y
            .checked_add(delta)
            .ok_or(FontError::Malformed("glyph y coordinate overflow"))?;
        if y < -32_768 || y > 32_767 {
            return Err(FontError::Malformed("glyph y coordinate outside i16"));
        }
        y_coords.push(y);
    }
    let mut glyph = Vec::with_capacity(contour_count);
    let mut start = 0usize;
    for end in end_points {
        let mut contour = Vec::with_capacity(end - start + 1);
        for index in start..=end {
            contour.push(FontPoint {
                point: Point::new(x_coords[index] as f64, y_coords[index] as f64),
                on_curve: flags[index] & ON_CURVE != 0,
            });
        }
        glyph.push(contour);
        start = end + 1;
    }
    Ok(glyph)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_points() -> GlyphPoints {
        vec![
            vec![
                FontPoint::on(Point::new(0.0, 0.0)),
                FontPoint::off(Point::new(100.0, 200.0)),
                FontPoint::on(Point::new(200.0, 0.0)),
                FontPoint::on(Point::new(200.0, -100.0)),
                FontPoint::on(Point::new(0.0, -100.0)),
            ],
            vec![
                FontPoint::on(Point::new(20.0, -20.0)),
                FontPoint::on(Point::new(20.0, -80.0)),
                FontPoint::on(Point::new(180.0, -80.0)),
                FontPoint::on(Point::new(180.0, -20.0)),
            ],
        ]
    }

    #[test]
    fn glyph_round_trip() {
        let glyph = sample_points();
        let bytes = write_glyph(&glyph).expect("write").expect("nonempty");
        let parsed = parse_glyph(&bytes).expect("parse");
        assert_eq!(glyph, parsed);
    }

    #[test]
    fn empty_glyph_has_no_bytes() {
        assert_eq!(write_glyph(&Vec::new()).expect("write"), None);
    }

    #[test]
    fn glyf_and_loca_round_trip() {
        let glyphs = vec![sample_points(), Vec::new(), sample_points()];
        let (glyf, loca) = write_glyf(&glyphs).expect("write");
        let loca_bytes = write_loca(&loca);
        let parsed_loca = parse_loca(&loca_bytes, glyphs.len(), true).expect("loca");
        assert_eq!(parsed_loca, loca);
        let parsed = parse_glyf(&glyf, &parsed_loca).expect("glyf");
        assert_eq!(parsed, glyphs);
        assert_eq!(loca[1], loca[2], "empty glyph shares its offset");
    }

    #[test]
    fn repeated_flags_are_compressed() {
        let mut glyph = Vec::new();
        let mut contour = Vec::new();
        for index in 0..64 {
            contour.push(FontPoint::on(Point::new(index as f64 * 5.0, 0.0)));
        }
        glyph.push(contour);
        let bytes = write_glyph(&glyph).expect("write").expect("glyph");
        // One contour header (10) + endpoint (2) + instruction length (2) +
        // flags (a handful of bytes) + x/y deltas.
        assert!(bytes.len() < 10 + 2 + 2 + 64 + 128);
        let parsed = parse_glyph(&bytes).expect("parse");
        assert_eq!(parsed, glyph);
    }

    #[test]
    fn composite_glyphs_are_rejected() {
        let mut bytes = write_glyph(&sample_points())
            .expect("write")
            .expect("glyph");
        bytes[0] = 0xff;
        bytes[1] = 0xff;
        assert!(matches!(
            parse_glyph(&bytes),
            Err(FontError::Unsupported(_))
        ));
    }

    #[test]
    fn malformed_contour_endpoints_are_rejected() {
        let mut bytes = write_glyph(&sample_points())
            .expect("write")
            .expect("glyph");
        // Two contours: endpoint array starts at offset 10.
        bytes[12] = 0;
        bytes[13] = 1;
        bytes[14] = 0;
        bytes[15] = 1;
        assert!(parse_glyph(&bytes).is_err());
    }

    #[test]
    fn loca_must_be_monotonic_and_bounded() {
        let bytes = write_loca(&[0, 16, 8]);
        assert!(parse_loca(&bytes, 2, true).is_err());
        let bytes = write_loca(&[0, 9999]);
        let loca = parse_loca(&bytes, 1, true).expect("loca");
        assert!(parse_glyf(&[0u8; 4], &loca).is_err());
    }

    #[test]
    fn short_loca_scales_by_two() {
        let mut writer = Writer::new();
        writer.u16(0);
        writer.u16(8);
        let offsets = parse_loca(writer.as_slice(), 1, false).expect("loca");
        assert_eq!(offsets, [0, 16]);
    }

    #[test]
    fn flag_repeat_overrun_is_rejected() {
        let mut writer = Writer::new();
        writer.i16(1);
        for _ in 0..4 {
            writer.i16(0);
        }
        writer.u16(1); // one point
        writer.u16(0); // no instructions
        writer.u8(ON_CURVE | REPEAT);
        writer.u8(10);
        assert!(parse_glyph(writer.as_slice()).is_err());
    }
}
