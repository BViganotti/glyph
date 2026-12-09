//! Variable font axes (`fvar`) and glyph variation deltas (`gvar`).
//!
//! Glyph writes one tuple per axis end with an embedded peak, no intermediate
//! region and no sparse points. Reading accepts those tuples plus shared tuples
//! and shared peak definitions, but rejects intermediate regions and sparse
//! point numbers because Glyph does not implement IUP (interpolation of
//! unmentioned points). This is documented in LIMITATIONS.md.

use std::collections::BTreeSet;

use crate::binary::{Reader, Writer};
use crate::error::{
    FontError, MAX_AXES, MAX_GLYPHS, MAX_GLYPH_POINTS, MAX_GLYPH_TUPLES, MAX_INSTANCES,
};
use crate::name::NameTable;
use crate::sfnt::{tag_string, Tag};

pub const AXIS_HIDDEN: u16 = 0x0001;
pub const PHANTOM_POINTS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    pub tag: Tag,
    pub min: f64,
    pub default: f64,
    pub max: f64,
    pub flags: u16,
    pub name_id: u16,
    pub name: String,
}

impl Axis {
    pub fn new(
        tag: Tag,
        min: f64,
        default: f64,
        max: f64,
        name: impl Into<String>,
    ) -> Self {
        Self {
            tag,
            min,
            default,
            max,
            flags: 0,
            name_id: 0,
            name: name.into(),
        }
    }

    pub fn validate(&self) -> Result<(), FontError> {
        for (what, value) in [
            ("min", self.min),
            ("default", self.default),
            ("max", self.max),
        ] {
            if !value.is_finite() {
                return Err(FontError::InvalidValue {
                    what,
                    value: i64::MAX,
                });
            }
            if value < -1_000_000.0 || value > 1_000_000.0 {
                return Err(FontError::InvalidValue {
                    what,
                    value: value as i64,
                });
            }
        }
        if self.min > self.default || self.default > self.max {
            return Err(FontError::Malformed("fvar axis range is not ordered"));
        }
        if self.tag.iter().any(|byte| *byte < 0x20 || *byte > 0x7e) {
            return Err(FontError::Malformed("fvar axis tag is not printable"));
        }
        Ok(())
    }

    /// Normalize a user-space coordinate to -1..=1 as defined by OpenType.
    #[must_use]
    pub fn normalize(&self, value: f64) -> f64 {
        if value < self.default {
            if self.default - self.min <= f64::EPSILON {
                0.0
            } else {
                ((value - self.default) / (self.default - self.min)).clamp(-1.0, 0.0)
            }
        } else if value > self.default {
            if self.max - self.default <= f64::EPSILON {
                0.0
            } else {
                ((value - self.default) / (self.max - self.default)).clamp(0.0, 1.0)
            }
        } else {
            0.0
        }
    }

    #[must_use]
    pub fn denormalize(&self, value: f64) -> f64 {
        let value = value.clamp(-1.0, 1.0);
        if value < 0.0 {
            self.default + value * (self.default - self.min)
        } else {
            self.default + value * (self.max - self.default)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NamedInstance {
    pub name_id: u16,
    pub name: String,
    pub coordinates: Vec<f64>,
    pub flags: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fvar {
    pub axes: Vec<Axis>,
    pub instances: Vec<NamedInstance>,
}

impl Fvar {
    pub fn validate(&self) -> Result<(), FontError> {
        if self.axes.len() > MAX_AXES {
            return Err(FontError::LimitExceeded {
                what: "variation axes",
                limit: MAX_AXES,
            });
        }
        if self.instances.len() > MAX_INSTANCES {
            return Err(FontError::LimitExceeded {
                what: "named instances",
                limit: MAX_INSTANCES,
            });
        }
        let mut tags = BTreeSet::new();
        for axis in &self.axes {
            axis.validate()?;
            if !tags.insert(axis.tag) {
                return Err(FontError::Malformed("duplicate fvar axis tag"));
            }
        }
        for instance in &self.instances {
            if instance.coordinates.len() != self.axes.len() {
                return Err(FontError::Malformed(
                    "fvar instance coordinate count does not match axes",
                ));
            }
            for (coordinate, axis) in instance.coordinates.iter().zip(self.axes.iter()) {
                if !coordinate.is_finite()
                    || *coordinate < axis.min
                    || *coordinate > axis.max
                {
                    return Err(FontError::Malformed(
                        "fvar instance coordinate outside the axis range",
                    ));
                }
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn normalized(&self, coordinates: &[(Tag, f64)]) -> Vec<f64> {
        self.axes
            .iter()
            .map(|axis| {
                let value = coordinates
                    .iter()
                    .find_map(|(tag, value)| (*tag == axis.tag).then_some(*value))
                    .unwrap_or(axis.default);
                axis.normalize(value)
            })
            .collect()
    }

    #[must_use]
    pub fn axis(&self, tag: Tag) -> Option<&Axis> {
        self.axes.iter().find(|axis| axis.tag == tag)
    }
}

pub fn parse_fvar(bytes: &[u8], names: &NameTable) -> Result<Fvar, FontError> {
    let mut reader = Reader::new(bytes);
    let major = reader.u16()?;
    let minor = reader.u16()?;
    if major != 1 || minor != 0 {
        return Err(FontError::Unsupported("fvar version"));
    }
    let axes_offset = reader.u16()? as usize;
    let count_size_pairs = reader.u16()?;
    if count_size_pairs != 2 {
        return Err(FontError::Malformed("fvar countSizePairs is not 2"));
    }
    let axis_count = reader.u16()? as usize;
    let axis_size = reader.u16()? as usize;
    let instance_count = reader.u16()? as usize;
    let instance_size = reader.u16()? as usize;
    if axis_count > MAX_AXES {
        return Err(FontError::LimitExceeded {
            what: "variation axes",
            limit: MAX_AXES,
        });
    }
    if instance_count > MAX_INSTANCES {
        return Err(FontError::LimitExceeded {
            what: "named instances",
            limit: MAX_INSTANCES,
        });
    }
    if axis_count > 0 && axis_size < 20 {
        return Err(FontError::Malformed("fvar axisSize is too small"));
    }
    if instance_count > 0 && instance_size < 4 + axis_count * 4 {
        return Err(FontError::Malformed("fvar instanceSize is too small"));
    }
    if axes_offset > bytes.len() {
        return Err(FontError::Malformed("fvar axes offset outside table"));
    }
    if axis_count > 0 {
        let needed = axes_offset
            .checked_add(axis_count * axis_size)
            .ok_or(FontError::Malformed("fvar axis array overflow"))?;
        if needed > bytes.len() {
            return Err(FontError::UnexpectedEof {
                offset: axes_offset,
                needed: axis_count * axis_size,
                available: bytes.len().saturating_sub(axes_offset),
            });
        }
    }
    let mut axes = Vec::with_capacity(axis_count);
    for _ in 0..axis_count {
        reader.seek(axes_offset + axes.len() * axis_size)?;
        let tag = reader.tag()?;
        let min = reader.fixed()?;
        let default = reader.fixed()?;
        let max = reader.fixed()?;
        let flags = reader.u16()?;
        let name_id = reader.u16()?;
        let axis = Axis {
            tag,
            min,
            default,
            max,
            flags,
            name_id,
            name: names
                .get(name_id)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Axis {}", tag_string(tag))),
        };
        axis.validate()?;
        axes.push(axis);
    }
    let instance_offset = axes_offset + axis_count * axis_size;
    let mut instances = Vec::with_capacity(instance_count);
    for index in 0..instance_count {
        let start = instance_offset
            .checked_add(index * instance_size)
            .ok_or(FontError::Malformed("fvar instance offset overflow"))?;
        if start + 4 + axis_count * 4 > bytes.len() {
            return Err(FontError::Malformed("fvar instance outside table"));
        }
        reader.seek(start)?;
        let name_id = reader.u16()?;
        let flags = reader.u16()?;
        let mut coordinates = Vec::with_capacity(axis_count);
        for axis in &axes {
            let value = reader.fixed()?;
            if !value.is_finite() {
                return Err(FontError::Malformed(
                    "fvar instance coordinate is not finite",
                ));
            }
            if value < axis.min || value > axis.max {
                return Err(FontError::Malformed(
                    "fvar instance coordinate outside the axis range",
                ));
            }
            coordinates.push(value);
        }
        instances.push(NamedInstance {
            name_id,
            name: names
                .get(name_id)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Instance {index}")),
            coordinates,
            flags,
        });
    }
    Ok(Fvar { axes, instances })
}

pub fn write_fvar(fvar: &Fvar) -> Result<Vec<u8>, FontError> {
    fvar.validate()?;
    let axis_count = fvar.axes.len();
    let instance_count = fvar.instances.len();
    let axes_offset = 16usize;
    let instance_offset = axes_offset + axis_count * 20;
    let instance_size = 4 + axis_count * 4;
    let total = instance_offset + instance_count * instance_size;
    let mut writer = Writer::with_capacity(total);
    writer.u16(1);
    writer.u16(0);
    writer.u16(axes_offset as u16);
    writer.u16(2);
    writer.u16(axis_count as u16);
    writer.u16(20);
    writer.u16(instance_count as u16);
    writer.u16(instance_size as u16);
    for axis in &fvar.axes {
        writer.tag(axis.tag);
        writer.fixed(axis.min);
        writer.fixed(axis.default);
        writer.fixed(axis.max);
        writer.u16(axis.flags);
        writer.u16(axis.name_id);
    }
    for instance in &fvar.instances {
        writer.u16(instance.name_id);
        writer.u16(instance.flags);
        for coordinate in &instance.coordinates {
            writer.fixed(*coordinate);
        }
    }
    debug_assert_eq!(writer.len(), total);
    Ok(writer.into_bytes())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Delta {
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TupleVariation {
    /// Normalized peak location, one entry per axis.
    pub peak: Vec<f64>,
    /// One delta per glyph point plus four phantom points.
    pub deltas: Vec<Delta>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gvar {
    pub glyphs: Vec<Vec<TupleVariation>>,
}

impl Gvar {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.glyphs.iter().all(Vec::is_empty)
    }

    pub fn validate(
        &self,
        axis_count: usize,
        point_counts: &[usize],
    ) -> Result<(), FontError> {
        if self.glyphs.len() != point_counts.len() {
            return Err(FontError::Malformed(
                "gvar glyph count does not match the font",
            ));
        }
        if self.glyphs.len() > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "gvar glyphs",
                limit: MAX_GLYPHS,
            });
        }
        for (glyph_index, tuples) in self.glyphs.iter().enumerate() {
            if tuples.len() > MAX_GLYPH_TUPLES {
                return Err(FontError::LimitExceeded {
                    what: "gvar tuples per glyph",
                    limit: MAX_GLYPH_TUPLES,
                });
            }
            let expected = point_counts[glyph_index]
                .checked_add(PHANTOM_POINTS)
                .ok_or(FontError::Malformed("gvar point count overflow"))?;
            for tuple in tuples {
                if tuple.peak.len() != axis_count {
                    return Err(FontError::Malformed("gvar peak has the wrong axis count"));
                }
                if tuple
                    .peak
                    .iter()
                    .any(|value| !value.is_finite() || value.abs() > 1.0)
                {
                    return Err(FontError::Malformed("gvar peak outside -1..1"));
                }
                if tuple.peak.iter().all(|value| value.abs() < 1e-9) {
                    return Err(FontError::Malformed("gvar peak is all zero"));
                }
                if tuple.deltas.len() != expected {
                    return Err(FontError::Malformed(
                        "gvar tuple delta count does not match glyph points plus phantoms",
                    ));
                }
            }
        }
        Ok(())
    }

    /// Total scalar for one normalized location, following the OpenType
    /// variation model for tuples without intermediate regions.
    #[must_use]
    pub fn scalar(peak: &[f64], location: &[f64]) -> f64 {
        if peak.len() != location.len() {
            return 0.0;
        }
        let mut scalar = 1.0;
        for (peak, value) in peak.iter().zip(location.iter()) {
            if peak.abs() < 1e-9 {
                continue;
            }
            if value.abs() < 1e-9 || value.signum() != peak.signum() {
                return 0.0;
            }
            let peak_abs = peak.abs().min(1.0);
            let value_abs = value.abs().min(1.0);
            let axis_scalar = if value_abs <= peak_abs {
                value_abs / peak_abs
            } else if peak_abs >= 1.0 - 1e-9 {
                1.0
            } else {
                (1.0 - value_abs) / (1.0 - peak_abs)
            };
            scalar *= axis_scalar.max(0.0);
        }
        scalar
    }

    /// Apply all tuples for one glyph at a normalized location. Deltas are in
    /// font units; rounding happens once at the end.
    #[must_use]
    pub fn glyph_delta(&self, glyph_index: usize, location: &[f64]) -> Vec<Delta> {
        let Some(tuples) = self.glyphs.get(glyph_index) else {
            return Vec::new();
        };
        let mut result: Vec<(f64, f64)> = Vec::new();
        for tuple in tuples {
            let scalar = Self::scalar(&tuple.peak, location);
            if scalar == 0.0 {
                continue;
            }
            if result.is_empty() {
                result.resize(tuple.deltas.len(), (0.0, 0.0));
            }
            for (index, delta) in tuple.deltas.iter().enumerate() {
                if let Some(entry) = result.get_mut(index) {
                    entry.0 += f64::from(delta.x) * scalar;
                    entry.1 += f64::from(delta.y) * scalar;
                }
            }
        }
        result
            .into_iter()
            .map(|(x, y)| Delta {
                x: x.round().clamp(-32_768.0, 32_767.0) as i16,
                y: y.round().clamp(-32_768.0, 32_767.0) as i16,
            })
            .collect()
    }
}

pub fn parse_gvar(
    bytes: &[u8],
    axis_count: usize,
    point_counts: &[usize],
) -> Result<Gvar, FontError> {
    if axis_count == 0 || axis_count > MAX_AXES {
        return Err(FontError::Malformed("gvar requires between 1 and 16 axes"));
    }
    let mut reader = Reader::new(bytes);
    let major = reader.u16()?;
    let minor = reader.u16()?;
    if major != 1 || minor != 0 {
        return Err(FontError::Unsupported("gvar version"));
    }
    let header_axis_count = reader.u16()? as usize;
    if header_axis_count != axis_count {
        return Err(FontError::Malformed("gvar axis count does not match fvar"));
    }
    let shared_tuple_count = reader.u16()? as usize;
    let shared_tuples_offset = reader.u32()? as usize;
    let glyph_count = reader.u16()? as usize;
    if glyph_count != point_counts.len() {
        return Err(FontError::Malformed("gvar glyph count does not match maxp"));
    }
    if glyph_count > MAX_GLYPHS {
        return Err(FontError::LimitExceeded {
            what: "gvar glyphs",
            limit: MAX_GLYPHS,
        });
    }
    let flags = reader.u16()?;
    if flags > 1 {
        return Err(FontError::Unsupported("gvar glyph data offset format"));
    }
    let data_array_offset = reader.u32()? as usize;
    let offset_size = if flags == 0 { 2 } else { 4 };
    let offsets_end = 20usize
        .checked_add((glyph_count + 1) * offset_size)
        .ok_or(FontError::Malformed("gvar offset array overflow"))?;
    if offsets_end > bytes.len() {
        return Err(FontError::Malformed("gvar offset array past end of table"));
    }
    if data_array_offset > bytes.len() || data_array_offset < offsets_end {
        return Err(FontError::Malformed(
            "gvar glyph data array offset is invalid",
        ));
    }
    let mut offsets = Vec::with_capacity(glyph_count + 1);
    for _ in 0..=glyph_count {
        let offset = if flags == 0 {
            u32::from(reader.u16()?) * 2
        } else {
            reader.u32()?
        };
        if let Some(previous) = offsets.last() {
            if offset < *previous {
                return Err(FontError::Malformed("gvar glyph offsets are not monotonic"));
            }
        }
        offsets.push(offset);
    }
    let mut shared_tuples = Vec::with_capacity(shared_tuple_count);
    if shared_tuple_count > 0 {
        if shared_tuple_count > MAX_GLYPHS {
            return Err(FontError::LimitExceeded {
                what: "gvar shared tuples",
                limit: MAX_GLYPHS,
            });
        }
        let needed = shared_tuple_count * axis_count * 2;
        let end = shared_tuples_offset
            .checked_add(needed)
            .ok_or(FontError::Malformed("gvar shared tuple range overflow"))?;
        if end > bytes.len() {
            return Err(FontError::Malformed("gvar shared tuples outside table"));
        }
        let mut tuple_reader = Reader::new(&bytes[shared_tuples_offset..end]);
        for _ in 0..shared_tuple_count {
            let mut peak = Vec::with_capacity(axis_count);
            for _ in 0..axis_count {
                peak.push(tuple_reader.f2dot14()?);
            }
            shared_tuples.push(peak);
        }
    }
    let last_offset = *offsets
        .last()
        .ok_or(FontError::Malformed("gvar has no offsets"))?;
    if data_array_offset
        .checked_add(last_offset as usize)
        .is_none_or(|end| end > bytes.len())
    {
        return Err(FontError::Malformed("gvar glyph data extends past table"));
    }
    let mut glyphs = Vec::with_capacity(glyph_count);
    for index in 0..glyph_count {
        let start = offsets[index] as usize;
        let end = offsets[index + 1] as usize;
        if end > last_offset as usize {
            return Err(FontError::Malformed("gvar glyph data offset outside table"));
        }
        if end == start {
            glyphs.push(Vec::new());
            continue;
        }
        let block_start = data_array_offset
            .checked_add(start)
            .ok_or(FontError::Malformed("gvar glyph data offset overflow"))?;
        let block_end = data_array_offset
            .checked_add(end)
            .ok_or(FontError::Malformed("gvar glyph data offset overflow"))?;
        if block_end > bytes.len() {
            return Err(FontError::Malformed("gvar glyph data extends past table"));
        }
        let block = &bytes[block_start..block_end];
        let expected_points = point_counts[index] + PHANTOM_POINTS;
        glyphs.push(parse_glyph_variations(
            block,
            axis_count,
            expected_points,
            &shared_tuples,
        )?);
    }
    let gvar = Gvar { glyphs };
    gvar.validate(axis_count, point_counts)?;
    Ok(gvar)
}

fn parse_glyph_variations(
    block: &[u8],
    axis_count: usize,
    total_points: usize,
    shared_tuples: &[Vec<f64>],
) -> Result<Vec<TupleVariation>, FontError> {
    if total_points > MAX_GLYPH_POINTS + PHANTOM_POINTS {
        return Err(FontError::LimitExceeded {
            what: "gvar points",
            limit: MAX_GLYPH_POINTS + PHANTOM_POINTS,
        });
    }
    let mut reader = Reader::new(block);
    let tuple_count_raw = reader.u16()?;
    if tuple_count_raw & 0x8000 != 0 {
        return Err(FontError::Unsupported("gvar shared point numbers"));
    }
    let tuple_count = (tuple_count_raw & 0x0fff) as usize;
    if tuple_count > MAX_GLYPH_TUPLES {
        return Err(FontError::LimitExceeded {
            what: "gvar tuples per glyph",
            limit: MAX_GLYPH_TUPLES,
        });
    }
    let data_offset = reader.u16()? as usize;
    struct Header {
        data_size: usize,
        peak: Vec<f64>,
        private_points: bool,
    }
    let mut headers = Vec::with_capacity(tuple_count);
    for _ in 0..tuple_count {
        let data_size = reader.u16()? as usize;
        let tuple_index = reader.u16()?;
        if tuple_index & 0x4000 != 0 {
            return Err(FontError::Unsupported("gvar intermediate regions"));
        }
        let peak = if tuple_index & 0x8000 != 0 {
            let mut peak = Vec::with_capacity(axis_count);
            for _ in 0..axis_count {
                peak.push(reader.f2dot14()?);
            }
            peak
        } else {
            let index = (tuple_index & 0x0fff) as usize;
            shared_tuples
                .get(index)
                .cloned()
                .ok_or(FontError::Malformed("gvar shared tuple index out of range"))?
        };
        headers.push(Header {
            data_size,
            peak,
            private_points: tuple_index & 0x2000 != 0,
        });
    }
    let headers_end = reader.position();
    if data_offset < headers_end || data_offset > block.len() {
        return Err(FontError::Malformed("gvar tuple data offset is invalid"));
    }
    let mut data_cursor = data_offset;
    let mut tuples = Vec::with_capacity(tuple_count);
    for header in headers {
        let end = data_cursor
            .checked_add(header.data_size)
            .ok_or(FontError::Malformed("gvar tuple data size overflow"))?;
        if end > block.len() {
            return Err(FontError::Malformed(
                "gvar tuple data extends past glyph block",
            ));
        }
        let data = &block[data_cursor..end];
        data_cursor = end;
        let mut data_reader = Reader::new(data);
        let points = if header.private_points {
            let points = read_packed_points(&mut data_reader, total_points)?;
            if points.len() != total_points
                || points
                    .iter()
                    .enumerate()
                    .any(|(index, point)| index != *point)
            {
                return Err(FontError::Unsupported(
                    "gvar sparse point numbers (IUP interpolation is not implemented)",
                ));
            }
            points
        } else {
            (0..total_points).collect()
        };
        let x_deltas = read_packed_deltas(&mut data_reader, points.len())?;
        let y_deltas = read_packed_deltas(&mut data_reader, points.len())?;
        let mut deltas = vec![Delta::default(); total_points];
        for (slot, point) in points.iter().enumerate() {
            deltas[*point] = Delta {
                x: x_deltas[slot],
                y: y_deltas[slot],
            };
        }
        tuples.push(TupleVariation {
            peak: header.peak,
            deltas,
        });
    }
    Ok(tuples)
}

fn read_packed_points(
    reader: &mut Reader<'_>,
    total_points: usize,
) -> Result<Vec<usize>, FontError> {
    let count = read_packed_count(reader)?;
    if count > total_points || count > MAX_GLYPH_POINTS + PHANTOM_POINTS {
        return Err(FontError::Malformed(
            "gvar point count exceeds glyph points",
        ));
    }
    let mut points = Vec::with_capacity(count);
    let mut current = 0usize;
    while points.len() < count {
        let control = reader.u8()?;
        let run = (control & 0x7f) as usize + 1;
        if points.len() + run > count {
            return Err(FontError::Malformed("gvar point run exceeds point count"));
        }
        for _ in 0..run {
            let delta = if control & 0x80 != 0 {
                reader.u16()? as usize
            } else {
                reader.u8()? as usize
            };
            current = current
                .checked_add(delta)
                .ok_or(FontError::Malformed("gvar point index overflow"))?;
            if current >= total_points {
                return Err(FontError::Malformed("gvar point index out of range"));
            }
            points.push(current);
        }
    }
    Ok(points)
}

fn read_packed_count(reader: &mut Reader<'_>) -> Result<usize, FontError> {
    let first = reader.u8()?;
    if first & 0x80 != 0 {
        Ok((usize::from(first & 0x7f) << 8) | usize::from(reader.u8()?))
    } else {
        Ok(usize::from(first))
    }
}

fn read_packed_deltas(
    reader: &mut Reader<'_>,
    count: usize,
) -> Result<Vec<i16>, FontError> {
    let mut values = Vec::with_capacity(count);
    while values.len() < count {
        let control = reader.u8()?;
        let run = (control & 0x7f) as usize + 1;
        if values.len() + run > count {
            return Err(FontError::Malformed("gvar delta run exceeds count"));
        }
        for _ in 0..run {
            let value = if control & 0x80 != 0 {
                reader.i16()?
            } else {
                i16::from(reader.i8()?)
            };
            values.push(value);
        }
    }
    Ok(values)
}

pub fn write_gvar(
    gvar: &Gvar,
    axis_count: usize,
    point_counts: &[usize],
) -> Result<Vec<u8>, FontError> {
    gvar.validate(axis_count, point_counts)?;
    if axis_count == 0 {
        return Err(FontError::Malformed("cannot write gvar without axes"));
    }
    let glyph_count = gvar.glyphs.len();
    let mut glyph_blocks: Vec<Vec<u8>> = Vec::with_capacity(glyph_count);
    let mut offsets = Vec::with_capacity(glyph_count + 1);
    offsets.push(0u32);
    let mut current = 0usize;
    for (glyph_index, tuples) in gvar.glyphs.iter().enumerate() {
        if tuples.is_empty() {
            offsets.push(current as u32);
            glyph_blocks.push(Vec::new());
            continue;
        }
        let block = encode_glyph_variations(tuples, axis_count)?;
        current = current
            .checked_add(block.len())
            .ok_or(FontError::Malformed("gvar data size overflow"))?;
        if current > u32::MAX as usize {
            return Err(FontError::LimitExceeded {
                what: "gvar data size",
                limit: u32::MAX as usize,
            });
        }
        offsets.push(current as u32);
        glyph_blocks.push(block);
        let _ = glyph_index;
    }
    let header_size = 20usize;
    let offsets_size = (glyph_count + 1) * 4;
    let data_array_offset = header_size + offsets_size;
    let mut writer = Writer::with_capacity(data_array_offset + current);
    writer.u16(1);
    writer.u16(0);
    writer.u16(axis_count as u16);
    writer.u16(0); // sharedTupleCount
    writer.u32(0); // sharedTuplesOffset
    writer.u16(glyph_count as u16);
    writer.u16(1); // long offsets
    writer.u32(data_array_offset as u32);
    for offset in &offsets {
        writer.u32(*offset);
    }
    for block in glyph_blocks {
        writer.bytes(&block);
    }
    debug_assert_eq!(writer.len(), data_array_offset + current);
    Ok(writer.into_bytes())
}

fn encode_glyph_variations(
    tuples: &[TupleVariation],
    axis_count: usize,
) -> Result<Vec<u8>, FontError> {
    let tuple_count = tuples.len();
    if tuple_count > MAX_GLYPH_TUPLES || tuple_count > 0x0fff {
        return Err(FontError::LimitExceeded {
            what: "gvar tuples per glyph",
            limit: MAX_GLYPH_TUPLES.min(0x0fff),
        });
    }
    let header_size = 4 + tuple_count * (4 + axis_count * 2);
    if header_size > u16::MAX as usize {
        return Err(FontError::LimitExceeded {
            what: "gvar glyph header",
            limit: u16::MAX as usize,
        });
    }
    let mut headers = Writer::with_capacity(tuple_count * (4 + axis_count * 2));
    let mut data = Writer::new();
    for tuple in tuples {
        let x: Vec<i16> = tuple.deltas.iter().map(|delta| delta.x).collect();
        let y: Vec<i16> = tuple.deltas.iter().map(|delta| delta.y).collect();
        let mut tuple_data = Writer::new();
        write_packed_deltas(&mut tuple_data, &x)?;
        write_packed_deltas(&mut tuple_data, &y)?;
        let size =
            u16::try_from(tuple_data.len()).map_err(|_| FontError::LimitExceeded {
                what: "gvar tuple data",
                limit: u16::MAX as usize,
            })?;
        headers.u16(size);
        headers.u16(0x8000); // embedded peak, no intermediate, no private points
        for value in &tuple.peak {
            headers.f2dot14(*value);
        }
        data.bytes(tuple_data.as_slice());
    }
    let data_offset = header_size;
    let mut writer = Writer::with_capacity(header_size + data.len());
    writer.u16(tuple_count as u16);
    writer.u16(data_offset as u16);
    writer.bytes(headers.as_slice());
    writer.bytes(data.as_slice());
    Ok(writer.into_bytes())
}

fn write_packed_deltas(writer: &mut Writer, deltas: &[i16]) -> Result<(), FontError> {
    let mut index = 0usize;
    while index < deltas.len() {
        let wide = !(-128..=127).contains(&deltas[index]);
        let mut run = 0usize;
        while index + run < deltas.len() && run < 128 {
            let value = deltas[index + run];
            let is_wide = !(-128..=127).contains(&value);
            if is_wide != wide {
                break;
            }
            run += 1;
        }
        let control = ((run - 1) as u8) | if wide { 0x80 } else { 0 };
        writer.u8(control);
        for value in &deltas[index..index + run] {
            if wide {
                writer.i16(*value);
            } else {
                writer.i8(*value as i8);
            }
        }
        index += run;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_fvar() -> Fvar {
        Fvar {
            axes: vec![
                Axis {
                    tag: *b"wght",
                    min: 100.0,
                    default: 400.0,
                    max: 900.0,
                    flags: 0,
                    name_id: 256,
                    name: "Weight".into(),
                },
                Axis {
                    tag: *b"wdth",
                    min: 75.0,
                    default: 100.0,
                    max: 125.0,
                    flags: AXIS_HIDDEN,
                    name_id: 257,
                    name: "Width".into(),
                },
            ],
            instances: Vec::new(),
        }
    }

    fn names_for(fvar: &Fvar) -> NameTable {
        let mut names = NameTable::new();
        names.set(1, "Test");
        for axis in &fvar.axes {
            names.set(axis.name_id, axis.name.clone());
        }
        names
    }

    #[test]
    fn axis_normalization_is_piecewise_linear() {
        let axis = &sample_fvar().axes[0];
        assert_eq!(axis.normalize(400.0), 0.0);
        assert!((axis.normalize(100.0) + 1.0).abs() < 1e-12);
        assert!((axis.normalize(650.0) - 0.5).abs() < 1e-12);
        assert!((axis.normalize(900.0) - 1.0).abs() < 1e-12);
        assert!((axis.denormalize(-1.0) - 100.0).abs() < 1e-9);
        assert!((axis.denormalize(0.5) - 650.0).abs() < 1e-9);
    }

    #[test]
    fn fvar_round_trip() {
        let fvar = sample_fvar();
        let names = names_for(&fvar);
        let bytes = write_fvar(&fvar).expect("write");
        let parsed = parse_fvar(&bytes, &names).expect("parse");
        assert_eq!(parsed, fvar);
        let normalized = parsed.normalized(&[(*b"wght", 650.0)]);
        assert!((normalized[0] - 0.5).abs() < 1e-12);
        assert_eq!(normalized[1], 0.0);
    }

    #[test]
    fn fvar_rejects_unsorted_axes() {
        let mut fvar = sample_fvar();
        fvar.axes[0].min = 500.0;
        assert!(fvar.validate().is_err());
    }

    #[test]
    fn fvar_instances_round_trip() {
        let mut fvar = sample_fvar();
        fvar.instances.push(NamedInstance {
            name_id: 300,
            name: "Bold".into(),
            coordinates: vec![700.0, 100.0],
            flags: 0,
        });
        let bytes = write_fvar(&fvar).expect("write");
        let mut names = names_for(&fvar);
        names.set(300, "Bold");
        let parsed = parse_fvar(&bytes, &names).expect("parse");
        assert_eq!(parsed.instances.len(), 1);
        assert_eq!(parsed.instances[0].name, "Bold");
    }

    #[test]
    fn gvar_round_trip() {
        let point_counts = [4usize, 6, 8, 0];
        let mut fixed = Gvar {
            glyphs: vec![Vec::new(); 4],
        };
        for (glyph_index, count) in point_counts.iter().enumerate() {
            if glyph_index == 1 || glyph_index == 2 {
                fixed.glyphs[glyph_index].push(TupleVariation {
                    peak: vec![if glyph_index == 1 { 1.0 } else { -1.0 }],
                    deltas: (0..count + PHANTOM_POINTS)
                        .map(|index| Delta {
                            x: index as i16,
                            y: -(index as i16),
                        })
                        .collect(),
                });
            }
        }
        let bytes = write_gvar(&fixed, 1, &point_counts).expect("write");
        let parsed = parse_gvar(&bytes, 1, &point_counts).expect("parse");
        assert_eq!(parsed, fixed);
    }

    #[test]
    fn gvar_scalar_follows_triangle_regions() {
        assert_eq!(Gvar::scalar(&[1.0], &[0.5]), 0.5);
        assert_eq!(Gvar::scalar(&[-1.0], &[-0.25]), 0.25);
        assert_eq!(Gvar::scalar(&[1.0], &[-0.25]), 0.0);
        assert_eq!(Gvar::scalar(&[0.5], &[0.25]), 0.5);
        assert_eq!(Gvar::scalar(&[0.5], &[0.75]), 0.5);
        assert_eq!(Gvar::scalar(&[0.0], &[0.5]), 1.0);
    }

    #[test]
    fn gvar_delta_accumulates_tuples() {
        let gvar = Gvar {
            glyphs: vec![vec![
                TupleVariation {
                    peak: vec![1.0],
                    deltas: vec![Delta { x: 10, y: 20 }; 5],
                },
                TupleVariation {
                    peak: vec![-1.0],
                    deltas: vec![Delta { x: 4, y: 8 }; 5],
                },
            ]],
        };
        let at_max = gvar.glyph_delta(0, &[1.0]);
        assert_eq!(at_max[0], Delta { x: 10, y: 20 });
        let at_min = gvar.glyph_delta(0, &[-1.0]);
        assert_eq!(at_min[0], Delta { x: 4, y: 8 });
        let midpoint_negative = gvar.glyph_delta(0, &[-0.5]);
        assert_eq!(midpoint_negative[0], Delta { x: 2, y: 4 });
    }

    #[test]
    fn gvar_validates_delta_lengths() {
        let gvar = Gvar {
            glyphs: vec![vec![TupleVariation {
                peak: vec![1.0],
                deltas: vec![Delta::default(); 7],
            }]],
        };
        assert!(gvar.validate(1, &[0]).is_err());
        assert!(gvar.validate(1, &[3]).is_ok());
    }

    #[test]
    fn gvar_rejects_value_outside_i16_peak() {
        let gvar = Gvar {
            glyphs: vec![vec![TupleVariation {
                peak: vec![1.5],
                deltas: vec![Delta::default(); 4],
            }]],
        };
        assert!(gvar.validate(1, &[0]).is_err());
    }

    #[test]
    fn truncated_gvar_fails_cleanly() {
        let point_counts = [1usize, 1];
        let gvar = Gvar {
            glyphs: vec![
                vec![TupleVariation {
                    peak: vec![1.0],
                    deltas: vec![Delta { x: 3, y: 4 }; 5],
                }],
                Vec::new(),
            ],
        };
        let bytes = write_gvar(&gvar, 1, &point_counts).expect("write");
        for length in 0..bytes.len() {
            let _ = parse_gvar(&bytes[..length], 1, &point_counts);
        }
    }
}
